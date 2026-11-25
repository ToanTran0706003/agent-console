//! A light PostgreSQL client (docs/design/DB_CLIENT.md): saved connections and their passwords, server connections
//! opened on demand, and the schema browser. Save performs a bounded role probe; constructing the service never opens
//! a socket or spawns a task (§1b).
#![allow(clippy::result_large_err)] // The IPC contract carries the optional structured rejection inline.

pub mod catalog;
mod connect;
pub mod export;
mod history;
pub mod model;
mod run;
pub mod schema;
pub mod script;
pub mod secrets;
#[cfg(any(test, feature = "testing"))]
pub mod test_cluster;

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension, Row};
use tokio::runtime::Handle;
use tokio_postgres::Client;

use crate::db::Db;
use crate::ids::{new_id, now_rfc3339};

pub use connect::parse_uri;
use connect::{connect, validate, Endpoint};
use model::{
    DbConnection, DbConnectionInput, DbConnectionState, DbConnectionStatus, DbEnvironment, DbError,
    DbErrorKind, DbObject, DbObjectKind, DbRoleCheck, DbSaveOutcome, DbSchema, DbServerInfo,
    DbSslMode, DbTableInfo, Password,
};
use secrets::SecretStore;

const CONNECTION_COLUMNS: &str = r#"id, name, host, port, "database", username, sslmode, color,
                                    write_enabled, agent_access, created_at, last_used_at, environment"#;

#[derive(Default)]
struct ConnectionCache {
    epoch: u64,
    default_database: Option<String>,
    clients: HashMap<String, Arc<Client>>,
    last_error: Option<DbErrorKind>,
}

impl ConnectionCache {
    fn invalidate(&mut self) {
        self.clients.clear();
        self.default_database = None;
        self.last_error = None;
        self.epoch = self.epoch.wrapping_add(1);
    }

    fn live_client(&self, database: Option<&str>) -> Option<Arc<Client>> {
        self.clients
            .get(database.or(self.default_database.as_deref())?)
            .filter(|client| !client.is_closed())
            .cloned()
    }
}

pub struct PgClient {
    db: Arc<Db>,
    secrets: Arc<dyn SecretStore>,
    rt: Handle,
    cache: Mutex<HashMap<String, ConnectionCache>>,
    tabs: Arc<run::TabStore>,
}

impl PgClient {
    pub fn new(db: Arc<Db>, secrets: Arc<dyn SecretStore>, rt: Handle) -> Arc<Self> {
        Arc::new(Self {
            db,
            secrets,
            rt,
            cache: Mutex::default(),
            tabs: Arc::default(),
        })
    }

