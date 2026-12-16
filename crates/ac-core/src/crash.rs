//! S-RS-27: a crash leaves a trace. A panic anywhere writes itself to `logs/panic.log` at once, and each run leaves a
//! mark in the data folder that only a normal quit deletes, so the next start knows when the last one ended badly.
//! No tauri here: `src-tauri` installs the hook and calls `begin_run` / `end_run`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

const PANIC_LOG: &str = "panic.log";
const PANIC_LOG_CAP: usize = 1024 * 1024;
static PANIC_LOG_WRITE: Mutex<()> = Mutex::new(());
const RUN_MARK: &str = "run-mark.json";

/// Writes each panic's message, place, thread name and `Backtrace::force_capture()` to `<logs_dir>/panic.log`, at once
/// and synchronously (append, flush). Then it logs one `tracing::error!` line and calls the hook that was there before.
///
/// A panic inside a panic hook aborts the process, so the hook only formats and appends, and ignores its own failures.
pub fn install_panic_hook(logs_dir: PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = info
            .payload_as_str()
            .unwrap_or("(a panic without a message)");
        let place = info.location().map_or_else(
            || "an unknown place".to_owned(),
            |at| format!("{}:{}:{}", at.file(), at.line(), at.column()),
        );
        let thread = std::thread::current();
        let thread = thread.name().unwrap_or("<unnamed>");
        let backtrace = std::backtrace::Backtrace::force_capture();
        let entry = format!(
            "{} panic in thread '{thread}' at {place}:\n{message}\nstack backtrace:\n{backtrace}\n\n",
            crate::ids::now_rfc3339()
        );
        let written = append(&logs_dir, &entry);
        let summary = format!(
            "panic in thread '{thread}' at {place}: {message} ({})",
            match written {
                Ok(()) => format!("details in {PANIC_LOG}"),
                Err(e) => format!("could not write {PANIC_LOG}: {e}"),
            }
        );
        tracing::error!("{}", crate::redact::redact(&summary));
        previous(info);
    }));
}

fn append(logs_dir: &Path, entry: &str) -> std::io::Result<()> {
    const TRUNCATED: &str = "\n[truncated]\n\n";
    let entry = crate::redact::redact(entry);
    let (entry, suffix) = if entry.len() > PANIC_LOG_CAP {
        (
            &entry[..entry.floor_char_boundary(PANIC_LOG_CAP - TRUNCATED.len())],
            TRUNCATED,
        )
    } else {
        (entry.as_ref(), "")
    };

    let _write = PANIC_LOG_WRITE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    std::fs::create_dir_all(logs_dir)?;
    let path = logs_dir.join(PANIC_LOG);
    let remaining = PANIC_LOG_CAP - entry.len() - suffix.len();
    match std::fs::metadata(&path) {
        Ok(metadata) if metadata.len() > remaining as u64 => {
            std::fs::rename(&path, logs_dir.join("panic.log.1"))?;
        }
        Ok(_) => (),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
        Err(error) => return Err(error),
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    file.write_all(entry.as_bytes())?;
    file.write_all(suffix.as_bytes())?;
    file.flush()
}

/// The run that did not close normally: the mark it left.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UncleanExit {
    pub version: String,
    pub started_at: String,
}

