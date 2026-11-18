//! A private PostgreSQL cluster for tests (DB_CLIENT.md §10): never the user's servers.
use std::env;
use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::Child;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, Once, Weak};
#[cfg(windows)]
use std::time::{Duration, Instant};

use tempfile::TempDir;
use tokio_postgres::{Client, Config, NoTls};

use super::model::{DbConnectionInput, DbSslMode};
use crate::model::PROJECT_COLORS;
#[cfg(windows)]
use crate::proc::JobGuard;

static SLOT: Mutex<Weak<TestCluster>> = Mutex::new(Weak::new());
static MISSING_BINARIES: Once = Once::new();

pub struct TestCluster {
    port: u16,
    pg_ctl: PathBuf,
    directory: TempDir,
    #[cfg(windows)]
    child: Option<Child>,
    #[cfg(windows)]
    job: JobGuard,
}

impl TestCluster {
    pub fn port(&self) -> u16 {
        self.port
    }

    /// The dialog's fields for this cluster: host 127.0.0.1, its port, user `ac_test`, sslmode disable, no password.
    pub fn input(&self, database: &str) -> DbConnectionInput {
        DbConnectionInput {
            id: None,
            name: "test".into(),
            host: "127.0.0.1".into(),
            port: self.port,
            database: database.into(),
            username: "ac_test".into(),
            sslmode: DbSslMode::Disable,
            color: PROJECT_COLORS[0].into(),
            write_enabled: false,
            agent_access: false,
            password: None,
        }
    }

    /// A plain client on `database`; its connection task runs on the current tokio runtime.
    pub async fn client(&self, database: &str) -> tokio_postgres::Client {
        connect(self.port, database).await
    }

    fn data(&self) -> PathBuf {
        self.directory.path().join("data")
    }

    #[cfg(windows)]
    fn set_direct_child(&mut self, child: Child) -> std::io::Result<&mut Child> {
        self.job = JobGuard::new(&child);
        let child = self.child.insert(child);
        if !self.job.is_assigned() {
            return Err(std::io::Error::other(
                "could not assign postgres to a process job",
            ));
        }
        Ok(child)
    }

    /// Never panics: it runs in `Drop`, maybe while a failed test unwinds.
    fn stop(&mut self) {
        if self.data().join("postmaster.pid").exists() {
            match command(&self.pg_ctl)
                .args(["stop", "-D"])
                .arg(self.data())
                .args(["-m", "immediate", "-w", "-t", "5"])
                .output()
            {
                Ok(output) if output.status.success() => {}
                Ok(output) => eprintln!("pg_ctl stop: {}", String::from_utf8_lossy(&output.stderr)),
                Err(error) => eprintln!("pg_ctl stop: {error}"),
            }
        }
        #[cfg(windows)]
        if let Some(mut child) = self.child.take() {
            self.job.close();
            if !matches!(child.try_wait(), Ok(Some(_))) {
                let _ = child.kill();
            }
            let _ = child.wait();
        }
    }
}

impl Drop for TestCluster {
    fn drop(&mut self) {
        self.stop();
    }
}

/// This test binary's cluster, started on first use and stopped when the last test holding it drops it; `None`, with
/// a printed reason naming `AC_PG_BIN`, when no PostgreSQL binaries are found (the test then returns early).
pub fn cluster() -> Option<Arc<TestCluster>> {
    let mut slot = SLOT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(cluster) = slot.upgrade() {
        return Some(cluster);
    }
    let Some(bin) = binaries() else {
        MISSING_BINARIES.call_once(|| {
            eprintln!(
                "PostgreSQL binaries not found: set AC_PG_BIN to the folder holding initdb and pg_ctl; skipping"
            );
        });
        return None;
    };
    let cluster = Arc::new(start(&bin));
    *slot = Arc::downgrade(&cluster);
    Some(cluster)
}

fn executable(name: &str) -> String {
    format!("{name}{}", env::consts::EXE_SUFFIX)
}

fn binaries() -> Option<PathBuf> {
    let valid = |dir: &Path| {
        dir.join(executable("pg_ctl")).is_file() && dir.join(executable("initdb")).is_file()
    };
    env::var_os("AC_PG_BIN")
        .map(PathBuf::from)
        .filter(|dir| valid(dir))
        .or_else(|| env::split_paths(&env::var_os("PATH")?).find(|dir| valid(dir)))
        .or_else(|| {
            if !cfg!(windows) {
                return None;
            }
            let root = PathBuf::from(env::var_os("ProgramFiles")?).join("PostgreSQL");
            fs::read_dir(root)
                .ok()?
                .filter_map(Result::ok)
                .filter_map(|entry| {
                    let version = entry
                        .file_name()
                        .to_str()?
                        .split('.')
                        .map(str::parse::<u32>)
                        .collect::<Result<Vec<_>, _>>()
                        .ok()?;
                    let bin = entry.path().join("bin");
                    valid(&bin).then_some((version, bin))
                })
                .max()
                .map(|(_, bin)| bin)
        })
}

fn command(path: &Path) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    command
}