    pub fn list(&self) -> Result<Vec<DbConnection>, DbError> {
        let mut connections = {
            let db = self.db.conn();
            let mut query =
                db.prepare(&format!("SELECT {CONNECTION_COLUMNS} FROM db_connections"))?;
            let rows = query.query_map([], read_connection)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        connections.sort_by_cached_key(|connection| {
            (
                connection.name.to_lowercase(),
                connection.created_at.clone(),
            )
        });
        for connection in &mut connections {
            connection.has_password = self.has_password(&connection.id);
        }
        Ok(connections)
    }

    pub fn get(&self, id: &str) -> Result<DbConnection, DbError> {
        let mut connection = get_connection(&self.db.conn(), id)?;
        connection.has_password = self.has_password(id);
        Ok(connection)
    }

    fn has_password(&self, id: &str) -> bool {
        match self.secrets.get(id) {
            Ok(password) => password.is_some(),
            Err(_) => {
                tracing::warn!(
                    connection_id = id,
                    "Could not read saved PostgreSQL password"
                );
                false
            }
        }
    }

    pub async fn save(
        self: &Arc<Self>,
        mut input: DbConnectionInput,
        accept_unsafe_role: bool,
    ) -> Result<DbSaveOutcome, DbError> {
        self.on_runtime(move |pg| async move {
            validate(&mut input)?;
            if let Some(id) = &input.id {
                get_connection(&pg.db.conn(), id)?;
            }
            let role =
                match tokio::time::timeout(Duration::from_secs(5), pg.probe(input.clone())).await {
                    Ok(Ok(info)) if info.superuser || info.can_write => DbRoleCheck::Unsafe {
                        superuser: info.superuser,
                        can_write: info.can_write,
                    },
                    Ok(Ok(_)) => DbRoleCheck::Safe,
                    Ok(Err(error)) if error.kind == DbErrorKind::Secret => return Err(error),
                    Ok(Err(error)) => DbRoleCheck::Unchecked { kind: error.kind },
                    Err(_) => DbRoleCheck::Unchecked {
                        kind: DbErrorKind::Timeout,
                    },
                };
            if input.agent_access
                && !accept_unsafe_role
                && matches!(role, DbRoleCheck::Unsafe { .. })
            {
                return Err(DbError::new(
                    DbErrorKind::UnsafeRole,
                    "Agent access to an unsafe role needs explicit acceptance",
                ));
            }
            let connection = pg.persist(input)?;
            if let DbRoleCheck::Unchecked { kind } = role {
                pg.cache()
                    .entry(connection.id.clone())
                    .or_default()
                    .last_error = Some(kind);
            }
            Ok(DbSaveOutcome { connection, role })
        })
        .await
    }

    pub fn duplicate(&self, id: &str, name: &str) -> Result<DbConnection, DbError> {
        let original = get_connection(&self.db.conn(), id)?;
        let password = self.secrets.get(id)?.map(Password);
        self.persist(DbConnectionInput {
            id: None,
            name: name.to_owned(),
            host: original.host,
            port: original.port,
            database: original.database,
            username: original.username,
            sslmode: original.sslmode,
            color: original.color,
            environment: original.environment,
            write_enabled: false,
            agent_access: false,
            password,
        })
    }

    pub fn status(&self) -> Result<Vec<DbConnectionState>, DbError> {
        let ids = {
            let db = self.db.conn();
            let mut query = db.prepare(
                "SELECT id FROM db_connections ORDER BY name COLLATE NOCASE, created_at",
            )?;
            let ids = query
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            ids
        };
        let cache = self.cache();
        Ok(ids
            .into_iter()
            .map(|id| {
                let status = match cache.get(&id) {
                    Some(entry) if entry.clients.values().any(|client| !client.is_closed()) => {
                        DbConnectionStatus::Connected
                    }
                    Some(ConnectionCache {
                        last_error: Some(kind),
                        ..
                    }) => DbConnectionStatus::Failed { kind: *kind },
                    _ => DbConnectionStatus::Idle,
                };
                DbConnectionState { id, status }
            })
            .collect())
    }

    fn persist(&self, mut input: DbConnectionInput) -> Result<DbConnection, DbError> {
        validate(&mut input)?;
        let mut db = self.db.conn();
        let tx = db.transaction()?;
        let creating = input.id.is_none();
        let id = input.id.unwrap_or_else(new_id);
        if creating {
            tx.execute(
                r#"INSERT INTO db_connections
                   (id, name, host, port, "database", username, sslmode, color, write_enabled, agent_access, created_at, environment)
                   VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)"#,
                params![
                    id, input.name, input.host, input.port, input.database, input.username,
                    input.sslmode.as_str(), input.color, input.write_enabled, input.agent_access,
                    now_rfc3339(), input.environment.as_str(),
                ],
            )?;
        } else if tx.execute(
            r#"UPDATE db_connections
               SET name = ?2, host = ?3, port = ?4, "database" = ?5, username = ?6,
                   sslmode = ?7, color = ?8, write_enabled = ?9, agent_access = ?10, environment = ?11
               WHERE id = ?1"#,
            params![
                id,
                input.name,
                input.host,
                input.port,
                input.database,
                input.username,
                input.sslmode.as_str(),
                input.color,
                input.write_enabled,
                input.agent_access,
                input.environment.as_str(),
            ],
        )? == 0
        {
            return Err(connection_not_found(&id));
        }
        let mut connection = get_connection(&tx, &id)?;
        let password_changed = match input.password {
            Some(password) if password.0.is_empty() => {
                self.secrets.delete(&id)?;
                Some(false)
            }
            Some(password) => {
                self.secrets.set(&id, &password.0)?;
                Some(true)
            }
            None => None,
        };
        if let Err(error) = tx.commit() {
            if creating && password_changed == Some(true) && self.secrets.delete(&id).is_err() {
                tracing::warn!(
                    connection_id = id,
                    "Could not clean up unsaved PostgreSQL password"
                );
            }
            return Err(error.into());
        }
        if !creating {
            self.disconnect(&id);
        }
        connection.has_password = password_changed.unwrap_or_else(|| self.has_password(&id));
        Ok(connection)
    }

