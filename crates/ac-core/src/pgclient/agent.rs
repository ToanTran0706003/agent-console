//! Read-only database tools for the authenticated per-session bridge.
use std::{
    collections::HashMap,
    future::Future,
    pin::pin,
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
    time::{Duration, Instant},
};

use futures_util::StreamExt;
use postgres_native_tls::MakeTlsConnector;
use serde_json::{json, Value};
use tokio::{
    runtime::Handle,
    sync::{watch, Mutex as AsyncMutex, OwnedMutexGuard},
    task::{AbortHandle, JoinHandle},
    time::{sleep_until, timeout, Instant as Deadline},
};
use tokio_postgres::{Client, SimpleQueryMessage};

use super::{
    bridge::{ToolCall, ToolHandler},
    connect::{connect_raw_with_name, verify_startup, Endpoint},
    get_connection, history,
    model::{
        DbAgentResult, DbColumnMeta, DbConnection, DbConstraintKind, DbError, DbErrorKind,
        DbHistoryEntry, DbQuerySource,
    },
    run::{elapsed_ms, rejected, statement_texts},
    schema,
    script::{self, DbGuard},
    PgClient,
};
use crate::{
    db::Db,
    events::{CoreEvent, EventSink},
    ids::{new_id, now_rfc3339},
    projects::ProjectService,
    sessions::SessionService,
};

const UNBOUND: &str = "no database is bound to this project for agents";
const MAX_ROWS: usize = 500;
const MAX_BYTES: usize = 256 * 1024;
const LOCK_TIMEOUT: &str = "SET lock_timeout = '2s'";
const ROLLBACK: &str = "ROLLBACK";

#[derive(Clone, Copy)]
struct AgentTimeouts {
    statement: Duration,
    slot: Duration,
    idle: Duration,
}

impl Default for AgentTimeouts {
    fn default() -> Self {
        Self {
            statement: Duration::from_secs(15),
            slot: Duration::from_secs(15),
            idle: Duration::from_secs(60),
        }
    }
}

#[derive(Default)]
pub(super) struct AgentPools {
    pools: Mutex<HashMap<String, Arc<AgentPool>>>,
    #[cfg(any(test, feature = "testing"))]
    timeouts: Mutex<AgentTimeouts>,
}

impl AgentPools {
    fn timeouts(&self) -> AgentTimeouts {
        #[cfg(any(test, feature = "testing"))]
        return *lock(&self.timeouts);
        #[cfg(not(any(test, feature = "testing")))]
        AgentTimeouts::default()
    }

    pub(super) fn close(&self, rt: &Handle, id: Option<&str>) {
        let pools = lock(&self.pools);
        for (_, pool) in pools
            .iter()
            .filter(|(key, _)| id.is_none_or(|id| id == *key))
        {
            pool.generation
                .send_modify(|generation| *generation = generation.wrapping_add(1));
            for slot in &pool.slots {
                let (pool, slot) = (pool.clone(), slot.clone());
                rt.spawn(async move {
                    let mut slot = slot.lock_owned().await;
                    if slot
                        .as_ref()
                        .is_some_and(|backend| backend.generation != *pool.generation.borrow())
                    {
                        discard(&mut slot, false).await;
                    }
                });
            }
        }
    }
}

type Slot = Arc<AsyncMutex<Option<AgentBackend>>>;
type CheckedOut = OwnedMutexGuard<Option<AgentBackend>>;

#[derive(Default)]
struct AgentPool {
    // Hold a slot during connect, execution and cleanup, as well as while idle.
    slots: [Slot; 2],
    generation: watch::Sender<u64>,
}

struct AgentTarget {
    connection: DbConnection,
    pool: Arc<AgentPool>,
    generation: watch::Receiver<u64>,
    epoch: u64,
}

impl AgentPool {
    async fn checkout(&self, wait: Duration, rt: &Handle) -> Result<AgentLease, DbError> {
        let slot = timeout(wait, async {
            tokio::select! {
                biased;
                slot = self.slots[0].clone().lock_owned() => (0, slot),
                slot = self.slots[1].clone().lock_owned() => (1, slot),
            }
        })
        .await
        .map_err(|_| {
            DbError::new(
                DbErrorKind::Timeout,
                "timed out waiting for an agent database connection",
            )
        })?;
        let (index, mut guard) = slot;
        if let Some(backend) = guard.as_mut() {
            backend.stop_idle_timer();
        }
        Ok(AgentLease {
            slot: Some(guard),
            owner: Arc::downgrade(&self.slots[index]),
            rt: rt.clone(),
        })
    }
}

