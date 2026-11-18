//! A light PostgreSQL client (docs/design/DB_CLIENT.md): saved connections and their passwords, server connections
//! opened on demand, and the schema browser. Nothing here opens a socket or spawns a task before the user first opens
//! a connection (§1b).
#![allow(clippy::result_large_err)] // The IPC contract carries the optional structured rejection inline.

pub(crate) mod agent;
pub mod bridge;
mod connect;
pub mod export;
mod history;
mod message_cap;
pub mod model;
mod run;
pub mod schema;
pub mod script;
pub mod secrets;
#[cfg(any(test, feature = "testing"))]
pub mod test_cluster;

use std::borrow::Cow;
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rusqlite::{params, Connection, OptionalExtension, Row};
use tokio::runtime::Handle;
use tokio_postgres::Client;

use crate::db::Db;
use crate::ids::{new_id, now_rfc3339};

pub use connect::parse_uri;
use connect::{connect, validate, Endpoint};
use model::{
    DbConnection, DbConnectionInput, DbError, DbObject, DbObjectKind, DbSchema, DbServerInfo,
    DbSslMode, DbTableInfo,
};
use secrets::SecretStore;

const CONNECTION_COLUMNS: &str = r#"id, name, host, port, "database", username, sslmode, color,
                                    write_enabled, agent_access, created_at, last_used_at"#;

const ELLIPSIS: &str = "…";

fn bounded_text(text: &str, max_bytes: usize) -> Cow<'_, str> {
    if text.len() <= max_bytes {
        return Cow::Borrowed(text);
    }
    let end = text.floor_char_boundary(max_bytes - ELLIPSIS.len());
    Cow::Owned(format!("{}{ELLIPSIS}", &text[..end]))
}

#[derive(Default)]
struct ConnectionCache {
    epoch: u64,
    default_database: Option<String>,
    clients: HashMap<String, Arc<Client>>,
}

impl ConnectionCache {
    fn invalidate(&mut self) {
        self.clients.clear();
        self.default_database = None;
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
    agents: Arc<agent::AgentPools>,
}

impl PgClient {
    pub fn new(db: Arc<Db>, secrets: Arc<dyn SecretStore>, rt: Handle) -> Arc<Self> {
        Arc::new(Self {
            db,
            secrets,
            rt,
            cache: Mutex::default(),
            tabs: Arc::default(),
            agents: Arc::default(),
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

    pub(crate) fn agent_access_enabled(&self, id: &str) -> crate::Result<bool> {
        Ok(self.db.conn().query_row(
            "SELECT EXISTS(SELECT 1 FROM db_connections WHERE id = ?1 AND agent_access = 1)",
            [id],
            |row| row.get(0),
        )?)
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

    pub fn save(&self, mut input: DbConnectionInput) -> Result<DbConnection, DbError> {
        validate(&mut input)?;
        let mut db = self.db.conn();
        let tx = db.transaction()?;
        let creating = input.id.is_none();
        let id = input.id.unwrap_or_else(new_id);
        if creating {
            tx.execute(
                r#"INSERT INTO db_connections
                   (id, name, host, port, "database", username, sslmode, color, write_enabled, agent_access, created_at)
                   VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"#,
                params![
                    id, input.name, input.host, input.port, input.database, input.username,
                    input.sslmode.as_str(), input.color, input.write_enabled, input.agent_access,
                    now_rfc3339(),
                ],
            )?;
        } else if tx.execute(
            r#"UPDATE db_connections
               SET name = ?2, host = ?3, port = ?4, "database" = ?5, username = ?6,
                   sslmode = ?7, color = ?8, write_enabled = ?9, agent_access = ?10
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
        self.agents.remove_deleted(&self.rt, id);
        Ok(())
    }

    pub fn disconnect(&self, id: &str) {
        self.agents.close(&self.rt, Some(id));
        self.tabs.close_connection(&self.rt, Some(id));
        if let Some(connection) = self.cache().get_mut(id) {
            connection.invalidate();
        }
    }

    pub fn close_all(&self) {
        self.agents.close(&self.rt, None);
        self.tabs.close_connection(&self.rt, None);
        for connection in self.cache().values_mut() {
            connection.invalidate();
        }
    }

    pub async fn test(
        self: &Arc<Self>,
        mut input: DbConnectionInput,
    ) -> Result<DbServerInfo, DbError> {
        self.on_runtime(move |pg| async move {
            validate(&mut input)?;
            let password = match (input.password, input.id) {
                (Some(password), _) => (!password.0.is_empty()).then_some(password.0),
                (None, Some(id)) => pg.secrets.get(&id)?,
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
        })
        .await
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
        let fresh = Arc::new(
            connect(
                Endpoint {
                    host: &connection.host,
                    port: connection.port,
                    user: &connection.username,
                    sslmode: connection.sslmode,
                    password: password.as_deref(),
                },
                database,
            )
            .await?,
        );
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
        write_enabled: row.get(8)?,
        agent_access: row.get(9)?,
        has_password: false,
        created_at: row.get(10)?,
        last_used_at: row.get(11)?,
    })
}
