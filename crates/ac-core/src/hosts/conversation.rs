use crate::error::ErrorCode;
use crate::hosts::exec::host_argv;
use crate::hosts::gate::{HostGate, Priority};
use crate::model::{AgentKind, Host};
use crate::{CoreError, Result};

// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
// Claude: $HOME/.claude/projects/<absolute path with / and . replaced by ->/*.jsonl.
pub const CLAUDE_PROJECT_LAYOUT: &str = "$HOME/.claude/projects/<encoded>/*.jsonl";
// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
// Codex: the first rollout line is session_meta with payload.id and payload.cwd.
pub const CODEX_ROLLOUT_LAYOUT: &str = "$HOME/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl";

// Keep this script free of backslashes, as required by the POSIX SSH transport.
// The path is only ever "$2": compared as a whole string, never expanded, globbed, matched as a pattern or run.
// The small awk reader (one copy, `verify`) decodes a JSON line strictly and reads one string key:
// - codex: line 1 only, payload.cwd of a session_meta, and payload.id;
// - claude: the first line with a top-level cwd (read to the end of the file if need be) must equal the path exactly;
//   a later line never rescues a file whose first cwd differs.
// The Claude folder name only finds the candidates: `/` and `.` both encode to `-`, so `a.b` and `a-b` share a folder.
// Three endings, so that a failure is never mistaken for "nothing there": the id (exit 0); a search that ran to its end
// without a match, including no candidate files at all (exit 0, nothing printed); and anything that stopped it (exit 3,
// nothing printed): a listing or a read that failed, a first line that is not JSON, a match without a valid id, an
// unknown agent or a path that is not absolute. No pipe feeds a loop, so no failure hides inside one.
pub const FIND_CONVERSATION_SCRIPT: &str = r#"
case "$2" in /*) ;; *) exit 3;; esac
case "$HOME" in /*) ;; *) exit 3;; esac
cwd="$2"
verify() {
    env LC_ALL=C AC_FIND_MODE="$1" AC_FIND_CWD="$cwd" awk '
    function fail() { bad=1; exit 3 }
    function ws() { while (substr(s,p,1) ~ /[[:space:]]/ && p<=length(s)) p++ }
    function hex(    i,n,c) {
        n=0
        for(i=0;i<4;i++) {
            c=index("0123456789abcdef",tolower(substr(s,p++,1)))-1
            if(c<0) fail()
            n=n*16+c
        }
        return n
    }
    function utf(n) {
        if(n<128) return sprintf("%c",n)
        if(n<2048) return sprintf("%c%c",192+int(n/64),128+n%64)
        if(n<65536) return sprintf("%c%c%c",224+int(n/4096),128+int(n/64)%64,128+n%64)
        return sprintf("%c%c%c%c",240+int(n/262144),128+int(n/4096)%64,128+int(n/64)%64,128+n%64)
    }
    function string(    out,c,n,low) {
        if(substr(s,p++,1)!=quote) fail()
        out=""
        while(p<=length(s)) {
            c=substr(s,p++,1)
            if(c==quote) return out
            if(c==bs) {
                c=substr(s,p++,1)
                if(c=="u") {
                    n=hex()
                    if(n>=55296 && n<=56319) {
                        if(substr(s,p++,1)!=bs || substr(s,p++,1)!="u") fail()
                        low=hex()
                        if(low<56320 || low>57343) fail()
                        n=65536+(n-55296)*1024+low-56320
                    } else if(n>=56320 && n<=57343) fail()
                    if(n==0) fail()
                    c=utf(n)
                } else if(c=="n") c=sprintf("%c",10)
                else if(c=="r") c=sprintf("%c",13)
                else if(c=="t") c=sprintf("%c",9)
                else if(c=="b") c=sprintf("%c",8)
                else if(c=="f") c=sprintf("%c",12)
                else if(c!=bs && c!=quote && c!="/") fail()
            } else if(c ~ /[[:cntrl:]]/) fail()
            out=out c
        }
        fail()
    }
    function value(d,    c,k,v,token) {
        if(d>32) fail()
        ws(); c=substr(s,p,1)
        if(c==quote) { v=string(); kind="string"; return v }
        if(c=="{") {
            p++; ws()
            if(substr(s,p,1)!="}") {
                while(1) {
                    ws(); k=string(); ws()
                    if(substr(s,p++,1)!=":") fail()
                    keys[d+1]=k
                    v=value(d+1)
                    if(mode=="claude") {
                        if(d==0 && k=="cwd") { if(cwds++ || kind!="string") fail(); cwd=v }
                    } else {
                        if(d==0 && k=="type") { if(types++ || kind!="string") fail(); typ=v }
                        if(d==0 && k=="payload") { if(payloads++ || kind!="object") fail() }
                        if(d==1 && keys[1]=="payload" && k=="cwd") { if(cwds++ || kind!="string") fail(); cwd=v }
                        if(d==1 && keys[1]=="payload" && k=="id") { if(ids++ || kind!="string") fail(); id=v }
                    }
                    ws(); c=substr(s,p++,1)
                    if(c=="}") break
                    if(c!=",") fail()
                }
            } else p++
            kind="object"; return ""
        }
        if(c=="[") {
            p++; ws()
            if(substr(s,p,1)!="]") {
                while(1) {
                    keys[d+1]=""; value(d+1); ws(); c=substr(s,p++,1)
                    if(c=="]") break
                    if(c!=",") fail()
                }
            } else p++
            kind="array"; return ""
        }
        token=""
        while(p<=length(s) && substr(s,p,1) !~ /[[:space:],}]/ && substr(s,p,1)!="]") token=token substr(s,p++,1)
        if(token!="true" && token!="false" && token!="null" && token !~ /^-?(0|[1-9][0-9]*)([.][0-9]+)?([eE][+-]?[0-9]+)?$/) fail()
        kind="literal"; return ""
    }
    BEGIN { mode=ENVIRON["AC_FIND_MODE"] }
    {
        s=$0; p=1; cwd=""; cwds=0; bs=sprintf("%c",92); quote=sprintf("%c",34)
        value(0); ws()
        if(p<=length(s) || kind!="object") fail()
        if(mode=="claude") {
            if(cwds) { if(cwd==ENVIRON["AC_FIND_CWD"]) print "found:"; exit }
            next
        }
        if(typ=="session_meta" && payloads==1 && cwds==1 && cwd==ENVIRON["AC_FIND_CWD"]) {
            clean=id; gsub(/-/,"",clean)
            if(ids==1 && length(id)==36 && substr(id,9,1)=="-" && substr(id,14,1)=="-" && substr(id,19,1)=="-" && substr(id,24,1)=="-" && length(clean)==32 && clean !~ /[^0123456789abcdefABCDEF]/) print "found:" id
            else print "found:"
        }
        exit
    }' "$2"
}
h='[0123456789abcdefABCDEF]'; h4=$h$h$h$h
nl='
'
case "$1" in
claude)
    encoded=$(printf '%s' "$2" | tr '/.' '-') || exit 3
    dir=$HOME/.claude/projects/$encoded
    [ -d "$dir" ] || exit 0
    list=$(ls -1t -- "$dir") || exit 3
    set -f; IFS=$nl
    for name in $list; do
        case "$name" in *.jsonl) ;; *) continue;; esac
        id=${name%.jsonl}
        case "$id" in
        $h4$h4-$h4-$h4-$h4-$h4$h4$h4) ;;
        *) continue;;
        esac
        [ -f "$dir/$name" ] || continue
        found=$(verify claude "$dir/$name") || exit 3
        case "$found" in found:) printf '%s' "$id"; exit 0;; esac
    done
    exit 0
    ;;
codex)
    base=$HOME/.codex/sessions
    [ -d "$base" ] || exit 0
    find "$base" -type d >/dev/null || exit 3
    set -- "$base"/*/*/*/rollout-*.jsonl
    [ -e "$1" ] || exit 0
    list=$(ls -1t -- "$@") || exit 3
    set -f; IFS=$nl
    for file in $list; do
        [ -f "$file" ] || continue
        found=$(verify codex "$file") || exit 3
        case "$found" in
        found:?*) printf '%s' "${found#found:}"; exit 0;;
        found:) exit 3;;
        esac
    done
    exit 0
    ;;
esac
exit 3
"#;

pub fn valid_conversation_id(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, byte)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

fn parse_output(output: &str) -> Option<String> {
    output
        .lines()
        .find(|line| valid_conversation_id(line))
        .map(str::to_owned)
}

fn finder_argv(
    host: &Host,
    agent: AgentKind,
    worktree: &str,
) -> Result<(std::path::PathBuf, Vec<std::ffi::OsString>)> {
    // A newline or a leading `-` is refused here on its own, whatever `valid_work_root` accepts later.
    if !host.enabled
        || worktree.starts_with('-')
        || worktree.contains(['\n', '\r'])
        || !crate::hosts::valid_work_root(worktree)
    {
        return Err(CoreError::coded(
            ErrorCode::ConversationLookupRefused,
            "Conversation lookup refused",
        ));
    }
    let agent = match agent {
        AgentKind::Claude => "claude",
        AgentKind::Codex => "codex",
        AgentKind::Blank => {
            return Err(CoreError::coded(
                ErrorCode::ConversationLookupNeedsAgent,
                "Conversation lookup requires an agent",
            ))
        }
    };
    host_argv(
        host,
        None,
        "sh",
        &["-c", FIND_CONVERSATION_SCRIPT, "sh", agent, worktree],
    )
}

pub fn find_conversation(host: &Host, agent: AgentKind, worktree: &str) -> Result<Option<String>> {
    find_conversation_with(
        host,
        agent,
        worktree,
        finder_transport(
            HostGate::global(),
            host,
            Priority::User,
            crate::monitor::remote::read_wsl_running,
        ),
    )
}

/// [`find_conversation`] as a Background read: what a new lost entry shows (S-UB-2). Skipped, never queued twice, when
/// it waited longer than its period; a stopped distro is not started.
pub fn find_conversation_background(
    host: &Host,
    agent: AgentKind,
    worktree: &str,
) -> Result<Option<String>> {
    find_conversation_with(
        host,
        agent,
        worktree,
        finder_transport(
            HostGate::global(),
            host,
            Priority::Background,
            crate::monitor::remote::read_wsl_running,
        ),
    )
}

/// The transport of [`find_conversation`]: the gate, with the reader of the running distros passed in. The host is asked
/// only if the distro is running at the moment the gate lets the command start, and the reader is not asked before that.
pub(crate) fn finder_transport<'a>(
    gate: &'a HostGate,
    host: &'a Host,
    priority: Priority,
    read_running: impl FnOnce() -> Option<Vec<String>> + 'a,
) -> impl FnOnce(std::process::Command) -> Result<Option<crate::proc::Captured>> + 'a {
    move |command| {
        gate.run_if(
            &host.id,
            priority,
            (priority == Priority::Background).then_some(std::time::Duration::from_secs(60)),
            || crate::recovery::wsl_ready(host, read_running),
            command,
            std::time::Duration::from_secs(30),
        )
    }
}

/// The only transport call is `transport`; it is reached after every refusal of [`finder_argv`].
pub(crate) fn find_conversation_with(
    host: &Host,
    agent: AgentKind,
    worktree: &str,
    transport: impl FnOnce(std::process::Command) -> Result<Option<crate::proc::Captured>>,
) -> Result<Option<String>> {
    let (program, args) = finder_argv(host, agent, worktree)?;
    let mut command = crate::proc::cmd(program);
    command.args(args);
    let output = transport(command)?
        .filter(|output| output.success)
        .ok_or_else(|| {
            CoreError::coded(
                ErrorCode::ConversationLookupFailed,
                "Conversation lookup failed",
            )
        })?;
    if output.stdout.trim().is_empty() {
        return Ok(None);
    }
    parse_output(&output.stdout).map(Some).ok_or_else(|| {
        CoreError::coded(
            ErrorCode::InvalidConversationResponse,
            "Invalid conversation lookup response",
        )
    })
}

pub fn ensure_conversation_available(
    id: &str,
    session_id: &str,
    live_refs: impl IntoIterator<Item = (String, String)>,
) -> Result<()> {
    if !valid_conversation_id(id)
        || live_refs
            .into_iter()
            .any(|(other, reference)| other != session_id && reference.eq_ignore_ascii_case(id))
    {
        Err(CoreError::coded(
            ErrorCode::ConversationReferenceRefused,
            "Conversation reference refused",
        ))
    } else {
        Ok(())
    }
}

/// T08 supplies its checked live-session references and serializes competing restores.
/// Persist only after the same shared validation that restore callers use.
pub fn set_conversation_ref(
    service: &crate::sessions::SessionService,
    session_id: &str,
    id: &str,
    live_refs: impl IntoIterator<Item = (String, String)>,
) -> Result<()> {
    ensure_conversation_available(id, session_id, live_refs)?;
    service.set_agent_ref(session_id, id)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    // S-UB-3
    #[test]
    fn failed_conversation_lookup_is_not_not_found() {
        for output in [
            None,
            Some(crate::proc::Captured {
                stdout: String::new(),
                stderr: String::new(),
                success: false,
            }),
        ] {
            assert!(
                find_conversation_with(&host(), AgentKind::Claude, "/home/demo/wt", |_| Ok(output))
                    .is_err(),
                "refused or failed transport is not NotFound"
            );
        }
        assert!(
            find_conversation_with(&host(), AgentKind::Claude, "/home/demo/wt", |_| Err(
                CoreError::Process("timeout".into())
            ))
            .is_err()
        );
        assert_eq!(
            find_conversation_with(&host(), AgentKind::Claude, "/home/demo/wt", |_| Ok(Some(
                crate::proc::Captured {
                    stdout: String::new(),
                    stderr: String::new(),
                    success: true
                }
            )))
            .unwrap(),
            None
        );
    }
    use serde_json::{json, Value};
    use std::path::{Path, PathBuf};
    use std::time::{Duration, UNIX_EPOCH};

    const ID: &str = "019a9c20-1234-7000-8000-12345678abcd";
    const DECOY_ID: &str = "dddddddd-1111-4222-8333-444444444444";

    fn host() -> Host {
        Host {
            id: "wsl:demo".into(),
            kind: crate::model::HostKind::Wsl,
            name: "Demo".into(),
            distro: Some("ac-test-demo".into()),
            target: None,
            ssh_endpoint: None,
            ssh_config_route: false,
            ssh_checked: None,
            work_root: None,
            enabled: true,
        }
    }

    /// The POSIX sh the finder tests run the real script with: Git for Windows' `sh.exe`, plus the directory of its
    /// `awk`, `ls`, `tr` and `env`. No silent skip: without it the finder is untested, so the test fails.
    pub(crate) fn posix_sh() -> (PathBuf, Option<PathBuf>) {
        if !cfg!(windows) {
            return (PathBuf::from("sh"), None);
        }
        let mut candidates: Vec<PathBuf> = ["ProgramFiles", "ProgramW6432"]
            .iter()
            .filter_map(std::env::var_os)
            .map(|base| PathBuf::from(base).join("Git").join("bin").join("sh.exe"))
            .collect();
        if let Some(git) = crate::proc::resolve_program("git.exe") {
            let dir = git.parent().unwrap().to_path_buf();
            candidates.extend([
                dir.join("sh.exe"),
                dir.join("../bin/sh.exe"),
                dir.join("../../bin/sh.exe"),
            ]);
        }
        let sh = candidates
            .iter()
            .find(|path| path.is_file())
            .unwrap_or_else(|| {
                panic!(
                    "Git for Windows sh.exe not found (looked at {candidates:?}); the conversation finder tests run \
                     the real script with it and cannot be skipped"
                )
            })
            .clone();
        let usr_bin = sh.parent().unwrap().join("../usr/bin");
        (sh.clone(), usr_bin.is_dir().then_some(usr_bin))
    }

    /// Runs `sh -c <script>` with `home` as HOME and as the working folder (a stray file shows up there). Data goes in
    /// through `data` (environment variables): the msys runtime re-parses an unquoted Windows argument, so a quote or
    /// a star in a path would change on its way into the shell, which a real ssh or wsl transport does not do.
    pub(crate) fn run_sh(home: &Path, script: &str, data: &[(&str, &str)]) -> std::process::Output {
        let (sh, usr_bin) = posix_sh();
        let path = std::env::join_paths(usr_bin.into_iter().chain(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        )))
        .unwrap();
        crate::proc::cmd(sh)
            .args(["-c", script])
            .envs(data.iter().copied())
            .env("HOME", home)
            .env("PATH", path)
            .current_dir(home)
            .output()
            .unwrap()
    }

    /// What the real `FIND_CONVERSATION_SCRIPT` ends with for `agent` and `cwd` under `home`: its exit code and stdout.
    /// It is started as `sh -c <SCRIPT> sh <agent> <cwd>` by a short wrapper that only hands the three words over
    /// unchanged. `fake` is a command name and shell body that the wrapper puts first on PATH (msys puts its own
    /// `/usr/bin` first, so the wrapper does it): a failing `ls`, `awk` or `find` is how a read failure is simulated,
    /// because `chmod 000` makes nothing unreadable under msys on NTFS.
    pub(crate) fn finder_result(
        home: &Path,
        agent: &str,
        cwd: &str,
        fake: Option<(&str, &str)>,
    ) -> (Option<i32>, String) {
        let bin = fake.map(|(name, body)| {
            let dir = home.join("fake-bin");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(name), format!("#!/bin/sh\n{body}\n")).unwrap();
            dir.to_string_lossy().into_owned()
        });
        let output = run_sh(
            home,
            r#"if [ -n "$T_BIN" ]; then PATH="$(cygpath -u "$T_BIN" 2>/dev/null || printf '%s' "$T_BIN"):$PATH"; fi
sh -c "$T_SCRIPT" sh "$T_AGENT" "$T_CWD""#,
            &[
                ("T_SCRIPT", FIND_CONVERSATION_SCRIPT),
                ("T_AGENT", agent),
                ("T_CWD", cwd),
                ("T_BIN", bin.as_deref().unwrap_or("")),
            ],
        );
        (
            output.status.code(),
            String::from_utf8(output.stdout).unwrap(),
        )
    }

    /// stdout of the real `FIND_CONVERSATION_SCRIPT` for `agent` and `cwd` under `home`; the script must end well.
    fn run_finder(home: &Path, agent: &str, cwd: &str) -> String {
        let (code, stdout) = finder_result(home, agent, cwd, None);
        assert_eq!(code, Some(0), "finder {agent} {cwd:?} did not end well");
        stdout
    }

    /// Writes JSON lines to `home/rel`; `rank` 0 is the newest file, each rank an hour older.
    pub(crate) fn put(home: &Path, rel: &str, lines: &[Value], rank: u64) {
        put_raw(
            home,
            rel,
            &lines
                .iter()
                .map(|line| format!("{line}\n"))
                .collect::<String>(),
            rank,
        );
    }

    /// [`put`] with the file text as it is (a truncated line, an empty file).
    fn put_raw(home: &Path, rel: &str, text: &str, rank: u64) {
        let path = home.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(UNIX_EPOCH + Duration::from_secs(1_800_000_000 - rank * 3600))
            .unwrap();
    }

    /// The fixture's files (`$HOME/...`, newest first) under `home`.
    fn build_tree(home: &Path, fixture: &Value, key: &str) {
        for (rank, entry) in fixture[key].as_array().unwrap().iter().enumerate() {
            let rel = entry["path"]
                .as_str()
                .unwrap()
                .strip_prefix("$HOME/")
                .unwrap();
            put(home, rel, entry["lines"].as_array().unwrap(), rank as u64);
        }
    }

    fn fixture(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    /// One Claude transcript made by the shell itself: a project folder name may hold `*` and `"`, which the Windows
    /// file API refuses but the msys shell stores, as it would on the Ubuntu host.
    fn put_claude_by_sh(home: &Path, cwd: &str, id: &str) {
        let line = json!({"type": "user", "cwd": cwd}).to_string();
        let folder = cwd.replace(['/', '.'], "-");
        let output = run_sh(
            home,
            r#"mkdir -p "$HOME/.claude/projects/$T_DIR" && printf '%s\n' "$T_LINE" > "$HOME/.claude/projects/$T_DIR/$T_ID.jsonl""#,
            &[("T_DIR", &folder), ("T_ID", id), ("T_LINE", &line)],
        );
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn session_meta(id: &str, cwd: &str) -> Value {
        json!({"type": "session_meta", "payload": {"id": id, "cwd": cwd}})
    }

    // S-UB-4
    #[test]
    fn find_claude_transcript_newest_for_cwd() {
        let fixture = fixture(include_str!(
            "../../../../fixtures/protocol/ubuntu/conversation-claude-2204.json"
        ));
        let cwd = fixture["cwd"].as_str().unwrap();
        let expected = fixture["stdout"].as_str().unwrap();
        assert_eq!(parse_output(expected).as_deref(), Some(ID));
        let (_, args) = finder_argv(&host(), AgentKind::Claude, cwd).unwrap();
        assert_eq!(args[args.len() - 2], "claude");
        assert_eq!(args.last().unwrap(), cwd);

        // The real script over the fixture tree: skips the newer transcript of the colliding path, the two names that
        // are not a full UUID (one has a dash where a hex digit belongs) and the file without a cwd, reads only a
        // top-level cwd (not the nested one), and takes the newest matching file although it sorts last by name
        // (`0000aaaa-...` is older and matches too): the answer follows mtime, not the name order of a glob.
        let home = crate::testing::temp_dir();
        build_tree(home.path(), &fixture, "files_newest_first");
        assert_eq!(
            run_finder(home.path(), "claude", cwd).trim_end(),
            expected.trim_end()
        );
        // No project folder, or a folder without a transcript of this path: nothing.
        assert_eq!(run_finder(home.path(), "claude", "/home/demo/wt/none"), "");
        assert_eq!(
            run_finder(crate::testing::temp_dir().path(), "claude", cwd),
            ""
        );
    }

    // S-UB-4: `/` and `.` both encode to `-`, so `a.b` and `a-b` share one project folder.
    #[test]
    fn claude_folder_collision_verified_by_exact_cwd() {
        let fixture = fixture(include_str!(
            "../../../../fixtures/protocol/ubuntu/conversation-claude-2204.json"
        ));
        let (cwd, other) = (
            fixture["cwd"].as_str().unwrap(),
            fixture["colliding_cwd"].as_str().unwrap(),
        );
        assert_eq!(cwd.replace(['/', '.'], "-"), other.replace(['/', '.'], "-"));
        let home = crate::testing::temp_dir();
        build_tree(home.path(), &fixture, "files_newest_first");
        assert_eq!(
            run_finder(home.path(), "claude", other).trim_end(),
            fixture["colliding_stdout"].as_str().unwrap().trim_end()
        );
        assert_ne!(
            run_finder(home.path(), "claude", cwd),
            run_finder(home.path(), "claude", other)
        );
        // Only the other path's transcripts in the shared folder: nothing verified, nothing printed.
        let only_other = crate::testing::temp_dir();
        let first = &fixture["files_newest_first"][0];
        put(
            only_other.path(),
            first["path"]
                .as_str()
                .unwrap()
                .strip_prefix("$HOME/")
                .unwrap(),
            first["lines"].as_array().unwrap(),
            0,
        );
        assert_eq!(run_finder(only_other.path(), "claude", cwd), "");
        assert_eq!(
            run_finder(only_other.path(), "claude", other).trim_end(),
            fixture["colliding_stdout"].as_str().unwrap().trim_end()
        );
    }

    // S-UB-4: the first top-level cwd of a transcript decides, wherever in the file it is.
    #[test]
    fn claude_cwd_read_to_the_first_top_level_cwd_only() {
        const CWD: &str = "/home/demo/wt/a.b";
        const OTHER: &str = "/home/demo/wt/a-b";
        const FOLDER: &str = ".claude/projects/-home-demo-wt-a-b";
        let user = |cwd: &str| json!({"type": "user", "cwd": cwd});
        // No line cap: the first cwd may come after any number of lines without one (50 was the old cap).
        for before in [50, 2000] {
            let home = crate::testing::temp_dir();
            let mut lines = vec![json!({"type": "progress", "step": 1}); before];
            lines.push(user(CWD));
            put(home.path(), &format!("{FOLDER}/{ID}.jsonl"), &lines, 0);
            assert_eq!(run_finder(home.path(), "claude", CWD), ID, "{before}");
        }
        // The first top-level cwd is another path, a later line has the right one: not accepted, the older file is.
        let home = crate::testing::temp_dir();
        put(
            home.path(),
            &format!("{FOLDER}/{ID}.jsonl"),
            &[user(OTHER), user(CWD)],
            0,
        );
        assert_eq!(run_finder(home.path(), "claude", CWD), "");
        put(
            home.path(),
            &format!("{FOLDER}/{DECOY_ID}.jsonl"),
            &[user(CWD)],
            1,
        );
        assert_eq!(run_finder(home.path(), "claude", CWD), DECOY_ID);
    }

    // S-UB-4: a transcript name counts only as a full UUID; any other name goes on to the next (older) file.
    #[test]
    fn claude_transcript_name_must_be_a_full_uuid() {
        const CWD: &str = "/home/demo/wt/a.b";
        for bad in [
            "019a9c20-1234-7000-8000-1234567-abcd",
            "019a9c20-1234-7000-8000-12345678abc-",
            "-19a9c20-1234-7000-8000-12345678abcd",
            "019a9c20-1234-7000-8000-12345678abcg",
            "019a9c201-234-7000-8000-12345678abcd",
            "019a9c20-1234-7000-8000-12345678abc",
            "019a9c20-1234-7000-8000-12345678abcde",
            "019a9c20_1234-7000-8000-12345678abcd",
            "not-a-uuid",
        ] {
            let home = crate::testing::temp_dir();
            let line = [json!({"type": "user", "cwd": CWD})];
            let file = |name: &str| format!(".claude/projects/-home-demo-wt-a-b/{name}.jsonl");
            put(home.path(), &file(bad), &line, 0);
            assert_eq!(run_finder(home.path(), "claude", CWD), "", "{bad}");
            put(home.path(), &file(ID), &line, 1);
            assert_eq!(run_finder(home.path(), "claude", CWD), ID, "{bad}");
        }
        // Upper case hex is a UUID too.
        let home = crate::testing::temp_dir();
        let upper = ID.to_uppercase();
        put(
            home.path(),
            &format!(".claude/projects/-home-demo-wt-a-b/{upper}.jsonl"),
            &[json!({"type": "user", "cwd": CWD})],
            0,
        );
        assert_eq!(run_finder(home.path(), "claude", CWD), upper);
    }

    // S-UB-4
    #[test]
    fn find_codex_rollout_by_cwd() {
        let fixture = fixture(include_str!(
            "../../../../fixtures/protocol/ubuntu/conversation-codex-2404.json"
        ));
        let cwd = fixture["cwd"].as_str().unwrap();
        let expected = fixture["stdout"].as_str().unwrap();
        assert_eq!(parse_output(expected).as_deref(), Some(ID));
        let (_, args) = finder_argv(&host(), AgentKind::Codex, cwd).unwrap();
        assert_eq!(args[args.len() - 2], "codex");
        assert_eq!(args.last().unwrap(), cwd);
        for output in [
            "",
            "--resume",
            "/tmp/path",
            " ; ",
            &format!(" {ID}"),
            &format!("{ID};"),
        ] {
            assert_eq!(parse_output(output), None);
        }

        // The real script over the fixture tree: the newest rollout has another cwd on line 1 (and a matching
        // session_meta on line 2, which is never read); of the two matching rollouts the newer one wins although its
        // path sorts after the older one's (mtime, not name order).
        let home = crate::testing::temp_dir();
        build_tree(home.path(), &fixture, "rollouts_newest_first");
        assert_eq!(
            run_finder(home.path(), "codex", cwd).trim_end(),
            expected.trim_end()
        );
        // No rollout of this cwd: nothing.
        assert_eq!(run_finder(home.path(), "codex", "/home/demo/wt/none"), "");
        assert_eq!(
            run_finder(crate::testing::temp_dir().path(), "codex", cwd),
            ""
        );
    }

    // S-UB-4
    #[test]
    fn conversation_id_must_be_uuid() {
        assert!(valid_conversation_id(ID));
        assert!(valid_conversation_id(&ID.to_uppercase()));
        for invalid in [
            "/tmp/id",
            "--x",
            ";",
            "\n",
            &ID[..35],
            &format!("{ID}a"),
            &format!("{ID}\n"),
            "019a9c201234-7000-8000-12345678abcd",
            "g19a9c20-1234-7000-8000-12345678abcd",
        ] {
            assert!(!valid_conversation_id(invalid));
        }
    }

    // S-UB-4
    #[test]
    fn cwd_is_an_argument_not_script_text() {
        let cwd = "/home/demo/wt/a.b [x] ; $(false) ' \"";
        assert!(!FIND_CONVERSATION_SCRIPT.contains(cwd));
        assert!(FIND_CONVERSATION_SCRIPT.contains("\"$2\""));
        assert!(
            !FIND_CONVERSATION_SCRIPT.contains('\\'),
            "SSH transport refuses backslashes in script words"
        );
        let (_, args) = finder_argv(&host(), AgentKind::Claude, cwd).unwrap();
        assert_eq!(args.last().unwrap(), cwd);
        assert_eq!(args[args.len() - 4], FIND_CONVERSATION_SCRIPT);
        let mut ssh = host();
        ssh.kind = crate::model::HostKind::Ssh;
        ssh.target = Some("demo".into());
        assert!(finder_argv(&ssh, AgentKind::Codex, cwd).is_ok());
        assert!(finder_argv(&host(), AgentKind::Blank, cwd).is_err());

        // The real script, both branches: a path is only ever compared, never expanded, globbed or run. Each case
        // has a decoy that a glob, a regex or an expansion built from the path would also hit.
        let cases = [
            ("/home/demo/wt/a b", "/home/demo/wt/a  b"),
            ("/home/demo/wt/it's", "/home/demo/wt/its"),
            ("/home/demo/wt/say \"hi\"", "/home/demo/wt/say hi"),
            ("/home/demo/wt/$HOME", "/home/demo/wt/HOME"),
            ("/home/demo/wt/$(touch PWNED)", "/home/demo/wt/PWNED"),
            ("/home/demo/wt/`touch PWNED`; [x] !", "/home/demo/wt/PWNED"),
            ("/home/demo/wt/star*", "/home/demo/wt/starX"),
            ("/home/demo/wt/a.+", "/home/demo/wt/aXX"),
            ("/home/demo/wt/-rf", "/home/demo/wt/-rg"),
        ];
        for (cwd, decoy) in cases {
            let home = crate::testing::temp_dir();
            put_claude_by_sh(home.path(), decoy, DECOY_ID);
            put_claude_by_sh(home.path(), cwd, ID);
            put(
                home.path(),
                ".codex/sessions/2026/11/21/rollout-decoy.jsonl",
                &[session_meta(DECOY_ID, decoy)],
                0,
            );
            put(
                home.path(),
                ".codex/sessions/2026/11/20/rollout-demo.jsonl",
                &[session_meta(ID, cwd)],
                1,
            );
            assert_eq!(run_finder(home.path(), "claude", cwd), ID, "claude {cwd}");
            assert_eq!(run_finder(home.path(), "codex", cwd), ID, "codex {cwd}");
            let only_decoy = crate::testing::temp_dir();
            put_claude_by_sh(only_decoy.path(), decoy, DECOY_ID);
            put(
                only_decoy.path(),
                ".codex/sessions/2026/11/21/rollout-decoy.jsonl",
                &[session_meta(DECOY_ID, decoy)],
                0,
            );
            for agent in ["claude", "codex"] {
                assert_eq!(
                    run_finder(only_decoy.path(), agent, cwd),
                    "",
                    "{agent} {cwd}"
                );
            }
            for dir in [home.path(), only_decoy.path()] {
                assert!(!dir.join("PWNED").exists(), "{cwd} was run as a command");
            }
        }
    }

    // S-UB-4
    #[test]
    fn worktree_newline_or_dash_refused_before_transport() {
        for bad in [
            "/home/demo/wt/a\nb",
            "/home/demo/wt/a\n",
            "\n/home/demo/wt/a",
            "-rf",
            "-/home/demo/wt/a",
            "--resume",
        ] {
            for agent in [AgentKind::Claude, AgentKind::Codex] {
                assert!(finder_argv(&host(), agent, bad).is_err(), "{bad:?}");
                let result = find_conversation_with(&host(), agent, bad, |_| {
                    panic!("transport reached for {bad:?}")
                });
                assert!(result.is_err(), "{bad:?}");
            }
        }
        let found =
            find_conversation_with(&host(), AgentKind::Claude, "/home/demo/wt/a.b", |cmd| {
                assert_eq!(cmd.get_args().last().unwrap(), "/home/demo/wt/a.b");
                Ok(Some(crate::proc::Captured {
                    success: true,
                    stdout: format!("{ID}\n"),
                    stderr: String::new(),
                }))
            });
        assert_eq!(found.unwrap().as_deref(), Some(ID));
    }

    // S-UB-4
    #[test]
    fn id_in_use_by_live_session_refused() {
        assert!(
            ensure_conversation_available(ID, "restoring", [("live".into(), ID.into())]).is_err()
        );
        assert!(ensure_conversation_available(
            ID,
            "restoring",
            [("live".into(), ID.to_uppercase())]
        )
        .is_err());
        assert!(
            ensure_conversation_available(ID, "restoring", [("restoring".into(), ID.into())])
                .is_ok()
        );
        assert!(ensure_conversation_available(ID, "restoring", []).is_ok());
        assert!(ensure_conversation_available("--bad", "restoring", []).is_err());
    }

    // S-UB-3: "nothing found" is only a search that ran to its end; any failure to list, read or verify ends with a
    // non-zero code and no id, so a restore cannot take it for NotFound and start a fresh agent beside a conversation
    // it could not see. Failures are simulated by a failing `ls`, `awk`, `find` or `tr` first on PATH.
    #[test]
    fn finder_failure_is_a_code_not_nothing() {
        let claude = fixture(include_str!(
            "../../../../fixtures/protocol/ubuntu/conversation-claude-2204.json"
        ));
        let codex = fixture(include_str!(
            "../../../../fixtures/protocol/ubuntu/conversation-codex-2404.json"
        ));
        let cwd = claude["cwd"].as_str().unwrap();
        let denied = "echo 'ls: cannot open directory: Permission denied' >&2; exit 2";
        for (agent, fake) in [
            ("claude", ("ls", denied)),
            (
                "claude",
                ("awk", "echo 'awk: cannot open file' >&2; exit 2"),
            ),
            ("claude", ("tr", "exit 1")),
            ("claude", ("env", "exit 127")),
            ("codex", ("ls", denied)),
            (
                "codex",
                ("find", "echo 'find: Permission denied' >&2; exit 1"),
            ),
            ("codex", ("awk", "echo 'awk: cannot open file' >&2; exit 2")),
            ("codex", ("env", "exit 127")),
        ] {
            let home = crate::testing::temp_dir();
            build_tree(home.path(), &claude, "files_newest_first");
            build_tree(home.path(), &codex, "rollouts_newest_first");
            assert_eq!(
                finder_result(home.path(), agent, cwd, Some(fake)),
                (Some(3), String::new()),
                "{agent} with a failing {}",
                fake.0
            );
            // The same tree without the failure still finds the conversation.
            assert_eq!(
                finder_result(home.path(), agent, cwd, None),
                (Some(0), ID.to_string()),
                "{agent}"
            );
        }
    }

    // S-UB-3: exit 0 with nothing printed is for a search that completed without a match, including no candidate
    // files at all.
    #[test]
    fn finder_nothing_found_is_exit_zero_and_empty() {
        const CWD: &str = "/home/demo/wt/none";
        const FOLDER: &str = ".claude/projects/-home-demo-wt-none";
        const ROLLOUT: &str = ".codex/sessions/2026/11/21/rollout-a.jsonl";
        let user_of = |cwd: &str| [json!({"type": "user", "cwd": cwd})];
        for (agent, what, setup) in [
            (
                "claude",
                "nothing in HOME",
                Box::new(|_: &Path| {}) as Box<dyn Fn(&Path)>,
            ),
            (
                "claude",
                "empty project folder",
                Box::new(|home: &Path| std::fs::create_dir_all(home.join(FOLDER)).unwrap()),
            ),
            (
                "claude",
                "no transcript of this path",
                Box::new(|home: &Path| {
                    put(
                        home,
                        &format!("{FOLDER}/{ID}.jsonl"),
                        &user_of("/home/demo/wt/other"),
                        0,
                    )
                }),
            ),
            (
                "claude",
                "only names that are not a UUID",
                Box::new(|home: &Path| {
                    put(home, &format!("{FOLDER}/notes.jsonl"), &user_of(CWD), 0)
                }),
            ),
            ("codex", "nothing in HOME", Box::new(|_: &Path| {})),
            (
                "codex",
                "empty sessions folder",
                Box::new(|home: &Path| {
                    std::fs::create_dir_all(home.join(".codex/sessions/2026/11/21")).unwrap()
                }),
            ),
            (
                "codex",
                "no rollout of this path",
                Box::new(|home: &Path| {
                    put(home, ROLLOUT, &[session_meta(ID, "/home/demo/wt/other")], 0)
                }),
            ),
            (
                "codex",
                "first line is not a session_meta",
                Box::new(|home: &Path| {
                    put(
                        home,
                        ROLLOUT,
                        &[json!({"type": "event_msg", "payload": {"cwd": CWD}})],
                        0,
                    )
                }),
            ),
        ] {
            let home = crate::testing::temp_dir();
            setup(home.path());
            assert_eq!(
                finder_result(home.path(), agent, CWD, None),
                (Some(0), String::new()),
                "{agent}: {what}"
            );
        }
    }

    // S-UB-3: a first line that cannot be read as JSON (or a rollout that matches but has no valid id) is not "no
    // match": the search cannot tell, so it fails. An empty file and lines that are never read are fine.
    #[test]
    fn finder_unreadable_json_is_a_code_not_nothing() {
        const CWD: &str = "/home/demo/wt/a.b";
        let claude = |name: &str| format!(".claude/projects/-home-demo-wt-a-b/{name}.jsonl");
        let rollout = |name: &str| format!(".codex/sessions/2026/11/21/{name}.jsonl");
        let user = json!({"type": "user", "cwd": CWD}).to_string();
        let older = "00000001-0000-4000-8000-000000000001";
        let truncated = "{\"type\":\"user\",\"cwd\":";
        // Claude: a newer transcript with a truncated first line hides whether it is this path's: fail.
        let home = crate::testing::temp_dir();
        put_raw(home.path(), &claude(ID), truncated, 0);
        put_raw(home.path(), &claude(older), &format!("{user}\n"), 1);
        assert_eq!(
            finder_result(home.path(), "claude", CWD, None),
            (Some(3), String::new())
        );
        // Claude: a corrupt line after the first top-level cwd is never read, and an empty file has no cwd.
        let home = crate::testing::temp_dir();
        put_raw(home.path(), &claude(ID), &format!("{user}\n{truncated}"), 0);
        assert_eq!(
            finder_result(home.path(), "claude", CWD, None),
            (Some(0), ID.to_string())
        );
        let home = crate::testing::temp_dir();
        put_raw(home.path(), &claude(DECOY_ID), "", 0);
        put_raw(home.path(), &claude(older), &format!("{user}\n"), 1);
        assert_eq!(
            finder_result(home.path(), "claude", CWD, None),
            (Some(0), older.to_string())
        );
        // Codex: a truncated first line, and a matching rollout whose id is not a UUID, both fail.
        for (what, text) in [
            ("truncated", truncated.to_string()),
            ("bad id", format!("{}\n", session_meta("not-a-uuid", CWD))),
        ] {
            let home = crate::testing::temp_dir();
            put_raw(home.path(), &rollout("rollout-new"), &text, 0);
            put(
                home.path(),
                &rollout("rollout-old"),
                &[session_meta(ID, CWD)],
                1,
            );
            assert_eq!(
                finder_result(home.path(), "codex", CWD, None),
                (Some(3), String::new()),
                "{what}"
            );
        }
    }

    // S-UB-3: a call that is not an absolute path of a known agent is a failure, not an empty search.
    #[test]
    fn finder_refuses_unknown_agent_and_relative_path() {
        let home = crate::testing::temp_dir();
        for (agent, cwd) in [
            ("gemini", "/home/demo/wt/a.b"),
            ("", "/home/demo/wt/a.b"),
            ("claude", "home/demo/wt/a.b"),
            ("codex", ""),
        ] {
            assert_eq!(
                finder_result(home.path(), agent, cwd, None),
                (Some(3), String::new()),
                "{agent:?} {cwd:?}"
            );
        }
    }
}