struct AgentLease {
    slot: Option<CheckedOut>,
    owner: Weak<AsyncMutex<Option<AgentBackend>>>,
    rt: Handle,
}

impl AgentLease {
    fn release(mut self, idle: Duration) {
        let mut slot = self.slot.take().expect("lease owns its slot");
        let backend = slot.as_mut().expect("returning an open backend");
        let expires = Deadline::now() + idle;
        let owner = self.owner.clone();
        backend.idle = Some(
            self.rt
                .spawn(async move {
                    sleep_until(expires).await;
                    let Some(owner) = owner.upgrade() else { return };
                    let mut slot = owner.lock_owned().await;
                    if let Some(backend) = slot.as_mut().filter(|backend| {
                        backend
                            .idle
                            .as_ref()
                            .is_some_and(|timer| timer.id() == tokio::task::id())
                    }) {
                        backend.idle = None;
                        discard(&mut slot, false).await;
                    }
                })
                .abort_handle(),
        );
    }
}

impl Drop for AgentLease {
    fn drop(&mut self) {
        if let Some(mut slot) = self.slot.take().filter(|slot| slot.is_some()) {
            // The query future is gone. Keep its backend reserved until cancel and cleanup finish.
            self.rt.spawn(async move { discard(&mut slot, true).await });
        }
    }
}

async fn discard(slot: &mut Option<AgentBackend>, cancel: bool) {
    if let Some(backend) = slot.as_mut() {
        backend.stop_idle_timer();
        if cancel && !backend.client.is_closed() {
            backend.cancel().await;
            let _ = timeout(
                Duration::from_secs(2),
                backend.client.batch_execute(ROLLBACK),
            )
            .await;
        }
        backend.driver.abort();
        let _ = (&mut backend.driver).await;
        slot.take();
    }
}

struct AgentBackend {
    client: Client,
    driver: JoinHandle<()>,
    tls: MakeTlsConnector,
    generation: u64,
    idle: Option<AbortHandle>,
    discard_after_rollback: bool,
}

impl AgentBackend {
    async fn open(
        connection: &DbConnection,
        password: Option<&str>,
        generation: u64,
        rt: &Handle,
    ) -> Result<Self, DbError> {
        let (client, driver, tls) = connect_raw_with_name(
            Endpoint {
                host: &connection.host,
                port: connection.port,
                user: &connection.username,
                sslmode: connection.sslmode,
                password,
            },
            &connection.database,
            "Agent Console (agent)",
        )
        .await?;
        let driver = rt.spawn(async move {
            let _ = driver.await;
        });
        Ok(Self {
            client,
            driver,
            tls,
            generation,
            idle: None,
            discard_after_rollback: false,
        })
    }

    async fn begin(&self, statement: Duration, fresh: bool) -> Result<(), DbError> {
        let statement_timeout = match statement.as_millis() {
            15_000 => "SET statement_timeout = '15s'".into(),
            millis => format!("SET statement_timeout = '{}ms'", millis.max(1)),
        };
        self.client.batch_execute(&statement_timeout).await?;
        self.client.batch_execute(LOCK_TIMEOUT).await?;
        if fresh {
            verify_startup(&self.client).await?;
            self.client
                .batch_execute("SET default_transaction_read_only = on")
                .await?;
        }
        self.client.batch_execute("BEGIN READ ONLY").await?;
        Ok(())
    }

    async fn cancel(&self) {
        let _ = timeout(
            Duration::from_secs(1),
            self.client.cancel_token().cancel_query(self.tls.clone()),
        )
        .await;
    }

    fn stop_idle_timer(&mut self) {
        if let Some(timer) = self.idle.take() {
            timer.abort();
        }
    }
}

impl Drop for AgentBackend {
    fn drop(&mut self) {
        self.stop_idle_timer();
        self.driver.abort();
    }
}

