//! PgClient against the private test cluster: the saved password reaches the server, one client per database is
//! cached, and disconnect / save / close_all close them.
#![cfg(feature = "testing")]

use std::sync::Arc;
use std::time::{Duration, Instant};

use ac_core::db::Db;
use ac_core::pgclient::model::{DbErrorKind, Password};
use ac_core::pgclient::secrets::MemoryStore;
use ac_core::pgclient::test_cluster::{cluster, TestCluster};
use ac_core::pgclient::PgClient;

fn service() -> (tokio::runtime::Runtime, Arc<PgClient>) {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let db = Arc::new(Db::open_in_memory().unwrap());
    let pg = PgClient::new(db, Arc::new(MemoryStore::default()), rt.handle().clone());
    (rt, pg)
}

/// The app's server connections on `database`, waited for up to 5 s to settle at `want` (a dropped client's backend
/// exits a moment later).
async fn app_connections(cluster: &TestCluster, database: &str, want: i64) -> i64 {
    let admin = cluster.client("postgres").await;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let count: i64 = admin
            .query_one(
                "SELECT count(*) FROM pg_stat_activity WHERE application_name = 'Agent Console' AND datname = $1",
                &[&database],
            )
            .await
            .unwrap()
            .get(0);
        if count == want || Instant::now() > deadline {
            return count;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

// S-DB-1
// S-DB-2
#[test]
fn pgclient_caches_one_connection_per_database_and_closes_them_on_disconnect_save_and_close_all() {
    let Some(cluster) = cluster() else {
        return;
    };
    let (rt, pg) = service();
    rt.block_on(async {
        let admin = cluster.client("postgres").await;
        for sql in [
            "CREATE DATABASE live_cache",
            "CREATE DATABASE live_cache_other",
        ] {
            admin.batch_execute(sql).await.unwrap();
        }
        let saved = pg
            .save(cluster.input("live_cache"), false)
            .await
            .unwrap()
            .connection;
        assert_eq!(
            app_connections(&cluster, "live_cache", 0).await,
            0,
            "Save releases its role probe"
        );
        let databases = pg.databases(&saved.id).await.unwrap();
        assert!(
            databases.contains(&"live_cache_other".to_owned()),
            "{databases:?}"
        );
        assert!(pg.get(&saved.id).unwrap().last_used_at.is_some());
        let schemas = pg.schemas(&saved.id, "live_cache").await.unwrap();
        assert!(schemas
            .iter()
            .any(|schema| schema.name == "public" && !schema.system));
        assert!(pg
            .objects(&saved.id, "live_cache", "public")
            .await
            .unwrap()
            .is_empty());
        assert_eq!(
            app_connections(&cluster, "live_cache", 1).await,
            1,
            "reused"
        );
        pg.schemas(&saved.id, "live_cache_other").await.unwrap();
        assert_eq!(app_connections(&cluster, "live_cache_other", 1).await, 1);

        pg.disconnect(&saved.id);
        assert_eq!(
            app_connections(&cluster, "live_cache", 0).await,
            0,
            "disconnect"
        );
        assert_eq!(
            app_connections(&cluster, "live_cache_other", 0).await,
            0,
            "disconnect"
        );
        pg.databases(&saved.id).await.unwrap();
        assert_eq!(
            app_connections(&cluster, "live_cache", 1).await,
            1,
            "reconnect"
        );

        let mut edit = cluster.input("live_cache");
        edit.id = Some(saved.id.clone());
        edit.name = "renamed".into();
        pg.save(edit, false).await.unwrap();
        assert_eq!(app_connections(&cluster, "live_cache", 0).await, 0, "save");
        pg.databases(&saved.id).await.unwrap();
        pg.close_all();
        assert_eq!(
            app_connections(&cluster, "live_cache", 0).await,
            0,
            "close_all"
        );
    });
}

// S-DB-1
#[test]
fn pgclient_sends_the_saved_password_and_reports_auth_and_database_errors() {
    let Some(cluster) = cluster() else {
        return;
    };
    let (rt, pg) = service();
    rt.block_on(async {
        let admin = cluster.client("postgres").await;
        for sql in [
            "CREATE ROLE ac_password LOGIN PASSWORD 'right'",
            "CREATE DATABASE live_auth",
        ] {
            admin.batch_execute(sql).await.unwrap();
        }
        let mut input = cluster.input("live_auth");
        input.username = "ac_password".into();
        input.password = Some(Password("wrong".into()));
        let error = pg.test(input.clone()).await.unwrap_err();
        assert_eq!(
            (error.kind, error.sqlstate.as_deref()),
            (DbErrorKind::Auth, Some("28P01"))
        );

        input.password = Some(Password("right".into()));
        let info = pg.test(input.clone()).await.unwrap();
        assert_eq!(info.user, "ac_password");
        assert!(!info.superuser && !info.can_write, "{info:?}");
        assert!(!info.server_version.is_empty());

        let saved = pg.save(input.clone(), false).await.unwrap().connection;
        input.id = Some(saved.id.clone());
        input.password = None;
        pg.test(input.clone()).await.unwrap();
        pg.databases(&saved.id).await.unwrap();

        input.password = Some(Password("wrong".into()));
        pg.save(input.clone(), false).await.unwrap();
        assert_eq!(
            pg.databases(&saved.id).await.unwrap_err().kind,
            DbErrorKind::Auth
        );
        input.password = Some(Password(String::new()));
        pg.save(input.clone(), false).await.unwrap();
        let error = pg.databases(&saved.id).await.unwrap_err();
        assert_eq!(error.kind, DbErrorKind::Auth, "{error:?}");

        input.password = Some(Password("right".into()));
        input.database = "live_missing".into();
        pg.save(input, false).await.unwrap();
        let error = pg.databases(&saved.id).await.unwrap_err();
        assert_eq!(
            (error.kind, error.sqlstate.as_deref()),
            (DbErrorKind::Database, Some("3D000"))
        );
    });
}
