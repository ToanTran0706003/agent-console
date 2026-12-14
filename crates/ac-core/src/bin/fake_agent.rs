use std::{
    fs::{self, OpenOptions},
    io::{self, BufRead, Read, Write},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
};

use serde_json::Value;

fn stamp_text(message: &mut Value, millis: u128, sequence: usize) {
    if message["event"]["type"] == "content_block_delta"
        && message["event"]["delta"]["type"] == "text_delta"
    {
        if let Some(text) = message["event"]["delta"]["text"].as_str() {
            message["event"]["delta"]["text"] =
                Value::String(format!("m21t{millis}x{sequence} {text}"));
        }
    }
}

/// Each replay of the recorded turn carries its own tool ids (`freeze-tool-3` becomes `freeze-tool-3-r2`), as a real agent
/// writes them: the call (`tool_use.id`) and its result (`tool_result.tool_use_id`) get the same suffix, so they stay paired.
fn stamp_tool_ids(message: &mut Value, replay: u64) {
    let suffixed = |id: &str| Value::String(format!("{id}-r{replay}"));
    if let Some(blocks) = message
        .get_mut("message")
        .and_then(|inner| inner.get_mut("content"))
        .and_then(Value::as_array_mut)
    {
        for block in blocks {
            let field = match block.get("type").and_then(Value::as_str) {
                Some("tool_use") => "id",
                Some("tool_result") => "tool_use_id",
                _ => continue,
            };
            if let Some(id) = block.get(field).and_then(Value::as_str).map(suffixed) {
                block[field] = id;
            }
        }
    }
    if let Some(entries) = message
        .get_mut("tool_result_meta")
        .and_then(Value::as_array_mut)
    {
        for entry in entries {
            if let Some(id) = entry.get("id").and_then(Value::as_str).map(suffixed) {
                entry["id"] = id;
            }
        }
    }
}

fn matches(expected: &Value, actual: &Value) -> bool {
    if let Some(kind) = expected.get("type") {
        actual.get("type") == Some(kind)
            && expected["request"]
                .get("subtype")
                .is_none_or(|subtype| actual["request"].get("subtype") == Some(subtype))
    } else if let Some(method) = expected.get("method") {
        actual.get("method") == Some(method)
    } else {
        actual.get("method").is_none() && expected.get("id").is_some() == actual.get("id").is_some()
    }
}

/// The four variables that override a Claude login. Only their names are ever written.
const CLAUDE_AUTH_VARS: [&str; 4] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "AWS_BEARER_TOKEN_BEDROCK",
];

/// AC_FAKE_ENV_JSON (S-AC-2): which login folder this process was started on, and which Claude auth variables it has.
/// The folders are the ones the test set; the auth variables are named, never their values.
fn write_env_json(path: &str) -> io::Result<()> {
    let folder = |name: &str| std::env::var(name).ok().map_or(Value::Null, Value::String);
    let auth_vars: Vec<&str> = CLAUDE_AUTH_VARS
        .into_iter()
        .filter(|name| std::env::var_os(name).is_some())
        .collect();
    let json = serde_json::json!({
        "claude": folder("CLAUDE_CONFIG_DIR"),
        "codex": folder("CODEX_HOME"),
        "auth_vars": auth_vars,
    });
    // write then rename: a test polling for the file never reads it half-written
    let partial = format!("{path}.partial");
    fs::write(&partial, json.to_string())?;
    fs::rename(partial, path)
}

fn save_after_eof(path: &std::path::Path) -> io::Result<()> {
    io::copy(&mut io::stdin().lock(), &mut io::sink())?;
    save_marker(path)
}

fn save_marker(path: &std::path::Path) -> io::Result<()> {
    thread::sleep(std::time::Duration::from_millis(300));
    fs::write(path, "saved")
}

