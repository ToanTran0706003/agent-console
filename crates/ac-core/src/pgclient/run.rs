use std::collections::HashMap;
use std::future::{poll_fn, Future};
use std::pin::pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use postgres_native_tls::MakeTlsConnector;
use tokio::runtime::Handle;
use tokio::sync::{watch, Mutex as AsyncMutex, Notify, OwnedMutexGuard};
use tokio::task::{AbortHandle, JoinHandle};
use tokio::time::{sleep_until, Instant as Deadline};
use tokio_postgres::{AsyncMessage, CancelToken, Client, SimpleQueryMessage};

use super::connect::{connect_raw, Endpoint};
use super::model::{
    DbColumnMeta, DbConnection, DbError, DbErrorKind, DbExplain, DbHistoryEntry, DbNotice, DbPage,
    DbQuerySource, DbResult, DbRun,
};
use super::script::{self, DbGuard, DbRejection, DbStatement, DbStatementKind};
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
    state: Mutex<Tabs>,
    #[cfg(any(test, feature = "testing"))]
    timeouts: Mutex<HashMap<String, TabTimeouts>>,
    #[cfg(any(test, feature = "testing"))]
    preparation_pauses: Mutex<HashMap<(String, bool), PreparationPause>>,
}

#[cfg(any(test, feature = "testing"))]
type PreparationPause = (
    tokio::sync::oneshot::Sender<()>,
    tokio::sync::oneshot::Receiver<()>,
);

#[derive(Default)]
struct Tabs {
    open: HashMap<String, TabEntry>,
    pending: HashMap<String, PendingRun>,
    sequence: u64,
}

struct PendingRun {
    ticket: RunTicket,
    connection_id: Option<String>,
    export_cancel: Option<watch::Sender<bool>>,
}

struct RunTicket {
    sequence: u64,
    cancelled: bool,
    closed: bool,
}

pub(super) struct Reservation {
    store: Arc<TabStore>,
    tab_id: String,
    sequence: u64,
}

impl Reservation {
    fn take(&self, tabs: &mut Tabs) -> Result<RunTicket, DbError> {
        let ticket = tabs
            .pending
            .remove(&self.tab_id)
            .expect("the reservation owns the pending ticket")
            .ticket;
        debug_assert_eq!(ticket.sequence, self.sequence);
        if ticket.closed {
            return Err(closed_tab());
        }
        if ticket.cancelled {
            return Err(cancelled());
        }
        Ok(ticket)
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        // An unpolled future releases its ticket without affecting a later run of the same tab.
        let mut tabs = lock(&self.store.state);
        if tabs
            .pending
            .get(&self.tab_id)
            .is_some_and(|pending| pending.ticket.sequence == self.sequence)
        {
            tabs.pending.remove(&self.tab_id);
        }
    }
}

struct TabEntry {
    tab: Arc<Tab>,
    connection_id: String,
    database: String,
    switching_to: Option<String>,
}

impl TabEntry {
    fn uses_connection(&self, id: &str) -> bool {
        self.connection_id == id || self.switching_to.as_deref() == Some(id)
    }
}

impl TabStore {
    fn reserve(
        self: &Arc<Self>,
        tab_id: &str,
        connection_id: Option<&str>,
        export_cancel: Option<watch::Sender<bool>>,
    ) -> Result<Reservation, DbError> {
        let mut tabs = lock(&self.state);
        if tabs.pending.contains_key(tab_id) {
            return Err(DbError::invalid(BUSY));
        }
        if let Some(entry) = tabs
            .open
            .get(tab_id)
            .filter(|entry| !entry.tab.is_closing())
        {
            let permit = entry.tab.acquire()?;
            if connection_id.is_none() && !permit.as_ref().is_some_and(|session| session.cursor) {
                return Err(expired());
            }
        } else if connection_id.is_none() {
            return Err(expired());
        } else if tabs.open.contains_key(tab_id) {
            return Err(DbError::invalid(BUSY));
        }
        tabs.sequence = tabs.sequence.wrapping_add(1);
        let sequence = tabs.sequence;
        tabs.pending.insert(
            tab_id.to_owned(),
            PendingRun {
                ticket: RunTicket {
                    sequence,
                    cancelled: false,
                    closed: false,
                },
                connection_id: connection_id.map(str::to_owned),
                export_cancel,
            },
        );
        Ok(Reservation {
            store: self.clone(),
            tab_id: tab_id.to_owned(),
            sequence,
        })
    }

