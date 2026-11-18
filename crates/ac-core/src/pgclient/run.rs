use std::collections::HashMap;
use std::future::poll_fn;
use std::pin::pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use postgres_native_tls::MakeTlsConnector;
use tokio::sync::{watch, Mutex as AsyncMutex, OwnedMutexGuard};
use tokio::task::{AbortHandle, JoinHandle};
use tokio::time::{sleep_until, Instant as Deadline};
use tokio_postgres::{AsyncMessage, CancelToken, Client, SimpleQueryMessage};

use super::connect::{connect_raw, Endpoint};
use super::model::{
    DbColumnMeta, DbConnection, DbError, DbErrorKind, DbExplain, DbHistoryEntry, DbNotice, DbPage,
    DbQuerySource, DbResult, DbRun,
};
use super::script::{self, DbGuard, DbRejectReason, DbRejection, DbStatement, DbStatementKind};
use super::{get_connection, history, PgClient};
use crate::ids::{new_id, now_rfc3339};

const PAGE_ROWS: usize = 1_000;
const BUFFER_ROWS: usize = 10_000;
const FETCH: &str = "FETCH 1000 FROM ac_cursor";
const DECLARE: &str = "DECLARE ac_cursor NO SCROLL CURSOR FOR ";
const STATEMENT_TIMEOUT: &str = "SET statement_timeout = '5min'"; // ponytail: until the S-DB-7 setting exists
const BUSY: &str = "a query is already running in this tab";

type Notices = Arc<Mutex<Vec<DbNotice>>>;
type Permit = OwnedMutexGuard<Option<Session>>;

#[derive(Clone, Copy)]
struct TabTimeouts {
    cursor: Duration,
    tab: Duration,
}

impl Default for TabTimeouts {
    fn default() -> Self {
        Self {
            cursor: Duration::from_secs(5 * 60),
            tab: Duration::from_secs(10 * 60),
        }
    }
}

#[derive(Default)]
pub(super) struct TabStore {
    open: Mutex<HashMap<String, Arc<Tab>>>,
    #[cfg(any(test, feature = "testing"))]
    timeouts: Mutex<HashMap<String, TabTimeouts>>,
}

impl TabStore {
    fn open(&self) -> MutexGuard<'_, HashMap<String, Arc<Tab>>> {
        lock(&self.open)
    }

    fn timeouts(&self, _tab_id: &str) -> TabTimeouts {
        #[cfg(any(test, feature = "testing"))]
        if let Some(timeouts) = lock(&self.timeouts).remove(_tab_id) {
            return timeouts;
        }
        TabTimeouts::default()
    }

    pub(super) fn close_connection(&self, id: Option<&str>) {
        self.open().retain(|_, tab| {
            let keep = id.is_some_and(|id| tab.connection_id != id);
            if !keep {
                tab.stop();
            }
            keep
        });
    }
}

struct Tab {
    connection_id: String,
    database: String,
    session: Arc<AsyncMutex<Option<Session>>>,
    closed: watch::Sender<bool>,
    timeouts: TabTimeouts,
    active: AsyncMutex<Option<CancelTarget>>,
    cancelled: AtomicBool,
}

impl Tab {
    fn new(connection_id: &str, database: &str, timeouts: TabTimeouts) -> Arc<Self> {
        Arc::new(Self {
            connection_id: connection_id.to_owned(),
            database: database.to_owned(),
            session: Arc::default(),
            closed: watch::channel(false).0,
            timeouts,
            active: AsyncMutex::default(),
            cancelled: AtomicBool::new(false),
        })
    }

    fn acquire(&self) -> Result<Permit, DbError> {
        self.session
            .clone()
            .try_lock_owned()
            .map_err(|_| DbError::invalid(BUSY))
    }

    fn stop(&self) {
        self.closed.send_replace(true);
    }

