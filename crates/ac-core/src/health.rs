use std::{
    io::Read,
    process::{Command, Stdio},
    sync::mpsc,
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
    version_of: impl Fn(&str) -> Option<String>,
    claude_path: Option<&str>,
    codex_path: Option<&str>,
) -> HealthReport {
    HealthReport {
        git: version_of("git"),
        claude: version_of(claude_path.unwrap_or("claude")),
        codex: version_of(codex_path.unwrap_or("codex")),
        webview: None,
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

fn version_of_command(mut command: Command, timeout: Duration) -> Option<String> {
    let start = Instant::now();
    let mut child = command
        .arg("--version")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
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
                crate::proc::kill_tree(&mut child);
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_uses_configured_paths_and_reports_issues() {
        let seen = std::cell::RefCell::new(vec![]);
        let r = detect(
            |exe| {
                seen.borrow_mut().push(exe.to_string());
                (exe == "git").then(|| "git version 2.54.0".into())
            },
            Some("D:\\tools\\claude.exe"),
            None,
        );
        assert_eq!(
            *seen.borrow(),
            vec!["git", "D:\\tools\\claude.exe", "codex"]
        );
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
        let probe = || {
            let mut command = crate::proc::cmd(&exe);
            command.current_dir(dir.path());
            version_of_command(command, std::time::Duration::from_millis(2000))
        };
        std::fs::write(dir.path().join("mode"), "ok").unwrap();
        assert_eq!(probe().as_deref(), Some("tool version 1.2.3"));
        for mode in ["fail", "empty", "timeout"] {
            std::fs::write(dir.path().join("mode"), mode).unwrap();
            let start = std::time::Instant::now();
            assert_eq!(probe(), None);
            assert!(start.elapsed() < std::time::Duration::from_secs(5));
        }
        assert_eq!(
            version_of_command(
                crate::proc::cmd(dir.path().join("missing")),
                std::time::Duration::from_millis(2000)
            ),
            None
        );
    }
}
