use std::time::Duration;

use native_tls::TlsConnector;
use postgres_native_tls::MakeTlsConnector;
use tokio_postgres::config::{Host, SslMode};
use tokio_postgres::{Client, Config, Connection, Socket};

use super::model::{DbConnectionInput, DbError, DbErrorKind, DbSslMode, Password};
use crate::model::PROJECT_COLORS;

pub(super) struct Endpoint<'a> {
    pub host: &'a str,
    pub port: u16,
    pub user: &'a str,
    pub sslmode: DbSslMode,
    pub password: Option<&'a str>,
}

pub(super) async fn connect(endpoint: Endpoint<'_>, database: &str) -> Result<Client, DbError> {
    let (client, connection, _) = connect_raw(endpoint, database).await?;
    tokio::spawn(async move {
        let failed = connection.await.is_err();
        tracing::debug!(failed, "PostgreSQL connection ended");
    });
    Ok(client)
}

pub(super) async fn connect_raw(
    endpoint: Endpoint<'_>,
    database: &str,
) -> Result<RawConnection, DbError> {
    connect_raw_with_name(endpoint, database, "Agent Console").await
}

type RawConnection = (
    Client,
    Connection<Socket, postgres_native_tls::TlsStream<Socket>>,
    MakeTlsConnector,
);

pub(super) async fn connect_raw_with_name(
    endpoint: Endpoint<'_>,
    database: &str,
    application_name: &str,
) -> Result<RawConnection, DbError> {
    let config = connection_config(&endpoint, database, application_name);
    let tls = MakeTlsConnector::new(tls_connector(endpoint.sslmode)?);
    let (client, connection) =
        tokio::time::timeout(Duration::from_secs(10), config.connect(tls.clone()))
            .await
            .map_err(|_| connect_timeout(&endpoint))??;
    Ok((client, connection, tls))
}

fn connection_config(endpoint: &Endpoint<'_>, database: &str, application_name: &str) -> Config {
    let mut config = Config::new();
    config
        .host(endpoint.host)
        .port(endpoint.port)
        .user(endpoint.user)
        .dbname(database)
        .application_name(application_name)
        .options("-c standard_conforming_strings=on -c client_encoding=UTF8")
        .keepalives_idle(Duration::from_secs(60))
        .ssl_mode(match endpoint.sslmode {
            DbSslMode::Disable => SslMode::Disable,
            DbSslMode::Prefer => SslMode::Prefer,
            DbSslMode::Require | DbSslMode::VerifyCa | DbSslMode::VerifyFull => SslMode::Require,
        });
    if let Some(password) = endpoint.password {
        config.password(password);
    }
    config
}

fn connect_timeout(endpoint: &Endpoint<'_>) -> DbError {
    DbError::new(
        DbErrorKind::Timeout,
        format!(
            "Timed out after 10 s connecting to {}:{}",
            endpoint.host, endpoint.port
        ),
    )
}

type AgentRawConnection = (
    Client,
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), tokio_postgres::Error>> + Send>>,
    TlsConnector,
    std::net::SocketAddr,
);

