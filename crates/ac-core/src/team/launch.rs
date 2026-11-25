use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::model::{AgentKind, PermissionMode};
use crate::Result;

// Kept private here: the public MCP SERVER_NAME belongs to team::mcp (T10).
const SERVER_NAME: &str = "ac_team";
const CODEX_TOOL_TIMEOUT_SEC: u16 = 660;

pub struct TeamEndpoint {
    pub port: u16,
    pub token: String,
    pub dir: PathBuf,
}

pub struct TeamFiles {
    pub mcp_config: PathBuf,
    pub auth_header: PathBuf,
}

pub struct TerminalTeamArgs {
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

pub fn terminal_args(
    agent: AgentKind,
    worker_mode: Option<PermissionMode>,
    files: &TeamFiles,
    settings_file: Option<&Path>,
    port: u16,
    sid: &str,
    curl: &Path,
) -> TerminalTeamArgs {
    // Defend the boundary as well as worker_mode: a worker can never inherit bypass.
    let worker_mode = worker_mode.map(|mode| {
        if mode == PermissionMode::Bypass {
            PermissionMode::Ask
        } else {
            mode
        }
    });
    let mut args = Vec::new();
    match agent {
        AgentKind::Claude => {
            if let Some(settings) = settings_file {
                args.extend(["--settings".into(), settings.to_string_lossy().into_owned()]);
            }
            if let Some(mode) = worker_mode {
                args.extend([
                    "--permission-mode".into(),
                    match mode {
                        PermissionMode::Ask | PermissionMode::Bypass => "manual",
                        PermissionMode::Plan => "plan",
                        PermissionMode::AcceptEdits => "acceptEdits",
                    }
                    .into(),
                ]);
            } else {
                args.extend(claude_lead_args(files));
            }
        }
        AgentKind::Codex => {
            if let Some(mode) = worker_mode {
                let (approval, sandbox) = codex_terminal_policy(mode);
                args.extend(["-a".into(), approval.into(), "-s".into(), sandbox.into()]);
            } else {
                args.extend(codex_lead_args(port));
            }
            let notify = serde_json::json!([
                curl.to_string_lossy(),
                "-s",
                "-H",
                format!("@{}", files.auth_header.display()),
                format!("http://127.0.0.1:{port}/notify/{sid}"),
                "--data-binary"
            ]);
            args.extend(["-c".into(), format!("notify={notify}")]);
        }
        AgentKind::Blank => {}
    }
    let env = team_agent_env(agent);
    TerminalTeamArgs { args, env }
}

/// The `-a`/`-s` values the Codex TUI accepts (M10-T27, live on `codex-cli 0.166.0`): its `-a` takes only `on-request` and
/// `never` ("`untrusted` is no longer supported"); `untrusted` still works in the app-server's `thread/start`, so the chat table
/// ([`crate::agents::codex::codex_policy`]) keeps it. Ask and Plan become Codex's own "Read Only" preset: reading is free,
/// every edit and command outside the read-only sandbox needs the user's approval.
fn codex_terminal_policy(mode: PermissionMode) -> (&'static str, &'static str) {
    match crate::agents::codex::codex_policy(mode) {
        ("untrusted", _) => ("on-request", "read-only"),
        policy => policy,
    }
}

pub fn curl_path(system_root: &Path) -> PathBuf {
    // Do not canonicalize: hooks run under Git Bash, where //?/ is not a usable drive path.
    let root = system_root.to_string_lossy();
    let root = root.strip_prefix(r"\\?\").unwrap_or(&root);
    PathBuf::from(root).join("System32").join("curl.exe")
}

/// Workers never receive Bypass, and a worker never gets more room to change things than its lead's mode gives.
/// That is not the same as asking as often: Ask is each agent's own idea of asking. A Codex terminal worker in Ask runs
/// `-a on-request -s read-only` (M10-T27, [`codex_terminal_policy`]), so it reads and runs read-only commands without
/// asking, which a Claude lead in Ask would have asked about; a write, an edit or a command the read-only sandbox refuses
/// is refused or has to ask the user (live, M10-T27 review S4: told to run `echo x > f.txt`, Codex declined it and no
/// file was written).
/// Codex AcceptEdits runs sandboxed commands without asking, so it requires
/// a Codex AcceptEdits lead or a Bypass lead. Read-only requests use the agent's
/// strict mode regardless of the lead's mode.
pub fn worker_mode(
    lead: PermissionMode,
    lead_agent: AgentKind,
    agent: AgentKind,
    edit: bool,
) -> PermissionMode {
    use PermissionMode::*;
    if agent == AgentKind::Blank {
        return Ask;
    }
    if !edit {
        return if agent == AgentKind::Claude {
            Plan
        } else {
            Ask
        };
    }
    match lead {
        Bypass => AcceptEdits,
        AcceptEdits if agent == AgentKind::Codex && lead_agent != AgentKind::Codex => Ask,
        Plan if agent == AgentKind::Codex => Ask,
        mode => mode,
    }
}

pub fn worker_branch(lead_creature: &str, n: u32, title: &str) -> String {
    let lead = crate::names::slugify(lead_creature);
    let title = crate::names::slugify(title);
    let title = if title.is_empty() { "worker" } else { &title };
    format!("team/{lead}/{n}-{title}")
}

/// `lead_creature` is the app-owned creature name, never agent-supplied text.
pub fn worker_name(lead_creature: &str, n: u32) -> String {
    format!("{lead_creature}-w{n}")
}

pub fn session_dir(data_dir: &Path, session_id: &str) -> Result<PathBuf> {
    if session_id.is_empty()
        || session_id.len() > 64
        || !session_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Err(crate::CoreError::Invalid("invalid team session id".into()));
    }
    Ok(data_dir.join("team").join(session_id))
}

fn checked_session_dir(dir: &Path) -> Result<PathBuf> {
    if dir
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Err(io::Error::other("invalid team directory").into());
    }
    let root = dir
        .parent()
        .ok_or_else(|| io::Error::other("missing team parent"))?;
    if root.file_name() != Some(std::ffi::OsStr::new("team")) {
        return Err(io::Error::other("directory outside team refused").into());
    }
    let data_dir = root
        .parent()
        .ok_or_else(|| io::Error::other("missing team data directory"))?;
    let id = dir
        .file_name()
        .and_then(|id| id.to_str())
        .ok_or_else(|| io::Error::other("invalid team session id"))?;
    session_dir(data_dir, id)
}