/// Reads `<data_dir>/run-mark.json`, if a run left one, then writes this run's mark (version, started_at).
pub fn begin_run(data_dir: &Path, version: &str) -> std::io::Result<Option<UncleanExit>> {
    let path = data_dir.join(RUN_MARK);
    let left = match std::fs::read(&path) {
        // A mark that cannot be read as one still says the run before did not end normally.
        Ok(bytes) => Some(
            serde_json::from_slice(&bytes).unwrap_or_else(|_| UncleanExit {
                version: String::new(),
                started_at: String::new(),
            }),
        ),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let mark = UncleanExit {
        version: version.to_owned(),
        started_at: crate::ids::now_rfc3339(),
    };
    let json = serde_json::to_vec(&mark).map_err(std::io::Error::other)?;
    // Written beside and renamed over, so a run killed mid-write never leaves half a mark.
    std::fs::create_dir_all(data_dir)?;
    let partial = data_dir.join(format!("{RUN_MARK}.partial"));
    std::fs::write(&partial, json)?;
    std::fs::rename(&partial, &path)?;
    Ok(left)
}

/// Deletes the mark: the run closed normally.
pub fn end_run(data_dir: &Path) {
    match std::fs::remove_file(data_dir.join(RUN_MARK)) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => tracing::warn!("could not delete the run mark: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panic_log_is_redacted_and_bounded() {
        const CAP: usize = 1024 * 1024;
        let dir = crate::testing::temp_dir();
        let logs = dir.path();
        let active = logs.join("panic.log");
        let rotated = logs.join("panic.log.1");

        append(logs, "panic token=fixture-value\nstack backtrace:\n").unwrap();
        let first = std::fs::read_to_string(&active).unwrap();
        assert!(
            first == "panic token=[redacted]\nstack backtrace:\n",
            "mask the panic payload and preserve the backtrace heading",
        );

        std::fs::write(&rotated, "previous rotation").unwrap();
        append(logs, &"x".repeat(CAP - first.len())).unwrap();
        assert_eq!(std::fs::metadata(&active).unwrap().len(), CAP as u64);
        assert_eq!(
            std::fs::read_to_string(&rotated).unwrap(),
            "previous rotation",
        );
        append(logs, "next panic\n").unwrap();
        assert_eq!(std::fs::read_to_string(&active).unwrap(), "next panic\n");
        assert_eq!(std::fs::metadata(&rotated).unwrap().len(), CAP as u64);
        assert!(std::fs::read_to_string(&rotated)
            .unwrap()
            .starts_with(&first));

        let large = format!("panic secret=fixture-value\n{}\n", "é".repeat(CAP));
        append(logs, &large).unwrap();
        let bounded = std::fs::read_to_string(&active).unwrap();
        assert!(bounded.starts_with("panic secret=[redacted]\n"));
        assert!(bounded.len() <= CAP);
        assert_eq!(std::fs::read_to_string(&rotated).unwrap(), "next panic\n");
    }

    // S-RS-27
    #[test]
    fn a_run_mark_left_behind_is_reported_once() {
        let dir = crate::testing::temp_dir();
        assert_eq!(begin_run(dir.path(), "0.3.0").unwrap(), None);
        let first: UncleanExit =
            serde_json::from_slice(&std::fs::read(dir.path().join("run-mark.json")).unwrap())
                .unwrap();
        assert_eq!(first.version, "0.3.0");
        // the first run never called end_run: the second start finds its mark
        assert_eq!(begin_run(dir.path(), "0.3.1").unwrap(), Some(first));
        end_run(dir.path());
        assert_eq!(begin_run(dir.path(), "0.3.1").unwrap(), None);
    }

    // S-RS-27
    #[test]
    fn the_panic_hook_writes_the_message_place_and_backtrace() {
        const CHILD: &str = "AC_TEST_PANIC_HOOK_LOGS";
        // The hook is process-wide: it is installed only in the child process this test starts, never here.
        if let Some(logs) = std::env::var_os(CHILD) {
            install_panic_hook(PathBuf::from(logs));
            std::thread::Builder::new()
                .name("boom-thread".into())
                .spawn(|| panic!("boom-31"))
                .unwrap()
                .join()
                .unwrap();
            return;
        }
        let dir = crate::testing::temp_dir();
        let logs = dir.path().join("logs");
        let out = crate::proc::cmd(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "crash::tests::the_panic_hook_writes_the_message_place_and_backtrace",
                "--nocapture",
            ])
            .env(CHILD, &logs)
            .env_remove("RUST_BACKTRACE")
            .env_remove("RUST_LIB_BACKTRACE")
            .output()
            .unwrap();
        assert!(!out.status.success(), "the child should have panicked");
        let log = std::fs::read_to_string(logs.join("panic.log")).unwrap_or_else(|e| {
            panic!(
                "no panic.log ({e}); child stderr:\n{}",
                String::from_utf8_lossy(&out.stderr)
            )
        });
        assert!(log.contains("boom-31"), "message missing:\n{log}");
        assert!(log.contains("crash.rs"), "place missing:\n{log}");
        assert!(log.contains("'boom-thread'"), "thread name missing:\n{log}");
        let frames = log
            .lines()
            .filter(|line| {
                let line = line.trim_start();
                line.split_once(": ")
                    .is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
            })
            .count();
        assert!(
            log.contains("stack backtrace") && frames > 0,
            "backtrace missing:\n{log}"
        );
    }
}