/// Unlike UI connections, agent connections enforce a plaintext message cap before decoding.
pub(super) async fn connect_agent_raw(
    endpoint: Endpoint<'_>,
    database: &str,
    cap: usize,
    exceeded: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<AgentRawConnection, DbError> {
    use super::message_cap::{cap_error, CappedStream, CappedTls};
    let config = connection_config(&endpoint, database, "Agent Console (agent)");
    let tls = tls_connector(endpoint.sslmode)?;
    let connector = CappedTls {
        inner: postgres_native_tls::TlsConnector::new(tls.clone(), endpoint.host),
        cap,
        exceeded: exceeded.clone(),
    };
    tokio::time::timeout(Duration::from_secs(10), async {
        let stream = tokio::net::TcpStream::connect((endpoint.host, endpoint.port))
            .await
            .map_err(|error| DbError::new(DbErrorKind::Closed, error.to_string()))?;
        stream
            .set_nodelay(true)
            .map_err(|error| DbError::internal(error.to_string()))?;
        let peer = stream
            .peer_addr()
            .map_err(|error| DbError::internal(error.to_string()))?;
        let stream = CappedStream::new(
            stream,
            cap,
            endpoint.sslmode != DbSslMode::Disable,
            exceeded.clone(),
        );
        let (client, connection) =
            config
                .connect_raw(stream, connector)
                .await
                .map_err(|error| {
                    if exceeded.load(std::sync::atomic::Ordering::Relaxed) {
                        cap_error(cap)
                    } else {
                        error.into()
                    }
                })?;
        Ok((client, Box::pin(connection) as _, tls, peer))
    })
    .await
    .map_err(|_| connect_timeout(&endpoint))?
}

/// Keep the PostgreSQL lexer aligned with the app's script guard.
pub(super) async fn verify_startup(client: &Client) -> Result<(), DbError> {
    let settings = client.query_one(
        "SELECT current_setting('standard_conforming_strings'), current_setting('client_encoding')",
        &[],
    ).await?;
    if settings.try_get::<_, Option<&str>>(0)? != Some("on")
        || settings.try_get::<_, Option<&str>>(1)? != Some("UTF8")
    {
        return Err(DbError::internal(
            "the server did not accept standard_conforming_strings = on and client_encoding = UTF8; the run was refused",
        ));
    }
    Ok(())
}

fn tls_connector(mode: DbSslMode) -> Result<TlsConnector, DbError> {
    let mut builder = TlsConnector::builder();
    if matches!(mode, DbSslMode::Prefer | DbSslMode::Require) {
        builder.danger_accept_invalid_certs(true);
    }
    if matches!(
        mode,
        DbSslMode::Prefer | DbSslMode::Require | DbSslMode::VerifyCa
    ) {
        builder.danger_accept_invalid_hostnames(true);
    }
    builder
        .build()
        .map_err(|error| DbError::new(DbErrorKind::Tls, error.to_string()))
}

pub fn parse_uri(uri: &str) -> Result<DbConnectionInput, DbError> {
    let (scheme, rest) = uri
        .trim()
        .split_once("://")
        .filter(|(scheme, _)| {
            scheme.eq_ignore_ascii_case("postgres") || scheme.eq_ignore_ascii_case("postgresql")
        })
        .ok_or_else(|| DbError::invalid("Expected a postgres:// or postgresql:// URI"))?;
    let (address, query) = rest.split_once('?').unwrap_or((rest, ""));
    let mut sslmode = DbSslMode::default();
    for parameter in query.split('&') {
        let (key, value) = parameter.split_once('=').unwrap_or((parameter, ""));
        if key == "sslmode" {
            sslmode = DbSslMode::parse(value)
                .ok_or_else(|| DbError::invalid(format!("Unknown sslmode: {value}")))?;
        }
    }
    let config = format!("{}://{address}", scheme.to_ascii_lowercase())
        .parse::<Config>()
        .map_err(|_| DbError::invalid("Invalid PostgreSQL URI"))?;
    #[cfg(unix)]
    let host = config.get_hosts().iter().find_map(|host| match host {
        Host::Tcp(host) => Some(host.as_str()),
        Host::Unix(_) => None,
    });
    #[cfg(not(unix))]
    let host = config
        .get_hosts()
        .first()
        .map(|Host::Tcp(host)| host.as_str());
    let host = host.unwrap_or("localhost");
    let username = config.get_user().unwrap_or("postgres");
    let database = config.get_dbname().unwrap_or(username);
    let password = config
        .get_password()
        .map(|bytes| {
            String::from_utf8(bytes.to_vec())
                .map(Password)
                .map_err(|_| DbError::invalid("Password in PostgreSQL URI is not valid UTF-8"))
        })
        .transpose()?;
    Ok(DbConnectionInput {
        id: None,
        name: format!("{database}@{host}"),
        host: host.into(),
        port: config.get_ports().first().copied().unwrap_or(5432),
        database: database.into(),
        username: username.into(),
        sslmode,
        color: PROJECT_COLORS[0].into(),
        write_enabled: false,
        agent_access: false,
        password,
    })
}

pub(super) fn validate(input: &mut DbConnectionInput) -> Result<(), DbError> {
    input.name = input.name.trim().to_owned();
    input.host = input.host.trim().to_owned();
    for (field, value) in [
        ("name", &input.name),
        ("host", &input.host),
        ("database", &input.database),
        ("username", &input.username),
    ] {
        if value.is_empty() {
            return Err(DbError::invalid(format!("{field} must not be empty")));
        }
    }
    if input.port == 0 {
        return Err(DbError::invalid("port must be between 1 and 65535"));
    }
    if !PROJECT_COLORS.contains(&input.color.as_str()) {
        return Err(DbError::invalid("Unknown connection color"));
    }
    if input
        .password
        .as_ref()
        .is_some_and(|password| password.0.chars().count() > 1000)
    {
        return Err(DbError::invalid(
            "password must have at most 1000 characters",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // S-DB-1
    #[test]
    fn parses_a_full_postgres_uri() {
        let input =
            parse_uri(" postgres://alice:secret@host.example:5555/sales?sslmode=require ").unwrap();
        assert_eq!(input.id, None);
        assert_eq!(input.name, "sales@host.example");
        assert_eq!(input.host, "host.example");
        assert_eq!(input.port, 5555);
        assert_eq!(input.database, "sales");
        assert_eq!(input.username, "alice");
        assert_eq!(input.password, Some(Password("secret".into())));
        assert_eq!(input.sslmode, DbSslMode::Require);
        assert_eq!(input.color, PROJECT_COLORS[0]);
        assert!(!input.write_enabled);
        assert!(!input.agent_access);
    }

    // S-DB-1
    #[test]
    fn decodes_uri_fields_and_handles_ipv6() {
        let input = parse_uri("postgresql://a%40b:p%3A%2F@[::1]/my%20db").unwrap();
        assert_eq!(input.username, "a@b");
        assert_eq!(input.password, Some(Password("p:/".into())));
        assert_eq!(input.host, "::1");
        assert_eq!(input.database, "my db");
        assert_eq!(input.port, 5432);
    }

    // S-DB-1
    #[test]
    fn supplies_uri_defaults() {
        let input = parse_uri("POSTGRESQL://alice@db.example").unwrap();
        assert_eq!(input.database, "alice");
        assert_eq!(input.sslmode, DbSslMode::Prefer);
        assert_eq!(input.password, None);
        let input = parse_uri("postgres:///sales").unwrap();
        assert_eq!(input.host, "localhost");
        assert_eq!(input.username, "postgres");
        assert_eq!(input.database, "sales");
    }

    // S-DB-1
    #[test]
    fn parses_all_ssl_modes_and_ignores_other_options() {
        for mode in DbSslMode::ALL {
            let input = parse_uri(&format!(
                "postgres://host/db?pgbouncer=true&sslmode={}&user=ignored&channel_binding=require",
                mode.as_str(),
            ))
            .unwrap();
            assert_eq!(input.sslmode, mode);
            assert_eq!(input.username, "postgres");
        }
    }

    // S-DB-1
    #[test]
    fn rejects_non_postgres_uris_unknown_ssl_modes_and_non_utf8_passwords() {
        assert_eq!(
            parse_uri("mysql://host/db").unwrap_err().kind,
            DbErrorKind::Invalid
        );
        let error = parse_uri("postgres://host/db?sslmode=wrong").unwrap_err();
        assert_eq!(error.kind, DbErrorKind::Invalid);
        assert_eq!(error.message, "Unknown sslmode: wrong");
        assert_eq!(
            parse_uri("postgres://user:%FF@host/db").unwrap_err().kind,
            DbErrorKind::Invalid
        );
    }

    // S-DB-1
    #[test]
    fn validates_connection_fields() {
        let mut input = parse_uri("postgres://host/db").unwrap();
        input.name = " example ".into();
        input.host = " example.com ".into();
        validate(&mut input).unwrap();
        assert_eq!(input.name, "example");
        assert_eq!(input.host, "example.com");

        fn invalid(mut input: DbConnectionInput, field: &str) {
            let error = validate(&mut input).unwrap_err();
            assert_eq!(error.kind, DbErrorKind::Invalid);
            assert!(error.message.to_ascii_lowercase().contains(field));
        }
        invalid(
            DbConnectionInput {
                name: " ".into(),
                ..input.clone()
            },
            "name",
        );
        invalid(
            DbConnectionInput {
                host: " ".into(),
                ..input.clone()
            },
            "host",
        );
        invalid(
            DbConnectionInput {
                database: "".into(),
                ..input.clone()
            },
            "database",
        );
        invalid(
            DbConnectionInput {
                username: "".into(),
                ..input.clone()
            },
            "username",
        );
        invalid(
            DbConnectionInput {
                port: 0,
                ..input.clone()
            },
            "port",
        );
        invalid(
            DbConnectionInput {
                color: "#abcdef".into(),
                ..input.clone()
            },
            "color",
        );
        input.password = Some(Password("é".repeat(1000)));
        validate(&mut input).unwrap();
        input.password = Some(Password("é".repeat(1001)));
        invalid(input, "password");
    }

    // S-DB-1
    #[test]
    fn builds_tls_connectors_for_every_mode() {
        for mode in DbSslMode::ALL {
            tls_connector(mode).unwrap();
        }
    }
}