fn create_team_dir(root: &Path) -> Result<()> {
    fs::create_dir_all(root)?;
    check_root(root)?;
    #[cfg(windows)]
    {
        let system_root =
            PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()));
        let system_root = if system_root.is_absolute() {
            system_root
        } else {
            PathBuf::from(r"C:\Windows")
        };
        let output = crate::proc::cmd(system_root.join("System32").join("icacls.exe"))
            .arg(root)
            .args(["/inheritance:r", "/grant:r", "*S-1-5-18:(OI)(CI)F", "*S-1-3-4:(OI)(CI)F"])
            .output()
            .map_err(|error| io::Error::other(format!("icacls failed to restrict team directory; token files were not written: {error}")))?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "icacls failed to restrict team directory; token files were not written ({}): {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ))
            .into());
        }
    }
    Ok(())
}

pub fn write_files(ep: &TeamEndpoint) -> Result<TeamFiles> {
    let dir = checked_session_dir(&ep.dir)?;
    let root = dir.parent().expect("validated team session parent");
    create_team_dir(root)?;
    if fs::symlink_metadata(&dir).is_ok_and(|meta| is_link(&meta)) {
        return Err(io::Error::other("linked team session refused").into());
    }
    fs::create_dir_all(&dir)?;
    let files = TeamFiles {
        mcp_config: dir.join("mcp.json"),
        auth_header: dir.join("auth.txt"),
    };
    let config = serde_json::json!({"mcpServers": {(SERVER_NAME): {
        "type": "http",
        "url": format!("http://127.0.0.1:{}/mcp", ep.port),
        "headers": {"Authorization": format!("Bearer {}", ep.token)}
    }}});
    fs::write(&files.mcp_config, config.to_string())?;
    // curl -H @file accepts a final header at EOF; no trailing newline is needed.
    fs::write(
        &files.auth_header,
        format!("Authorization: Bearer {}", ep.token),
    )?;
    Ok(files)
}

