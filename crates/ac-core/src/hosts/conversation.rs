use crate::hosts::exec::host_argv;
use crate::hosts::gate::{HostGate, Priority};
use crate::model::{AgentKind, Host, HostKind};
use crate::{CoreError, Result};

// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
// Claude: $HOME/.claude/projects/<absolute path with / and . replaced by ->/*.jsonl.
pub const CLAUDE_PROJECT_LAYOUT: &str = "$HOME/.claude/projects/<encoded>/*.jsonl";
// assumption until M13-T01 (spike S4 BLOCKED: no disposable host)
// Codex: the first rollout line is session_meta with payload.id and payload.cwd.
pub const CODEX_ROLLOUT_LAYOUT: &str = "$HOME/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl";

// Keep this script free of backslashes, as required by the POSIX SSH transport.
// The small awk reader decodes JSON strings, compares cwd literally, and only reads line 1.
// It does not execute JSON, source files, or interpret a path as a pattern.
pub const FIND_CONVERSATION_SCRIPT: &str = r#"
case "$1" in
claude)
    encoded=$(printf '%s' "$2" | tr '/.' '-')
    dir=$HOME/.claude/projects/$encoded
    [ -d "$dir" ] || exit 0
    ls -1t -- "$dir"/*.jsonl 2>/dev/null | while IFS= read -r file; do
        [ -f "$file" ] || continue
        id=${file##*/}; id=${id%.jsonl}
        case "$id" in
        ????????-????-????-????-????????????)
            case "$id" in *[!0123456789abcdefABCDEF-]*) ;; *) printf '%s' "$id";; esac;;
        esac
        break
    done
    ;;
codex)
    ls -1t -- "$HOME"/.codex/sessions/*/*/*/rollout-*.jsonl 2>/dev/null |
    while IFS= read -r file; do
        [ -f "$file" ] || continue
        id=$(env LC_ALL=C AC_FIND_CWD="$2" awk '
        function fail() { bad=1; exit }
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
                        if(d==0 && k=="type") { if(types++ || kind!="string") fail(); typ=v }
                        if(d==0 && k=="payload") { if(payloads++ || kind!="object") fail() }
                        if(d==1 && keys[1]=="payload" && k=="cwd") { if(cwds++ || kind!="string") fail(); cwd=v }
                        if(d==1 && keys[1]=="payload" && k=="id") { if(ids++ || kind!="string") fail(); id=v }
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
        NR==1 {
            s=$0; p=1; bs=sprintf("%c",92); quote=sprintf("%c",34)
            value(0); ws()
            if(p<=length(s) || kind!="object") fail()
            if(typ=="session_meta" && payloads==1 && cwds==1 && cwd==ENVIRON["AC_FIND_CWD"]) {
                clean=id; gsub(/-/,"",clean)
                if(ids==1 && length(id)==36 && substr(id,9,1)=="-" && substr(id,14,1)=="-" && substr(id,19,1)=="-" && substr(id,24,1)=="-" && length(clean)==32 && clean !~ /[^0123456789abcdefABCDEF]/) print "found:" id
                else print "found:"
            }
            exit
        }' "$file")
        case "$id" in found:*) printf '%s' "${id#found:}"; break;; esac
    done
    ;;
esac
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
    if !host.enabled || !crate::hosts::valid_work_root(worktree) {
        return Err(CoreError::Invalid("Conversation lookup refused".into()));
    }
    let agent = match agent {
        AgentKind::Claude => "claude",
        AgentKind::Codex => "codex",
        AgentKind::Blank => {
            return Err(CoreError::Invalid(
                "Conversation lookup requires an agent".into(),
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
    let (program, args) = finder_argv(host, agent, worktree)?;
    let mut command = crate::proc::cmd(program);
    command.args(args);
    let ready = || {
        host.kind != HostKind::Wsl || {
            let (Some(running), Some(distro)) = (
                crate::monitor::remote::read_wsl_running(),
                host.distro.as_deref(),
            ) else {
                return false;
            };
            crate::monitor::remote::may_probe(distro, &running)
        }
    };
    let output = HostGate::global().run_if(
        &host.id,
        Priority::User,
        None,
        ready,
        command,
        std::time::Duration::from_secs(30),
    )?;
    Ok(output
        .filter(|output| output.success)
        .and_then(|output| parse_output(&output.stdout)))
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
        Err(CoreError::Invalid("Conversation reference refused".into()))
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
mod tests {
    use super::*;
    const ID: &str = "019a9c20-1234-7000-8000-12345678abcd";

    fn host() -> Host {
        Host {
            id: "wsl:demo".into(),
            kind: crate::model::HostKind::Wsl,
            name: "Demo".into(),
            distro: Some("ac-test-demo".into()),
            target: None,
            work_root: None,
            enabled: true,
        }
    }

    // S-UB-4
    #[test]
    fn find_claude_transcript_newest_for_cwd() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../fixtures/protocol/ubuntu/conversation-claude-2204.json"
        ))
        .unwrap();
        assert_eq!(
            parse_output(fixture["stdout"].as_str().unwrap()).as_deref(),
            Some(ID)
        );
        let (_, args) =
            finder_argv(&host(), AgentKind::Claude, fixture["cwd"].as_str().unwrap()).unwrap();
        assert_eq!(args[args.len() - 2], "claude");
        assert_eq!(args.last().unwrap(), fixture["cwd"].as_str().unwrap());
    }

    // S-UB-4
    #[test]
    fn find_codex_rollout_by_cwd() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../fixtures/protocol/ubuntu/conversation-codex-2404.json"
        ))
        .unwrap();
        assert_eq!(
            parse_output(fixture["stdout"].as_str().unwrap()).as_deref(),
            Some(ID)
        );
        let (_, args) =
            finder_argv(&host(), AgentKind::Codex, fixture["cwd"].as_str().unwrap()).unwrap();
        assert_eq!(args[args.len() - 2], "codex");
        assert_eq!(args.last().unwrap(), fixture["cwd"].as_str().unwrap());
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
}
