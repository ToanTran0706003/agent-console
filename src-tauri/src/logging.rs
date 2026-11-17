use std::path::{Path, PathBuf};

pub fn logs_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("logs")
}

pub fn init_logging(data_dir: &Path) -> tracing_appender::non_blocking::WorkerGuard {
    let appender = tracing_appender::rolling::RollingFileAppender::builder()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("agent-console.log")
        .max_log_files(7)
        .build(logs_dir(data_dir))
        .expect("could not initialize log files");
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let level = std::env::var("AC_LOG")
        .ok()
        .and_then(|value| value.parse::<tracing::level_filters::LevelFilter>().ok())
        .unwrap_or(tracing::level_filters::LevelFilter::INFO);
    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(level)
        .with_writer(writer)
        .init();
    guard
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logs_go_to_data_dir_logs() {
        let data = std::env::temp_dir().join("agent-console-logging-path");
        assert_eq!(logs_dir(&data), data.join("logs"));
    }

    #[test]
    fn daily_logs_are_flushed_when_guard_drops() {
        let data =
            std::env::temp_dir().join(format!("agent-console-logging-{}", std::process::id()));
        let guard = init_logging(&data);
        tracing::info!("logging regression marker");
        drop(guard);
        let files: Vec<_> = std::fs::read_dir(logs_dir(&data))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(files.len(), 1);
        assert!(files[0]
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("agent-console.log."));
        assert!(std::fs::read_to_string(&files[0])
            .unwrap()
            .contains("logging regression marker"));
        std::fs::remove_dir_all(&data).unwrap();
    }
}
