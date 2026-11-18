//! Read-only database tools for the authenticated per-session bridge.
use std::{
    borrow::Cow,
    collections::HashMap,
    future::Future,
    pin::pin,
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
    time::{Duration, Instant},
};

use futures_util::StreamExt;
use native_tls::TlsConnector;
use serde_json::{json, Value};
use tokio::{
    runtime::Handle,
    sync::{watch, Mutex as AsyncMutex, OwnedMutexGuard},
    task::{AbortHandle, JoinHandle},
    time::{sleep_until, timeout, Instant as Deadline},
};
use tokio_postgres::{Client, SimpleQueryMessage};

use super::{
    bounded_text,
    bridge::{ToolCall, ToolHandler},
    connect::{connect_agent_raw, verify_startup, Endpoint},
    get_connection, history,
    message_cap::{cap_error, AGENT_MAX_MESSAGE_BYTES},
    model::{
        DbAgentResult, DbColumnMeta, DbConnection, DbError, DbErrorKind, DbHistoryEntry,
        DbQuerySource,
    },
    run::{elapsed_ms, rejected, statement_texts},
    schema,
    script::{self, DbGuard},
    PgClient, ELLIPSIS,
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
const MAX_ERROR_BYTES: usize = 2 * 1024;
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
    #[cfg(any(test, feature = "testing"))]
    max_row_bytes: std::sync::atomic::AtomicUsize,
    #[cfg(any(test, feature = "testing"))]
    message_cap: std::sync::atomic::AtomicUsize,
}

impl AgentPools {
    fn message_cap(&self) -> usize {
        #[cfg(any(test, feature = "testing"))]
        {
            let cap = self.message_cap.load(std::sync::atomic::Ordering::Relaxed);
            if cap > 0 {
                return cap;
            }
        }
        AGENT_MAX_MESSAGE_BYTES
    }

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

    pub(super) fn remove_deleted(self: &Arc<Self>, rt: &Handle, id: &str) {
        let Some(pool) = lock(&self.pools).get(id).cloned() else {
            return;
        };
        let (pools, id) = (self.clone(), id.to_owned());
        rt.spawn(async move {
            // Deletion already invalidated the generation. Wait for both leases and any
            // cancellation cleanup holding their slots to finish before removing the pool.
            let (_first, _second) = tokio::join!(pool.slots[0].lock(), pool.slots[1].lock());
            let mut pools = lock(&pools.pools);
            if pools
                .get(&id)
                .is_some_and(|current| Arc::ptr_eq(current, &pool))
            {
                pools.remove(&id);
            }
        });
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
    tls: TlsConnector,
    host: String,
    peer: std::net::SocketAddr,
    message_cap: usize,
    message_cap_exceeded: Arc<std::sync::atomic::AtomicBool>,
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
        message_cap: usize,
    ) -> Result<Self, DbError> {
        let message_cap_exceeded = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (client, driver, tls, peer) = connect_agent_raw(
            Endpoint {
                host: &connection.host,
                port: connection.port,
                user: &connection.username,
                sslmode: connection.sslmode,
                password,
            },
            &connection.database,
            message_cap,
            message_cap_exceeded.clone(),
        )
        .await
        .map_err(|error| {
            if message_cap_exceeded.load(std::sync::atomic::Ordering::Relaxed) {
                cap_error(message_cap)
            } else {
                agent_connect_error(error)
            }
        })?;
        let driver = rt.spawn(async move {
            let _ = driver.await;
        });
        Ok(Self {
            client,
            driver,
            tls,
            host: connection.host.clone(),
            peer,
            message_cap,
            message_cap_exceeded,
            generation,
            idle: None,
            discard_after_rollback: false,
        })
    }