pub fn claude_lead_args(f: &TeamFiles) -> Vec<String> {
    vec![
        "--mcp-config".into(),
        f.mcp_config.to_string_lossy().into_owned(),
        "--allowedTools".into(),
        format!("mcp__{SERVER_NAME}"),
    ]
}

pub fn codex_lead_args(port: u16) -> Vec<String> {
    [
        format!("mcp_servers.{SERVER_NAME}.url=\"http://127.0.0.1:{port}/mcp\""),
        // `-c` merges key by key over the project's and the user's config (T27, live): their `ac_team` with
        // `enabled = false` would stay off and the lead would have no team tool. The name is the app's.
        format!("mcp_servers.{SERVER_NAME}.enabled=true"),
        format!("mcp_servers.{SERVER_NAME}.bearer_token_env_var=\"AC_TEAM_TOKEN\""),
        format!("mcp_servers.{SERVER_NAME}.default_tools_approval_mode=\"approve\""),
        format!("mcp_servers.{SERVER_NAME}.tool_timeout_sec={CODEX_TOOL_TIMEOUT_SEC}"),
    ]
    .into_iter()
    .flat_map(|setting| ["-c".into(), setting])
    .collect()
}

pub fn codex_lead_env(token: &str) -> Vec<(String, String)> {
    vec![("AC_TEAM_TOKEN".into(), token.into())]
}

pub(crate) fn team_agent_env(agent: AgentKind) -> Vec<(String, String)> {
    if agent == AgentKind::Claude {
        vec![("MCP_TOOL_TIMEOUT".into(), "660000".into())]
    } else {
        Vec::new()
    }
}

/// Remove only a direct child of an app-derived `<data_dir>/team` directory.
/// Reject traversal and a linked team root before deletion; data ancestors may be links.
/// Rust's remove_dir_all
/// removes nested symlinks/junctions themselves without traversing their targets.
pub fn remove_dir(dir: &Path) {
    let result = (|| -> io::Result<()> {
        let dir = std::path::absolute(checked_session_dir(dir).map_err(io::Error::other)?)?;
        let root = dir
            .parent()
            .ok_or_else(|| io::Error::other("missing team parent"))?;
        check_root(root)?;
        match fs::symlink_metadata(&dir) {
            Ok(meta)
                if meta.is_dir() || meta.file_type().is_symlink() && is_directory_link(&meta) =>
            {
                fs::remove_dir_all(&dir)
            }
            Ok(_) => fs::remove_file(&dir),
            Err(error) => Err(error),
        }
    })();
    log_cleanup_error(result);
}

pub fn remove_stale(data_dir: &Path) {
    let result = (|| -> io::Result<()> {
        if data_dir
            .components()
            .any(|c| matches!(c, Component::ParentDir))
        {
            return Err(io::Error::other("invalid team data directory"));
        }
        let root = std::path::absolute(data_dir)?.join("team");
        check_root(&root)?;
        for entry in fs::read_dir(root)? {
            match entry {
                Ok(entry) => remove_dir(&entry.path()),
                Err(error) => log_cleanup_error(Err(error)),
            }
        }
        Ok(())
    })();
    log_cleanup_error(result);
}