    pub(super) fn reserve_export(
        self: &Arc<Self>,
        tab_id: &str,
        connection_id: &str,
    ) -> Result<(Reservation, watch::Receiver<bool>), DbError> {
        let (send, receive) = watch::channel(false);
        // Register the signal with admission so a concurrent cancel cannot target the old grid cursor.
        let reservation = self.reserve(tab_id, Some(connection_id), Some(send))?;
        Ok((reservation, receive))
    }

    fn timeouts(&self, _tab_id: &str) -> TabTimeouts {
        #[cfg(any(test, feature = "testing"))]
        if let Some(timeouts) = lock(&self.timeouts).remove(_tab_id) {
            return timeouts;
        }
        TabTimeouts::default()
    }

    pub(super) fn close_connection(self: &Arc<Self>, runtime: &Handle, id: Option<&str>) {
        let mut tabs = lock(&self.state);
        let Tabs { open, pending, .. } = &mut *tabs;
        for run in pending.values_mut() {
            if id.is_none_or(|id| run.connection_id.as_deref() == Some(id)) {
                run.ticket.closed = true;
                if let Some(signal) = &run.export_cancel {
                    signal.send_replace(true);
                }
            }
        }
        for (tab_id, entry) in open {
            if id.is_none_or(|id| entry.uses_connection(id)) {
                if let Some(run) = pending.get_mut(tab_id) {
                    run.ticket.closed = true;
                    if let Some(signal) = &run.export_cancel {
                        signal.send_replace(true);
                    }
                }
                if entry.tab.begin_close() {
                    self.spawn_close(runtime, tab_id, &entry.tab);
                }
            }
        }
    }

    fn spawn_close(
        self: &Arc<Self>,
        runtime: &Handle,
        tab_id: &str,
        tab: &Arc<Tab>,
    ) -> JoinHandle<()> {
        let (store, tab_id, tab) = (self.clone(), tab_id.to_owned(), tab.clone());
        runtime.spawn(async move { store.close_tab(&tab_id, &tab).await })
    }

    async fn close_tab(&self, tab_id: &str, tab: &Arc<Tab>) {
        let mut permit = match tab.session.try_lock() {
            Ok(permit) => permit,
            Err(_) => {
                let target = tab.request_cancel();
                let cleanup = tokio::time::timeout(tab.timeouts.rollback, async {
                    if let Some(target) = target {
                        let _ = target.send().await;
                    }
                    tab.session.lock().await
                });
                match cleanup.await {
                    Ok(permit) => permit,
                    Err(_) => {
                        tab.stop();
                        tab.session.lock().await
                    }
                }
            }
        };
        self.close_session(tab_id, tab, &mut permit).await;
    }

    async fn close_session(&self, tab_id: &str, tab: &Arc<Tab>, permit: &mut Option<Session>) {
        if let Some(session) = permit.as_mut() {
            session.close().await;
            permit.take();
        }
        // Hold both the permit and the slot until the driver's socket is gone.
        let mut tabs = lock(&self.state);
        if tabs
            .open
            .get(tab_id)
            .is_some_and(|current| Arc::ptr_eq(&current.tab, tab))
        {
            tabs.open.remove(tab_id);
        }
    }
}

struct Tab {
    session: Arc<AsyncMutex<Option<Session>>>,
    closing: AtomicBool,
    stop_driver: watch::Sender<bool>,
    timeouts: TabTimeouts,
    run: Mutex<RunState>,
    cancel_requested: Notify,
}

#[derive(Default)]
struct RunState {
    ticket: Option<RunTicket>,
    target: Option<CancelTarget>,
}

