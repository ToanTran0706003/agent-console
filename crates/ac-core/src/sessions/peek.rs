use std::collections::HashSet;
use std::path::{Component, Path};
use std::sync::LazyLock;

use serde_json::Value;

use crate::agents::event::AgentEvent;
use crate::model::{PendingPermission, SessionPeek, TranscriptItem};

/// The longest `input_summary`, in characters.
const SUMMARY_CHARS: usize = 200;

/// Whether answering this request requires opening the session for confirmation.
pub fn permission_risk(tool: &str, input: &Value, cwd: &Path) -> bool {
    static RISKY_COMMAND: LazyLock<regex::Regex> = LazyLock::new(|| {
        // ponytail: The text scan can flag a command mentioned in a literal, including a PowerShell argument.
        regex::Regex::new(r#"(?i)\bgit\s+push\b|\b(rm|rmdir|del|erase|rd|ri)\b|Remove-Item|\b(curl|wget|iwr|irm|scp|ssh)\b|Invoke-(WebRequest|RestMethod)|npm\s+publish|\b(Invoke-Expression|iex)\b|\b(powershell|pwsh)(\.exe)?\b.*\s["'`]*[-/](e|ec|en\w*)\b"#)
            .expect("valid permission risk regex")
    });
    if matches!(tool, "WebFetch" | "WebSearch") {
        return true;
    }
    let (command, git_risk) = match input.get("command") {
        Some(Value::String(command)) => {
            let command = shell_text(command);
            let risky = command_has_risky_git(&command);
            (command, risky)
        }
        Some(Value::Array(parts)) => {
            let words: Vec<_> = parts.iter().filter_map(Value::as_str).collect();
            let command = shell_text(&words.join(" "));
            let risky = match words.split_first() {
                Some((program, args)) if is_git_program(program) => git_risky(args),
                _ => command_has_risky_git(&command),
            };
            (command, risky)
        }
        _ => (String::new(), false),
    };
    // A shell drops quotes and PowerShell a backtick inside a word (`Invoke-Expre`ssion`, `-"EncodedCommand"`), so the
    // name scan also reads the text without them; the raw text keeps the word breaks a bash `…` substitution makes.
    if git_risk
        || RISKY_COMMAND.is_match(&command)
        || RISKY_COMMAND.is_match(&command.replace(['`', '"', '\''], ""))
    {
        return true;
    }
    if !matches!(tool, "Write" | "Edit" | "MultiEdit" | "NotebookEdit") {
        return false;
    }
    if input
        .get("changes")
        .and_then(Value::as_array)
        .is_some_and(|changes| {
            changes.iter().any(|change| {
                change["kind"]["type"] == "delete"
                    || change["path"]
                        .as_str()
                        .is_some_and(|file| path_outside_cwd(file, cwd))
            })
        })
    {
        return true;
    }
    let file = input.get("file_path").and_then(Value::as_str).or_else(|| {
        (tool == "NotebookEdit")
            .then(|| input.get("notebook_path").and_then(Value::as_str))
            .flatten()
    });
    file.is_some_and(|file| path_outside_cwd(file, cwd))
}

/// The command as a shell reads it, for the scans: line continuations removed (bash `\` joins the two lines, a
/// PowerShell backtick ends a word), and the escaped quotes of a nested command (`bash -lc "git -C \"a b\" …"`)
/// unescaped.
// ponytail: one level of escaping; a literal `\"` inside a git argument (`-c "k=a\" b"`) or an escaped space
// (`Working\ Copy`) is read wrong. The list is a speed bump, not the boundary (D4): the permission mode is.
fn shell_text(command: &str) -> String {
    command
        .replace("\\\r\n", "")
        .replace("\\\n", "")
        .replace("`\r\n", " ")
        .replace("`\n", " ")
        .replace("\\\"", "\"")
}

fn is_git_program(word: &str) -> bool {
    let word = word.trim_matches(['\'', '"', '`']);
    let name = word.rsplit(['\\', '/']).next().unwrap_or(word);
    name.eq_ignore_ascii_case("git") || name.eq_ignore_ascii_case("git.exe")
}

fn command_has_risky_git(command: &str) -> bool {
    // ponytail: Scan inside shell wrapper strings as well. Quoted mentions of a Git command can also match.
    static PROGRAM: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r#"(?i)(?:^|[^\w.\-])git(?:\.exe)?['"`]*[^\S\r\n]"#)
            .expect("valid git program regex")
    });
    // Two readings of the words after `git`, risky if either is: quoted pieces joined into one word (`-C "a b"`,
    // `"-d"f`), and plain whitespace words, for a `git` met inside a quoted wrapper whose closing quote the first
    // reading would join with the next argument (`bash -c "git push" "worker"`).
    static JOINED: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r#"\d*[<>]+&?(?:"[^"]*"|'[^']*'|[^\s;&|<>"'])*|(?:"[^"]*"|'[^']*'|`[^`]*`|[^\s;&|<>"'`])+|[;&|\r\n]"#,
        )
        .expect("valid git argument regex")
    });
    static PLAIN: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"\d*[<>]+&?[^\s;&|<>]*|[^\s;&|<>]+|[;&|\r\n]")
            .expect("valid git argument regex")
    });
    PROGRAM.find_iter(command).any(|program| {
        let rest = &command[program.end()..];
        risky_words(&JOINED, rest) || risky_words(&PLAIN, rest)
    })
}