    pub fn delete(&self, id: &str) -> Result<(), DbError> {
        let db = self.db.conn();
        let exists: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM db_connections WHERE id = ?1)",
            [id],
            |row| row.get(0),
        )?;
        if !exists {
            return Err(connection_not_found(id));
        }
        self.disconnect(id);
        self.secrets.delete(id)?;
        db.execute("DELETE FROM db_connections WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn disconnect(&self, id: &str) {
        self.tabs.close_connection(&self.rt, Some(id));
        if let Some(connection) = self.cache().get_mut(id) {
            connection.invalidate();
        }
    }

    pub fn close_all(&self) {
        self.tabs.close_connection(&self.rt, None);
        for connection in self.cache().values_mut() {
            connection.invalidate();
        }
    }

    pub async fn test(self: &Arc<Self>, input: DbConnectionInput) -> Result<DbServerInfo, DbError> {
        self.on_runtime(move |pg| async move { pg.probe(input).await })
            .await
    }

    async fn probe(&self, mut input: DbConnectionInput) -> Result<DbServerInfo, DbError> {
        validate(&mut input)?;
        let password = match (input.password, input.id) {
            (Some(password), _) => (!password.0.is_empty()).then_some(password.0),
            (None, Some(id)) => self.secrets.get(&id)?,
            (None, None) => None,
        };
        let client = connect(
            Endpoint {
                host: &input.host,
                port: input.port,
                user: &input.username,
                sslmode: input.sslmode,
                password: password.as_deref(),
            },
            &input.database,
        )
        .await?;
        schema::server_info(&client).await
    }

    pub async fn databases(self: &Arc<Self>, id: &str) -> Result<Vec<String>, DbError> {
        let id = id.to_owned();
        self.on_runtime(move |pg| async move {
            let client = pg.cached_client(&id, None).await?;
            schema::databases(&client).await
        })
        .await
    }

    pub async fn schemas(
        self: &Arc<Self>,
        id: &str,
        database: &str,
    ) -> Result<Vec<DbSchema>, DbError> {
        let (id, database) = (id.to_owned(), database.to_owned());
        self.on_runtime(move |pg| async move {
            let client = pg.cached_client(&id, Some(&database)).await?;
            schema::schemas(&client).await
        })
        .await
    }

    pub async fn catalog(
        self: &Arc<Self>,
        id: &str,
        database: &str,
    ) -> Result<model::DbCatalog, DbError> {
        let (id, database) = (id.to_owned(), database.to_owned());
        self.on_runtime(move |pg| async move {
            let client = pg.cached_client(&id, Some(&database)).await?;
            catalog::read(&client).await
        })
        .await
    }

    pub async fn objects(
        self: &Arc<Self>,
        id: &str,
        database: &str,
        schema: &str,
    ) -> Result<Vec<DbObject>, DbError> {
        let (id, database, schema) = (id.to_owned(), database.to_owned(), schema.to_owned());
        self.on_runtime(move |pg| async move {
            let client = pg.cached_client(&id, Some(&database)).await?;
            schema::objects(&client, &schema).await
        })
        .await
    }

    pub async fn table_info(
        self: &Arc<Self>,
        id: &str,
        database: &str,
        schema: &str,
        name: &str,
    ) -> Result<DbTableInfo, DbError> {
        let (id, database, schema, name) = (
            id.to_owned(),
            database.to_owned(),
            schema.to_owned(),
            name.to_owned(),
        );
        self.on_runtime(move |pg| async move {
            let client = pg.cached_client(&id, Some(&database)).await?;
            schema::table_info(&client, &schema, &name).await
        })
        .await
    }

    pub async fn ddl(
        self: &Arc<Self>,
        id: &str,
        database: &str,
        schema: &str,
        name: &str,
        kind: DbObjectKind,
        signature: Option<&str>,
    ) -> Result<String, DbError> {
        let (id, database, schema, name) = (
            id.to_owned(),
            database.to_owned(),
            schema.to_owned(),
            name.to_owned(),
        );
        let signature = signature.map(str::to_owned);
        self.on_runtime(move |pg| async move {
            let client = pg.cached_client(&id, Some(&database)).await?;
            schema::ddl(&client, &schema, &name, kind, signature.as_deref()).await
        })
        .await
    }

    async fn on_runtime<T, F>(
        self: &Arc<Self>,
        call: impl FnOnce(Arc<Self>) -> F + Send + 'static,
    ) -> Result<T, DbError>
    where
        T: Send + 'static,
        F: Future<Output = Result<T, DbError>> + Send + 'static,
    {
        let pg = self.clone();
        self.rt
            .spawn(async move { call(pg).await })
            .await
            .map_err(|error| DbError::internal(format!("PostgreSQL task failed: {error}")))?
    }

    fn cache(&self) -> MutexGuard<'_, HashMap<String, ConnectionCache>> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn cached_client(
        &self,
        id: &str,
        database: Option<&str>,
    ) -> Result<Arc<Client>, DbError> {
        if let Some(client) = self
            .cache()
            .get(id)
            .and_then(|entry| entry.live_client(database))
        {
            return Ok(client);
        }
        let (epoch, connection, password) = {
            let db = self.db.conn();
            let connection = get_connection(&db, id)?;
            let epoch = {
                let mut cache = self.cache();
                let entry = cache.entry(id.to_owned()).or_default();
                if let Some(client) = entry.live_client(database) {
                    return Ok(client);
                }
                entry.epoch
            };
            (epoch, connection, self.secrets.get(id)?)
        };
        let database = database.unwrap_or(&connection.database);
        let fresh = match connect(
            Endpoint {
                host: &connection.host,
                port: connection.port,
                user: &connection.username,
                sslmode: connection.sslmode,
                password: password.as_deref(),
            },
            database,
        )
        .await
        {
            Ok(client) => Arc::new(client),
            Err(error) => {
                if let Some(entry) = self
                    .cache()
                    .get_mut(id)
                    .filter(|entry| entry.epoch == epoch)
                {
                    entry.last_error = Some(error.kind);
                }
                return Err(error);
            }
        };
        self.db.conn().execute(
            "UPDATE db_connections SET last_used_at = ?1 WHERE id = ?2",
            params![now_rfc3339(), id],
        )?;
        let mut cache = self.cache();
        let entry = cache.entry(id.to_owned()).or_default();
        if entry.epoch != epoch {
            return Ok(fresh);
        }
        if let Some(client) = entry.live_client(Some(database)) {
            return Ok(client);
        }
        entry.clients.insert(database.to_owned(), fresh.clone());
        entry.last_error = None;
        entry.default_database = Some(connection.database);
        Ok(fresh)
    }
}