    async fn activate(&self, session: &Session) {
        self.cancelled.store(false, Ordering::Relaxed);
        *self.active.lock().await = Some(CancelTarget {
            token: session.client.cancel_token(),
            tls: session.tls.clone(),
        });
    }

    async fn deactivate(&self) -> Result<(), DbError> {
        // Wait for an in-flight protocol cancel before issuing ROLLBACK or admitting another run.
        self.active.lock().await.take();
        self.check_cancelled()
    }

    fn check_cancelled(&self) -> Result<(), DbError> {
        if self.cancelled.load(Ordering::Relaxed) {
            return Err(DbError::new(
                DbErrorKind::Cancelled,
                "canceling statement due to user request",
            ));
        }
        Ok(())
    }
}

struct CancelTarget {
    token: CancelToken,
    tls: MakeTlsConnector,
}

struct Session {
    client: Client,
    driver: JoinHandle<()>,
    tls: MakeTlsConnector,
    notices: Notices,
    cursor: bool,
    idle: Option<AbortHandle>,
    usable: bool,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop_idle_timer();
        self.driver.abort();
    }
}

impl Session {
    async fn open(
        tab: &Tab,
        connection: &DbConnection,
        password: Option<&str>,
    ) -> Result<Self, DbError> {
        let mut closed = tab.closed.subscribe();
        let endpoint = Endpoint {
            host: &connection.host,
            port: connection.port,
            user: &connection.username,
            sslmode: connection.sslmode,
            password,
        };
        let (client, mut driver, tls) = tokio::select! {
            _ = closed.wait_for(|closed| *closed) => return Err(closed_tab()),
            result = connect_raw(endpoint, &tab.database) => result?,
        };
        let notices: Notices = Arc::default();
        let driver = tokio::spawn({
            let notices = notices.clone();
            async move {
                loop {
                    let message = tokio::select! {
                        _ = closed.wait_for(|closed| *closed) => break,
                        message = poll_fn(|cx| driver.poll_message(cx)) => message,
                    };
                    match message {
                        Some(Ok(AsyncMessage::Notice(notice))) => lock(&notices).push(DbNotice {
                            severity: notice.severity().to_owned(),
                            message: notice.message().to_owned(),
                            detail: notice.detail().map(str::to_owned),
                            hint: notice.hint().map(str::to_owned),
                        }),
                        Some(Ok(_)) => {}
                        Some(Err(_)) | None => break,
                    }
                }
            }
        });
        let session = Self {
            client,
            driver,
            tls,
            notices,
            cursor: false,
            idle: None,
            usable: true,
        };
        session.client.batch_execute(STATEMENT_TIMEOUT).await?;
        if !connection.write_enabled {
            session
                .client
                .batch_execute("SET default_transaction_read_only = on")
                .await?;
        }
        Ok(session)
    }

    fn stop_idle_timer(&mut self) {
        if let Some(timer) = self.idle.take() {
            timer.abort();
        }
    }

    fn take_notices(&self) -> Vec<DbNotice> {
        std::mem::take(&mut *lock(&self.notices))
    }

    async fn rollback(&mut self) -> Result<(), DbError> {
        self.cursor = false;
        let result = self.client.batch_execute("ROLLBACK").await;
        self.usable &= result.is_ok();
        Ok(result?)
    }

    async fn close(mut self) {
        self.stop_idle_timer();
        if self.cursor {
            let _ = self.rollback().await;
        }
        self.driver.abort();
        let _ = (&mut self.driver).await;
    }

    /// An unexpected driver error can leave the protocol in COPY mode or otherwise unable to accept ROLLBACK.
    /// Closing the socket in that case lets PostgreSQL roll back the transaction itself.
    async fn recover(&mut self, error: &DbError, transaction: bool) {
        self.usable &= !matches!(
            error.kind,
            DbErrorKind::Closed | DbErrorKind::Connect | DbErrorKind::Internal
        );
        if transaction && self.usable {
            let _ = self.rollback().await;
        }
    }