    async fn begin(&self, statement: Duration, fresh: bool) -> Result<(), AgentError> {
        let statement_timeout = match statement.as_millis() {
            15_000 => "SET statement_timeout = '15s'".into(),
            millis => format!("SET statement_timeout = '{}ms'", millis.max(1)),
        };
        self.client.batch_execute(&statement_timeout).await?;
        self.client.batch_execute(LOCK_TIMEOUT).await?;
        if fresh {
            verify_startup(&self.client)
                .await
                .map_err(AgentError::Connect)?;
            self.client
                .batch_execute("SET default_transaction_read_only = on")
                .await?;
        }
        self.client.batch_execute("BEGIN READ ONLY").await?;
        Ok(())
    }

    async fn cancel(&self) {
        let _ = timeout(Duration::from_secs(1), async {
            // connect_raw does not populate the token's socket configuration.
            // Cancel on the same peer, keeping its original hostname for TLS validation.
            if let Ok(stream) = tokio::net::TcpStream::connect(self.peer).await {
                let connector =
                    postgres_native_tls::TlsConnector::new(self.tls.clone(), &self.host);
                let _ = self
                    .client
                    .cancel_token()
                    .cancel_query_raw(stream, connector)
                    .await;
            }
        })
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
    /// Exercise the agent query and audit path with a test-selected connection.
    #[cfg(any(test, feature = "testing"))]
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
            let mut audit = AgentAudit::new(&pg, session_id, &sql, None);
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

    #[cfg(any(test, feature = "testing"))]
    pub fn set_agent_message_cap(&self, bytes: usize) {
        assert!(bytes > 0);
        self.agents
            .message_cap
            .store(bytes, std::sync::atomic::Ordering::Relaxed);
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn agent_max_row_bytes(&self) -> usize {
        self.agents
            .max_row_bytes
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    async fn query_for_agent(
        &self,
        target: AgentTarget,
        sql: &str,
    ) -> Result<DbAgentResult, DbError> {
        let started = Instant::now();
        let checked = script::check(sql, DbGuard::Agent);
        let statements: Cow<'_, [script::DbStatement]> = match &checked {
            Ok(statements) => Cow::Borrowed(statements),
            Err(error) if error.token.is_empty() => return Err(agent_rejected(error.clone())),
            Err(_) => Cow::Owned(script::split(sql)),
        };
        if statements.len() != 1 {
            return Err(DbError::invalid("one statement per call"));
        }
        if statements[0].keyword == "EXPLAIN" {
            return Err(DbError::invalid(
                "EXPLAIN is not available to agents; run the query itself (results are capped)",
            ));
        }
        let checked = checked.map_err(agent_rejected)?;
        let text = statement_texts(sql, &checked)
            .next()
            .expect("checked one statement");
        let mut result = self
            .with_agent_backend(target, async |backend| {
                stream_query(
                    backend,
                    text,
                    &checked[0],
                    #[cfg(any(test, feature = "testing"))]
                    &self.agents.max_row_bytes,
                )
                .await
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
        operation: impl AsyncFnOnce(&mut AgentBackend) -> Result<T, AgentError>,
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
            let password = match self.rt.spawn_blocking(move || secrets.get(&key)).await {
                Ok(Ok(password)) => password,
                failure => {
                    tracing::warn!(error = ?failure, "Could not read saved PostgreSQL password for agent");
                    return Err(DbError::new(
                        DbErrorKind::Secret,
                        "the saved password could not be read",
                    ));
                }
            };
            let slot = lease.slot.as_mut().expect("lease owns its slot");
            if slot
                .as_ref()
                .is_some_and(|backend| backend.generation != epoch || backend.client.is_closed())
            {
                discard(slot, false).await;
            }
            let fresh = slot.is_none();
            if fresh {
                let backend = AgentBackend::open(
                    &connection,
                    password.as_deref(),
                    epoch,
                    &self.rt,
                    self.agents.message_cap(),
                )
                .await?;
                **slot = Some(backend);
            }
            let backend = slot.as_mut().expect("opened backend");
            let result = timeout(limits.statement + Duration::from_secs(1), async {
                backend.begin(limits.statement, fresh).await?;
                Ok::<_, AgentError>(operation(backend).await)
            })
            .await;
            if backend
                .message_cap_exceeded
                .load(std::sync::atomic::Ordering::Relaxed)
            {
                let error = cap_error(backend.message_cap);
                discard(slot, false).await;
                return Err(error);
            }
            let result = match result {
                Ok(result) => result
                    .map_err(|error| error.public(password.as_deref(), &connection.username))?,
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
            .map_err(|_| {
                DbError::new(DbErrorKind::Timeout, "agent database rollback timed out").into()
            })
            .and_then(|result| result.map_err(AgentError::from));
            if backend
                .message_cap_exceeded
                .load(std::sync::atomic::Ordering::Relaxed)
            {
                let error = cap_error(backend.message_cap);
                discard(slot, false).await;
                return Err(error);
            }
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
            result.map_err(|error| error.public(password.as_deref(), &connection.username))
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
            &call_text(&call),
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
            let prefix = "unexpected argument: ";
            let key = bounded_text(key, MAX_ERROR_BYTES - prefix.len());
            return Err(DbError::invalid(format!("{prefix}{key}")));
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
            let items = pg
                .with_agent_backend(target, async |backend| {
                    schema::agent_tables(&backend.client, namespace, MAX_ROWS, MAX_BYTES).await
                })
                .await?;
            let result = bounded_metadata(
                json!({"tables": [], "truncated": false}),
                &["tables"],
                items,
            )?;
            let rows = result["tables"].as_array().expect("tables array").len() as u64;
            Ok((result, rows))
        }
        Tool::Describe(namespace, table) => {
            let (kind, items) = pg
                .with_agent_backend(target, async |backend| {
                    schema::agent_table_info(&backend.client, namespace, table, MAX_ROWS, MAX_BYTES)
                        .await
                })
                .await?;
            let result = bounded_metadata(
                json!({"kind": kind, "columns": [], "primary_key": null,
                       "indexes": [], "foreign_keys": [], "truncated": false}),
                &["primary_key", "columns", "indexes", "foreign_keys"],
                items,
            )?;
            let rows = result["columns"].as_array().expect("columns array").len() as u64;
            Ok((result, rows))
        }
    }
}

fn bounded_metadata(
    mut result: Value,
    sections: &[&str],
    items: schema::MetadataItems,
) -> Result<Value, DbError> {
    let mut bytes = result.to_string().len();
    for (position, (section, item)) in items.into_iter().enumerate() {
        let Some(item) = item.filter(|_| position < MAX_ROWS) else {
            result["truncated"] = json!(true);
            break;
        };
        let value: Value = serde_json::from_str(&item)
            .map_err(|_| DbError::internal("invalid database metadata"))?;
        let field = &mut result[sections[section as usize]];
        let entry_bytes = value.to_string().len();
        let growth = match field.as_array() {
            Some(array) => entry_bytes + usize::from(!array.is_empty()),
            None => entry_bytes - "null".len(),
        };
        bytes += growth;
        if bytes > MAX_BYTES {
            result["truncated"] = json!(true);
            break;
        }
        match field.as_array_mut() {
            Some(array) => array.push(value),
            None => *field = value,
        }
    }
    Ok(result)
}

fn call_text(call: &ToolCall) -> Cow<'_, str> {
    let arg = |name, default| {
        call.arguments
            .get(name)
            .and_then(Value::as_str)
            .unwrap_or(default)
    };
    let quoted = |value: &str| format!("'{}'", value.replace('\'', "''"));
    match call.tool.as_str() {
        "db_query" => arg("sql", "db_query()").into(),
        "db_list_tables" => format!("db_list_tables({})", quoted(arg("schema", "public"))).into(),
        "db_describe_table" => format!(
            "db_describe_table({}, {})",
            quoted(arg("schema", "public")),
            quoted(arg("table", ""))
        )
        .into(),
        _ => call.tool.as_str().into(),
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
    fn new(pg: &PgClient, session_id: String, sql: &str, event: Option<AuditEvent>) -> Self {
        Self {
            db: pg.db.clone(),
            rt: pg.rt.clone(),
            connection_id: None,
            started: Instant::now(),
            entry: Some(DbHistoryEntry {
                id: new_id(),
                sql: bounded_text(sql, history::MAX_AGENT_HISTORY_BYTES).into_owned(),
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
    let Some(code) = &error.sqlstate else {
        return bounded_text(&error.message, MAX_ERROR_BYTES).into_owned();
    };
    let suffix = format!(" (SQLSTATE {code})");
    let message = bounded_text(&error.message, MAX_ERROR_BYTES - suffix.len());
    format!("{message}{suffix}")
}

fn agent_rejected(mut rejection: script::DbRejection) -> DbError {
    if let Cow::Owned(token) = bounded_text(&rejection.token, MAX_ERROR_BYTES) {
        rejection.token = token;
    }
    let mut error = rejected(rejection);
    if let Cow::Owned(message) = bounded_text(&error.message, MAX_ERROR_BYTES) {
        error.message = message;
    }
    error
}

async fn stream_query(
    backend: &mut AgentBackend,
    sql: &str,
    statement: &script::DbStatement,
    #[cfg(any(test, feature = "testing"))] max_row_bytes: &std::sync::atomic::AtomicUsize,
) -> Result<DbAgentResult, AgentError> {
    let columns: Vec<_> = backend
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
    let cursor = script::cursor_ok(statement);
    let query = if cursor {
        let bounded = bounded_select(sql, columns.len());
        backend
            .client
            .batch_execute(&format!(
                "DECLARE ac_agent_cursor NO SCROLL CURSOR FOR {bounded}"
            ))
            .await
            .map_err(|error| {
                if matches!(
                    error.code().map(|code| code.code()),
                    Some("42601" | "0A000")
                ) {
                    DbError::invalid("this statement cannot be run as a bounded agent query").into()
                } else {
                    AgentError::from(error)
                }
            })?;
        "FETCH FORWARD 501 FROM ac_agent_cursor"
    } else if statement.keyword == "SHOW" {
        sql
    } else {
        return Err(
            DbError::invalid("this statement cannot be run as a bounded agent query").into(),
        );
    };
    let (rows, truncated, cancel) = read_rows(
        &backend.client,
        query,
        #[cfg(any(test, feature = "testing"))]
        max_row_bytes,
    )
    .await?;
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

fn bounded_select(sql: &str, columns: usize) -> String {
    // Every cell is a ::text cast of its value: bool true/false, char(n) without padding.
    let probe = MAX_BYTES + 1;
    let source = format!("FROM (\n{sql}\n) AS q");
    if columns == 0 {
        return format!("SELECT {source}");
    }
    let names: Vec<_> = (1..=columns).map(|n| format!("c{n}")).collect();
    let aliases = names.join(", ");
    let text_cell = |name: &str| format!("pg_catalog.left(q.{name}::pg_catalog.text, {probe})");
    if columns == 1 {
        let cell = text_cell(&names[0]);
        return format!("SELECT {cell} {source}({aliases})");
    }
    // A DataRow holds all its columns. Give each cell only the remaining row budget, plus a
    // probe byte. left() counts characters, so the wire bound allows up to four UTF-8 bytes
    // per character in the last nonempty cell. Rust applies the exact byte limit below.
    let projection = (1..=columns)
        .map(|n| format!("bounded.cells[{n}]"))
        .collect::<Vec<_>>()
        .join(", ");
    let cells = names
        .iter()
        .enumerate()
        .map(|(index, name)| format!("({}, {})", index + 1, text_cell(name)))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "SELECT {projection} {source}({aliases})
         CROSS JOIN LATERAL (
             SELECT pg_catalog.array_agg(pg_catalog.left(cell,
                        greatest(0, {probe} - COALESCE(prior_bytes, 0))::pg_catalog.int4) ORDER BY ord) AS cells
             FROM (
                 SELECT cell, ord, pg_catalog.sum(pg_catalog.octet_length(cell)) OVER (
                     ORDER BY ord ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING
                 ) AS prior_bytes
                 FROM (VALUES {cells}) AS parts(ord, cell)
             ) AS measured
         ) AS bounded"
    )
}

type Rows = Vec<Vec<Option<String>>>;

async fn read_rows(
    client: &Client,
    sql: &str,
    #[cfg(any(test, feature = "testing"))] max_row_bytes: &std::sync::atomic::AtomicUsize,
) -> Result<(Rows, bool, bool), tokio_postgres::Error> {
    let mut stream = pin!(client.simple_query_raw(sql).await?);
    let mut rows = Vec::new();
    let mut remaining = MAX_BYTES;
    while let Some(message) = stream.next().await {
        if let SimpleQueryMessage::Row(row) = message? {
            let values = (0..row.len())
                .map(|index| row.try_get(index))
                .collect::<Result<Vec<_>, _>>()?;
            let bytes = values
                .iter()
                .flatten()
                .map(|cell| cell.len())
                .sum::<usize>();
            #[cfg(any(test, feature = "testing"))]
            max_row_bytes.fetch_max(
                bytes + 7 + 4 * row.len(),
                std::sync::atomic::Ordering::Relaxed,
            );
            if rows.len() == MAX_ROWS {
                return Ok((rows, true, false));
            }
            if bytes > remaining {
                if bytes > MAX_BYTES && remaining > 0 {
                    rows.push(
                        values
                            .into_iter()
                            .map(|cell| {
                                cell.map(|cell| {
                                    let end = cell.floor_char_boundary(remaining.min(cell.len()));
                                    remaining = if end < cell.len() { 0 } else { remaining - end };
                                    cell[..end].to_owned()
                                })
                            })
                            .collect(),
                    );
                }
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

fn agent_connect_error(error: DbError) -> DbError {
    tracing::warn!(?error, "Could not open PostgreSQL connection for agent");
    DbError::new(error.kind, "could not connect to the database server")
}

pub(super) enum AgentError {
    Tool(DbError),
    Postgres(tokio_postgres::Error),
    Connect(DbError),
}

impl From<DbError> for AgentError {
    fn from(error: DbError) -> Self {
        Self::Tool(error)
    }
}

impl From<tokio_postgres::Error> for AgentError {
    fn from(error: tokio_postgres::Error) -> Self {
        Self::Postgres(error)
    }
}

impl AgentError {
    fn public(self, password: Option<&str>, username: &str) -> DbError {
        let error = match self {
            Self::Tool(error) => error,
            Self::Connect(error) => return agent_connect_error(error),
            Self::Postgres(error) => {
                // The statement is time-limited, and PostgreSQL still sends the full ErrorResponse.
                // Bound our copy and omit detail and hint, which can also echo arbitrary input.
                if let Some(db) = error.as_db_error() {
                    let message = redacted_text(db.message(), password, username);
                    return DbError::from_server_error(db, message, false);
                }
                error.into()
            }
        };
        redact_error(error, password, username)
    }
}

fn redact_error(mut error: DbError, password: Option<&str>, username: &str) -> DbError {
    error.message = redacted_text(&error.message, password, username);
    error.detail = None;
    error.hint = None;
    error
}

fn redacted_text(mut text: &str, password: Option<&str>, username: &str) -> String {
    let mut output = String::with_capacity(text.len().min(MAX_ERROR_BYTES));
    while let Some(first) = text.chars().next() {
        // Match against the original text so a secret crossing the output boundary is redacted.
        let first = &text[..first.len_utf8()];
        let secret = [password, Some(username)]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty() && text.starts_with(s))
            .max_by_key(|s| s.len());
        let (consumed, next) = secret.map_or((first, first), |s| (s, "[redacted]"));
        if output.len() + next.len() > MAX_ERROR_BYTES {
            let end =
                output.floor_char_boundary(output.len().min(MAX_ERROR_BYTES - ELLIPSIS.len()));
            output.truncate(end);
            output.push_str(ELLIPSIS);
            break;
        }
        output.push_str(next);
        text = &text[consumed.len()..];
    }
    output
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pgclient::{
        parse_uri,
        secrets::{MemoryStore, SecretStore},
    };

    struct UnreadableStore;

    impl SecretStore for UnreadableStore {
        fn get(&self, _id: &str) -> Result<Option<String>, DbError> {
            Err(DbError::new(
                DbErrorKind::Secret,
                "credentials at C:/private/agent-store",
            ))
        }

        fn set(&self, _id: &str, _secret: &str) -> Result<(), DbError> {
            Ok(())
        }

        fn delete(&self, _id: &str) -> Result<(), DbError> {
            Ok(())
        }
    }

    fn agent_test_connection(secrets: Arc<dyn SecretStore>) -> (Arc<PgClient>, String) {
        let pg = PgClient::new(
            Arc::new(Db::open_in_memory().unwrap()),
            secrets,
            Handle::current(),
        );
        let mut input =
            parse_uri("postgres://private-role@localhost:5444/database?sslmode=disable").unwrap();
        // An embedded NUL makes address resolution fail locally.
        input.host = "private\0host".into();
        input.agent_access = true;
        let id = pg.save(input).unwrap().id;
        (pg, id)
    }

    // S-DB-4
    #[tokio::test]
    async fn agent_raw_connection_cancels_on_the_same_peer() {
        use super::super::model::DbSslMode;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        for mode in [DbSslMode::Disable, DbSslMode::Prefer] {
            let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
                .await
                .unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = tokio::spawn(async move {
                let (mut query, _) = listener.accept().await.unwrap();
                if mode == DbSslMode::Prefer {
                    let mut ssl = [0; 8];
                    query.read_exact(&mut ssl).await.unwrap();
                    assert_eq!(ssl, [0, 0, 0, 8, 4, 210, 22, 47]);
                    query.write_all(b"N").await.unwrap();
                }
                let length = query.read_u32().await.unwrap() as usize;
                let mut startup = vec![0; length - 4];
                query.read_exact(&mut startup).await.unwrap();
                // AuthenticationOk, BackendKeyData (PID 42, key 77), ReadyForQuery.
                query
                    .write_all(&[
                        b'R', 0, 0, 0, 8, 0, 0, 0, 0, b'K', 0, 0, 0, 12, 0, 0, 0, 42, 0, 0, 0, 77,
                        b'Z', 0, 0, 0, 5, b'I',
                    ])
                    .await
                    .unwrap();
                let (mut cancel, _) = listener.accept().await.unwrap();
                if mode == DbSslMode::Prefer {
                    let mut ssl = [0; 8];
                    cancel.read_exact(&mut ssl).await.unwrap();
                    assert_eq!(ssl, [0, 0, 0, 8, 4, 210, 22, 47]);
                    cancel.write_all(b"N").await.unwrap();
                }
                let mut packet = Vec::new();
                cancel.read_to_end(&mut packet).await.unwrap();
                assert_eq!(
                    packet,
                    [0, 0, 0, 16, 4, 210, 22, 46, 0, 0, 0, 42, 0, 0, 0, 77]
                );
            });
            let (pg, id) = agent_test_connection(Arc::new(MemoryStore::default()));
            let mut connection = get_connection(&pg.db.conn(), &id).unwrap();
            connection.host = "localhost".into();
            connection.port = port;
            connection.sslmode = mode;
            let backend = AgentBackend::open(
                &connection,
                None,
                0,
                &Handle::current(),
                AGENT_MAX_MESSAGE_BYTES,
            )
            .await
            .unwrap();
            backend.cancel().await;
            timeout(Duration::from_secs(2), server)
                .await
                .expect("cancel must connect to the original peer and send its backend key")
                .unwrap();
        }
    }

    // S-DB-4
    #[tokio::test]
    async fn agent_refuses_explain_before_reading_secrets_and_audits() {
        let (pg, id) = agent_test_connection(Arc::new(UnreadableStore));
        let expected =
            "EXPLAIN is not available to agents; run the query itself (results are capped)";
        for sql in [
            "EXPLAIN SELECT 1",
            "EXPLAIN (VERBOSE) SELECT repeat('x', 50000000)",
            "EXPLAIN ANALYZE SELECT 1",
            "explain select 1",
            "/* leading comment */ EXPLAIN SELECT 1",
        ] {
            let error = pg.agent_query("s", &id, sql).await.unwrap_err();
            assert_eq!(error.message, expected, "{sql}");
            let history = pg.history(&id, 50, None).unwrap();
            let entry = history.iter().find(|entry| entry.sql == sql).unwrap();
            assert_eq!(entry.error.as_deref(), Some(expected));
        }
    }

    // S-DB-4
    #[tokio::test]
    async fn agent_hides_connection_open_diagnostics() {
        let (pg, id) = agent_test_connection(Arc::new(MemoryStore::default()));
        let error = pg.agent_query("s", &id, "SELECT 1").await.unwrap_err();
        assert_eq!(error.message, "could not connect to the database server");
        assert_eq!(
            pg.history(&id, 1, None).unwrap()[0].error.as_deref(),
            Some(error.message.as_str())
        );
    }

    // S-DB-4
    #[tokio::test]
    async fn agent_hides_secret_store_diagnostics() {
        let (pg, id) = agent_test_connection(Arc::new(UnreadableStore));
        let error = pg.agent_query("s", &id, "SELECT 1").await.unwrap_err();
        assert_eq!(error.message, "the saved password could not be read");
        assert_eq!(
            pg.history(&id, 1, None).unwrap()[0].error.as_deref(),
            Some(error.message.as_str())
        );
    }

    // S-DB-4
    #[tokio::test]
    async fn agent_pools_remove_a_deleted_connection_after_the_last_lease() {
        let (pg, id) = agent_test_connection(Arc::new(MemoryStore::default()));
        let mut target = pg.agent_target(&id).await.unwrap();
        let lease = target
            .pool
            .checkout(Duration::from_secs(1), &pg.rt)
            .await
            .unwrap();
        pg.delete(&id).unwrap();
        target.generation.changed().await.unwrap();
        assert!(lock(&pg.agents.pools).contains_key(&id));
        assert!(pg.agent_target(&id).await.is_err());
        drop(lease);
        timeout(Duration::from_secs(1), async {
            while lock(&pg.agents.pools).contains_key(&id) {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the deleted pool should be removed once the last lease ends");
    }

    // S-DB-4
    #[test]
    fn agent_errors_are_bounded_after_redaction_and_keep_sqlstate() {
        let mut error = DbError::invalid(format!("password {}", "é".repeat(4000)));
        error.sqlstate = Some("22P02".into());
        error.detail = Some("private detail".into());
        error.hint = Some("private hint".into());
        let error = redact_error(error, Some("password"), "user");
        assert!(error.message.len() <= 2048);
        assert!(error.message.starts_with("[redacted] "));
        assert!(error.message.ends_with('…'));
        assert!(error.detail.is_none() && error.hint.is_none());
        let text = error_text(&error);
        assert!(text.len() <= 2048);
        assert!(text.ends_with("… (SQLSTATE 22P02)"));
        assert!(error_text(&DbError::invalid("x".repeat(8000))).len() <= 2048);
    }
}
