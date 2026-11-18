use std::collections::HashMap;
use std::future::{poll_fn, Future};
use std::pin::pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use postgres_native_tls::MakeTlsConnector;
use tokio::runtime::Handle;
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
    rollback: Duration,
    #[cfg(any(test, feature = "testing"))]
    rollback_delay: Duration,
}

impl Default for TabTimeouts {
    fn default() -> Self {
        Self {
            cursor: Duration::from_secs(5 * 60),
            tab: Duration::from_secs(10 * 60),
            rollback: Duration::from_secs(5),
            #[cfg(any(test, feature = "testing"))]
            rollback_delay: Duration::ZERO,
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

    pub(super) fn close_connection(self: &Arc<Self>, runtime: &Handle, id: Option<&str>) {
        for (tab_id, tab) in self.open().iter() {
            if id.is_none_or(|id| tab.connection_id == id) && tab.begin_close() {
                let (store, tab_id, tab) = (self.clone(), tab_id.clone(), tab.clone());
                runtime.spawn(async move { store.close_tab(&tab_id, &tab).await });
            }
        }
    }

    async fn close_tab(&self, tab_id: &str, tab: &Arc<Tab>) {
        let mut permit = match tab.session.try_lock() {
            Ok(permit) => permit,
            Err(_) => {
                // Interrupt an in-flight operation so it releases the session permit.
                tab.stop();
                tab.session.lock().await
            }
        };
        self.close_session(tab_id, tab, &mut permit).await;
    }

    async fn close_session(&self, tab_id: &str, tab: &Arc<Tab>, permit: &mut Option<Session>) {
        if let Some(session) = permit.take() {
            session.close().await;
        }
        // Hold both the permit and the slot until the driver's socket is gone.
        let mut tabs = self.open();
        if tabs
            .get(tab_id)
            .is_some_and(|current| Arc::ptr_eq(current, tab))
        {
            tabs.remove(tab_id);
        }
    }
}

struct Tab {
    connection_id: String,
    database: String,
    session: Arc<AsyncMutex<Option<Session>>>,
    closing: AtomicBool,
    stop_driver: watch::Sender<bool>,
    timeouts: TabTimeouts,
    active: AsyncMutex<Option<CancelTarget>>,
    run_sequence: AtomicU64,
    cancelled: AtomicBool,
}

impl Tab {
    fn new(connection_id: &str, database: &str, timeouts: TabTimeouts) -> Arc<Self> {
        Arc::new(Self {
            connection_id: connection_id.to_owned(),
            database: database.to_owned(),
            session: Arc::default(),
            closing: AtomicBool::new(false),
            stop_driver: watch::channel(false).0,
            timeouts,
            active: AsyncMutex::default(),
            run_sequence: AtomicU64::new(0),
            cancelled: AtomicBool::new(false),
        })
    }

    fn acquire(&self) -> Result<Permit, DbError> {
        if self.is_closing() {
            return Err(DbError::invalid(BUSY));
        }
        self.session
            .clone()
            .try_lock_owned()
            .map_err(|_| DbError::invalid(BUSY))
    }

    fn begin_close(&self) -> bool {
        !self.closing.swap(true, Ordering::Relaxed)
    }

    fn is_closing(&self) -> bool {
        self.closing.load(Ordering::Relaxed)
    }

    fn stop(&self) {
        self.stop_driver.send_replace(true);
    }

    async fn activate(&self, session: &Session) {
        let mut active = self.active.lock().await;
        self.cancelled.store(false, Ordering::Relaxed);
        let sequence = self
            .run_sequence
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1);
        *active = Some(CancelTarget {
            sequence,
            token: session.client.cancel_token(),
            tls: session.tls.clone(),
        });
    }

    async fn deactivate(&self, session: &mut Session) -> Result<(), DbError> {
        // Wait for the send to finish. PostgreSQL can still deliver the cancel after that.
        self.active.lock().await.take();
        let cancelled = self.check_cancelled();
        session.usable &= cancelled.is_ok();
        cancelled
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
    sequence: u64,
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
    timeouts: TabTimeouts,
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
        let mut closed = tab.stop_driver.subscribe();
        let endpoint = Endpoint {
            host: &connection.host,
            port: connection.port,
            user: &connection.username,
            sslmode: connection.sslmode,
            password,
        };
        let (client, mut driver, tls) = tokio::select! {
            biased;
            _ = closed.wait_for(|closed| *closed) => return Err(closed_tab()),
            result = connect_raw(endpoint, &tab.database) => result?,
        };
        let notices: Notices = Arc::default();
        let driver = tokio::spawn({
            let notices = notices.clone();
            async move {
                loop {
                    let message = tokio::select! {
                        biased;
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
            timeouts: tab.timeouts,
        };
        if let Err(error) = session.initialize(connection.write_enabled).await {
            session.close().await;
            return Err(error);
        }
        Ok(session)
    }

    async fn initialize(&self, write_enabled: bool) -> Result<(), DbError> {
        let settings = self
            .client
            .query_one(
                "SELECT current_setting('standard_conforming_strings'), current_setting('client_encoding')",
                &[],
            )
            .await?;
        if settings.try_get::<_, Option<&str>>(0)? != Some("on")
            || settings.try_get::<_, Option<&str>>(1)? != Some("UTF8")
        {
            return Err(DbError::internal(
                "the server did not accept standard_conforming_strings = on and client_encoding = UTF8; the run was refused",
            ));
        }
        self.client.batch_execute(STATEMENT_TIMEOUT).await?;
        if !write_enabled {
            self.client
                .batch_execute("SET default_transaction_read_only = on")
                .await?;
        }
        Ok(())
    }

    fn stop_idle_timer(&mut self) {
        if let Some(timer) = self.idle.take() {
            timer.abort();
        }
    }

    fn is_current_idle_timer(&self) -> bool {
        self.idle
            .as_ref()
            .is_some_and(|timer| timer.id() == tokio::task::id())
    }

    fn take_notices(&self) -> Vec<DbNotice> {
        std::mem::take(&mut *lock(&self.notices))
    }

    async fn rollback(&mut self) -> Result<(), DbError> {
        self.cursor = false;
        let rollback = async {
            #[cfg(any(test, feature = "testing"))]
            if !self.timeouts.rollback_delay.is_zero() {
                tokio::time::sleep(self.timeouts.rollback_delay).await;
            }
            self.client
                .batch_execute("ROLLBACK")
                .await
                .map_err(DbError::from)
        };
        let result = tokio::time::timeout(self.timeouts.rollback, rollback)
            .await
            .unwrap_or_else(|_| {
                Err(DbError::new(
                    DbErrorKind::Timeout,
                    "Timed out rolling back PostgreSQL transaction",
                ))
            });
        self.usable &= result.is_ok();
        result
    }

    async fn close(mut self) {
        self.stop_idle_timer();
        if self.cursor && self.usable && !self.client.is_closed() {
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
            let cancellation = tab.deactivate(session).await;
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
            pg.finish_tab(&tab_id, &tab, &mut permit).await;
            result
        })
        .await
    }

    pub fn cancel(
        self: &Arc<Self>,
        tab_id: &str,
    ) -> impl Future<Output = Result<(), DbError>> + Send + 'static {
        let target = self
            .tabs
            .open()
            .get(tab_id)
            .map(|tab| (tab.clone(), tab.run_sequence.load(Ordering::Relaxed)));
        let pg = self.clone();
        async move {
            let Some((tab, sequence)) = target else {
                return Ok(());
            };
            pg.on_runtime(move |_| async move {
                let active = tab.active.lock().await;
                if let Some(target) = active.as_ref().filter(|target| target.sequence == sequence) {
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
    }

    pub async fn close_tab(self: &Arc<Self>, tab_id: &str) -> Result<(), DbError> {
        let tab = self
            .tabs
            .open()
            .get(tab_id)
            .filter(|tab| tab.begin_close())
            .cloned();
        let Some(tab) = tab else {
            return Ok(());
        };
        let tab_id = tab_id.to_owned();
        self.on_runtime(move |pg| async move {
            pg.tabs.close_tab(&tab_id, &tab).await;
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
        let mut all = lock(&self.tabs.timeouts);
        let timeouts = all.entry(tab_id.to_owned()).or_default();
        timeouts.cursor = cursor;
        timeouts.tab = tab;
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn set_tab_cleanup_timing(&self, tab_id: &str, deadline: Duration, delay: Duration) {
        let mut all = lock(&self.tabs.timeouts);
        let timeouts = all.entry(tab_id.to_owned()).or_default();
        timeouts.rollback = deadline;
        timeouts.rollback_delay = delay;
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
        let (connection, checked, tab, mut permit) = loop {
            let (old_tab, mut old_permit) = {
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
                if let Some((tab, permit)) = previous {
                    if tab.connection_id == connection_id && tab.database == database {
                        break (connection, checked, tab, permit);
                    }
                    if tab.connection_id != connection_id {
                        check_tab_limit(&tabs, connection_id)?;
                    }
                    (tab, permit)
                } else {
                    check_tab_limit(&tabs, connection_id)?;
                    let tab = Tab::new(connection_id, database, self.tabs.timeouts(tab_id));
                    let permit = tab.acquire()?;
                    tabs.insert(tab_id.to_owned(), tab.clone());
                    break (connection, checked, tab, permit);
                }
            };
            // A database or saved connection switch must release the old client's slot first.
            self.tabs
                .close_session(tab_id, &old_tab, &mut old_permit)
                .await;
            if old_tab.is_closing() {
                return Err(closed_tab());
            }
        };
        let outcome = async {
            if permit
                .as_ref()
                .is_some_and(|session| !session.usable || session.client.is_closed())
            {
                if let Some(session) = permit.take() {
                    session.close().await;
                }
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
        self.finish_tab(tab_id, &tab, &mut permit).await;
        outcome
    }

    fn lock_tab(&self, tab_id: &str) -> Result<Option<(Arc<Tab>, Permit)>, DbError> {
        self.tabs
            .open()
            .get(tab_id)
            .filter(|tab| !tab.is_closing())
            .map(|tab| tab.acquire().map(|permit| (tab.clone(), permit)))
            .transpose()
    }

    async fn finish_tab(
        self: &Arc<Self>,
        tab_id: &str,
        tab: &Arc<Tab>,
        permit: &mut Option<Session>,
    ) {
        let Some(session) = permit
            .as_mut()
            .filter(|session| session.usable && !session.client.is_closed() && !tab.is_closing())
        else {
            self.tabs.close_session(tab_id, tab, permit).await;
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
                    let (Some(pg), Some(tab)) = (pg.upgrade(), tab.upgrade()) else {
                        return;
                    };
                    let mut permit = tab.session.lock().await;
                    let Some(session) = permit.as_mut().filter(|s| s.is_current_idle_timer())
                    else {
                        return;
                    };
                    if session.rollback().await.is_err() {
                        session.idle = None; // this task is the timer being removed
                        pg.tabs.close_session(&tab_id, &tab, &mut permit).await;
                        return;
                    }
                }
                sleep_until(expires).await;
                let (Some(pg), Some(tab)) = (pg.upgrade(), tab.upgrade()) else {
                    return;
                };
                let mut permit = tab.session.lock().await;
                let Some(session) = permit.as_mut().filter(|s| s.is_current_idle_timer()) else {
                    return;
                };
                session.idle = None; // this task is the timer being removed
                pg.tabs.close_session(&tab_id, &tab, &mut permit).await;
            })
            .abort_handle(),
        );
    }
}

fn check_tab_limit(tabs: &HashMap<String, Arc<Tab>>, connection_id: &str) -> Result<(), DbError> {
    let count = tabs
        .values()
        .filter(|tab| tab.connection_id == connection_id)
        .count();
    if count >= 8 {
        return Err(DbError::invalid(
            "too many open query tabs for this connection",
        ));
    }
    Ok(())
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
                rows_affected: if raw.columns.is_empty() || stmt.kind != DbStatementKind::Read {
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
    let cancellation = tab.deactivate(session).await;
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
    #[tokio::test]
    async fn disconnect_keeps_a_tab_registered_while_it_holds_the_session_permit() {
        let pg = PgClient::new(
            Arc::new(crate::db::Db::open_in_memory().unwrap()),
            Arc::new(super::super::secrets::MemoryStore::default()),
            tokio::runtime::Handle::current(),
        );
        let tab = Tab::new("connection", "database", TabTimeouts::default());
        let permit = tab.acquire().unwrap();
        pg.tabs.open().insert("tab".to_owned(), tab);

        pg.disconnect("connection");
        assert!(pg.tabs.open().contains_key("tab"));
        drop(permit);
        tokio::time::timeout(Duration::from_secs(1), async {
            while pg.tabs.open().contains_key("tab") {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
    }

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