fn check_root(root: &Path) -> io::Result<()> {
    if root.file_name() != Some(std::ffi::OsStr::new("team")) {
        return Err(io::Error::other("cleanup outside team directory refused"));
    }
    match fs::symlink_metadata(root) {
        Ok(meta) if is_link(&meta) => return Err(io::Error::other("linked team root refused")),
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    Ok(())
}

fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_REPARSE_POINT also catches junctions and other reparse tags.
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

fn is_directory_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x10 != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

fn log_cleanup_error(result: io::Result<()>) {
    if let Err(error) = result {
        if error.kind() != io::ErrorKind::NotFound {
            tracing::warn!("could not clean up team directory: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    fn terminal(mode: Option<PermissionMode>, agent: AgentKind) -> TerminalTeamArgs {
        terminal_args(
            agent,
            mode,
            &TeamFiles {
                mcp_config: PathBuf::from("mcp.json"),
                auth_header: PathBuf::from("auth.txt"),
            },
            Some(Path::new("settings.json")),
            1234,
            "worker-1",
            Path::new(r"C:\Windows\System32\curl.exe"),
        )
    }

    #[test]
    fn claude_worker_ask_is_manual_never_bypass() {
        for (mode, expected) in [
            (PermissionMode::Ask, "manual"),
            (PermissionMode::Plan, "plan"),
            (PermissionMode::AcceptEdits, "acceptEdits"),
            (PermissionMode::Bypass, "manual"),
        ] {
            assert_eq!(
                terminal(Some(mode), AgentKind::Claude).args,
                ["--settings", "settings.json", "--permission-mode", expected]
            );
        }
        let lead = terminal(None, AgentKind::Claude);
        assert!(lead
            .args
            .windows(2)
            .any(|p| p == ["--allowedTools", "mcp__ac_team"]));
        assert!(!lead.args.iter().any(|p| p == "--permission-mode"));
    }

    #[test]
    fn codex_worker_policy_is_what_the_codex_tui_accepts() {
        // Terminal workers intentionally downgrade Bypass to Ask in terminal_args;
        // the chat policy table itself still supports Bypass for user sessions.
        // `codex-cli 0.166.0` refuses `-a untrusted` ("possible values: on-request, never"), so Ask and Plan are its
        // "Read Only" preset (`on-request` + `read-only`: edits and commands need approval), never `untrusted`.
        for (mode, approval, sandbox) in [
            (PermissionMode::Ask, "on-request", "read-only"),
            (PermissionMode::Plan, "on-request", "read-only"),
            (PermissionMode::AcceptEdits, "on-request", "workspace-write"),
            (PermissionMode::Bypass, "on-request", "read-only"),
        ] {
            let args = terminal(Some(mode), AgentKind::Codex).args;
            assert_eq!(
                args.get(..4),
                Some(["-a", approval, "-s", sandbox].map(String::from).as_slice())
            );
            assert!(
                !args.iter().any(|arg| arg == "untrusted" || arg == "never"),
                "a terminal worker never gets a policy the CLI refuses or one that never asks: {args:?}"
            );
            let notify = args.last().unwrap().strip_prefix("notify=").unwrap();
            let notify: Vec<String> = serde_json::from_str(notify).unwrap();
            assert_eq!(notify[3], "@auth.txt");
            assert_eq!(notify[4], "http://127.0.0.1:1234/notify/worker-1");
            assert_eq!(notify.last().unwrap(), "--data-binary");
        }
    }

    #[test]
    fn curl_path_from_systemroot_not_verbatim() {
        assert_eq!(
            curl_path(Path::new(r"D:\Windows")),
            PathBuf::from(r"D:\Windows\System32\curl.exe")
        );
        assert_eq!(
            curl_path(Path::new(r"\\?\D:\Windows")),
            PathBuf::from(r"D:\Windows\System32\curl.exe")
        );
    }

    // S-TEAM-6
    #[test]
    fn session_dir_rejects_invalid_ids() {
        let data = Path::new("app-data");
        for id in ["..", "a/b", "", "a\\b", "a_b", "é", &"a".repeat(65)] {
            assert!(
                session_dir(data, id).is_err(),
                "accepted invalid id: {id:?}"
            );
        }
        for id in ["a", "AZ-az-09", &"a".repeat(64)] {
            assert_eq!(session_dir(data, id).unwrap(), data.join("team").join(id));
        }
    }

    // S-TEAM-6
    #[test]
    fn writing_and_removing_reject_invalid_session_paths() {
        let data = crate::testing::temp_dir();
        let invalid = data.path().join("team").join("bad_id");
        let ep = TeamEndpoint {
            port: 43210,
            token: "secret".into(),
            dir: invalid.clone(),
        };
        assert!(write_files(&ep).is_err());
        assert!(!invalid.exists());
        fs::create_dir_all(&invalid).unwrap();
        fs::write(invalid.join("keep"), b"keep").unwrap();
        remove_dir(&invalid);
        assert!(invalid.join("keep").exists());
    }

    // S-TEAM-6
    #[test]
    fn worker_mode_table() {
        use PermissionMode::*;
        let mut results = Vec::new();
        for (lead, lead_agent, claude, codex) in [
            (Ask, AgentKind::Claude, Ask, Ask),
            (Ask, AgentKind::Codex, Ask, Ask),
            (AcceptEdits, AgentKind::Claude, AcceptEdits, Ask),
            (AcceptEdits, AgentKind::Codex, AcceptEdits, AcceptEdits),
            (Plan, AgentKind::Claude, Plan, Ask),
            (Plan, AgentKind::Codex, Plan, Ask),
            (Bypass, AgentKind::Claude, AcceptEdits, AcceptEdits),
            (Bypass, AgentKind::Codex, AcceptEdits, AcceptEdits),
        ] {
            for (agent, editable, readonly) in [
                (AgentKind::Claude, claude, Plan),
                (AgentKind::Codex, codex, Ask),
            ] {
                for (edit, expected) in [(false, readonly), (true, editable)] {
                    let actual = worker_mode(lead, lead_agent, agent, edit);
                    assert_eq!(
                        actual, expected,
                        "{lead:?} lead={lead_agent:?} worker={agent:?} edit={edit}"
                    );
                    results.push(actual);
                }
            }
        }
        assert_eq!(results.len(), 32);
        for result in results {
            assert_ne!(result, Bypass);
        }
        for lead in [Ask, AcceptEdits, Plan, Bypass] {
            for lead_agent in [AgentKind::Claude, AgentKind::Codex, AgentKind::Blank] {
                for edit in [false, true] {
                    assert_eq!(worker_mode(lead, lead_agent, AgentKind::Blank, edit), Ask);
                }
            }
        }
    }

    #[test]
    fn worker_branch_is_app_named() {
        assert_eq!(
            worker_branch("coral", 2, "../../x; rm -rf"),
            "team/coral/2-x-rm-rf"
        );
        for title in ["", "!@#$%^&*()", "\0\r\n / .."] {
            assert_eq!(worker_branch("coral", 2, title), "team/coral/2-worker");
        }
        assert_eq!(
            worker_branch("coral", 2, "Sửa lỗi Đơn hàng"),
            "team/coral/2-sua-loi-don-hang"
        );
        assert_eq!(
            worker_branch("../Cỏ Rál\n", 0, "--a/b..c"),
            "team/co-ral/0-a-b-c"
        );
        let branch = worker_branch("coral", u32::MAX, &"ab ".repeat(40));
        let slug = branch.rsplit_once('-').unwrap();
        assert!(!slug.1.is_empty());
        let title = branch.strip_prefix("team/coral/4294967295-").unwrap();
        assert!(title.len() <= 40 && !title.ends_with('-'));
        assert_eq!(worker_name("coral", 2), "coral-w2");
    }

    #[test]
    fn two_leads_get_distinct_branches() {
        assert_ne!(
            worker_branch("coral", 1, "fix"),
            worker_branch("manta", 1, "fix")
        );
        assert_ne!(
            worker_branch("coral", 1, "fix"),
            worker_branch("coral", 2, "fix")
        );
    }

    #[test]
    fn mcp_config_shape() {
        let data = crate::testing::temp_dir();
        let ep = TeamEndpoint {
            port: 43210,
            token: "quote\"backslash\\token".into(),
            dir: data.path().join("team").join("sid"),
        };
        let files = write_files(&ep).unwrap();
        assert_eq!(files.mcp_config, ep.dir.join("mcp.json"));
        assert_eq!(files.auth_header, ep.dir.join("auth.txt"));
        let config: serde_json::Value =
            serde_json::from_slice(&fs::read(&files.mcp_config).unwrap()).unwrap();
        assert_eq!(
            config,
            json!({"mcpServers":{"ac_team":{"type":"http","url":"http://127.0.0.1:43210/mcp","headers":{"Authorization":format!("Bearer {}", ep.token)}}}})
        );
        assert_eq!(
            fs::read_to_string(&files.auth_header).unwrap(),
            format!("Authorization: Bearer {}", ep.token)
        );
    }

    // S-TEAM-6
    #[test]
    fn claude_lead_args_allow_team_tools() {
        let dir = Path::new("app-data").join("team").join("sid");
        let files = TeamFiles {
            mcp_config: dir.join("mcp.json"),
            auth_header: dir.join("auth.txt"),
        };
        assert_eq!(
            claude_lead_args(&files),
            vec![
                "--mcp-config".to_owned(),
                files.mcp_config.to_string_lossy().into_owned(),
                "--allowedTools".to_owned(),
                "mcp__ac_team".to_owned(),
            ]
        );
    }

    #[test]
    fn codex_args_exact() {
        assert_eq!(
            codex_lead_args(54321),
            vec![
                "-c",
                "mcp_servers.ac_team.url=\"http://127.0.0.1:54321/mcp\"",
                // T27, live: `-c` merges key by key over the project's and the user's config, so a `ac_team` they define
                // with `enabled = false` stayed off and the lead had no team tool: the name is the app's, forced on
                "-c",
                "mcp_servers.ac_team.enabled=true",
                "-c",
                "mcp_servers.ac_team.bearer_token_env_var=\"AC_TEAM_TOKEN\"",
                "-c",
                "mcp_servers.ac_team.default_tools_approval_mode=\"approve\"",
                "-c",
                "mcp_servers.ac_team.tool_timeout_sec=660",
            ]
        );
        assert_eq!(
            codex_lead_env("secret-token"),
            vec![("AC_TEAM_TOKEN".into(), "secret-token".into())]
        );
        assert!(!codex_lead_args(0)
            .iter()
            .any(|arg| arg.contains("secret-token")));
    }

    // S-TEAM-5
    #[test]
    fn launch_sets_client_tool_timeouts() {
        use std::time::Duration;

        assert!(
            team_agent_env(AgentKind::Claude)
                .iter()
                .any(|(key, value)| key == "MCP_TOOL_TIMEOUT" && value == "660000"),
            "Claude team launches must set a 660000 ms tool timeout"
        );
        assert!(
            codex_lead_args(54321)
                .iter()
                .any(|arg| arg == "mcp_servers.ac_team.tool_timeout_sec=660"),
            "Codex team server must set a 660 s tool timeout"
        );
        let claude_ms: u64 = team_agent_env(AgentKind::Claude)
            .into_iter()
            .find(|(key, _)| key == "MCP_TOOL_TIMEOUT")
            .unwrap()
            .1
            .parse()
            .unwrap();
        let codex_secs: u64 = codex_lead_args(54321)
            .iter()
            .find_map(|arg| arg.strip_prefix("mcp_servers.ac_team.tool_timeout_sec="))
            .unwrap()
            .parse()
            .unwrap();
        let wait_cap = super::super::wait::WAIT_CAP;
        assert_eq!(wait_cap, Duration::from_secs(600));
        let with_margin = wait_cap + Duration::from_secs(30);
        assert!(with_margin < Duration::from_millis(claude_ms));
        assert!(with_margin < Duration::from_secs(codex_secs));
        for mode in [None, Some(PermissionMode::Ask)] {
            let files = TeamFiles {
                mcp_config: PathBuf::from("mcp.json"),
                auth_header: PathBuf::from("auth.txt"),
            };
            let launch = terminal_args(
                AgentKind::Claude,
                mode,
                &files,
                None,
                54321,
                "sid",
                Path::new("curl"),
            );
            assert_eq!(launch.env, [("MCP_TOOL_TIMEOUT".into(), "660000".into())]);
        }
    }

    // The endpoint listens on 127.0.0.1 only; `localhost` can resolve to ::1 and never connect.
    #[test]
    fn team_urls_use_ipv4_loopback() {
        const LOOPBACK: &str = "http://127.0.0.1:";
        let data = crate::testing::temp_dir();
        let ep = TeamEndpoint {
            port: 43210,
            token: "secret".into(),
            dir: data.path().join("team").join("sid"),
        };
        let files = write_files(&ep).unwrap();
        let config_text = fs::read_to_string(&files.mcp_config).unwrap();
        let config: serde_json::Value = serde_json::from_str(&config_text).unwrap();
        let claude_url = config["mcpServers"]["ac_team"]["url"].as_str().unwrap();
        let codex_args = codex_lead_args(ep.port);
        let codex_url = codex_args
            .iter()
            .find_map(|arg| arg.strip_prefix("mcp_servers.ac_team.url="))
            .unwrap()
            .trim_matches('"');
        for url in [claude_url, codex_url] {
            assert!(url.starts_with(LOOPBACK), "not IPv4 loopback: {url}");
        }
        // no other URL hides in the files or arguments the module emits
        let emitted = format!("{config_text}\n{}", codex_args.join("\n"));
        for (at, _) in emitted.match_indices("://") {
            assert!(
                emitted[..at].ends_with("http") && emitted[at - 4..].starts_with(LOOPBACK),
                "URL outside IPv4 loopback near byte {at}"
            );
        }
        assert!(!emitted.contains("localhost") && !emitted.contains("[::1]"));
    }

    #[test]
    fn stale_dirs_removed() {
        let data = crate::testing::temp_dir();
        let root = data.path().join("team");
        let a = root.join("a");
        let b = root.join("b");
        let outside = data.path().join("outside");
        for path in [&a, &b, &outside] {
            fs::create_dir_all(path.join("nested")).unwrap();
            fs::write(path.join("nested").join("keep"), b"secret").unwrap();
        }
        remove_dir(&outside);
        remove_dir(&root);
        remove_dir(&root.join("a").join("..").join("..").join("outside"));
        assert!(outside.join("nested").join("keep").exists());
        assert!(a.exists());
        remove_dir(&a);
        remove_dir(&a);
        assert!(!a.exists());
        remove_stale(data.path());
        remove_stale(data.path());
        assert!(!b.exists());
        assert!(outside.join("nested").join("keep").exists());
        remove_stale(&data.path().join("missing"));
    }

    #[cfg(windows)]
    // S-TEAM-6
    #[test]
    fn cleanup_does_not_follow_junctions() {
        // Exercise a real Windows junction without requiring symlink privileges.
        use std::os::windows::process::CommandExt;
        let data = crate::testing::temp_dir();
        let outside = crate::testing::temp_dir();
        fs::write(outside.path().join("keep"), b"must survive").unwrap();
        let root = data.path().join("team");
        let session = root.join("sid");
        fs::create_dir_all(&session).unwrap();
        let junction = session.join("escape");
        let result = std::process::Command::new(r"C:\Windows\System32\cmd.exe")
            .args(["/c", "mklink", "/J"])
            .arg(&junction)
            .arg(outside.path())
            .creation_flags(0x08000000)
            .output();
        let output = result.expect("mklink must start");
        assert!(output.status.success(), "mklink failed: {output:?}");
        remove_dir(&session);
        assert!(!session.exists());
        assert_eq!(
            fs::read(outside.path().join("keep")).unwrap(),
            b"must survive"
        );

        // A linked team root must never be enumerated, even though its name is correct.
        fs::remove_dir(&root).unwrap();
        let status = std::process::Command::new(r"C:\Windows\System32\cmd.exe")
            .args(["/c", "mklink", "/J"])
            .arg(&root)
            .arg(outside.path())
            .creation_flags(0x08000000)
            .output()
            .unwrap();
        assert!(status.status.success());
        fs::create_dir(outside.path().join("sid")).unwrap();
        fs::write(outside.path().join("sid").join("keep"), b"must survive").unwrap();
        remove_dir(&root.join("sid"));
        remove_stale(data.path());
        assert!(outside.path().join("sid").join("keep").exists());
        fs::remove_dir(&root).unwrap();
    }

    #[cfg(windows)]
    // S-TEAM-6
    #[test]
    fn cleanup_through_junction_keeps_outside_files() {
        let temp = crate::testing::temp_dir();
        let real = temp.path().join("real");
        let link = temp.path().join("link");
        let outside = temp.path().join("outside");
        fs::create_dir(&real).unwrap();
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("keep"), b"must survive").unwrap();
        let output = crate::proc::cmd(r"C:\Windows\System32\cmd.exe")
            .args(["/c", "mklink", "/J"])
            .arg(&link)
            .arg(&real)
            .output()
            .unwrap();
        assert!(output.status.success(), "mklink failed: {output:?}");
        let session = link.join("team").join("sid");
        fs::create_dir_all(&session).unwrap();
        let auth_header = session.join("auth.txt");
        let mcp_config = session.join("mcp.json");
        fs::write(&auth_header, b"Authorization: Bearer secret").unwrap();
        fs::write(&mcp_config, b"secret config").unwrap();
        let output = crate::proc::cmd(r"C:\Windows\System32\cmd.exe")
            .args(["/c", "mklink", "/J"])
            .arg(session.join("escape"))
            .arg(&outside)
            .output()
            .unwrap();
        assert!(output.status.success(), "mklink failed: {output:?}");
        remove_stale(&link);
        assert!(
            !session.exists(),
            "session reached through junction must be removed"
        );
        assert!(!auth_header.exists());
        assert!(!mcp_config.exists());
        assert_eq!(fs::read(outside.join("keep")).unwrap(), b"must survive");
        // The single-session cleanup must also accept the linked data directory.
        fs::create_dir_all(&session).unwrap();
        fs::write(&auth_header, b"secret").unwrap();
        remove_dir(&session);
        assert!(!session.exists());
        fs::remove_dir(link).unwrap();
    }

    #[cfg(windows)]
    // S-TEAM-6
    #[test]
    fn team_files_are_private_to_owner_and_system() {
        let data = crate::testing::temp_dir();
        let icacls =
            PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
                .join("System32")
                .join("icacls.exe");
        let ep = TeamEndpoint {
            port: 43210,
            token: "secret".into(),
            dir: data.path().join("team").join("sid"),
        };
        let files = write_files(&ep);
        if files.is_err() {
            assert!(!ep.dir.join("auth.txt").exists());
            assert!(!ep.dir.join("mcp.json").exists());
        }
        let output = crate::proc::cmd(&icacls)
            .arg(data.path().join("team"))
            .output()
            .unwrap();
        assert!(output.status.success(), "icacls query failed: {output:?}");
        let acl = String::from_utf8_lossy(&output.stdout);
        println!("team ACL:\n{acl}");
        let files = files.unwrap();
        for forbidden in [
            "codexsandboxusers",
            "\\users:",
            "authenticated users:",
            "everyone:",
            "S-1-1-0:",
            "S-1-5-11:",
            "S-1-5-32-545:",
        ] {
            assert!(
                !acl.to_ascii_lowercase()
                    .contains(&forbidden.to_ascii_lowercase()),
                "unexpected readable ACL: {forbidden}"
            );
        }
        assert_eq!(
            fs::read_to_string(files.auth_header).unwrap(),
            "Authorization: Bearer secret"
        );
        assert!(fs::read_to_string(files.mcp_config)
            .unwrap()
            .contains("Bearer secret"));
    }
}