fn run() -> Result<i32, Box<dyn std::error::Error>> {
    // AC_FAKE_STDERR (S-CH-8): what the agent says on stderr before anything else, also before AC_FAKE_CRASH_AFTER=0
    if let Ok(text) = std::env::var("AC_FAKE_STDERR") {
        eprintln!("{text}");
    }
    // S-SE-12: chat also uses -p, but its output format is stream-json.
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "--eof-marker") {
        save_after_eof(args[1].as_ref())?;
        return Ok(0);
    }
    if let Ok(dir) = std::env::var("CODEX_HOME") {
        let dir = std::path::Path::new(&dir);
        if args.first().is_some_and(|arg| arg == "app-server") && dir.join("fake-account").is_file()
        {
            for line in io::stdin().lock().lines() {
                let message: Value = serde_json::from_str(&line?)?;
                if let Some(id) = message["id"].as_u64() {
                    println!(
                        "{}",
                        serde_json::json!({"id": id, "result": {"account": null}})
                    );
                    io::stdout().flush()?;
                }
            }
            save_marker(&dir.join("saved"))?;
            return Ok(0);
        }
    }
    if let Ok(ready) = std::env::var("AC_FAKE_IGNORE_EOF") {
        let mut child = ac_core::proc::cmd(std::env::current_exe()?)
            .args(["--source-control-delay-ms", "60000"])
            .spawn()?;
        fs::write(&ready, child.id().to_string())?;
        io::copy(&mut io::stdin().lock(), &mut io::sink())?;
        fs::write(std::path::Path::new(&ready).with_extension("eof"), "")?;
        thread::sleep(std::time::Duration::from_secs(60));
        child.wait()?;
        return Ok(0);
    }
    if args
        .first()
        .is_some_and(|arg| arg == "--source-control-delay-ms")
    {
        thread::sleep(std::time::Duration::from_millis(args[1].parse()?));
        return Ok(0);
    }
    // first, so that a helper's run (`--output-format json`) reports it too
    if let Ok(path) = std::env::var("AC_FAKE_ENV_JSON") {
        write_env_json(&path)?;
    }
    if args
        .windows(2)
        .any(|pair| pair == ["--output-format", "json"])
    {
        let mut prompt = String::new();
        io::stdin().read_to_string(&mut prompt)?;
        fs::write("source-control-prompt.txt", prompt)?;
        fs::write(
            "source-control-env.txt",
            std::env::var("CLAUDE_CONFIG_DIR").unwrap_or_default(),
        )?;
        fs::write(
            "source-control-args.json",
            serde_json::to_vec(&std::env::args().skip(1).collect::<Vec<_>>())?,
        )?;
        // S-SE-12: per-worktree delay, isolated from parallel chat tests.
        if let Ok(delay) = fs::read_to_string("source-control-sleep-ms.txt") {
            // Inherit the output pipes so the timeout must end the whole tree,
            // otherwise runtime shutdown waits for this descendant's EOF.
            ac_core::proc::cmd(std::env::current_exe()?)
                .args(["--source-control-delay-ms", delay.trim()])
                .spawn()?
                .wait()?;
        }
        print!("{}", fs::read_to_string("source-control-response.json")?);
        return Ok(0);
    }
    // which login folder the app pointed this agent at (S-AC-8)
    if let Ok(path) = std::env::var("AC_FAKE_ENV_LOG") {
        let folder = std::env::var("CLAUDE_CONFIG_DIR").or_else(|_| std::env::var("CODEX_HOME"));
        fs::write(path, folder.unwrap_or_default())?;
    }
    if let Ok(path) = std::env::var("AC_FAKE_ARGS_LOG") {
        // write then rename: a test polling for the file never reads it half-written
        let partial = format!("{path}.partial");
        fs::write(
            &partial,
            serde_json::to_vec(&std::env::args().skip(1).collect::<Vec<_>>())?,
        )?;
        fs::rename(partial, path)?;
    }
    // A test-controlled agent that does not read stdin until explicitly released.
    if let Ok(path) = std::env::var("AC_FAKE_STDIN_GATE") {
        let path = std::path::PathBuf::from(path);
        fs::write(&path, b"ready")?;
        while !path.with_extension("release").exists() {
            thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    let fixture = fs::read_to_string(std::env::var("AC_FAKE_FIXTURE")?)?;
    let log = std::env::var("AC_FAKE_LOG")
        .ok()
        .map(|path| OpenOptions::new().create(true).append(true).open(path))
        .transpose()?;
    // AC_FAKE_HANG_AFTER=n (M21-T05a): after n printed lines the agent writes nothing more and reads nothing more, as a
    // CLI that hangs: what the app writes then stays in the pipe.
    let hang_after = std::env::var("AC_FAKE_HANG_AFTER")
        .ok()
        .and_then(|n| n.parse::<usize>().ok());
    let hung = Arc::new(AtomicBool::new(false));
    let reader_hung = hung.clone();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut log = log;
        for line in io::stdin().lock().lines() {
            if reader_hung.load(Ordering::Acquire) {
                loop {
                    thread::park();
                }
            }
            let Ok(line) = line else {
                break;
            };
            if let Some(log) = &mut log {
                if writeln!(log, "{line}").and_then(|_| log.flush()).is_err() {
                    break;
                }
            }
            if let Ok(value) = serde_json::from_str::<Value>(&line) {
                if tx.send(value).is_err() {
                    break;
                }
            }
        }
    });
    let crash_after = std::env::var("AC_FAKE_CRASH_AFTER")
        .ok()
        .and_then(|n| n.parse::<usize>().ok());
    let mut printed = 0;
    let mut initial_user_seen = false;
    let mut stdout = io::stdout().lock();
    if crash_after == Some(0) {
        return Ok(3);
    }
    // Soak runs (tools/e2e-soak.mjs): a pause before each line the agent writes, and with AC_FAKE_LOOP the turn (from
    // the first user line on) plays again for every further message, until stdin closes.
    let pace = std::env::var("AC_FAKE_PACE_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .map(std::time::Duration::from_millis);
    let rows = fixture
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<Vec<Value>, _>>()?;
    let turn = rows
        .iter()
        .position(|row| row["_dir"] == "host->cli" && row["msg"]["type"] == "user")
        .unwrap_or(0);
    let mut from = 0;
    let mut replay: u64 = 0;
    let stamp = std::env::var("AC_FAKE_STAMP").is_ok_and(|value| value == "1");
    loop {
        for row in &rows[from..] {
            match row["_dir"].as_str() {
                Some("cli->host") => {
                    if let Some(pace) = pace {
                        thread::sleep(pace);
                    }
                    if stamp {
                        let mut message = row["msg"].clone();
                        stamp_text(
                            &mut message,
                            std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)?
                                .as_millis(),
                            printed,
                        );
                        stamp_tool_ids(&mut message, replay);
                        writeln!(stdout, "{message}")?;
                    } else {
                        writeln!(stdout, "{}", row["msg"])?;
                    }
                    stdout.flush()?;
                    printed += 1;
                    if crash_after == Some(printed) {
                        return Ok(3);
                    }
                    if hang_after == Some(printed) {
                        hung.store(true, Ordering::Release);
                        loop {
                            thread::park();
                        }
                    }
                }
                Some("host->cli") => {
                    // A queued send does not supply the recording's injected mid-turn
                    // user line. Skip those rows (M4-T06 NOTE); stdin is still logged.
                    if row["msg"]["type"] == "user" {
                        if initial_user_seen {
                            continue;
                        }
                        initial_user_seen = true;
                    }
                    loop {
                        let value = rx.recv()?;
                        if matches(&row["msg"], &value) {
                            break;
                        }
                    }
                }
                _ => {}
            }
        }
        if std::env::var_os("AC_FAKE_LOOP").is_none() {
            break;
        }
        from = turn;
        initial_user_seen = false;
        replay += 1;
    }
    Ok(0)
}

