use std::path::{Path, PathBuf};

use ac_core::proc::PRIVATE_PROCESS_OUTPUT_TARGET;
use tracing_subscriber::fmt::writer::MakeWriterExt;

pub fn logs_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("logs")
}

pub fn init_logging(data_dir: &Path) -> Option<tracing_appender::non_blocking::WorkerGuard> {
    // The appender looks for old log files to prune before it makes the folder, and prints an error when there is none yet.
    if let Err(e) = std::fs::create_dir_all(logs_dir(data_dir)) {
        eprintln!("could not create the logs folder: {e}"); // the appender below then fails with the reason
    }
    let appender = tracing_appender::rolling::RollingFileAppender::builder()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("agent-console.log")
        .max_log_files(7)
        .build(logs_dir(data_dir));
    let level = std::env::var("AC_LOG")
        .ok()
        .and_then(|value| value.parse::<tracing::level_filters::LevelFilter>().ok())
        .unwrap_or(tracing::level_filters::LevelFilter::INFO);
    match appender {
        Ok(appender) => {
            let (writer, guard) = tracing_appender::non_blocking(appender);
            let _ = tracing_subscriber::fmt()
                .with_ansi(false)
                .with_max_level(level)
                .with_writer(writer)
                .try_init();
            Some(guard)
        }
        Err(error) => {
            eprintln!("could not initialize log files; using stderr: {error}");
            let writer = std::io::stderr
                .with_filter(|metadata| metadata.target() != PRIVATE_PROCESS_OUTPUT_TARGET);
            let _ = tracing_subscriber::fmt()
                .with_ansi(false)
                .with_max_level(level)
                .with_writer(writer)
                .try_init();
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // S-OB-1: logging failure must not prevent startup.
    #[test]
    fn logs_file_falls_back_to_stderr() {
        if let Ok(data) = std::env::var("AC_LOGGING_FALLBACK_CHILD") {
            assert!(init_logging(Path::new(&data)).is_none());
            tracing::error!("stderr fallback marker");
            tracing::warn!(target: PRIVATE_PROCESS_OUTPUT_TARGET, "private output marker");
            return;
        }
        let data = ac_core::testing::temp_dir();
        std::fs::write(logs_dir(data.path()), "not a directory").unwrap();
        let out = ac_core::proc::cmd(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "logging::tests::logs_file_falls_back_to_stderr",
                "--nocapture",
            ])
            .env("AC_LOGGING_FALLBACK_CHILD", data.path())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "startup panicked: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(String::from_utf8_lossy(&out.stderr).contains("stderr fallback marker"));
        assert!(
            !String::from_utf8_lossy(&out.stderr).contains("private output marker"),
            "fallback stderr leaked private process output"
        );
    }

    #[test]
    fn logs_go_to_data_dir_logs() {
        let data = std::env::temp_dir().join("agent-console-logging-path");
        assert_eq!(logs_dir(&data), data.join("logs"));
    }

    /// The first start: `logs` does not exist yet. The appender looks for old log files in it before it makes it, and said
    /// "Error reading the log directory/files … (os error 3)" on stderr. Run in a child process because a global
    /// subscriber can be set once per process (the next test sets it too) and stderr is the thing to look at.
    #[test]
    fn the_first_start_prints_nothing_to_stderr() {
        if let Ok(data) = std::env::var("AC_LOGGING_CHILD") {
            drop(init_logging(Path::new(&data)));
            return;
        }
        let data = ac_core::testing::temp_dir();
        let out = ac_core::proc::cmd(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "logging::tests::the_first_start_prints_nothing_to_stderr",
                "--nocapture",
            ])
            .env("AC_LOGGING_CHILD", data.path())
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "the child failed: {stderr}");
        assert!(
            !stderr.contains("Error reading the log directory"),
            "stderr: {stderr}"
        );
        assert!(logs_dir(data.path()).is_dir());
    }

    #[test]
    fn daily_logs_are_flushed_when_guard_drops() {
        let data = ac_core::testing::temp_dir();
        let guard = init_logging(data.path());
        tracing::info!("logging regression marker");
        tracing::warn!(target: PRIVATE_PROCESS_OUTPUT_TARGET, "private output marker");
        drop(guard);
        let files: Vec<_> = std::fs::read_dir(logs_dir(data.path()))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(files.len(), 1);
        assert!(files[0]
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("agent-console.log."));
        let text = std::fs::read_to_string(&files[0]).unwrap();
        assert!(text.contains("logging regression marker"));
        assert!(text.contains("private output marker"));
    }
}
