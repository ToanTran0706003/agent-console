use std::{
    fs::{self, OpenOptions},
    io::{self, BufRead, Read, Write},
    sync::mpsc,
    thread,
};

use serde_json::Value;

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

fn run() -> Result<i32, Box<dyn std::error::Error>> {
    // S-SE-12: chat also uses -p, but its output format is stream-json.
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args
        .windows(2)
        .any(|pair| pair == ["--output-format", "json"])
    {
        let mut prompt = String::new();
        io::stdin().read_to_string(&mut prompt)?;
        fs::write("source-control-prompt.txt", prompt)?;
        fs::write(
            "source-control-args.json",
            serde_json::to_vec(&std::env::args().skip(1).collect::<Vec<_>>())?,
        )?;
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
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut log = log;
        for line in io::stdin().lock().lines() {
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
    for row in fixture.lines() {
        let row: Value = serde_json::from_str(row)?;
        match row["_dir"].as_str() {
            Some("cli->host") => {
                writeln!(stdout, "{}", row["msg"])?;
                stdout.flush()?;
                printed += 1;
                if crash_after == Some(printed) {
                    return Ok(3);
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
    use super::matches;
    use serde_json::json;

    // S-CX-1: the new context request must not release a replay's interrupt gate.
    #[test]
    fn control_requests_match_the_recorded_subtype() {
        let interrupt = json!({"type":"control_request","request":{"subtype":"interrupt"}});
        let context = json!({"type":"control_request","request":{"subtype":"get_context_usage"}});
        assert!(!matches(&interrupt, &context));
        assert!(matches(&interrupt, &interrupt));
    }
}