    async fn parser_settings(&self, transaction: bool) -> Result<(), DbError> {
        // Keep the server's SQL lexer aligned with script::check, even after a user statement changes a setting.
        let sql = if transaction {
            "SET LOCAL standard_conforming_strings = on; SET LOCAL client_encoding = 'UTF8'"
        } else {
            "SET standard_conforming_strings = on; SET client_encoding = 'UTF8'"
        };
        Ok(self.client.batch_execute(sql).await?)
    }

    async fn describe(
        &self,
        sql: &str,
        columns: &mut [DbColumnMeta],
        transaction: bool,
    ) -> Result<(), DbError> {
        if columns.is_empty() {
            return Ok(());
        }
        if transaction {
            // An unsuccessful extended-protocol parse aborts the current transaction without a savepoint.
            self.client.batch_execute("SAVEPOINT ac_describe").await?;
        }
        match self.client.prepare(sql).await {
            Ok(statement) => {
                for (column, info) in columns.iter_mut().zip(statement.columns()) {
                    column.type_name = info.type_().name().to_owned();
                }
            }
            Err(_) if transaction => {
                self.client
                    .batch_execute("ROLLBACK TO SAVEPOINT ac_describe")
                    .await?
            }
            Err(_) => {}
        }
        if transaction {
            self.client
                .batch_execute("RELEASE SAVEPOINT ac_describe")
                .await?;
        }
        Ok(())
    }
}

impl PgClient {
    pub async fn run(
        self: &Arc<Self>,
        tab_id: &str,
        connection_id: &str,
        database: &str,
        sql: &str,
        explain: Option<DbExplain>,
    ) -> Result<DbRun, DbError> {
        let (tab_id, connection_id, database, sql) = (
            tab_id.to_owned(),
            connection_id.to_owned(),
            database.to_owned(),
            sql.to_owned(),
        );
        self.on_runtime(move |pg| async move {
            let start = Instant::now();
            let id = new_id();
            let started_at = now_rfc3339();
            let result = pg
                .run_tab(&tab_id, &connection_id, &database, &sql, explain)
                .await;
            let rows = result
                .as_ref()
                .ok()
                .and_then(|run| run.results.last())
                .map(|result| {
                    if result.columns.is_empty() {
                        result.rows_affected.unwrap_or_default()
                    } else {
                        result.rows.len() as u64
                    }
                });
            let entry = DbHistoryEntry {
                id,
                sql,
                source: DbQuerySource::User,
                session_id: None,
                started_at,
                duration_ms: Some(elapsed_ms(start)),
                rows,
                error: result.as_ref().err().map(|error| error.message.clone()),
            };
            if let Err(error) = history::record(&pg.db, &connection_id, &entry) {
                // Preserve the query outcome, especially if the transaction has already committed.
                tracing::warn!(%error, "Could not record PostgreSQL query history");
            }
            result
        })
        .await
    }

    pub async fn fetch(self: &Arc<Self>, tab_id: &str) -> Result<DbPage, DbError> {
        let (tab, mut permit) = self.lock_tab(tab_id)?.ok_or_else(expired)?;
        if !permit.as_ref().is_some_and(|session| session.cursor) {
            return Err(expired());
        }
        let tab_id = tab_id.to_owned();
        self.on_runtime(move |pg| async move {
            let session = permit.as_mut().expect("the cursor has a session");
            session.stop_idle_timer();
            session.take_notices();
            tab.activate(session).await;
            let result = read_text(&session.client, FETCH, PAGE_ROWS)
                .await
                .map_err(|e| query_error(e, &tab, "", 0, 0));
            let cancellation = tab.deactivate().await;
            let result = match result.and_then(|page| cancellation.map(|()| page)) {
                Ok(page) => {
                    let has_more = page.rows.len() == PAGE_ROWS;
                    let ended = if has_more {
                        Ok(())
                    } else {
                        session.rollback().await
                    };
                    ended.map(|()| DbPage {
                        rows: page.rows,
                        has_more,
                        notices: session.take_notices(),
                    })
                }
                Err(error) => {
                    session.recover(&error, true).await;
                    Err(error)
                }
            };
            pg.finish_tab(&tab_id, &tab, &mut permit);
            result
        })
        .await
    }

