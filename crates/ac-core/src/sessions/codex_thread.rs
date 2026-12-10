//! The Codex thread a terminal session runs (S-AC-16). Codex chooses its thread's id itself and prints it nowhere a PTY
//! can read, so a restart on the Codex choice finds it among the rollouts Codex writes: the layout
//! `hosts/conversation.rs` already reads on a remote host (`CODEX_ROLLOUT_LAYOUT`), here on this computer.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// A first line longer than this is not a session_meta Termplex can use (Codex's is a few tens of KB).
const FIRST_LINE_MAX: u64 = 1 << 20;

/// The newest rollout in `<store>/sessions/YYYY/MM/DD/rollout-*.jsonl` that was written after `since`, whose first line is
/// a session_meta with this `cwd`, and that no other live session holds as agent_ref (`taken`). Only the first line of a
/// file is read.
pub fn find_thread(
    store: &Path,
    cwd: &Path,
    since: SystemTime,
    taken: &[String],
) -> Option<String> {
    let mut rollouts: Vec<(SystemTime, PathBuf)> = entries(store.join("sessions"))
        .flat_map(entries)
        .flat_map(entries)
        .flat_map(entries)
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("rollout-") && name.ends_with(".jsonl"))
        })
        .filter_map(|path| Some((path.metadata().ok()?.modified().ok()?, path)))
        .filter(|(written, _)| *written >= since)
        .collect();
    // newest first
    rollouts.sort_by_key(|(written, _)| std::cmp::Reverse(*written));
    let here = resolved(cwd);
    rollouts.into_iter().find_map(|(_, path)| {
        let mut line = String::new();
        BufReader::new(std::fs::File::open(&path).ok()?)
            .take(FIRST_LINE_MAX)
            .read_line(&mut line)
            .ok()?;
        let first: serde_json::Value = serde_json::from_str(&line).ok()?;
        let id = first["payload"]["id"].as_str()?;
        let folder = resolved(Path::new(first["payload"]["cwd"].as_str()?));
        (first["type"] == "session_meta"
            && crate::hosts::conversation::valid_conversation_id(id)
            && (folder == here
                || (cfg!(windows) && folder.as_os_str().eq_ignore_ascii_case(here.as_os_str())))
            && !taken.iter().any(|other| other.eq_ignore_ascii_case(id)))
        .then(|| id.to_owned())
    })
}

/// The entries of a folder; none when it cannot be read.
fn entries(dir: PathBuf) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
}

/// The folder as the file system resolves it, else as it is spelled.
fn resolved(path: &Path) -> PathBuf {
    path.canonicalize()
        .unwrap_or_else(|_| path.components().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const MINE: &str = "019a9c20-1234-7000-8000-12345678abcd";
    const OLDER: &str = "0000aaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";
    const OTHER: &str = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
    const CLAIMED: &str = "cccccccc-1111-4222-8333-444444444444";
    const SECOND_LINE: &str = "dddddddd-2222-4333-8444-555555555555";

    fn meta(id: &str, cwd: &Path) -> String {
        serde_json::json!({
            "timestamp": "2026-12-10T09:00:00.000Z",
            "type": "session_meta",
            "payload": {"id": id, "cwd": cwd},
        })
        .to_string()
    }

    /// A rollout as Codex writes it, under `day`, modified `at`.
    fn rollout(store: &Path, day: &str, name: &str, lines: &[String], at: SystemTime) {
        let file = store
            .join("sessions")
            .join(day)
            .join(format!("rollout-{name}.jsonl"));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, lines.join("\n") + "\n").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(at)
            .unwrap();
    }

    // S-AC-16: the thread a Codex terminal runs is the newest rollout of its own folder written since it started that no
    // other session holds. Another worktree's rollout, one from before this run, a claimed one, a first line that cannot
    // be read, and a session_meta that is not on the first line are never taken.
    #[test]
    fn find_thread_picks_this_folders_newest_unclaimed_rollout() {
        let dir = crate::testing::temp_dir();
        let store = dir.path().join("codex");
        let cwd = dir.path().join("wt-a");
        let other = dir.path().join("wt-b");
        for folder in [&cwd, &other] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let since = SystemTime::now() - Duration::from_secs(600);
        let after = |seconds: u64| since + Duration::from_secs(seconds);
        let day = "2026/12/10";
        rollout(
            &store,
            day,
            "mine",
            &[meta(MINE, &cwd), "{}".into()],
            after(10),
        );
        rollout(
            &store,
            "2026/12/09",
            "older",
            &[meta(OLDER, &cwd)],
            since - Duration::from_secs(60),
        );
        rollout(&store, day, "claimed", &[meta(CLAIMED, &cwd)], after(20));
        rollout(&store, day, "other", &[meta(OTHER, &other)], after(30));
        rollout(
            &store,
            day,
            "broken",
            &[r#"{"type":"session_meta","payload":{"id":"#.into()],
            after(40),
        );
        rollout(
            &store,
            day,
            "second-line",
            &[
                r#"{"type":"event_msg","payload":{}}"#.into(),
                meta(SECOND_LINE, &cwd),
            ],
            after(50),
        );
        assert_eq!(
            find_thread(&store, &cwd, since, &[CLAIMED.to_owned()]).as_deref(),
            Some(MINE)
        );
        assert_eq!(
            find_thread(&store, &cwd, since, &[]).as_deref(),
            Some(CLAIMED),
            "unclaimed, the newer one of this folder"
        );
        assert_eq!(
            find_thread(&store, &other, since, &[]).as_deref(),
            Some(OTHER)
        );
        assert_eq!(
            find_thread(&store, &cwd, after(60), &[]),
            None,
            "none since"
        );
        assert_eq!(
            find_thread(&dir.path().join("none"), &cwd, since, &[]),
            None
        );
    }
}