fn start(bin: &Path) -> TestCluster {
    let mut cluster = TestCluster {
        port: 0,
        pg_ctl: bin.join(executable("pg_ctl")),
        directory: tempfile::tempdir().expect("create PostgreSQL test directory"),
        #[cfg(windows)]
        child: None,
        #[cfg(windows)]
        job: JobGuard::default(),
    };
    let data = cluster.data();
    let log = cluster.directory.path().join("server.log");
    let output = command(&bin.join(executable("initdb")))
        .arg("-D")
        .arg(&data)
        .args([
            "-U",
            "ac_test",
            "--auth=trust",
            "-E",
            "UTF8",
            "--no-locale",
            "--no-sync",
        ])
        .output()
        .unwrap_or_else(|error| panic!("initdb: {error}"));
    assert!(
        output.status.success(),
        "initdb: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    // Every role is trusted except `ac_password`, which a test creates to see the password reach the server.
    let hba = data.join("pg_hba.conf");
    let trusted = fs::read_to_string(&hba).expect("read pg_hba.conf");
    let locked = "host all ac_password 127.0.0.1/32 scram-sha-256\n";
    fs::write(&hba, format!("{locked}{trusted}")).expect("write pg_hba.conf");

    let mut failure = String::new();
    for _ in 0..3 {
        let port = TcpListener::bind(("127.0.0.1", 0))
            .expect("bind test port on 127.0.0.1")
            .local_addr()
            .unwrap()
            .port();
        let options = format!("-p {port} -c listen_addresses=127.0.0.1 -c fsync=off");
        // pg_ctl's own output goes to a file, not a pipe: the postmaster inherits pg_ctl's handles on Windows and keeps
        // them open while it runs, so reading a pipe to its end would wait for the server to stop.
        let ctl_out = cluster.directory.path().join("pg_ctl.out");
        let ctl_file = fs::File::create(&ctl_out).expect("create pg_ctl output file");
        let status = command(&cluster.pg_ctl)
            .args(["start", "-D"])
            .arg(&data)
            .args(["-w", "-t", "60", "-l"])
            .arg(&log)
            .arg("-o")
            .arg(options)
            .stdin(Stdio::null())
            .stdout(ctl_file.try_clone().expect("clone pg_ctl output file"))
            .stderr(ctl_file)
            .status();
        let started = match status {
            Ok(status) if status.success() => true,
            Ok(_) => {
                failure = fs::read_to_string(&ctl_out).unwrap_or_default();
                #[cfg(windows)]
                if failure.contains("could not create restricted token: error code 87") {
                    match start_direct(&mut cluster, bin, &data, &log, port) {
                        Ok(started) => started,
                        Err(error) => {
                            failure = format!("{failure}\npostgres direct startup: {error}");
                            false
                        }
                    }
                } else {
                    false
                }
                #[cfg(not(windows))]
                false
            }
            Err(error) => {
                failure = error.to_string();
                false
            }
        };
        if started {
            // A caller can already be inside a Tokio runtime.
            std::thread::spawn(move || {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap()
                    .block_on(async {
                        let client = connect(port, "postgres").await;
                        let row = client
                            .query_one("SELECT current_setting('data_directory')", &[])
                            .await
                            .unwrap();
                        let actual: String = row.get(0);
                        assert_eq!(
                            fs::canonicalize(actual).expect("canonicalize server data directory"),
                            fs::canonicalize(data).expect("canonicalize test data directory"),
                            "connected to a different PostgreSQL cluster"
                        );
                    });
            })
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            cluster.port = port;
            return cluster;
        }
        cluster.stop();
    }
    let server_log = fs::read(&log).unwrap_or_default();
    let tail = &server_log[server_log.len().saturating_sub(4096)..];
    panic!("pg_ctl start: {failure}\n{}", String::from_utf8_lossy(tail));
}

/// Under an already restricted Windows token, pg_ctl may fail to create another one. Run only the
/// freshly initialized private cluster directly, and keep its job alive for cleanup.
#[cfg(windows)]
fn start_direct(
    cluster: &mut TestCluster,
    bin: &Path,
    data: &Path,
    log: &Path,
    port: u16,
) -> std::io::Result<bool> {
    let port = port.to_string();
    let file = fs::File::create(log)?;
    let child = command(&bin.join(executable("postgres")))
        .arg("-D")
        .arg(data)
        .args([
            "-p",
            &port,
            "-c",
            "listen_addresses=127.0.0.1",
            "-c",
            "fsync=off",
        ])
        .stdin(Stdio::null())
        .stdout(file.try_clone()?)
        .stderr(file)
        .spawn()?;
    let child = cluster.set_direct_child(child)?;
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline && child.try_wait()?.is_none() {
        if let Ok(pid_file) = fs::read_to_string(data.join("postmaster.pid")) {
            let mut lines = pid_file.lines();
            if lines.next().and_then(|line| line.parse().ok()) == Some(child.id())
                && lines.nth(6).is_some_and(|status| status.trim() == "ready")
            {
                return Ok(true);
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(false)
}

async fn connect(port: u16, database: &str) -> Client {
    let (client, connection) = Config::new()
        .host("127.0.0.1")
        .port(port)
        .user("ac_test")
        .dbname(database)
        .connect(NoTls)
        .await
        .unwrap_or_else(|error| {
            panic!("connect to PostgreSQL test cluster on 127.0.0.1:{port}: {error:?}")
        });
    tokio::spawn(connection);
    client
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    // S-DB-3
    #[test]
    fn closing_the_direct_postgres_job_terminates_its_child() {
        let mut cluster = TestCluster {
            port: 0,
            pg_ctl: PathBuf::new(),
            directory: tempfile::tempdir().unwrap(),
            child: None,
            job: JobGuard::default(),
        };
        // A child blocked on its stdin models the directly spawned server without starting PostgreSQL.
        let child = command(Path::new(r"C:\Windows\System32\cmd.exe"))
            .args(["/d", "/c", "pause"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        cluster.set_direct_child(child).unwrap();
        let child = cluster.child.as_mut().unwrap();
        assert!(child.try_wait().unwrap().is_none());
        assert!(cluster.job.close());
        let deadline = Instant::now() + Duration::from_secs(1);
        while child.try_wait().unwrap().is_none() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