fn connection_not_found(id: &str) -> DbError {
    DbError::not_found(format!("No saved PostgreSQL connection with id {id}"))
}

fn get_connection(db: &Connection, id: &str) -> Result<DbConnection, DbError> {
    db.query_row(
        &format!("SELECT {CONNECTION_COLUMNS} FROM db_connections WHERE id = ?1"),
        [id],
        read_connection,
    )
    .optional()?
    .ok_or_else(|| connection_not_found(id))
}

fn read_connection(row: &Row<'_>) -> rusqlite::Result<DbConnection> {
    let mode: String = row.get(6)?;
    let sslmode = DbSslMode::parse(&mode).ok_or(rusqlite::Error::InvalidQuery)?;
    Ok(DbConnection {
        id: row.get(0)?,
        name: row.get(1)?,
        host: row.get(2)?,
        port: row.get(3)?,
        database: row.get(4)?,
        username: row.get(5)?,
        sslmode,
        color: row.get(7)?,
        environment: DbEnvironment::parse(&row.get::<_, String>(12)?)
            .ok_or(rusqlite::Error::InvalidQuery)?,
        write_enabled: row.get(8)?,
        agent_access: row.get(9)?,
        has_password: false,
        created_at: row.get(10)?,
        last_used_at: row.get(11)?,
    })
}