impl PgClient {
    /// Run and record an agent query for an app-resolved saved connection.
    pub async fn agent_query(
        self: &Arc<Self>,
        session_id: &str,
        connection_id: &str,
        sql: &str,
    ) -> Result<DbAgentResult, DbError> {
        let (pg, session_id, connection_id, sql) = (
            self.clone(),
            session_id.to_owned(),
            connection_id.to_owned(),
            sql.to_owned(),
        );
        on_runtime(&self.rt, async move {
            let mut audit = AgentAudit::new(&pg, session_id, sql.clone(), None);
            audit.connection_id = Some(connection_id.clone());
            let result = match pg.agent_target(&connection_id).await {
                Ok(target) => pg.query_for_agent(target, &sql).await,
                Err(error) => Err(error),
            };
            audit
                .finish(result.as_ref().map(|result| result.rows.len() as u64))
                .await;
            result
        })
        .await?
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn set_agent_timeouts(&self, statement: Duration, slot: Duration, idle: Duration) {
        *lock(&self.agents.timeouts) = AgentTimeouts {
            statement,
            slot,
            idle,
        };
    }

    async fn query_for_agent(
        &self,
        target: AgentTarget,
        sql: &str,
    ) -> Result<DbAgentResult, DbError> {
        let started = Instant::now();
        let checked = script::check(sql, DbGuard::Agent);
        let count = match &checked {
            Ok(statements) => statements.len(),
            Err(error) if error.token.is_empty() => return Err(rejected(error.clone())),
            Err(_) => script::split(sql).len(),
        };
        if count != 1 {
            return Err(DbError::invalid("one statement per call"));
        }
        let checked = checked.map_err(rejected)?;
        let text = statement_texts(sql, &checked)
            .next()
            .expect("checked one statement");
        let mut result = self
            .with_agent_backend(target, async |backend| {
                stream_query(backend, text, script::cursor_ok(&checked[0])).await
            })
            .await?;
        result.duration_ms = elapsed_ms(started);
        Ok(result)
    }

    async fn agent_target(&self, id: &str) -> Result<AgentTarget, DbError> {
        let (db, agents, id) = (self.db.clone(), self.agents.clone(), id.to_owned());
        self.rt
            .spawn_blocking(move || {
                // Save/delete take the same locks in this order. The generation owns this settings snapshot.
                let db = db.conn();
                let connection = get_connection(&db, &id).map_err(|error| {
                    if error.kind == DbErrorKind::NotFound {
                        unbound()
                    } else {
                        error
                    }
                })?;
                if !connection.agent_access {
                    return Err(unbound());
                }
                let mut pools = lock(&agents.pools);
                let pool = pools.entry(id).or_default().clone();
                let generation = pool.generation.subscribe();
                let epoch = *generation.borrow();
                Ok(AgentTarget {
                    connection,
                    pool,
                    generation,
                    epoch,
                })
            })
            .await
            .map_err(|_| DbError::internal("could not load the database binding"))?
    }

    async fn with_agent_backend<T>(
        &self,
        target: AgentTarget,
        operation: impl AsyncFnOnce(&mut AgentBackend) -> Result<T, DbError>,
    ) -> Result<T, DbError> {
        let AgentTarget {
            connection,
            pool,
            mut generation,
            epoch,
        } = target;
        let limits = self.agents.timeouts();
        let secrets = self.secrets.clone();
        let key = connection.id.clone();
        let work = async {
            let mut lease = pool.checkout(limits.slot, &self.rt).await?;
            let password = self
                .rt
                .spawn_blocking(move || secrets.get(&key))
                .await
                .map_err(|_| DbError::internal("could not read the database credential"))??;
            let slot = lease.slot.as_mut().expect("lease owns its slot");
            if slot
                .as_ref()
                .is_some_and(|backend| backend.generation != epoch || backend.client.is_closed())
            {
                discard(slot, false).await;
            }
            let fresh = slot.is_none();
            if fresh {
                let backend = AgentBackend::open(&connection, password.as_deref(), epoch, &self.rt)
                    .await
                    .map_err(|error| {
                        redact_error(error, password.as_deref(), &connection.username)
                    })?;
                **slot = Some(backend);
            }
            let backend = slot.as_mut().expect("opened backend");
            let result = timeout(limits.statement + Duration::from_secs(1), async {
                backend.begin(limits.statement, fresh).await?;
                Ok::<_, DbError>(operation(backend).await)
            })
            .await;
            let result = match result {
                Ok(result) => result.map_err(|error| {
                    redact_error(error, password.as_deref(), &connection.username)
                })?,
                Err(_) => {
                    return Err(DbError::new(
                        DbErrorKind::Timeout,
                        "agent database statement timed out",
                    ))
                }
            };
            let rollback = timeout(
                Duration::from_secs(2),
                backend.client.batch_execute(ROLLBACK),
            )
            .await
            .map_err(|_| DbError::new(DbErrorKind::Timeout, "agent database rollback timed out"))
            .and_then(|result| result.map_err(DbError::from));
            let result = match (backend.discard_after_rollback, rollback) {
                (true, _) => {
                    discard(slot, false).await;
                    result
                }
                (false, Ok(())) => {
                    lease.release(limits.idle);
                    result
                }
                (false, Err(error)) => {
                    discard(slot, false).await;
                    result.and(Err(error))
                }
            };
            result.map_err(|error| redact_error(error, password.as_deref(), &connection.username))
        };
        tokio::select! {
            biased;
            _ = generation.changed() => Err(DbError::new(DbErrorKind::Closed, "the agent database connection was closed")),
            result = work => result,
        }
    }
}

pub(crate) fn tool_handler(
    projects: Arc<ProjectService>,
    sessions: Weak<SessionService>,
    pg: Arc<PgClient>,
    sink: Arc<dyn EventSink>,
) -> ToolHandler {
    Arc::new(move |call| {
        let (projects, sessions, pg) = (Arc::clone(&projects), sessions.clone(), pg.clone());
        let audit = AgentAudit::new(
            &pg,
            call.session_id.clone(),
            call_text(&call),
            Some(AuditEvent {
                sink: sink.clone(),
                tool: call.tool.clone(),
                tool_use_id: call.tool_use_id.clone(),
            }),
        );
        Box::pin(async move {
            let runtime = pg.rt.clone();
            on_runtime(&runtime, dispatch(projects, sessions, pg, call, audit))
                .await
                .map_err(|error| error_text(&error))?
        })
    })
}

async fn dispatch(
    projects: Arc<ProjectService>,
    sessions: Weak<SessionService>,
    pg: Arc<PgClient>,
    call: ToolCall,
    mut audit: AgentAudit,
) -> Result<Value, String> {
    let session_id = call.session_id.clone();
    let binding = pg
        .rt
        .spawn_blocking(move || {
            // The session service owns the runtime that holds this bridge.
            let session = sessions.upgrade()?.get(&session_id).ok()?;
            projects
                .get(&session.project_id)
                .ok()?
                .config
                .workflow
                .db_connection_id
        })
        .await;
    let result = match binding {
        Ok(id) => {
            audit.connection_id = id;
            match Tool::parse(&call) {
                Ok(tool) => match audit.connection_id.as_deref() {
                    Some(id) => execute_tool(&pg, id, tool).await,
                    None => Err(unbound()),
                },
                Err(error) => Err(error),
            }
        }
        Err(_) => Err(DbError::internal("could not resolve the database binding")),
    };
    audit.finish(result.as_ref().map(|(_, rows)| *rows)).await;
    result
        .map(|(value, _)| value)
        .map_err(|error| error_text(&error))
}

enum Tool<'a> {
    Query(&'a str),
    List(&'a str),
    Describe(&'a str, &'a str),
}

impl<'a> Tool<'a> {
    fn parse(call: &'a ToolCall) -> Result<Self, DbError> {
        let allowed: &[&str] = match call.tool.as_str() {
            "db_query" => &["sql"],
            "db_list_tables" => &["schema"],
            "db_describe_table" => &["schema", "table"],
            _ => return Err(DbError::invalid("unknown tool")),
        };
        let arguments = call
            .arguments
            .as_object()
            .ok_or_else(|| DbError::invalid("expected an arguments object"))?;
        if let Some(key) = arguments
            .keys()
            .find(|key| !allowed.contains(&key.as_str()))
        {
            return Err(DbError::invalid(format!("unexpected argument: {key}")));
        }
        let argument = |name| {
            arguments
                .get(name)
                .and_then(Value::as_str)
                .ok_or_else(|| DbError::invalid(format!("{name} must be a string")))
        };
        let schema = || {
            if arguments.contains_key("schema") {
                argument("schema")
            } else {
                Ok("public")
            }
        };
        Ok(match call.tool.as_str() {
            "db_query" => Self::Query(argument("sql")?),
            "db_list_tables" => Self::List(schema()?),
            "db_describe_table" => Self::Describe(schema()?, argument("table")?),
            _ => unreachable!("validated tool name"),
        })
    }
}

async fn execute_tool(pg: &PgClient, id: &str, tool: Tool<'_>) -> Result<(Value, u64), DbError> {
    let target = pg.agent_target(id).await?;
    match tool {
        Tool::Query(sql) => {
            let result = pg.query_for_agent(target, sql).await?;
            let rows = result.rows.len() as u64;
            Ok((json!(result), rows))
        }
        Tool::List(namespace) => {
            let objects = pg
                .with_agent_backend(target, async |backend| {
                    schema::objects(&backend.client, namespace).await
                })
                .await?;
            let tables: Vec<_> = objects.into_iter().filter(|object| object.kind.is_relation())
                .map(|object| json!({
                    "name": object.name, "kind": object.kind, "row_estimate": object.row_estimate
                })).collect();
            let rows = tables.len() as u64;
            Ok((json!(tables), rows))
        }
        Tool::Describe(namespace, table) => {
            let info = pg
                .with_agent_backend(target, async |backend| {
                    schema::table_info(&backend.client, namespace, table).await
                })
                .await?;
            let columns: Vec<_> = info.columns.into_iter().map(|column| json!({
                "name": column.name, "type": column.data_type, "nullable": column.nullable, "default": column.default
            })).collect();
            let primary_key = info
                .constraints
                .iter()
                .find(|constraint| constraint.kind == DbConstraintKind::PrimaryKey);
            let foreign_keys: Vec<_> = info
                .constraints
                .iter()
                .filter(|constraint| constraint.kind == DbConstraintKind::ForeignKey)
                .collect();
            let rows = columns.len() as u64;
            Ok((
                json!({
                    "kind": info.kind, "columns": columns, "primary_key": primary_key,
                    "indexes": info.indexes, "foreign_keys": foreign_keys
                }),
                rows,
            ))
        }
    }
}

fn call_text(call: &ToolCall) -> String {
    let arg = |name, default| {
        call.arguments
            .get(name)
            .and_then(Value::as_str)
            .unwrap_or(default)
    };
    let quoted = |value: &str| format!("'{}'", value.replace('\'', "''"));
    match call.tool.as_str() {
        "db_query" => arg("sql", "db_query()").to_owned(),
        "db_list_tables" => format!("db_list_tables({})", quoted(arg("schema", "public"))),
        "db_describe_table" => format!(
            "db_describe_table({}, {})",
            quoted(arg("schema", "public")),
            quoted(arg("table", ""))
        ),
        _ => call.tool.clone(),
    }
}

struct AuditEvent {
    sink: Arc<dyn EventSink>,
    tool: String,
    tool_use_id: Option<String>,
}

struct AgentAudit {
    db: Arc<Db>,
    rt: Handle,
    connection_id: Option<String>,
    started: Instant,
    entry: Option<DbHistoryEntry>,
    event: Option<AuditEvent>,
}

impl AgentAudit {
    fn new(pg: &PgClient, session_id: String, sql: String, event: Option<AuditEvent>) -> Self {
        Self {
            db: pg.db.clone(),
            rt: pg.rt.clone(),
            connection_id: None,
            started: Instant::now(),
            entry: Some(DbHistoryEntry {
                id: new_id(),
                sql,
                source: DbQuerySource::Agent,
                session_id: Some(session_id),
                started_at: now_rfc3339(),
                duration_ms: None,
                rows: None,
                error: None,
            }),
            event,
        }
    }

    async fn finish(mut self, result: Result<u64, &DbError>) {
        let (rows, error) = match result {
            Ok(rows) => (Some(rows), None),
            Err(error) => (None, Some(error_text(error))),
        };
        if let Some(write) = self.write(rows, error) {
            let _ = write.await;
        }
    }

    fn write(&mut self, rows: Option<u64>, error: Option<String>) -> Option<JoinHandle<()>> {
        let mut entry = self.entry.take()?;
        entry.duration_ms = Some(elapsed_ms(self.started));
        entry.rows = rows;
        entry.error = error;
        let (db, id, event) = (
            self.db.clone(),
            self.connection_id.take(),
            self.event.take(),
        );
        Some(self.rt.spawn_blocking(move || {
            let stored_id = match history::record_agent(&db, id.as_deref(), &entry) {
                Ok(id) => id,
                Err(error) => {
                    tracing::warn!(%error, "Could not record agent PostgreSQL query history");
                    id
                }
            };
            if let Some(AuditEvent {
                sink,
                tool,
                tool_use_id,
            }) = event
            {
                sink.emit(CoreEvent::DbAgentQuery {
                    connection_id: stored_id.unwrap_or_default(),
                    entry,
                    tool,
                    tool_use_id,
                });
            }
        }))
    }
}

impl Drop for AgentAudit {
    fn drop(&mut self) {
        // A pipe disconnect still leaves an audit record for the cancelled request.
        self.write(None, Some("agent database call cancelled".into()));
    }
}

fn error_text(error: &DbError) -> String {
    error.sqlstate.as_ref().map_or_else(
        || error.message.clone(),
        |code| format!("{} (SQLSTATE {code})", error.message),
    )
}

async fn stream_query(
    backend: &mut AgentBackend,
    sql: &str,
    cursor: bool,
) -> Result<DbAgentResult, DbError> {
    let columns = backend
        .client
        .prepare(sql)
        .await?
        .columns()
        .iter()
        .map(|column| DbColumnMeta {
            name: column.name().to_owned(),
            type_name: column.type_().name().to_owned(),
        })
        .collect();
    let query = if cursor {
        backend
            .client
            .batch_execute(&format!(
                "DECLARE ac_agent_cursor NO SCROLL CURSOR FOR {sql}"
            ))
            .await?;
        "FETCH FORWARD 501 FROM ac_agent_cursor"
    } else {
        sql
    };
    let (rows, truncated, cancel) = read_rows(&backend.client, query).await?;
    if cancel || (truncated && !cursor) {
        // The fetch can still be producing rows. Cancel before rollback and never reuse this backend.
        backend.discard_after_rollback = true;
        backend.cancel().await;
    }
    Ok(DbAgentResult {
        columns,
        rows,
        truncated,
        duration_ms: 0,
    })
}

type Rows = Vec<Vec<Option<String>>>;

async fn read_rows(client: &Client, sql: &str) -> Result<(Rows, bool, bool), DbError> {
    let mut stream = pin!(client.simple_query_raw(sql).await?);
    let mut rows = Vec::new();
    let mut remaining = MAX_BYTES;
    while let Some(message) = stream.next().await {
        if let SimpleQueryMessage::Row(row) = message? {
            if rows.len() == MAX_ROWS {
                return Ok((rows, true, false));
            }
            let values = (0..row.len())
                .map(|index| row.try_get(index))
                .collect::<Result<Vec<_>, _>>()?;
            let bytes = values
                .iter()
                .flatten()
                .map(|cell| cell.len())
                .sum::<usize>();
            if bytes > remaining {
                return Ok((rows, true, true));
            }
            remaining -= bytes;
            rows.push(
                values
                    .into_iter()
                    .map(|cell| cell.map(str::to_owned))
                    .collect(),
            );
        }
    }
    Ok((rows, false, false))
}

fn unbound() -> DbError {
    DbError::invalid(UNBOUND)
}

fn redact_error(mut error: DbError, password: Option<&str>, username: &str) -> DbError {
    for secret in [password, Some(username)]
        .into_iter()
        .flatten()
        .filter(|secret| !secret.is_empty())
    {
        error.message = error.message.replace(secret, "[redacted]");
    }
    // The tool uses the public message and code. The server can echo arbitrary input in diagnostics.
    error.detail = None;
    error.hint = None;
    error
}

async fn on_runtime<T: Send + 'static>(
    runtime: &Handle,
    work: impl Future<Output = T> + Send + 'static,
) -> Result<T, DbError> {
    struct AbortOnDrop(AbortHandle);
    impl Drop for AbortOnDrop {
        fn drop(&mut self) {
            self.0.abort();
        }
    }

    let task = runtime.spawn(work);
    let _abort = AbortOnDrop(task.abort_handle());
    task.await
        .map_err(|_| DbError::internal("agent database task ended"))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