    pub async fn cancel(self: &Arc<Self>, tab_id: &str) -> Result<(), DbError> {
        let tab = self.tabs.open().get(tab_id).cloned();
        let Some(tab) = tab else {
            return Ok(());
        };
        self.on_runtime(move |_| async move {
            let active = tab.active.lock().await;
            if let Some(target) = active.as_ref() {
                tab.cancelled.store(true, Ordering::Relaxed);
                tokio::time::timeout(
                    Duration::from_secs(1),
                    target.token.cancel_query(target.tls.clone()),
                )
                .await
                .map_err(|_| {
                    DbError::new(
                        DbErrorKind::Timeout,
                        "Timed out sending PostgreSQL cancel request",
                    )
                })??;
            }
            Ok(())
        })
        .await
    }

    pub async fn close_tab(self: &Arc<Self>, tab_id: &str) -> Result<(), DbError> {
        let tab = self.tabs.open().remove(tab_id);
        let Some(tab) = tab else {
            return Ok(());
        };
        self.on_runtime(move |_| async move {
            match tab.acquire() {
                Ok(mut permit) => {
                    if let Some(session) = permit.take() {
                        session.close().await;
                    }
                }
                Err(_) => tab.stop(),
            }
            Ok(())
        })
        .await
    }

    pub fn history(
        &self,
        connection_id: &str,
        limit: i64,
        before: Option<&str>,
    ) -> Result<Vec<DbHistoryEntry>, DbError> {
        history::list(&self.db, connection_id, limit, before)
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn set_tab_timeouts(&self, tab_id: &str, cursor: Duration, tab: Duration) {
        lock(&self.tabs.timeouts).insert(tab_id.to_owned(), TabTimeouts { cursor, tab });
    }

    async fn run_tab(
        self: &Arc<Self>,
        tab_id: &str,
        connection_id: &str,
        database: &str,
        sql: &str,
        explain: Option<DbExplain>,
    ) -> Result<DbRun, DbError> {
        let start = Instant::now();
        let (connection, checked, tab, mut permit, previous) = {
            // Saving/deleting takes these locks in the same order. A run cannot reserve an obsolete connection.
            let db = self.db.conn();
            let connection = get_connection(&db, connection_id)?;
            let mut tabs = self.tabs.open();
            let previous = tabs
                .get(tab_id)
                .map(|tab| tab.acquire().map(|permit| (tab.clone(), permit)))
                .transpose()?;
            let guard = if connection.write_enabled {
                DbGuard::Write
            } else {
                DbGuard::ReadOnly
            };
            let checked = script::check(sql, guard).map_err(rejected)?;
            if explain.is_some() && checked.len() != 1 {
                return Err(DbError::invalid("EXPLAIN requires exactly one statement"));
            }
            let (tab, permit, previous) = match previous {
                Some((tab, permit))
                    if tab.connection_id == connection_id && tab.database == database =>
                {
                    (tab, permit, None)
                }
                previous => {
                    let count = tabs
                        .values()
                        .filter(|tab| tab.connection_id == connection_id)
                        .count();
                    let reuse_slot = previous
                        .as_ref()
                        .is_some_and(|(tab, _)| tab.connection_id == connection_id);
                    if count >= 8 && !reuse_slot {
                        return Err(DbError::invalid(
                            "too many open query tabs for this connection",
                        ));
                    }
                    let tab = Tab::new(connection_id, database, self.tabs.timeouts(tab_id));
                    let permit = tab.acquire()?;
                    tabs.insert(tab_id.to_owned(), tab.clone());
                    (tab, permit, previous)
                }
            };
            (connection, checked, tab, permit, previous)
        };
        if let Some((_old_tab, mut previous)) = previous {
            if let Some(session) = previous.take() {
                session.close().await;
            }
        }
        let outcome = async {
            if permit
                .as_ref()
                .is_some_and(|session| session.client.is_closed())
            {
                permit.take();
            }
            if permit.is_none() {
                let password = self.secrets.get(connection_id)?;
                *permit = Some(Session::open(&tab, &connection, password.as_deref()).await?);
            }
            let session = permit.as_mut().expect("session was opened");
            session.stop_idle_timer();
            session.take_notices();
            if session.cursor {
                session.rollback().await?;
            }
            execute(session, &tab, &connection, sql, &checked, explain, start).await
        }
        .await;
        self.finish_tab(tab_id, &tab, &mut permit);
        outcome
    }

    fn lock_tab(&self, tab_id: &str) -> Result<Option<(Arc<Tab>, Permit)>, DbError> {
        self.tabs
            .open()
            .get(tab_id)
            .map(|tab| tab.acquire().map(|permit| (tab.clone(), permit)))
            .transpose()
    }

    fn finish_tab(self: &Arc<Self>, tab_id: &str, tab: &Arc<Tab>, permit: &mut Option<Session>) {
        let Some(session) = permit.as_mut().filter(|session| {
            session.usable && !session.client.is_closed() && !*tab.closed.borrow()
        }) else {
            permit.take();
            self.remove_tab(tab_id, tab);
            return;
        };
        let now = Deadline::now();
        let expires = now + tab.timeouts.tab;
        let cursor_expires = now + tab.timeouts.cursor;
        let has_cursor = session.cursor;
        let (pg, tab, tab_id) = (Arc::downgrade(self), Arc::downgrade(tab), tab_id.to_owned());
        session.idle = Some(
            tokio::spawn(async move {
                if has_cursor && cursor_expires < expires {
                    sleep_until(cursor_expires).await;
                    let Some(tab) = tab.upgrade() else {
                        return;
                    };
                    let mut permit = tab.session.lock().await;
                    if let Some(session) = permit.as_mut() {
                        let _ = session.rollback().await;
                    }
                }
                sleep_until(expires).await;
                let (Some(pg), Some(tab)) = (pg.upgrade(), tab.upgrade()) else {
                    return;
                };
                let mut permit = tab.session.lock().await;
                pg.remove_tab(&tab_id, &tab);
                if let Some(mut session) = permit.take() {
                    session.idle = None; // this task is the timer being removed
                    session.close().await;
                }
            })
            .abort_handle(),
        );
    }

    fn remove_tab(&self, tab_id: &str, tab: &Arc<Tab>) {
        let mut tabs = self.tabs.open();
        if tabs
            .get(tab_id)
            .is_some_and(|current| Arc::ptr_eq(current, tab))
        {
            tabs.remove(tab_id);
        }
    }
}

async fn execute(
    session: &mut Session,
    tab: &Tab,
    connection: &DbConnection,
    sql: &str,
    checked: &[DbStatement],
    explain: Option<DbExplain>,
    start: Instant,
) -> Result<DbRun, DbError> {
    let read_only = !connection.write_enabled
        || checked
            .iter()
            .all(|stmt| stmt.kind == DbStatementKind::Read);
    let transaction = explain.is_some()
        || read_only
        || checked
            .first()
            .is_none_or(|stmt| stmt.kind != DbStatementKind::Alone);
    let commit = !read_only && explain.is_none();
    tab.activate(session).await;
    let result = async {
        if transaction {
            let begin = if read_only {
                "BEGIN READ ONLY"
            } else {
                "BEGIN"
            };
            session
                .client
                .batch_execute(begin)
                .await
                .map_err(|e| query_error(e, tab, "", 0, 0))?;
        }
        let mut results = Vec::new();
        let mut plan = None;
        for (index, (stmt, text)) in checked
            .iter()
            .zip(statement_texts(sql, checked))
            .enumerate()
        {
            tab.check_cancelled()?;
            session.parser_settings(transaction).await?;
            tab.check_cancelled()?;
            let started = Instant::now();
            if let Some(explain) = explain {
                let prefix = if explain.analyze {
                    "EXPLAIN (FORMAT JSON, ANALYZE) "
                } else {
                    "EXPLAIN (FORMAT JSON) "
                };
                let query = format!("{prefix}{text}");
                let raw = read_text(&session.client, &query, 1)
                    .await
                    .map_err(|e| query_error(e, tab, text, stmt.from, prefix.len()))?;
                plan = raw
                    .rows
                    .into_iter()
                    .next()
                    .and_then(|row| row.into_iter().next())
                    .flatten();
                continue;
            }
            let paged = read_only && index + 1 == checked.len() && script::cursor_ok(stmt);
            let (query, limit) = if paged {
                session
                    .client
                    .batch_execute(&format!("{DECLARE}{text}"))
                    .await
                    .map_err(|e| query_error(e, tab, text, stmt.from, DECLARE.len()))?;
                tab.check_cancelled()?;
                (FETCH, PAGE_ROWS)
            } else {
                (text, BUFFER_ROWS)
            };
            let mut raw = read_text(&session.client, query, limit)
                .await
                .map_err(|e| query_error(e, tab, text, stmt.from, 0))?;
            tab.check_cancelled()?;
            session
                .describe(text, &mut raw.columns, transaction)
                .await?;
            let has_more = paged && raw.rows.len() == PAGE_ROWS;
            if raw.truncated {
                lock(&session.notices).push(DbNotice {
                    severity: "NOTICE".to_owned(),
                    message: format!("Result truncated to {BUFFER_ROWS} rows"),
                    detail: None,
                    hint: None,
                });
            }
            results.push(DbResult {
                statement: index as u32,
                keyword: stmt.keyword.clone(),
                rows_affected: if raw.columns.is_empty()
                    || matches!(
                        stmt.keyword.as_str(),
                        "INSERT" | "UPDATE" | "DELETE" | "MERGE"
                    ) {
                    raw.affected
                } else {
                    None
                },
                columns: raw.columns,
                rows: raw.rows,
                has_more,
                truncated: raw.truncated,
                duration_ms: elapsed_ms(started),
            });
        }
        Ok((results, plan))
    }
    .await;
    let cancellation = tab.deactivate().await;
    let (results, plan) = match result.and_then(|value| cancellation.map(|()| value)) {
        Ok(value) => value,
        Err(error) => {
            session.recover(&error, transaction).await;
            return Err(error);
        }
    };
    session.cursor = results.last().is_some_and(|result| result.has_more);
    if transaction && !session.cursor {
        if commit {
            if let Err(error) = session.client.batch_execute("COMMIT").await {
                let error = DbError::from(error);
                session.recover(&error, true).await;
                return Err(error);
            }
        } else {
            session.rollback().await?;
        }
    }
    Ok(DbRun {
        results,
        notices: session.take_notices(),
        read_only,
        plan,
        duration_ms: elapsed_ms(start),
    })
}

#[derive(Default)]
struct TextResult {
    columns: Vec<DbColumnMeta>,
    rows: Vec<Vec<Option<String>>>,
    affected: Option<u64>,
    truncated: bool,
}

async fn read_text(
    client: &Client,
    sql: &str,
    limit: usize,
) -> Result<TextResult, tokio_postgres::Error> {
    let mut stream = pin!(client.simple_query_raw(sql).await?);
    let mut result = TextResult::default();
    while let Some(message) = stream.next().await {
        match message? {
            SimpleQueryMessage::RowDescription(columns) => {
                result.columns = columns
                    .iter()
                    .map(|column| DbColumnMeta {
                        name: column.name().to_owned(),
                        type_name: String::new(),
                    })
                    .collect();
            }
            SimpleQueryMessage::Row(row) if result.rows.len() < limit => {
                result.rows.push(
                    (0..row.len())
                        .map(|index| row.try_get(index).map(|value| value.map(str::to_owned)))
                        .collect::<Result<_, _>>()?,
                );
            }
            SimpleQueryMessage::Row(_) => result.truncated = true,
            SimpleQueryMessage::CommandComplete(rows) => result.affected = Some(rows),
            _ => {}
        }
    }
    Ok(result)
}

fn statement_texts<'a>(sql: &'a str, checked: &'a [DbStatement]) -> impl Iterator<Item = &'a str> {
    let mut chars = sql.char_indices().peekable();
    let mut utf16 = 0;
    let mut byte_at = move |target| {
        while utf16 < target {
            utf16 += chars
                .next()
                .expect("statement offset inside its script")
                .1
                .len_utf16() as u32;
        }
        chars.peek().map_or(sql.len(), |(byte, _)| *byte)
    };
    checked
        .iter()
        .map(move |stmt| &sql[byte_at(stmt.from)..byte_at(stmt.to)])
}

fn query_error(
    error: tokio_postgres::Error,
    tab: &Tab,
    sql: &str,
    start: u32,
    prefix: usize,
) -> DbError {
    let mut error = DbError::from(error);
    if error.sqlstate.as_deref() == Some("57014") && tab.cancelled.load(Ordering::Relaxed) {
        error.kind = DbErrorKind::Cancelled;
    }
    error.position = error
        .position
        .and_then(|position| script_position(sql, start, prefix, position));
    error
}

fn script_position(sql: &str, start: u32, prefix: usize, position: u32) -> Option<u32> {
    let chars_before = (position as usize).checked_sub(prefix + 1)?;
    let mut chars = sql.chars();
    let units_before: usize =
        (0..chars_before).try_fold(0, |units, _| Some(units + chars.next()?.len_utf16()))?;
    Some(start.saturating_add(units_before as u32).saturating_add(1))
}

fn rejected(rejection: DbRejection) -> DbError {
    let reason = match rejection.reason {
        DbRejectReason::TransactionControl => "transaction_control",
        DbRejectReason::MustRunAlone => "must_run_alone",
        DbRejectReason::Copy => "copy",
        DbRejectReason::Call => "call",
        DbRejectReason::DoBlock => "do_block",
        DbRejectReason::SessionChange => "session_change",
        DbRejectReason::AgentForbidden => "agent_forbidden",
    };
    let mut error = DbError::new(
        DbErrorKind::Rejected,
        format!("{reason}: {}", rejection.token),
    );
    error.rejection = Some(rejection);
    error
}

fn expired() -> DbError {
    DbError::new(
        DbErrorKind::Expired,
        "the result was closed; run the query again",
    )
}

fn closed_tab() -> DbError {
    DbError::new(DbErrorKind::Closed, "the query tab was closed")
}

fn elapsed_ms(start: Instant) -> u64 {
    start.elapsed().as_millis().try_into().unwrap_or(u64::MAX)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    // S-DB-3
    #[test]
    fn positions_include_the_statement_start_and_utf16_width() {
        assert_eq!(script_position("SELECT '😀', x", 31, 0, 13), Some(45));
        assert_eq!(
            script_position(
                "SELECT '😀', x",
                31,
                DECLARE.len(),
                13 + DECLARE.len() as u32
            ),
            Some(45)
        );
        assert_eq!(script_position("SELECT", 31, DECLARE.len(), 2), None);
        let sql = "SELECT '😀';\n -- 😀\n SELECT x";
        assert_eq!(
            statement_texts(sql, &script::split(sql)).collect::<Vec<_>>(),
            ["SELECT '😀'", "SELECT x"]
        );
    }
}