fn main() {
    let code = match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("fake-agent: {e}");
            1
        }
    };
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::{matches, stamp_text, stamp_tool_ids};
    use serde_json::json;

    // Freeze measurements retain the text and identify each native write; this does not assert the speed budget.
    #[test]
    fn stamp_carries_wall_clock_and_preserves_unicode_text() {
        let mut message = json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Xin chào"}}});
        stamp_text(&mut message, 1795700000123, 7);
        assert_eq!(
            message["event"]["delta"]["text"],
            "m21t1795700000123x7 Xin chào"
        );
    }

    #[test]
    fn stamp_leaves_tool_and_control_messages_unchanged() {
        let mut message = json!({"type":"control_request","request":{"subtype":"can_use_tool"}});
        let original = message.clone();
        stamp_text(&mut message, 123, 1);
        assert_eq!(message, original);
    }

    // S-RS-11: the freeze load replays one recorded turn for every message of a chat. A real agent never repeats a tool id
    // across turns (Claude's `toolu_…`, Codex's uuids), and a repeated one makes the window group the whole transcript again
    // at every event (PERF.md, "M24 profile"). Only this file and tools/e2e-soak.mjs read AC_FAKE_STAMP.
    #[test]
    fn stamp_gives_every_replay_its_own_tool_ids() {
        let call = json!({"type":"assistant","message":{"content":[{"type":"text","text":"x"},{"type":"tool_use","id":"freeze-tool-3","name":"Write","input":{}}]}});
        let (mut first, mut second) = (call.clone(), call);
        stamp_tool_ids(&mut first, 0);
        stamp_tool_ids(&mut second, 1);
        assert_eq!(first["message"]["content"][1]["id"], "freeze-tool-3-r0");
        assert_eq!(second["message"]["content"][1]["id"], "freeze-tool-3-r1");
        assert_eq!(first["message"]["content"][0]["text"], "x");
    }

    // S-RS-11: a result still names the call it answers, in `content` and in `tool_result_meta`.
    #[test]
    fn stamp_keeps_a_result_paired_with_its_call() {
        let mut call = json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":"freeze-tool-3","name":"Write","input":{}}]}});
        let mut result = json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"freeze-tool-3","content":"ok"}]},"tool_result_meta":[{"id":"freeze-tool-3","permission_decision":{"decision":"accept"}}]});
        stamp_tool_ids(&mut call, 5);
        stamp_tool_ids(&mut result, 5);
        assert_eq!(
            call["message"]["content"][0]["id"],
            result["message"]["content"][0]["tool_use_id"]
        );
        assert_eq!(result["tool_result_meta"][0]["id"], "freeze-tool-3-r5");
        assert_eq!(
            result["tool_result_meta"][0]["permission_decision"]["decision"],
            "accept"
        );
    }

    // S-RS-11: a call changes its id and nothing else; anything that is not a tool call or its result is written exactly as
    // recorded (no key is added).
    #[test]
    fn stamp_tool_ids_changes_the_ids_and_nothing_else() {
        let mut message = json!({"type":"assistant","message":{"content":[{"type":"text","text":"x"},{"type":"tool_use","id":"freeze-tool-3","name":"Write","input":{"file_path":"a"}}]}});
        let mut expected = message.clone();
        expected["message"]["content"][1]["id"] = json!("freeze-tool-3-r2");
        stamp_tool_ids(&mut message, 2);
        assert_eq!(message, expected);
        for original in [
            json!({"type":"control_request","request":{"subtype":"can_use_tool","tool_use_id":"freeze-tool-3"}}),
            json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"hi"}}}),
            json!({"type":"result","subtype":"success"}),
        ] {
            let mut message = original.clone();
            stamp_tool_ids(&mut message, 2);
            assert_eq!(message, original);
        }
    }

    // S-CX-1: the new context request must not release a replay's interrupt gate.
    #[test]
    fn control_requests_match_the_recorded_subtype() {
        let interrupt = json!({"type":"control_request","request":{"subtype":"interrupt"}});
        let context = json!({"type":"control_request","request":{"subtype":"get_context_usage"}});
        assert!(!matches(&interrupt, &context));
        assert!(matches(&interrupt, &interrupt));
    }
}