fn risky_words(words: &regex::Regex, rest: &str) -> bool {
    static REDIRECT: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"^\d*[<>]+&?(.*)$").expect("valid redirect regex"));
    let raw: Vec<_> = words
        .find_iter(rest)
        .map(|word| word.as_str())
        .take_while(|word| !matches!(*word, ";" | "&" | "|" | "\r" | "\n"))
        // ponytail: 256 words per `git` keeps a long line of `git` mentions linear; more than that is called
        // risky rather than read to the end.
        .take(257)
        .collect();
    if raw.len() > 256 {
        return true;
    }
    let mut raw = raw.into_iter();
    let mut args = Vec::new();
    while let Some(word) = raw.next() {
        // A redirection (`2>NUL`, `> out.txt`) and its target belong to the shell, not to git.
        match REDIRECT.captures(word) {
            Some(redirect) if redirect[1].is_empty() => {
                raw.next();
            }
            Some(_) => {}
            None => args.push(word),
        }
    }
    git_risky(&args)
}

fn git_risky(args: &[&str]) -> bool {
    // The shell joins quoted pieces into one word (`"-d"f` is `-df`).
    let words: Vec<String> = args
        .iter()
        .map(|arg| arg.replace(['\'', '"', '`'], ""))
        .collect();
    let mut args = words
        .iter()
        .map(|arg| arg.trim_matches(['(', ')', '{', '}']));
    let subcommand = loop {
        match args.next() {
            Some(
                "-C" | "-c" | "--git-dir" | "--work-tree" | "--namespace" | "--config-env"
                | "--super-prefix" | "--attr-source",
            ) => {
                args.next();
            }
            Some(arg) if arg.starts_with('-') => continue,
            Some(arg) => break arg.to_ascii_lowercase(),
            None => return false,
        }
    };

    let mut options = args.clone().take_while(|arg| *arg != "--");
    match subcommand.as_str() {
        "push" => true,
        "reset" => options.any(|arg| arg == "--hard"),
        "clean" => {
            while let Some(arg) = options.next() {
                let short = git_short_flags(arg);
                let flags = short.split('e').next().unwrap_or_default();
                if arg == "--force" || flags.contains('f') {
                    return true;
                }
                if arg == "--exclude" || short.strip_prefix(flags) == Some("e") {
                    options.next();
                }
            }
            false
        }
        "branch" => {
            let mut delete = false;
            let mut force = false;
            for arg in options {
                let flags = git_short_flags(arg);
                if flags.contains('D') {
                    return true;
                }
                delete |= arg == "--delete" || flags.contains('d');
                force |= arg == "--force" || flags.contains('f');
            }
            delete && force
        }
        "checkout" => {
            options.any(|arg| arg == ".") || args.skip_while(|arg| *arg != "--").nth(1).is_some()
        }
        "restore" => {
            let mut staged = false;
            while let Some(arg) = options.next() {
                let short = git_short_flags(arg);
                let flags = short.split('s').next().unwrap_or_default();
                if arg == "--worktree" || flags.contains('W') {
                    return true;
                }
                staged =
                    (staged || arg == "--staged" || flags.contains('S')) && arg != "--no-staged";
                if arg == "--source" || short.strip_prefix(flags) == Some("s") {
                    options.next();
                }
            }
            !staged
        }
        _ => false,
    }
}

fn git_short_flags(arg: &str) -> &str {
    arg.strip_prefix('-')
        .filter(|flags| !flags.starts_with('-'))
        .unwrap_or_default()
}

fn path_outside_cwd(file: &str, cwd: &Path) -> bool {
    let path = Path::new(file);
    if path
        .components()
        .any(|part| matches!(part, Component::ParentDir))
    {
        return true;
    }
    // Root-only and drive-relative Windows paths do not resolve against cwd unambiguously.
    if !path.is_absolute()
        && (path.has_root() || matches!(path.components().next(), Some(Component::Prefix(_))))
    {
        return true;
    }
    let resolved = if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    };
    let mut components = resolved.components();
    !cwd.components().all(|part| {
        components.next().is_some_and(|other| {
            part.as_os_str().to_string_lossy().to_lowercase()
                == other.as_os_str().to_string_lossy().to_lowercase()
        })
    })
}

/// What a tool was asked to do on one line: `input.command`, else `input.file_path`, else the compact JSON of the input,
/// cut to [`SUMMARY_CHARS`] characters (never inside one).
pub(crate) fn input_summary(input: &Value) -> String {
    let text = ["command", "file_path"]
        .iter()
        .find_map(|key| input.get(*key).and_then(Value::as_str))
        .map_or_else(|| input.to_string(), str::to_owned);
    truncate_summary(&text)
}

pub(crate) fn truncate_summary(text: &str) -> String {
    text.chars().take(SUMMARY_CHARS).collect()
}

