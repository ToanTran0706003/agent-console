use std::{
    io::Read,
    process::{Command, Stdio},
    sync::{mpsc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HealthReport {
    pub git: Option<String>,
    pub claude: Option<String>,
    pub codex: Option<String>,
    pub webview: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum HealthIssue {
    GitMissing,
    NoAgentCli,
}

impl HealthReport {
    pub fn issues(&self) -> Vec<HealthIssue> {
        let mut issues = Vec::new();
        if self.git.is_none() {
            issues.push(HealthIssue::GitMissing);
        }
        if self.claude.is_none() && self.codex.is_none() {
            issues.push(HealthIssue::NoAgentCli);
        }
        issues
    }
}

pub fn detect(
    version_of: impl Fn(&str) -> Option<String> + Sync,
    claude_path: Option<&str>,
    codex_path: Option<&str>,
) -> HealthReport {
    std::thread::scope(|scope| {
        let git = scope.spawn(|| version_of("git"));
        let claude = scope.spawn(|| version_of(claude_path.unwrap_or("claude")));
        let codex = scope.spawn(|| version_of(codex_path.unwrap_or("codex")));
        HealthReport {
            git: git.join().unwrap(),
            claude: claude.join().unwrap(),
            codex: codex.join().unwrap(),
            webview: None,
        }
    })
}

/// The last report per configured CLI paths. A probe starts three processes and waits for the slowest (`codex --version`
/// is a Node start, about 0.3 s), so `app_info` answers from here; Settings' checks ask for a fresh probe, which also
/// replaces what is kept. A change of a CLI path is a new key, so it is probed.
#[derive(Default)]
pub struct HealthCache(Mutex<Option<Probed>>);

/// The Claude and Codex paths a report was probed with, and the report.
type Probed = (Option<String>, Option<String>, HealthReport);

impl HealthCache {
    pub fn get(
        &self,
        fresh: bool,
        claude_path: Option<&str>,
        codex_path: Option<&str>,
        probe: impl FnOnce(Option<&str>, Option<&str>) -> HealthReport,
    ) -> HealthReport {
        // Held while probing: a caller that comes meanwhile waits for this probe instead of starting its own.
        let mut last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((claude, codex, report)) = &*last {
            if !fresh && claude.as_deref() == claude_path && codex.as_deref() == codex_path {
                return report.clone();
            }
        }
        let report = probe(claude_path, codex_path);
        *last = Some((
            claude_path.map(str::to_owned),
            codex_path.map(str::to_owned),
            report.clone(),
        ));
        report
    }
}

pub fn detect_system(claude_path: Option<&str>, codex_path: Option<&str>) -> HealthReport {
    detect(
        |exe| {
            let program = crate::proc::resolve_program(exe)?;
            version_of_command(crate::proc::cmd(program), Duration::from_secs(5))
        },
        claude_path,
        codex_path,
    )
}

/// What a version probe starts: `command --version` with its output piped. Nothing starts here. A CLI shim runs `node`
/// through cmd.exe, which looks in the current folder first: the variable (set after the caller's own environment, which
/// does not take it back) stops that.
fn version_command(mut command: Command) -> Command {
    command
        .arg("--version")
        .env(crate::proc::NO_CWD_SEARCH, "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    command
}

fn version_of_command(command: Command, timeout: Duration) -> Option<String> {
    let start = Instant::now();
    let mut child = version_command(command).spawn().ok()?;
    // The job ends a probe that never answers together with what it started (a CLI shim's node), so the timeout does not
    // have to start `taskkill`: that is a process of its own, 2.5-7 s on a loaded machine, and the timeout waited for it.
    let mut job = crate::proc::JobGuard::new(&child);
    let mut stdout = child.stdout.take()?;
    let (sender, receiver) = mpsc::channel();
    // Drain concurrently so a tool cannot fill stdout and block its own exit.
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = stdout.read_to_end(&mut bytes).map(|_| bytes);
        let _ = sender.send(result);
    });
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let bytes = receiver
                    .recv_timeout(timeout.saturating_sub(start.elapsed()))
                    .ok()?
                    .ok()?;
                let text = String::from_utf8_lossy(&bytes);
                let first = text.lines().next()?.trim();
                return (!first.is_empty()).then(|| first.to_owned());
            }
            Ok(None) if start.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => {
                if job.close() {
                    let _ = child.wait();
                } else {
                    // A host that refuses jobs keeps the old way.
                    crate::proc::kill_tree(&mut child);
                }
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // PERF.md: app_info took 151 ms because every call started the three version probes again.
    #[test]
    fn the_cache_probes_once_per_cli_paths_unless_asked_for_a_fresh_probe() {
        let cache = HealthCache::default();
        let probes = std::cell::Cell::new(0);
        let probe = |claude: Option<&str>, _: Option<&str>| {
            probes.set(probes.get() + 1);
            HealthReport {
                git: Some("git version 2.54.0".into()),
                claude: claude.map(Into::into),
                codex: None,
                webview: None,
            }
        };
        let first = cache.get(false, None, None, probe);
        assert_eq!(cache.get(false, None, None, probe), first);
        assert_eq!(probes.get(), 1);
        let other = cache.get(false, Some("D:\\claude.exe"), None, probe);
        assert_eq!(other.claude.as_deref(), Some("D:\\claude.exe"));
        assert_eq!(probes.get(), 2);
        cache.get(true, Some("D:\\claude.exe"), None, probe);
        cache.get(false, Some("D:\\claude.exe"), None, probe);
        assert_eq!(probes.get(), 3);
    }

    #[test]
    fn detect_uses_configured_paths_and_reports_issues() {
        let seen = std::sync::Mutex::new(vec![]);
        let r = detect(
            |exe| {
                seen.lock().unwrap().push(exe.to_string());
                (exe == "git").then(|| "git version 2.54.0".into())
            },
            Some("D:\\tools\\claude.exe"),
            None,
        );
        let mut seen = seen.into_inner().unwrap();
        seen.sort();
        assert_eq!(seen, vec!["D:\\tools\\claude.exe", "codex", "git"]);
        assert_eq!(r.issues(), vec![HealthIssue::NoAgentCli]);
        let ok = HealthReport {
            git: Some("g".into()),
            claude: None,
            codex: Some("c".into()),
            webview: None,
        };
        assert!(ok.issues().is_empty());
        assert_eq!(
            detect(|_| None, None, None).issues(),
            vec![HealthIssue::GitMissing, HealthIssue::NoAgentCli]
        );
        assert!(r.webview.is_none());
    }

    #[test]
    fn slow_version_probes_run_in_parallel_and_keep_their_results() {
        // Overlap is proved by the probes, not by a stopwatch: a loaded machine needs 100-300 ms to start each thread and
        // 100+ ms more to wake a sleeping one, so no bound on the elapsed time tells three overlapping probes from three in
        // a row. Each probe waits until all three are running; one after the other, the first would wait out the limit.
        let running = (Mutex::new(0), std::sync::Condvar::new());
        let overlapped = std::sync::atomic::AtomicUsize::new(0);
        let report = detect(
            |exe| {
                let (count, changed) = &running;
                let mut count = count.lock().unwrap();
                *count += 1;
                changed.notify_all();
                let (_count, wait) = changed
                    .wait_timeout_while(count, Duration::from_secs(10), |count| *count < 3)
                    .unwrap();
                if !wait.timed_out() {
                    overlapped.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
                (exe != "codex").then(|| format!("{exe} version 1"))
            },
            Some("custom-claude"),
            None,
        );
        assert_eq!(
            overlapped.load(std::sync::atomic::Ordering::SeqCst),
            3,
            "the three probes did not run at the same time"
        );
        assert_eq!(report.git.as_deref(), Some("git version 1"));
        assert_eq!(report.claude.as_deref(), Some("custom-claude version 1"));
        assert_eq!(report.codex, None);
        assert_eq!(report.webview, None);
    }

    // S-AC-6: on Windows the npm-installed Codex is `codex.cmd`; the version check has to find it, as the agent does.
    #[cfg(windows)]
    #[test]
    fn detect_system_finds_a_cmd_shim_by_its_bare_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("fakeagent.cmd"), "@echo fakeagent 9.8.7\n").unwrap();
        let old = std::env::var("PATH").unwrap();
        std::env::set_var("PATH", format!("{};{old}", dir.path().display()));
        let report = detect_system(None, Some("fakeagent"));
        std::env::set_var("PATH", old);
        assert_eq!(report.codex.as_deref(), Some("fakeagent 9.8.7"));
    }

    // S-AC-6 (SEC, review of the spawns): the CLI is often npm's `.cmd` shim, which runs `node` through cmd.exe, and cmd.exe
    // looks in the current folder first. The probe asks it not to, after any variable of the caller's own (whatever its
    // case: Windows names are not case-sensitive).
    #[test]
    fn health_probe_spawn_has_no_cwd_search() {
        for user_value in [None, Some("0")] {
            let mut command = crate::proc::cmd("agent");
            if let Some(value) = user_value {
                command.env("nodefaultcurrentdirectoryinexepath", value);
            }
            let probe = version_command(command);
            let set: Vec<_> = probe
                .get_envs()
                .filter(|(name, _)| name.eq_ignore_ascii_case(crate::proc::NO_CWD_SEARCH))
                .map(|(_, value)| value.map(|value| value.to_string_lossy().into_owned()))
                .collect();
            assert_eq!(set, [Some("1".to_owned())], "user value {user_value:?}");
            assert_eq!(
                probe.get_args().collect::<Vec<_>>(),
                [std::ffi::OsStr::new("--version")]
            );
        }
    }

    #[test]
    fn version_probe_trims_first_line_and_handles_failure_and_timeout() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("probe.rs");
        let exe = dir
            .path()
            .join(if cfg!(windows) { "probe.exe" } else { "probe" });
        std::fs::write(
            &src,
            r#"
fn main() {
    assert_eq!(std::env::args().nth(1).as_deref(), Some("--version"));
    let mode = std::fs::read_to_string("mode").unwrap();
    match mode.as_str() {
        "fail" => std::process::exit(2),
        "empty" => (),
        "timeout" => std::thread::sleep(std::time::Duration::from_secs(30)),
        _ => println!("  tool version 1.2.3  \nextra line"),
    }
}
"#,
        )
        .unwrap();
        let output = crate::proc::cmd("rustc")
            .arg(&src)
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let probe = |limit| {
            let mut command = crate::proc::cmd(&exe);
            command.current_dir(dir.path());
            version_of_command(command, limit)
        };
        // A probe that ends by itself gets all the time a loaded machine needs: starting this program took up to 2 s there,
        // and the old 2 s limit turned its answer into None. The limit is for the probe that hangs.
        let patient = std::time::Duration::from_secs(30);
        std::fs::write(dir.path().join("mode"), "ok").unwrap();
        assert_eq!(probe(patient).as_deref(), Some("tool version 1.2.3"));
        for mode in ["fail", "empty"] {
            std::fs::write(dir.path().join("mode"), mode).unwrap();
            let start = std::time::Instant::now();
            assert_eq!(probe(patient), None);
            // None because the tool ended, not because the limit ran out.
            assert!(start.elapsed() < patient, "{mode} ran into the limit");
        }
        // The hung tool sleeps 30 s: the probe has to be back at its own 2 s limit, not when the tool ends. It took
        // 2.0-2.04 s with the tool ended through its job (2.5-7 s more when `taskkill` did it on a loaded machine).
        std::fs::write(dir.path().join("mode"), "timeout").unwrap();
        let start = std::time::Instant::now();
        assert_eq!(probe(std::time::Duration::from_secs(2)), None);
        assert!(
            start.elapsed() < std::time::Duration::from_secs(10),
            "the probe waited for the hung tool: {:?}",
            start.elapsed()
        );
        assert_eq!(
            version_of_command(
                crate::proc::cmd(dir.path().join("missing")),
                std::time::Duration::from_millis(2000)
            ),
            None
        );
    }
}
