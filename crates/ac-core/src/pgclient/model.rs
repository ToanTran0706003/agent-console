//! What the PostgreSQL client sends over IPC (exported to `ui/src/bindings`). Every `db_*` command rejects with a
//! [`DbError`] object, never a bare string.
use std::fmt;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::script::DbRejection;

/// How a connection uses TLS, named as libpq names it. `prefer` and `require` encrypt without checking the
/// certificate; `verify-ca` checks it against the Windows certificate store; `verify-full` also checks the host name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum DbSslMode {
    Disable,
    #[default]
    Prefer,
    Require,
    VerifyCa,
    VerifyFull,
}

impl DbSslMode {
    pub const ALL: [DbSslMode; 5] = [
        DbSslMode::Disable,
        DbSslMode::Prefer,
        DbSslMode::Require,
        DbSslMode::VerifyCa,
        DbSslMode::VerifyFull,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            DbSslMode::Disable => "disable",
            DbSslMode::Prefer => "prefer",
            DbSslMode::Require => "require",
            DbSslMode::VerifyCa => "verify-ca",
            DbSslMode::VerifyFull => "verify-full",
        }
    }

    pub fn parse(text: &str) -> Option<DbSslMode> {
        Self::ALL.into_iter().find(|mode| mode.as_str() == text)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DbEnvironment {
    #[default]
    None,
    Dev,
    Staging,
    Prod,
}

impl DbEnvironment {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Dev => "dev",
            Self::Staging => "staging",
            Self::Prod => "prod",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "none" => Some(Self::None),
            "dev" => Some(Self::Dev),
            "staging" => Some(Self::Staging),
            "prod" => Some(Self::Prod),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DbRoleCheck {
    Safe,
    Unsafe { superuser: bool, can_write: bool },
    Unchecked { kind: DbErrorKind },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbSaveOutcome {
    pub connection: DbConnection,
    pub role: DbRoleCheck,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DbConnectionStatus {
    Connected,
    Idle,
    Failed { kind: DbErrorKind },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbConnectionState {
    pub id: String,
    pub status: DbConnectionStatus,
}

/// A saved connection. The password is never part of it: `has_password` says one is in the credential store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbConnection {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub database: String,
    pub username: String,
    pub sslmode: DbSslMode,
    /// One of `PROJECT_COLORS`.
    pub color: String,
    pub environment: DbEnvironment,
    pub write_enabled: bool,
    pub agent_access: bool,
    pub has_password: bool,
    pub created_at: String,
    pub last_used_at: Option<String>,
}

/// What the connection dialog sends: `db_connection_save` creates (`id` null) or updates; `db_connection_test` tries it
/// without saving; `db_parse_uri` fills it from a pasted `postgres://` URI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbConnectionInput {
    pub id: Option<String>,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub database: String,
    pub username: String,
    pub sslmode: DbSslMode,
    pub color: String,
    #[serde(default)]
    pub environment: DbEnvironment,
    pub write_enabled: bool,
    pub agent_access: bool,
    /// `null` keeps the saved password (a new connection has none), `""` removes it, any other text replaces it.
    #[ts(type = "string | null")]
    pub password: Option<Password>,
}

/// A password on its way to the credential store. `Debug` never prints it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Password(pub String);

impl fmt::Debug for Password {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Password(***)")
    }
}

/// What "Kiểm tra kết nối" found. `superuser` or `can_write` make agent access unsafe (S-DB-1 role warning).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbServerInfo {
    /// `SHOW server_version`, e.g. "18.4".
    pub server_version: String,
    pub user: String,
    pub superuser: bool,
    /// The role may INSERT, UPDATE, DELETE or TRUNCATE some table of this database.
    pub can_write: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbSchema {
    pub name: String,
    /// `pg_catalog`, `information_schema` and the other `pg_*` schemas.
    pub system: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbCatalog {
    pub schemas: Vec<DbCatalogSchema>,
    pub truncated: bool,
    pub read_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbCatalogSchema {
    pub name: String,
    pub relations: Vec<DbCatalogRelation>,
    pub functions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbCatalogRelation {
    pub name: String,
    pub kind: DbObjectKind,
    pub columns: Vec<DbCatalogColumn>,
    pub foreign_keys: Vec<DbCatalogForeignKey>,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbCatalogColumn {
    pub name: String,
    pub type_name: String,
    pub nullable: bool,
    pub primary_key: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbCatalogForeignKey {
    pub columns: Vec<String>,
    pub ref_schema: String,
    pub ref_table: String,
    pub ref_columns: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DbObjectKind {
    Table,
    PartitionedTable,
    View,
    MaterializedView,
    ForeignTable,
    Sequence,
    Function,
    Procedure,
    Aggregate,
}

impl DbObjectKind {
    /// Kinds that have columns: `db_table_info` answers for these.
    pub fn is_relation(self) -> bool {
        !matches!(
            self,
            DbObjectKind::Sequence
                | DbObjectKind::Function
                | DbObjectKind::Procedure
                | DbObjectKind::Aggregate
        )
    }
}

/// One entry of a schema in the tree. Partitions are listed as tables.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbObject {
    pub name: String,
    pub kind: DbObjectKind,
    /// Routines only: the identity arguments, e.g. "a integer, b text" (overloads share a name).
    pub signature: Option<String>,
    /// Tables and materialized views: `reltuples`, null when never analysed.
    #[ts(type = "number | null")]
    pub row_estimate: Option<i64>,
}

/// The "Cấu trúc" tab of a table, view, materialized view or foreign table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbTableInfo {
    pub kind: DbObjectKind,
    pub columns: Vec<DbColumn>,
    pub indexes: Vec<DbIndex>,
    pub constraints: Vec<DbConstraint>,
    pub triggers: Vec<DbTrigger>,
    #[ts(type = "number | null")]
    pub row_estimate: Option<i64>,
    /// `pg_total_relation_size` (table, indexes and TOAST); null for a view.
    #[ts(type = "number | null")]
    pub total_bytes: Option<i64>,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbColumn {
    pub name: String,
    /// `format_type`, e.g. "character varying(80)".
    pub data_type: String,
    pub nullable: bool,
    /// The default expression, or "GENERATED ALWAYS AS IDENTITY" / "GENERATED ALWAYS AS (…) STORED".
    pub default: Option<String>,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbIndex {
    pub name: String,
    /// `pg_get_indexdef`, e.g. "CREATE UNIQUE INDEX orders_pkey ON public.orders USING btree (id)".
    pub definition: String,
    pub primary: bool,
    pub unique: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DbConstraintKind {
    PrimaryKey,
    ForeignKey,
    Unique,
    Check,
    Exclusion,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbConstraint {
    pub name: String,
    pub kind: DbConstraintKind,
    /// `pg_get_constraintdef`, e.g. "FOREIGN KEY (customer_id) REFERENCES customers(id)".
    pub definition: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbTrigger {
    pub name: String,
    /// `pg_get_triggerdef`.
    pub definition: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbColumnMeta {
    pub name: String,
    /// The PostgreSQL catalog type name (`pg_type.typname`).
    pub type_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbResult {
    pub statement: u32,
    pub keyword: String,
    pub columns: Vec<DbColumnMeta>,
    pub rows: Vec<Vec<Option<String>>>,
    #[ts(type = "number | null")]
    pub rows_affected: Option<u64>,
    pub has_more: bool,
    pub truncated: bool,
    #[ts(type = "number")]
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbNotice {
    pub severity: String,
    pub message: String,
    pub detail: Option<String>,
    pub hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbRun {
    pub results: Vec<DbResult>,
    pub notices: Vec<DbNotice>,
    pub read_only: bool,
    pub plan: Option<String>,
    #[ts(type = "number")]
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbPage {
    pub rows: Vec<Vec<Option<String>>>,
    pub has_more: bool,
    pub notices: Vec<DbNotice>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbExplain {
    pub analyze: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DbQuerySource {
    User,
    Agent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbHistoryEntry {
    pub id: String,
    pub sql: String,
    pub source: DbQuerySource,
    pub session_id: Option<String>,
    pub started_at: String,
    #[ts(type = "number | null")]
    pub duration_ms: Option<u64>,
    #[ts(type = "number | null")]
    pub rows: Option<u64>,
    pub error: Option<String>,
}

/// Which translated title the UI shows above the raw `message` (C5: translated title + raw detail).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DbErrorKind {
    /// A field or connection string the app refuses before connecting.
    Invalid,
    /// No saved connection, database object or schema by that name.
    NotFound,
    /// The server cannot be reached (refused, DNS, network).
    Connect,
    Timeout,
    Tls,
    /// Wrong user or password, or the server wants a password and none is saved.
    Auth,
    /// The database does not exist (3D000).
    Database,
    /// Any other error the server reported; `sqlstate` says which.
    Server,
    /// The connection was closed (server restart, network drop); the next call reconnects.
    Closed,
    /// The Windows credential store failed.
    Secret,
    /// The script guard refused to run any statement.
    Rejected,
    Cancelled,
    /// The server-side cursor has been closed.
    Expired,
    ProdConfirm,
    UnsafeRole,
    Internal,
}

/// Every `db_*` command rejects with this object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[error("{message}")]
#[ts(export)]
pub struct DbError {
    pub kind: DbErrorKind,
    /// The raw text of the server or the driver, shown as the detail under the title.
    pub message: String,
    pub sqlstate: Option<String>,
    pub detail: Option<String>,
    pub hint: Option<String>,
    /// For `db_run`, a 1-based UTF-16 position in the whole script. Other server positions are 1-based in the query.
    pub position: Option<u32>,
    #[serde(default)]
    pub rejection: Option<DbRejection>,
}

impl DbError {
    pub fn new(kind: DbErrorKind, message: impl Into<String>) -> DbError {
        DbError {
            kind,
            message: message.into(),
            sqlstate: None,
            detail: None,
            hint: None,
            position: None,
            rejection: None,
        }
    }

    pub fn invalid(message: impl Into<String>) -> DbError {
        DbError::new(DbErrorKind::Invalid, message)
    }

    pub fn not_found(message: impl Into<String>) -> DbError {
        DbError::new(DbErrorKind::NotFound, message)
    }

    pub fn internal(message: impl Into<String>) -> DbError {
        DbError::new(DbErrorKind::Internal, message)
    }
}

impl From<rusqlite::Error> for DbError {
    fn from(error: rusqlite::Error) -> Self {
        DbError::internal(format!("app database: {error}"))
    }
}

impl From<tokio_postgres::Error> for DbError {
    fn from(error: tokio_postgres::Error) -> Self {
        if let Some(db) = error.as_db_error() {
            let kind = match db.code().code() {
                "28P01" | "28000" => DbErrorKind::Auth,
                "3D000" => DbErrorKind::Database,
                "57014" | "55P03" => DbErrorKind::Timeout,
                _ => DbErrorKind::Server,
            };
            return DbError {
                kind,
                message: db.message().to_owned(),
                sqlstate: Some(db.code().code().to_owned()),
                detail: db.detail().map(str::to_owned),
                hint: db.hint().map(str::to_owned),
                position: match db.position() {
                    Some(tokio_postgres::error::ErrorPosition::Original(at)) => Some(*at),
                    _ => None,
                },
                rejection: None,
            };
        }
        // tokio-postgres keeps its error kind private; its Display is only the kind's fixed text ("error connecting to
        // server"), so the causes are appended: they say what actually went wrong.
        let mut message = error.to_string();
        let mut cause = std::error::Error::source(&error);
        while let Some(inner) = cause {
            message = format!("{message}: {inner}");
            cause = inner.source();
        }
        let timed_out = std::error::Error::source(&error)
            .and_then(|source| source.downcast_ref::<std::io::Error>())
            .is_some_and(|io| io.kind() == std::io::ErrorKind::TimedOut);
        let kind = if error.is_closed() {
            DbErrorKind::Closed
        } else if timed_out || message.starts_with("timeout") {
            DbErrorKind::Timeout
        } else if message.starts_with("error performing TLS handshake") {
            DbErrorKind::Tls
        } else if message.starts_with("authentication error")
            // The server asked for a password and none is saved.
            || message == "invalid configuration: password missing"
        {
            DbErrorKind::Auth
        } else if message.starts_with("error connecting to server")
            || message.starts_with("error communicating with the server")
        {
            DbErrorKind::Connect
        } else if message.starts_with("invalid connection string")
            || message.starts_with("invalid configuration")
        {
            DbErrorKind::Invalid
        } else {
            DbErrorKind::Internal
        };
        DbError::new(kind, message)
    }
}