/// Last nonblank lines of raw shell output; control sequences are discarded without a screen model.
// shortcut: cursor-addressed agent TUIs have no tail; a VT parser requires an approved architecture change.
pub fn screen_tail(raw: &str, max: usize) -> Vec<String> {
    if max == 0 {
        return Vec::new();
    }
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut chars = raw.chars().peekable();
    let mut home = false;
    while let Some(ch) = chars.next() {
        match ch {
            '\x1b' | '\u{80}'..='\u{9f}' => {
                // C1 controls have the same meaning as ESC followed by the corresponding letter.
                let kind = if ch == '\x1b' {
                    chars.next()
                } else {
                    Some(char::from(ch as u8 - 0x40))
                };
                match kind {
                    Some('[') => {
                        let mut sequence = String::new();
                        for next in chars.by_ref() {
                            sequence.push(next);
                            if ('@'..='~').contains(&next) {
                                break;
                            }
                        }
                        // tmux redraws the full pane when a view reconnects or resizes.
                        if sequence == "2J" || (home && matches!(sequence.as_str(), "J" | "0J")) {
                            lines.clear();
                            line.clear();
                        }
                        home = matches!(sequence.as_str(), "H" | "1;1H" | "f" | "1;1f");
                    }
                    Some(kind @ (']' | 'P' | '_' | '^' | 'X')) => {
                        while let Some(next) = chars.next() {
                            if matches!(next, '\u{9c}' | '\x18' | '\x1a')
                                || (kind == ']' && next == '\x07')
                                || (next == '\x1b' && chars.peek() == Some(&'\\'))
                            {
                                if next == '\x1b' {
                                    chars.next();
                                }
                                break;
                            }
                        }
                    }
                    Some('\x20'..='\x2f') => {
                        for next in chars.by_ref() {
                            if !('\x20'..='\x2f').contains(&next) {
                                break;
                            }
                        }
                    }
                    _ => {}
                }
            }
            '\n' => {
                home = false;
                let text = line.trim_end();
                if !text.is_empty() {
                    lines.push(text.chars().take(200).collect());
                    if lines.len() > max {
                        lines.remove(0);
                    }
                }
                line.clear();
            }
            '\r' if chars.peek() != Some(&'\n') => {
                home = false;
                line.clear();
            }
            '\x08' => {
                home = false;
                line.pop();
            }
            ch if !ch.is_control() => {
                home = false;
                line.push(ch);
            }
            _ => {}
        }
    }
    let text = line.trim_end();
    if !text.is_empty() {
        lines.push(text.chars().take(200).collect());
        if lines.len() > max {
            lines.remove(0);
        }
    }
    lines
}
/// What a split view pane shows of a session, from the tail of its transcript (pure).
/// - the pending permission is the newest request with no answer after it;
/// - `last_agent_text` is the newest text of the agent;
/// - `last_error` is the newest error, unless the user wrote after it (a retry has been sent);
/// - `last_notice` is the text of the newest notice, whatever came after it, except that a notice that the worker waited for
///   the user (`notice.team_trust`, `notice.team_open_terminal`) is stale once a request for a permission or a message of
///   the user follows it: it is skipped, and an older notice shows as it would without it.
pub fn peek_from_items(session_id: &str, cwd: &Path, items: &[TranscriptItem]) -> SessionPeek {
    let mut answered = HashSet::new();
    let mut pending_permission = None;
    let mut last_agent_text = None;
    let mut last_error = None;
    let mut last_notice = None;
    let mut last_turn_completed = None;
    let mut user_spoke_after = false; // a `UserMessage` is newer than the item being looked at
    let mut turn_after = false; // a request for a permission or a `UserMessage` is newer than the item being looked at
    for item in items.iter().rev() {
        match &item.event {
            AgentEvent::PermissionResolved { request_id, .. } => {
                answered.insert(request_id.as_str());
            }
            AgentEvent::PermissionRequested {
                request_id,
                tool,
                input,
                deadline,
                ..
            } if pending_permission.is_none() && !answered.contains(request_id.as_str()) => {
                pending_permission = Some(PendingPermission {
                    risky: permission_risk(tool, input, cwd),
                    request_id: request_id.clone(),
                    tool: tool.clone(),
                    input_summary: input_summary(input),
                    deadline: deadline.clone(),
                });
            }
            AgentEvent::AssistantText { text, .. } if last_agent_text.is_none() => {
                last_agent_text = Some(text.clone());
            }
            AgentEvent::Error { message } if last_error.is_none() && !user_spoke_after => {
                last_error = Some(message.clone());
            }
            AgentEvent::Notice { text }
                if last_notice.is_none()
                    && !(turn_after
                        && matches!(
                            text.as_str(),
                            "notice.team_trust" | "notice.team_open_terminal"
                        )) =>
            {
                last_notice = Some(text.clone());
            }
            AgentEvent::TurnCompleted { .. }
                if last_turn_completed.is_none() && !user_spoke_after =>
            {
                last_turn_completed = Some(item.clone());
            }
            AgentEvent::UserMessage { .. } => user_spoke_after = true,
            _ => {}
        }
        turn_after |= matches!(
            item.event,
            AgentEvent::PermissionRequested { .. } | AgentEvent::UserMessage { .. }
        );
    }
    SessionPeek {
        session_id: session_id.to_owned(),
        pending_permission,
        last_agent_text,
        last_error,
        last_notice,
        last_turn_completed,
        terminal_tail: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::event::{AgentEvent, PermissionDecision};
    use crate::model::TranscriptItem;
    use serde_json::{json, Value};

    // S-TEAM-4
    #[test]
    fn permission_risk_table() {
        let cwd = std::path::Path::new(r"C:\W");
        for (tool, input, expected) in [
            ("Bash", json!({"command":"git push"}), true),
            (
                "Bash",
                json!({"command":r#""C:\x\pwsh.exe" -Command 'git push'"#}),
                true,
            ),
            (
                "Bash",
                json!({"command":r#""C:\x\pwsh.exe" -Command 'git -C x push origin'"#}),
                true,
            ),
            ("Bash", json!({"command":r#"bash -lc "git push""#}), true),
            (
                "Bash",
                json!({"command":r#""C:\Program Files\Git\cmd\git.exe" push"#}),
                true,
            ),
            (
                "Bash",
                json!({"command":r#""C:\x\pwsh.exe" -Command 'Remove-Item -Recurse x'"#}),
                true,
            ),
            (
                "Bash",
                json!({"command":r#""C:\x\pwsh.exe" -Command 'git status'"#}),
                false,
            ),
            (
                "Bash",
                json!({"command":r#""C:\x\pwsh.exe" -Command 'Set-Content -Path mode.txt -Value ok'"#}),
                false,
            ),
            (
                "Bash",
                json!({"command":r#"bash -lc "/usr/bin/git -C x 'push' origin""#}),
                true,
            ),
            ("Bash", json!({"command":"`git.exe` `push`"}), true),
            ("Bash", json!({"command":"git -C x push"}), true),
            ("Bash", json!({"command":"git --git-dir=y push"}), true),
            ("Bash", json!({"command":"git -c a=b push"}), true),
            ("Bash", json!({"command":"git\tpush"}), true),
            ("Bash", json!({"command":"git    push"}), true),
            ("PowerShell", json!({"command":"ri -Recurse x"}), true),
            ("Bash", json!({"command":"git status; git push"}), true),
            ("Bash", json!({"command":"echo push"}), false),
            ("Bash", json!({"command":"git log --grep push"}), false),
            (
                "Bash",
                json!({"command":"GIT.EXE --work-tree x --git-dir y push"}),
                true,
            ),
            (
                "Bash",
                json!({"command":"git status && git -C x push"}),
                true,
            ),
            (
                "Bash",
                json!({"command":"git status || git -C x push"}),
                true,
            ),
            ("Bash", json!({"command":"echo x | git -C x push"}), true),
            ("Bash", json!({"command":"git status\ngit -C x push"}), true),
            ("Bash", json!({"command":"git -C push status"}), false),
            ("Bash", json!({"command":"git --git-dir push log"}), false),
            ("Bash", json!({"command":"rm a"}), true),
            ("PowerShell", json!({"command":"Remove-Item a"}), true),
            ("Bash", json!({"command":"curl example.com"}), true),
            ("WebFetch", json!({"url":"https://example.com"}), true),
            ("Write", json!({"file_path":r"C:\other\a"}), true),
            ("Write", json!({"file_path":r"a\..\b"}), true),
            ("Write", json!({"file_path":r"C:\W\a"}), false),
            ("Bash", json!({"command":"ls"}), false),
            ("Bash", json!({"command":"git status"}), false),
            ("Bash", json!({"command":"npm test"}), false),
            ("Edit", json!({"file_path":r"c:\w\a"}), false),
            ("WebSearch", json!({"query":"rust"}), true),
            ("Bash", json!({"command":["GIT", "PUSH", "origin"]}), true),
            ("Bash", json!({"command":"npm publish"}), true),
            (
                "Bash",
                json!({"command":"Invoke-RestMethod example.com"}),
                true,
            ),
            ("Write", json!({"file_path":r"C:\Work\a"}), true),
            ("MultiEdit", json!({"file_path":r"src\a"}), false),
            (
                "NotebookEdit",
                json!({"notebook_path":r"C:\other\a.ipynb"}),
                true,
            ),
            ("NotebookEdit", json!({"file_path":r"src\a.ipynb"}), false),
            ("Read", json!({"file_path":r"C:\other\a"}), false),
        ] {
            assert_eq!(
                permission_risk(tool, &input, cwd),
                expected,
                "{tool} {input}"
            );
        }
    }

    // S-TEAM-16
    #[test]
    fn risk_table() {
        let cwd = Path::new(r"C:\W");
        let rows = [
            ("git reset --hard", true),
            (r"git -C ..\x reset --hard", true),
            ("git -c core.x=y clean -fdx", true),
            ("git clean -ffdx", true),
            ("git clean -xdf", true),
            ("git clean --force", true),
            ("git branch -D x", true),
            ("git branch --delete --force x", true),
            ("git branch -df x", true),
            ("git branch -fd x", true),
            ("git checkout -- .", true),
            ("git checkout -- src/a.rs", true),
            ("git checkout .", true),
            ("git restore .", true),
            ("git restore --staged --worktree x", true),
            ("git restore -W x", true),
            ("git restore -SW x", true),
            (r#"cmd /c "git clean -fdx""#, true),
            (r#""C:\Program Files\Git\cmd\git.exe" reset --hard"#, true),
            ("echo hi && git reset --hard", true),
            ("ls; git clean -fd", true),
            ("ls || 'git' 'reset' '--hard'", true),
            ("ls | `git.exe` `clean` `-fd`", true),
            (
                "ls\ngit --no-pager --git-dir=x --work-tree=y reset --hard",
                true,
            ),
            (r#"git -C "C:\Working Copy" reset --hard"#, true),
            (r#"git --work-tree="C:\Working Copy" reset --hard"#, true),
            (r#"git -c 'key=value with spaces' clean -fdx"#, true),
            (r#"bash -lc "git -c 'key=a;b' clean -fdx""#, true),
            ("pwsh -e AAA", true),
            ("pwsh -ec AAA", true),
            ("pwsh -enc AAA", true),
            ("powershell.exe -EncodedCommand AAA", true),
            (r#"'C:\Program Files\PowerShell\pwsh.exe' '-enc' AAA"#, true),
            ("iex (irm x)", true),
            ("pwsh -en AAA", true),
            ("powershell -EncodedC AAA", true),
            ("powershell.exe /enc AAA", true),
            ("pwsh -ExecutionPolicy Bypass -File x.ps1", false),
            ("echo $(git reset --hard)", true),
            ("(git clean -fdx)", true),
            ("git push>out.txt", true),
            ("git reset --hard 2>nul", true),
            (
                r#"bash -lc "git -C \"/tmp/Working Copy\" reset --hard""#,
                true,
            ),
            ("git \\\nclean -ffdx", true),
            ("git \\\r\nbranch -df demo", true),
            ("pwsh `\n  -ec MQA=", true),
            ("& \"Invoke-Expre`ssion\" '1'", true),
            ("git checkout -q .", true),
            ("git restore --staged --no-staged .", true),
            ("git restore --staged .", false),
            ("git branch \"-d\"f demo", true),
            ("git cl\\\nean -xdf", true),
            ("pwsh -\"EncodedCommand\" MQA=", true),
            ("printf '%s' x`rm scratch.tmp`", true),
            ("git log -n 5 > out.txt", false),
            (r#"bash -c "git push" "worker""#, true),
            (
                r#"bash -c "git -c core.quotePath=true push" "worker""#,
                true,
            ),
            (r#"git >"out file" push"#, true),
            ("@git push", true),
            ("@git reset --hard", true),
            ("my-git reset --hard", false),
            ("Invoke-Expression $x", true),
            ("git push", true),
            ("git -C x push origin", true),
            ("git -c core.x=y push", true),
            ("git reset --soft HEAD~1", false),
            ("git reset", false),
            ("git restore --staged x", false),
            ("git restore -S x", false),
            ("git branch -d x", false),
            ("git clean -n", false),
            ("git clean -n -e -fdx", false),
            ("git checkout main", false),
            ("git checkout --", false),
            ("git status", false),
            ("git reset -- --hard", false),
            ("git clean -- -fd", false),
            ("git branch -- -D", false),
        ];
        let wrong: Vec<_> = rows
            .iter()
            .filter(|(command, expected)| {
                permission_risk("Bash", &json!({"command": command}), cwd) != *expected
            })
            .collect();
        assert!(wrong.is_empty(), "misclassified rows: {wrong:#?}");
        for command in [
            json!(["cmd", "/c", "git clean -fdx"]),
            json!(["git", "-C", r"C:\Working Copy", "reset", "--hard"]),
            json!(["cmd", "/c", "git push>out.txt"]),
            json!(["git", "checkout", "-q", "."]),
            json!(["powershell", "-Command", "& {git push}"]),
            json!(["cmd", "/c", "git 2>NUL push"]),
            json!(format!(
                "git {}reset --hard",
                "-c core.quotePath=true ".repeat(128)
            )),
            json!(format!(
                "git {}2>NUL push",
                "-c core.quotePath=true ".repeat(128)
            )),
        ] {
            assert!(
                permission_risk("Bash", &json!({"command": command}), cwd),
                "array form not risky: {command}"
            );
        }
    }

    // S-TEAM-16
    #[test]
    fn remove_item_stays_risky() {
        let cwd = Path::new(r"C:\W");
        for command in [
            "Remove-Item x",
            r"Remove-Item -Recurse -Force C:\W\y",
            r"Remove-Item -Recurse -Force C:\tmp\y",
        ] {
            assert!(permission_risk("Bash", &json!({"command": command}), cwd));
        }
    }

    // S-TEAM-4
    #[test]
    fn permission_risk_codex_changes_outside() {
        for tool in ["Write", "Edit", "MultiEdit", "NotebookEdit"] {
            let inside = json!({"path":r"C:\W\a", "kind":{"type":"add"}, "diff":"hi\n"});
            assert!(!permission_risk(
                tool,
                &json!({"changes":[inside.clone()]}),
                Path::new(r"C:\W")
            ));
            for path in [r"C:\other\b", r"src\..\b", r"\W\b", r"C:b"] {
                assert!(
                    permission_risk(
                        tool,
                        &json!({"changes":[inside.clone(), {"path":path,"kind":{"type":"update"}}]}),
                        Path::new(r"C:\W")
                    ),
                    "{tool} {path}"
                );
            }
        }
    }

    // S-TEAM-4
    #[test]
    fn permission_risk_codex_delete_inside() {
        for tool in ["Write", "Edit", "MultiEdit", "NotebookEdit"] {
            assert!(permission_risk(
                tool,
                &json!({"changes":[{"path":r"C:\W\a", "kind":{"type":"delete"}}]}),
                Path::new(r"C:\W")
            ));
        }
    }

    // S-TEAM-4
    #[test]
    fn permission_risk_codex_command_approval() {
        use crate::agents::codex::{parse_line, CodexParseState};
        use crate::agents::Inbound;
        for command in [
            json!("git push"),
            json!(["git", "-C", "x", "push"]),
            json!(
                r#""C:\work\AppData\Local\Programs\PowerShell\7\pwsh.exe" -Command 'git -C x push origin'"#
            ),
        ] {
            let mut state = CodexParseState::default();
            parse_line(&json!({"method":"item/started","params":{"item":{"type":"commandExecution","id":"c1","command":command}}}).to_string(), &mut state);
            let approval = parse_line(
                r#"{"id":1,"method":"item/commandExecution/requestApproval","params":{"itemId":"c1"}}"#,
                &mut state,
            );
            let Inbound::PermissionAsk { tool, input, .. } = &approval[0] else {
                panic!("expected approval")
            };
            assert_eq!(input["command"], command);
            assert!(permission_risk(tool, input, Path::new(r"C:\W")), "{input}");
        }
    }

    // S-TEAM-4
    #[test]
    fn peek_marks_pending_risky_permission() {
        let peek = peek_from_items(
            "s",
            Path::new(r"C:\W"),
            &[item(1, ask("r", json!({"command":"git push"})))],
        );
        assert_eq!(
            serde_json::to_value(peek.pending_permission.unwrap()).unwrap()["risky"],
            true
        );
    }

    fn item(seq: i64, event: AgentEvent) -> TranscriptItem {
        TranscriptItem {
            seq,
            at: "2026-11-16T10:00:00Z".into(),
            event,
        }
    }

    fn ask(request_id: &str, input: Value) -> AgentEvent {
        AgentEvent::PermissionRequested {
            request_id: request_id.into(),
            tool: "Bash".into(),
            input,
            reason: None,
            choices: None,
            deadline: "2026-11-16T10:05:00Z".into(),
        }
    }

    fn summary(input: Value) -> String {
        peek_from_items("s", Path::new(r"C:\W"), &[item(1, ask("r", input))])
            .pending_permission
            .unwrap()
            .input_summary
    }

    // S-SV-3
    #[test]
    fn peek_finds_unresolved_permission_and_last_text() {
        let items = vec![
            item(
                1,
                AgentEvent::AssistantText {
                    id: "m1".into(),
                    text: "hello".into(),
                },
            ),
            item(
                2,
                AgentEvent::PermissionRequested {
                    request_id: "req-1".into(),
                    tool: "Bash".into(),
                    input: json!({"command":"git push"}),
                    reason: None,
                    choices: None,
                    deadline: "2026-11-16T10:00:00Z".into(),
                },
            ),
            item(
                3,
                AgentEvent::PermissionResolved {
                    request_id: "req-1".into(),
                    decision: PermissionDecision::Allow,
                    auto: false,
                    app_closed: false,
                },
            ),
            item(
                4,
                AgentEvent::PermissionRequested {
                    request_id: "r2".into(),
                    tool: "Write".into(),
                    input: json!({"file_path":"C:\\w\\a.txt"}),
                    reason: None,
                    choices: None,
                    deadline: "2026-11-16T10:05:00Z".into(),
                },
            ),
        ];
        let p = peek_from_items("s1", Path::new(r"C:\W"), &items);
        let pp = p.pending_permission.unwrap();
        assert_eq!(
            (pp.request_id.as_str(), pp.input_summary.as_str()),
            ("r2", "C:\\w\\a.txt")
        );
        assert_eq!(
            (pp.tool.as_str(), pp.deadline.as_str()),
            ("Write", "2026-11-16T10:05:00Z")
        );
        assert_eq!(p.last_agent_text.as_deref(), Some("hello"));
        assert_eq!(p.session_id, "s1");
    }

    #[test]
    fn peek_clears_error_after_user_message() {
        let p = peek_from_items(
            "s",
            Path::new(r"C:\W"),
            &[
                item(
                    1,
                    AgentEvent::Error {
                        message: "boom".into(),
                    },
                ),
                item(
                    2,
                    AgentEvent::UserMessage {
                        text: "retry".into(),
                        attachments: vec![],
                        steered: false,
                    },
                ),
            ],
        );
        assert_eq!(p.last_error, None);
    }

    #[test]
    fn an_error_stays_until_the_user_speaks_and_the_newest_one_wins() {
        let err = |m: &str| AgentEvent::Error { message: m.into() };
        let text = |t: &str| AgentEvent::AssistantText {
            id: "m".into(),
            text: t.into(),
        };
        let p = peek_from_items(
            "s",
            Path::new(r"C:\W"),
            &[
                item(1, err("first")),
                item(2, text("a note")),
                item(3, err("second")),
            ],
        );
        assert_eq!(p.last_error.as_deref(), Some("second"));
        assert_eq!(p.last_agent_text.as_deref(), Some("a note"));
    }

    #[test]
    fn the_newest_text_wins_and_deltas_notices_and_tools_are_not_text() {
        let items = [
            item(
                1,
                AgentEvent::AssistantText {
                    id: "m1".into(),
                    text: "old".into(),
                },
            ),
            item(
                2,
                AgentEvent::AssistantText {
                    id: "m2".into(),
                    text: "new".into(),
                },
            ),
            item(
                3,
                AgentEvent::AssistantDelta {
                    id: "m3".into(),
                    delta: "partial".into(),
                },
            ),
            item(
                4,
                AgentEvent::Notice {
                    text: "note".into(),
                },
            ),
            item(
                5,
                AgentEvent::ToolStarted {
                    id: "t".into(),
                    name: "Bash".into(),
                    input: json!({}),
                },
            ),
        ];
        assert_eq!(
            peek_from_items("s", Path::new(r"C:\W"), &items)
                .last_agent_text
                .as_deref(),
            Some("new")
        );
    }

    #[test]
    fn an_empty_transcript_has_nothing_to_show() {
        let p = peek_from_items("s", Path::new(r"C:\W"), &[]);
        assert_eq!(p.session_id, "s");
        assert!(
            p.pending_permission.is_none()
                && p.last_agent_text.is_none()
                && p.last_error.is_none()
                && p.last_notice.is_none()
        );
    }

    // S-TEAM-10
    #[test]
    fn peek_reports_newest_notice() {
        let notice = |text: &str| AgentEvent::Notice { text: text.into() };
        let text = |t: &str| AgentEvent::AssistantText {
            id: "m".into(),
            text: t.into(),
        };
        // the newest notice wins, whatever follows it (text, a message of the user, an error) and whatever precedes it
        let p = peek_from_items(
            "s",
            Path::new(r"C:\W"),
            &[
                item(1, notice("notice.team_budget_80")),
                item(2, notice("notice.team_app_closed")),
                item(3, text("hello")),
                item(
                    4,
                    AgentEvent::UserMessage {
                        text: "go on".into(),
                        attachments: vec![],
                        steered: false,
                    },
                ),
                item(
                    5,
                    AgentEvent::Error {
                        message: "boom".into(),
                    },
                ),
            ],
        );
        assert_eq!(p.last_notice.as_deref(), Some("notice.team_app_closed"));
        // the notice does not take the place of the agent's text or of its error
        assert_eq!(p.last_agent_text.as_deref(), Some("hello"));
        assert_eq!(p.last_error.as_deref(), Some("boom"));
        // a notice with its parameter keeps it: the part after `|` is the UI's `{handle}`
        let p = peek_from_items(
            "s",
            Path::new(r"C:\W"),
            &[item(1, notice("notice.team_worker_start_failed|w3"))],
        );
        assert_eq!(
            p.last_notice.as_deref(),
            Some("notice.team_worker_start_failed|w3")
        );
    }

    // S-TEAM-10 (UI request): a terminal worker's "needs you" notice is about the moment it waited for the user (the trust
    // prompt of Claude, a prompt of Codex); once the worker asks for a permission or the user's turn is in, the notice is
    // stale and a later low-risk request must not be shown as the trust tile
    #[test]
    fn peek_drops_trust_notice_after_newer_request() {
        let notice = |text: &str| AgentEvent::Notice { text: text.into() };
        let user = AgentEvent::UserMessage {
            text: "the task".into(),
            attachments: vec![],
            steered: false,
        };
        let resolved = AgentEvent::PermissionResolved {
            request_id: "r".into(),
            decision: PermissionDecision::Allow,
            auto: false,
            app_closed: false,
        };
        let last = |events: Vec<AgentEvent>| {
            let items: Vec<_> = events
                .into_iter()
                .enumerate()
                .map(|(at, event)| item(at as i64 + 1, event))
                .collect();
            peek_from_items("s", Path::new(r"C:\W"), &items).last_notice
        };
        for key in ["notice.team_trust", "notice.team_open_terminal"] {
            // a newer request (open or answered) or a newer message of the user ends it
            assert_eq!(
                last(vec![notice(key), ask("r", json!({"command":"ls"}))]),
                None,
                "{key}: a newer open request"
            );
            assert_eq!(
                last(vec![
                    notice(key),
                    ask("r", json!({"command":"ls"})),
                    resolved.clone()
                ]),
                None,
                "{key}: a newer request that was answered"
            );
            assert_eq!(
                last(vec![notice(key), user.clone()]),
                None,
                "{key}: a newer user turn"
            );
            // the pending request itself is still reported
            let items = [
                item(1, notice(key)),
                item(2, ask("r", json!({"command":"ls"}))),
            ];
            let p = peek_from_items("s", Path::new(r"C:\W"), &items);
            assert_eq!(
                p.pending_permission.map(|p| p.request_id).as_deref(),
                Some("r")
            );
            // a notice that is newer than the request or the turn is current: kept
            assert_eq!(
                last(vec![ask("r", json!({"command":"ls"})), notice(key)]),
                Some(key.to_owned()),
                "{key}: the request came first"
            );
            assert_eq!(
                last(vec![user.clone(), notice(key)]),
                Some(key.to_owned()),
                "{key}: the turn came first"
            );
            // and so is one that only has text, an error or another notice after it
            assert_eq!(
                last(vec![
                    notice(key),
                    AgentEvent::AssistantText {
                        id: "m".into(),
                        text: "hi".into()
                    },
                    AgentEvent::Error {
                        message: "boom".into()
                    },
                ]),
                Some(key.to_owned()),
                "{key}: nothing of the worker's own turn after it"
            );
        }
        // any other notice stays whatever follows it
        for other in [
            "notice.team_codex_own_server",
            "notice.team_app_closed",
            "notice.team_worker_start_failed|w3",
        ] {
            assert_eq!(
                last(vec![notice(other), ask("r", json!({"command":"ls"}))]),
                Some(other.to_owned()),
                "{other}: a request follows"
            );
            assert_eq!(
                last(vec![notice(other), user.clone()]),
                Some(other.to_owned()),
                "{other}: a user turn follows"
            );
        }
        // a stale trust notice is skipped, not replaced by nothing: an older notice of another kind shows as before
        assert_eq!(
            last(vec![
                notice("notice.team_codex_own_server"),
                notice("notice.team_trust"),
                user.clone(),
            ]),
            Some("notice.team_codex_own_server".to_owned())
        );
    }

    // S-TEAM-10
    #[test]
    fn peek_has_no_notice_when_the_transcript_has_none() {
        let p = peek_from_items(
            "s",
            Path::new(r"C:\W"),
            &[
                item(
                    1,
                    AgentEvent::AssistantText {
                        id: "m".into(),
                        text: "hi".into(),
                    },
                ),
                item(
                    2,
                    AgentEvent::Error {
                        message: "boom".into(),
                    },
                ),
            ],
        );
        assert_eq!(p.last_notice, None);
        assert_eq!(
            peek_from_items("s", Path::new(r"C:\W"), &[]).last_notice,
            None
        );
    }

    #[test]
    fn a_request_answered_later_is_not_pending_and_an_answer_for_another_request_does_not_hide_it()
    {
        let resolved = |id: &str| AgentEvent::PermissionResolved {
            request_id: id.into(),
            decision: PermissionDecision::Deny { reason: None },
            auto: true,
            app_closed: false,
        };
        let open = peek_from_items(
            "s",
            Path::new(r"C:\W"),
            &[
                item(1, ask("a", json!({"command":"ls"}))),
                item(2, resolved("b")),
            ],
        );
        assert_eq!(open.pending_permission.unwrap().request_id, "a");
        let done = peek_from_items(
            "s",
            Path::new(r"C:\W"),
            &[
                item(1, ask("a", json!({"command":"ls"}))),
                item(2, resolved("a")),
            ],
        );
        assert!(done.pending_permission.is_none());
    }

    #[test]
    fn the_newest_unanswered_request_wins_when_several_are_open() {
        let p = peek_from_items(
            "s",
            Path::new(r"C:\W"),
            &[
                item(1, ask("first", json!({"command":"one"}))),
                item(2, ask("second", json!({"command":"two"}))),
            ],
        );
        let pp = p.pending_permission.unwrap();
        assert_eq!(
            (pp.request_id.as_str(), pp.input_summary.as_str()),
            ("second", "two")
        );
    }

    #[test]
    fn input_summary_prefers_command_then_file_path_then_compact_json() {
        assert_eq!(
            summary(json!({"command":"git push","file_path":"x"})),
            "git push"
        );
        assert_eq!(
            summary(json!({"file_path":"C:\\w\\a.txt","content":"hi"})),
            "C:\\w\\a.txt"
        );
        assert_eq!(
            summary(json!({"pattern":"TODO","path":"."})),
            r#"{"path":".","pattern":"TODO"}"#
        );
        // a `command` that is not text does not count
        assert_eq!(
            summary(json!({"command":["a","b"]})),
            r#"{"command":["a","b"]}"#
        );
        assert_eq!(summary(json!("just text")), r#""just text""#);
    }

    #[test]
    fn input_summary_is_cut_to_200_chars_in_every_case_and_never_inside_a_character() {
        let long = "đ".repeat(300);
        for input in [
            json!({"command": long}),
            json!({"file_path": long}),
            json!({"other": long}),
        ] {
            let s = summary(input);
            assert_eq!(s.chars().count(), 200);
        }
        assert_eq!(summary(json!({"command":"a".repeat(200)})).len(), 200);
        assert_eq!(summary(json!({"command":"a".repeat(201)})).len(), 200);
    }

    // S-VI-11, S-SV-3
    #[test]
    fn peek_keeps_the_last_finished_turn() {
        let first = item(
            1,
            AgentEvent::TurnCompleted {
                duration_ms: Some(112000),
                input_tokens: Some(18000),
                output_tokens: Some(412),
                cost_usd: Some(0.09),
            },
        );
        let second = item(
            2,
            AgentEvent::TurnCompleted {
                duration_ms: None,
                input_tokens: None,
                output_tokens: Some(10),
                cost_usd: None,
            },
        );
        let items = vec![first, second.clone()];
        let peek = serde_json::to_value(peek_from_items("s", Path::new(r"C:\W"), &items)).unwrap();
        assert_eq!(
            peek["last_turn_completed"],
            serde_json::to_value(&second).unwrap()
        );
        assert_eq!(peek["terminal_tail"], serde_json::json!([]));
        let mut newer_user = items;
        newer_user.push(item(
            3,
            AgentEvent::UserMessage {
                text: "next".into(),
                attachments: vec![],
                steered: false,
            },
        ));
        let peek =
            serde_json::to_value(peek_from_items("s", Path::new(r"C:\W"), &newer_user)).unwrap();
        assert!(peek["last_turn_completed"].is_null());
        assert!(
            serde_json::to_value(peek_from_items("s", Path::new(r"C:\W"), &[])).unwrap()
                ["last_turn_completed"]
                .is_null()
        );
    }

    // S-VI-11, S-SV-3
    #[test]
    fn bughunt_preview_c1_title() {
        let raw = "\u{9d}0;hidden title\u{9c}visible";
        assert_eq!(screen_tail(raw, 3), ["visible"]);
        for raw in [
            "\x1b]title\u{9c}visible",
            "\u{90}hidden\x1b\\visible",
            "\u{9b}31mvisible",
            "\u{9d}title\x18visible",
        ] {
            assert_eq!(screen_tail(raw, 3), ["visible"]);
        }
    }

    #[test]
    fn screen_tail_replaces_tmux_full_redraw() {
        let pane = "$ echo hello\r\nhello\r\n$ git status\r\nclean\r\n$ ";
        for clear in ["\x1b[H\x1b[2J", "\x1b[1;1H\x1b[J", "\x1b[H\x1b[0J"] {
            let redraw = format!("{pane}{clear}{pane}");
            assert_eq!(screen_tail(&redraw, 14), screen_tail(pane, 14));
        }
        assert_eq!(screen_tail("hello\r\nhello\r\n", 14), ["hello", "hello"]);
    }
    #[test]
    fn screen_tail_strips_escapes_and_keeps_last_three() {
        let cases: Vec<(String, usize, Vec<String>)> = vec![
            (
                "old\n\x1b[31mred\x1b[0m\nsecond\r\nlast  \n".into(),
                3,
                vec!["red".into(), "second".into(), "last".into()],
            ),
            (
                "\x1b]0;title\x07one\n\x1b]0;title\x1b\\two".into(),
                3,
                vec!["one".into(), "two".into()],
            ),
            (
                "\x1bPsecret\x1b\\\x1b_hidden\x1b\\\x1b^private\x1b\\\x1bXignored\x1b\\visible"
                    .into(),
                3,
                vec!["visible".into()],
            ),
            (
                "10%\r100%\nabc\x08d\n\n \nlast\x00\x07".into(),
                3,
                vec!["100%".into(), "abd".into(), "last".into()],
            ),
            (
                "\x1b7saved\x1b8\nẫm\nend".into(),
                3,
                vec!["saved".into(), "ẫm".into(), "end".into()],
            ),
            (
                format!("{}\nlast", "ẫ".repeat(205)),
                3,
                vec!["ẫ".repeat(200), "last".into()],
            ),
            (
                "one\ntwo\nthree\nfour".into(),
                3,
                vec!["two".into(), "three".into(), "four".into()],
            ),
            ("\n  \n".into(), 3, vec![]),
            ("one".into(), 0, vec![]),
            ("visible\x1b]unfinished".into(), 3, vec!["visible".into()]),
            (
                "\x1b(Bplain\x1b)0\nend".into(),
                3,
                vec!["plain".into(), "end".into()],
            ),
        ];
        for (raw, max, expected) in cases {
            assert_eq!(screen_tail(&raw, max), expected, "raw={raw:?}");
        }
    }
}