impl RunState {
    fn is_cancelled(&self) -> bool {
        self.ticket.as_ref().is_some_and(|ticket| ticket.cancelled)
    }
}

impl Tab {
    fn new(timeouts: TabTimeouts) -> Arc<Self> {
        Arc::new(Self {
            session: Arc::default(),
            closing: AtomicBool::new(false),
            stop_driver: watch::channel(false).0,
            timeouts,
            run: Mutex::default(),
            cancel_requested: Notify::new(),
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

    async fn until_stopped<T>(
        &self,
        work: impl Future<Output = Result<T, DbError>>,
    ) -> Result<T, DbError> {
        let mut stopped = self.stop_driver.subscribe();
        tokio::select! {
            biased;
            _ = stopped.wait_for(|stopped| *stopped) => Err(closed_tab()),
            result = work => result,
        }
    }

    fn admit(&self, ticket: RunTicket) {
        let mut run = lock(&self.run);
        debug_assert!(run.ticket.is_none());
        run.ticket = Some(ticket);
    }

    fn activate(&self, session: &Session) -> Result<(), DbError> {
        let mut run = lock(&self.run);
        if run.is_cancelled() || self.is_closing() {
            return Err(cancelled());
        }
        run.target = Some(CancelTarget {
            token: session.client.cancel_token(),
            tls: session.tls.clone(),
        });
        Ok(())
    }

    fn request_cancel(&self) -> Option<CancelTarget> {
        let mut run = lock(&self.run);
        run.ticket.as_mut()?.cancelled = true;
        self.cancel_requested.notify_one();
        run.target.clone()
    }

    fn finish_run<T>(
        &self,
        sequence: u64,
        session: &mut Option<Session>,
        result: Result<T, DbError>,
    ) -> Result<T, DbError> {
        let mut run = lock(&self.run);
        let ticket = run.ticket.take().expect("the tab has an active ticket");
        debug_assert_eq!(ticket.sequence, sequence);
        run.target = None;
        let requested = ticket.cancelled || self.is_closing();
        if let Some(session) = session {
            // A protocol cancel can reach PostgreSQL after the command returns.
            session.usable &= !requested;
        }
        result.map_err(|error| classify_run_error(error, requested))
    }

    fn is_cancelled(&self) -> bool {
        lock(&self.run).is_cancelled() || self.is_closing()
    }

    async fn wait_for_cancel(&self) {
        while !self.is_cancelled() {
            self.cancel_requested.notified().await;
        }
    }

    fn check_cancelled(&self) -> Result<(), DbError> {
        if self.is_cancelled() {
            return Err(cancelled());
        }
        Ok(())
    }

    async fn command<T>(
        &self,
        command: impl Future<Output = Result<T, tokio_postgres::Error>>,
    ) -> Result<T, DbError> {
        let mut command = pin!(command);
        let mut first_poll = true;
        poll_fn(|cx| {
            if std::mem::take(&mut first_poll) {
                // Publish the command to the driver before a concurrent cancel can use its token.
                let run = lock(&self.run);
                if run.is_cancelled() || self.is_closing() {
                    return std::task::Poll::Ready(Err(cancelled()));
                }
                return command.as_mut().poll(cx).map_err(DbError::from);
            }
            command.as_mut().poll(cx).map_err(DbError::from)
        })
        .await
    }
}

#[derive(Clone)]
struct CancelTarget {
    token: CancelToken,
    tls: MakeTlsConnector,
}

impl CancelTarget {
    async fn send(self) -> Result<(), DbError> {
        tokio::time::timeout(Duration::from_secs(1), self.token.cancel_query(self.tls))
            .await
            .map_err(|_| {
                DbError::new(
                    DbErrorKind::Timeout,
                    "Timed out sending PostgreSQL cancel request",
                )
            })??;
        Ok(())
    }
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
        database: &str,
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
            _ = tab.wait_for_cancel() => return if tab.is_closing() { Err(closed_tab()) } else { Err(cancelled()) },
            result = connect_raw(endpoint, database) => result?,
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
        Ok(Self {
            client,
            driver,
            tls,
            notices,
            cursor: false,
            idle: None,
            usable: true,
            timeouts: tab.timeouts,
        })
    }

    async fn initialize(&self, tab: &Tab, write_enabled: bool) -> Result<(), DbError> {
        let settings = tab.command(self.client.query_one(
                "SELECT current_setting('standard_conforming_strings'), current_setting('client_encoding')",
                &[],
            ))
            .await?;
        if settings.try_get::<_, Option<&str>>(0)? != Some("on")
            || settings.try_get::<_, Option<&str>>(1)? != Some("UTF8")
        {
            return Err(DbError::internal(
                "the server did not accept standard_conforming_strings = on and client_encoding = UTF8; the run was refused",
            ));
        }
        tab.command(self.client.batch_execute(STATEMENT_TIMEOUT))
            .await?;
        if !write_enabled {
            tab.command(
                self.client
                    .batch_execute("SET default_transaction_read_only = on"),
            )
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

    async fn close(&mut self) {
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

    async fn parser_settings(&self, tab: &Tab, transaction: bool) -> Result<(), DbError> {
        // Keep the server's SQL lexer aligned with script::check, even after a user statement changes a setting.
        let sql = if transaction {
            "SET LOCAL standard_conforming_strings = on; SET LOCAL client_encoding = 'UTF8'"
        } else {
            "SET standard_conforming_strings = on; SET client_encoding = 'UTF8'"
        };
        tab.command(self.client.batch_execute(sql)).await
    }

    async fn describe(
        &self,
        tab: &Tab,
        sql: &str,
        columns: &mut [DbColumnMeta],
        transaction: bool,
    ) -> Result<(), DbError> {
        if columns.is_empty() {
            return Ok(());
        }
        if transaction {
            // An unsuccessful extended-protocol parse aborts the current transaction without a savepoint.
            tab.command(self.client.batch_execute("SAVEPOINT ac_describe"))
                .await?;
        }
        match tab.command(self.client.prepare(sql)).await {
            Ok(statement) => {
                for (column, info) in columns.iter_mut().zip(statement.columns()) {
                    column.type_name = info.type_().name().to_owned();
                }
            }
            Err(error)
                if error.kind == DbErrorKind::Cancelled
                    || error.sqlstate.as_deref() == Some("57014") =>
            {
                return Err(error)
            }
            Err(_) if transaction => {
                tab.command(
                    self.client
                        .batch_execute("ROLLBACK TO SAVEPOINT ac_describe"),
                )
                .await?
            }
            Err(_) => {}
        }
        if transaction {
            tab.command(self.client.batch_execute("RELEASE SAVEPOINT ac_describe"))
                .await?;
        }
        Ok(())
    }
}

impl PgClient {
    /// Pauses once after a switching tab's old driver stops, or before a rerun rolls back its cursor.
    #[cfg(any(test, feature = "testing"))]
    pub fn pause_tab_preparation(
        &self,
        tab_id: &str,
        switching: bool,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        let (reached, ready) = tokio::sync::oneshot::channel();
        let (resume, released) = tokio::sync::oneshot::channel();
        lock(&self.tabs.preparation_pauses)
            .insert((tab_id.to_owned(), switching), (reached, released));
        (ready, resume)
    }

    #[cfg(any(test, feature = "testing"))]
    async fn wait_at_tab_preparation(&self, tab_id: &str, switching: bool) {
        let pause = lock(&self.tabs.preparation_pauses).remove(&(tab_id.to_owned(), switching));
        if let Some((reached, released)) = pause {
            let _ = reached.send(());
            let _ = released.await;
        }
    }

    pub fn run(
        self: &Arc<Self>,
        tab_id: &str,
        connection_id: &str,
        database: &str,
        sql: &str,
        explain: Option<DbExplain>,
        prod_confirm: Option<&str>,
    ) -> impl Future<Output = Result<DbRun, DbError>> + Send + 'static {
        let reservation = self.tabs.reserve(tab_id, Some(connection_id), None);
        let (connection_id, database, sql) = (
            connection_id.to_owned(),
            database.to_owned(),
            sql.to_owned(),
        );
        let pg = self.clone();
        let prod_confirm = prod_confirm.map(str::to_owned);
        async move {
            pg.on_runtime(move |pg| async move {
                let start = Instant::now();
                let id = new_id();
                let started_at = now_rfc3339();
                let result = match reservation {
                    Ok(reservation) => {
                        pg.run_tab(
                            &reservation,
                            &connection_id,
                            &database,
                            &sql,
                            explain,
                            prod_confirm.as_deref(),
                        )
                        .await
                    }
                    Err(error) => Err(error),
                };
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
    }

    pub fn fetch(
        self: &Arc<Self>,
        tab_id: &str,
    ) -> impl Future<Output = Result<DbPage, DbError>> + Send + 'static {
        let reservation = self.tabs.reserve(tab_id, None, None);
        let pg = self.clone();
        async move {
            let reservation = reservation?;
            pg.on_runtime(move |pg| async move { pg.fetch_tab(&reservation).await })
                .await
        }
    }

    async fn fetch_tab(self: &Arc<Self>, reservation: &Reservation) -> Result<DbPage, DbError> {
        let tab_id = &reservation.tab_id;
        let (tab, mut permit) = {
            let mut tabs = lock(&self.tabs.state);
            let ticket = reservation.take(&mut tabs)?;
            let tab = &tabs
                .open
                .get(tab_id)
                .filter(|entry| !entry.tab.is_closing())
                .ok_or_else(expired)?
                .tab;
            let permit = tab.acquire()?;
            if !permit.as_ref().is_some_and(|session| session.cursor) {
                return Err(expired());
            }
            tab.admit(ticket);
            (tab.clone(), permit)
        };
        let result = tab
            .until_stopped(async {
                let session = permit.as_mut().expect("the cursor has a session");
                session.stop_idle_timer();
                session.take_notices();
                tab.activate(session)?;
                let page = match tab
                    .command(read_text(&session.client, FETCH, PAGE_ROWS))
                    .await
                {
                    Ok(page) => page,
                    Err(error) => {
                        if !tab.is_cancelled() {
                            session.recover(&error, true).await;
                        }
                        return Err(statement_error(error, "", 0, 0));
                    }
                };
                tab.check_cancelled()?;
                let has_more = page.rows.len() == PAGE_ROWS;
                if !has_more {
                    session.rollback().await?;
                }
                tab.check_cancelled()?;
                Ok(DbPage {
                    rows: page.rows,
                    has_more,
                    notices: session.take_notices(),
                })
            })
            .await;
        let result = tab.finish_run(reservation.sequence, &mut permit, result);
        self.finish_tab(tab_id, &tab, &mut permit).await;
        result
    }

    pub fn cancel(
        self: &Arc<Self>,
        tab_id: &str,
    ) -> impl Future<Output = Result<(), DbError>> + Send + 'static {
        // Record the request at invocation, even if the run has no server token yet.
        let target = {
            let mut tabs = lock(&self.tabs.state);
            let exporting = if let Some(run) = tabs.pending.get_mut(tab_id) {
                run.ticket.cancelled = true;
                if let Some(signal) = &run.export_cancel {
                    signal.send_replace(true);
                    true
                } else {
                    false
                }
            } else {
                false
            };
            // An export owns a separate connection; do not cancel the grid's retained cursor.
            if exporting {
                None
            } else {
                tabs.open
                    .get(tab_id)
                    .and_then(|entry| entry.tab.request_cancel())
            }
        };
        let send = target.map(|target| self.rt.spawn(target.send()));
        async move {
            if let Some(send) = send {
                send.await.map_err(|error| {
                    DbError::internal(format!("PostgreSQL task failed: {error}"))
                })??;
            }
            Ok(())
        }
    }

    pub fn close_tab(
        self: &Arc<Self>,
        tab_id: &str,
    ) -> impl Future<Output = Result<(), DbError>> + Send + 'static {
        let close = {
            let mut tabs = lock(&self.tabs.state);
            if let Some(run) = tabs.pending.get_mut(tab_id) {
                run.ticket.closed = true;
                if let Some(signal) = &run.export_cancel {
                    signal.send_replace(true);
                }
            }
            tabs.open
                .get(tab_id)
                .filter(|entry| entry.tab.begin_close())
                .map(|entry| self.tabs.spawn_close(&self.rt, tab_id, &entry.tab))
        };
        async move {
            if let Some(close) = close {
                close.await.map_err(|error| {
                    DbError::internal(format!("PostgreSQL task failed: {error}"))
                })?;
            }
            Ok(())
        }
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
        reservation: &Reservation,
        connection_id: &str,
        database: &str,
        sql: &str,
        explain: Option<DbExplain>,
        prod_confirm: Option<&str>,
    ) -> Result<DbRun, DbError> {
        let start = Instant::now();
        let tab_id = reservation.tab_id.as_str();
        let (connection, checked, tab, mut permit, switching) = {
            // Saving/deleting takes these locks in the same order. A run cannot reserve an obsolete connection.
            let db = self.db.conn();
            let mut tabs = lock(&self.tabs.state);
            // Taking the ticket and admitting it to the tab are atomic to cancel and close.
            let ticket = reservation.take(&mut tabs)?;
            let connection = get_connection(&db, connection_id)?;
            let tabs = &mut tabs.open;
            let previous = tabs
                .get(tab_id)
                .map(|entry| entry.tab.acquire())
                .transpose()?;
            let guard = if connection.write_enabled {
                DbGuard::Write
            } else {
                DbGuard::ReadOnly
            };
            let checked = script::check(sql, guard).map_err(rejected)?;
            if connection.environment == super::model::DbEnvironment::Prod
                && checked
                    .iter()
                    .any(|statement| statement.kind != DbStatementKind::Read)
                && prod_confirm != Some(database)
            {
                return Err(DbError::new(
                    DbErrorKind::ProdConfirm,
                    "Type the target database name before writing to prod",
                ));
            }
            if explain.is_some() && checked.len() != 1 {
                return Err(DbError::invalid("EXPLAIN requires exactly one statement"));
            }
            if tabs
                .get(tab_id)
                .is_none_or(|entry| entry.connection_id != connection_id)
            {
                check_tab_limit(tabs, connection_id)?;
            }
            let (tab, permit, switching) = if let Some(permit) = previous {
                let entry = tabs.get_mut(tab_id).expect("the occupied tab has an entry");
                let switching = entry.connection_id != connection_id || entry.database != database;
                if switching {
                    entry.switching_to = Some(connection_id.to_owned());
                }
                (entry.tab.clone(), permit, switching)
            } else {
                let tab = Tab::new(self.tabs.timeouts(tab_id));
                let permit = tab.acquire()?;
                tabs.insert(
                    tab_id.to_owned(),
                    TabEntry {
                        tab: tab.clone(),
                        connection_id: connection_id.to_owned(),
                        database: database.to_owned(),
                        switching_to: None,
                    },
                );
                (tab, permit, false)
            };
            tab.admit(ticket);
            (connection, checked, tab, permit, switching)
        };
        let check_preparation = || {
            if switching && tab.is_closing() {
                Err(closed_tab())
            } else {
                tab.check_cancelled()
            }
        };
        let outcome = tab
            .until_stopped(async {
                if switching {
                    if let Some(session) = permit.as_mut() {
                        session.close().await;
                        permit.take();
                    }
                    #[cfg(any(test, feature = "testing"))]
                    self.wait_at_tab_preparation(tab_id, true).await;
                    // Preserve the record and reserve both connection limits until the old driver has stopped.
                    let mut tabs = lock(&self.tabs.state);
                    if tab.is_closing() {
                        return Err(closed_tab());
                    }
                    let entry = tabs
                        .open
                        .get_mut(tab_id)
                        .expect("the switching tab has an entry");
                    entry.connection_id = entry
                        .switching_to
                        .take()
                        .expect("a switch has a destination");
                    entry.database = database.to_owned();
                }
                check_preparation()?;
                if permit
                    .as_ref()
                    .is_some_and(|session| !session.usable || session.client.is_closed())
                {
                    if let Some(session) = permit.as_mut() {
                        session.close().await;
                        permit.take();
                    }
                }
                let fresh = permit.is_none();
                if fresh {
                    let password = self.secrets.get(connection_id)?;
                    check_preparation()?;
                    *permit = Some(
                        Session::open(&tab, &connection, database, password.as_deref()).await?,
                    );
                }
                let session = permit.as_mut().expect("session was opened");
                session.stop_idle_timer();
                session.take_notices();
                if session.cursor {
                    #[cfg(any(test, feature = "testing"))]
                    self.wait_at_tab_preparation(tab_id, false).await;
                    session.rollback().await?;
                }
                tab.activate(session)?;
                if fresh {
                    session.usable = false;
                    session.initialize(&tab, connection.write_enabled).await?;
                    session.usable = true;
                }
                execute(session, &tab, &connection, sql, &checked, explain, start).await
            })
            .await;
        let outcome = tab.finish_run(reservation.sequence, &mut permit, outcome);
        self.finish_tab(tab_id, &tab, &mut permit).await;
        outcome
    }

    async fn finish_tab(
        self: &Arc<Self>,
        tab_id: &str,
        tab: &Arc<Tab>,
        permit: &mut Option<Session>,
    ) {
        if tab.is_closing() {
            return; // The close task joins the driver before releasing this tab's slot.
        }
        let Some(session) = permit
            .as_mut()
            .filter(|session| session.usable && !session.client.is_closed())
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

fn check_tab_limit(tabs: &HashMap<String, TabEntry>, connection_id: &str) -> Result<(), DbError> {
    let count = tabs
        .values()
        .filter(|entry| entry.uses_connection(connection_id))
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
    let result = async {
        // A write run may have reset the session (DISCARD ALL, RESET ALL, SET); its own round trip, because a
        // SET inside the run's transaction would roll back with it.
        tab.command(session.client.batch_execute(STATEMENT_TIMEOUT))
            .await
            .map_err(|e| statement_error(e, "", 0, 0))?;
        if transaction {
            let begin = if read_only {
                "BEGIN READ ONLY"
            } else {
                "BEGIN"
            };
            tab.command(session.client.batch_execute(begin))
                .await
                .map_err(|e| statement_error(e, "", 0, 0))?;
        }
        let mut results = Vec::new();
        let mut plan = None;
        for (index, (stmt, text)) in checked
            .iter()
            .zip(statement_texts(sql, checked))
            .enumerate()
        {
            session.parser_settings(tab, transaction).await?;
            let started = Instant::now();
            if let Some(explain) = explain {
                let prefix = explain_prefix(explain.analyze);
                let query = format!("{prefix}{text}");
                let raw = tab
                    .command(read_text(&session.client, &query, 1))
                    .await
                    .map_err(|e| statement_error(e, text, stmt.from, prefix.len()))?;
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
                tab.command(session.client.batch_execute(&format!("{DECLARE}{text}")))
                    .await
                    .map_err(|e| statement_error(e, text, stmt.from, DECLARE.len()))?;
                (FETCH, PAGE_ROWS)
            } else {
                (text, BUFFER_ROWS)
            };
            let mut raw = tab
                .command(read_text(&session.client, query, limit))
                .await
                .map_err(|e| statement_error(e, text, stmt.from, 0))?;
            session
                .describe(tab, text, &mut raw.columns, transaction)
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
                rows_affected: if raw.columns.is_empty() || script::affects_rows(text) {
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
        tab.check_cancelled()?;
        Ok((results, plan))
    }
    .await;
    let (results, plan) = match result {
        Ok(value) => value,
        Err(error) => {
            if !tab.is_cancelled() {
                session.recover(&error, transaction).await;
            }
            return Err(error);
        }
    };
    session.cursor = results.last().is_some_and(|result| result.has_more);
    if transaction && !session.cursor {
        if commit {
            if let Err(error) = tab.command(session.client.batch_execute("COMMIT")).await {
                if !tab.is_cancelled() {
                    session.recover(&error, true).await;
                }
                return Err(error);
            }
        } else {
            session.rollback().await?;
            tab.check_cancelled()?;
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

fn classify_run_error(mut error: DbError, cancelled: bool) -> DbError {
    if cancelled && error.sqlstate.as_deref() == Some("57014") {
        error.kind = DbErrorKind::Cancelled;
    }
    error
}

fn statement_error(mut error: DbError, sql: &str, start: u32, prefix: usize) -> DbError {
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
    // the serde name, the same string the UI receives in `rejection.reason`
    let reason = serde_json::to_value(rejection.reason)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default();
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

fn cancelled() -> DbError {
    DbError::new(
        DbErrorKind::Cancelled,
        "canceling statement due to user request",
    )
}

fn explain_prefix(analyze: bool) -> &'static str {
    if analyze {
        "EXPLAIN (FORMAT JSON, ANALYZE, BUFFERS) "
    } else {
        "EXPLAIN (FORMAT JSON) "
    }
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

    // S-DB-11
    #[test]
    fn explain_statement_requests_buffers_only_with_analyze() {
        assert_eq!(explain_prefix(false), "EXPLAIN (FORMAT JSON) ");
        assert_eq!(
            explain_prefix(true),
            "EXPLAIN (FORMAT JSON, ANALYZE, BUFFERS) "
        );
    }

    // S-DB-3
    #[tokio::test]
    async fn run_observes_cancel_and_close_invoked_before_its_first_poll() {
        let pg = PgClient::new(
            Arc::new(crate::db::Db::open_in_memory().unwrap()),
            Arc::new(super::super::secrets::MemoryStore::default()),
            Handle::current(),
        );
        let running = pg.run("tab", "missing", "database", "SELECT 1", None, None);
        let cancel = pg.cancel("tab");
        assert_eq!(running.await.unwrap_err().kind, DbErrorKind::Cancelled);
        cancel.await.unwrap();

        let running = pg.run("tab", "missing", "database", "SELECT 1", None, None);
        let close = pg.close_tab("tab");
        assert_eq!(running.await.unwrap_err().kind, DbErrorKind::Closed);
        close.await.unwrap();
    }

    // S-DB-3
    #[test]
    fn only_query_canceled_sqlstate_is_reclassified_after_a_cancel_request() {
        for (sqlstate, original, requested, expected) in [
            ("57014", DbErrorKind::Timeout, true, DbErrorKind::Cancelled),
            ("57014", DbErrorKind::Timeout, false, DbErrorKind::Timeout),
            ("55P03", DbErrorKind::Timeout, true, DbErrorKind::Timeout),
            ("22012", DbErrorKind::Server, true, DbErrorKind::Server),
        ] {
            let mut error = DbError::new(original, "server error");
            error.sqlstate = Some(sqlstate.to_owned());
            let error = classify_run_error(error, requested);
            assert_eq!(
                (error.kind, error.sqlstate.as_deref()),
                (expected, Some(sqlstate))
            );
        }
    }

    // S-DB-3
    #[tokio::test]
    async fn disconnect_keeps_a_tab_registered_while_it_holds_the_session_permit() {
        let pg = PgClient::new(
            Arc::new(crate::db::Db::open_in_memory().unwrap()),
            Arc::new(super::super::secrets::MemoryStore::default()),
            tokio::runtime::Handle::current(),
        );
        let tab = Tab::new(TabTimeouts::default());
        let permit = tab.acquire().unwrap();
        lock(&pg.tabs.state).open.insert(
            "tab".to_owned(),
            TabEntry {
                tab,
                connection_id: "connection".to_owned(),
                database: "database".to_owned(),
                switching_to: None,
            },
        );

        pg.disconnect("connection");
        assert!(lock(&pg.tabs.state).open.contains_key("tab"));
        drop(permit);
        tokio::time::timeout(Duration::from_secs(1), async {
            while lock(&pg.tabs.state).open.contains_key("tab") {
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
