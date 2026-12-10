//! Promises kept by reading the shipped source (SPEC §25): what the app may do on the network (S-HD-2), how it starts
//! processes and makes links (S-HD-3). Test code is left out: whole test-only files, and every item under `#[cfg(test)]`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Files compiled only for tests (`#[cfg(test)]` / `feature = "testing"` modules, the fake agent binary).
const TEST_ONLY_FILES: &[&str] = &[
    "crates/ac-core/src/testing.rs",
    "crates/ac-core/src/pgclient/test_cluster.rs",
    "crates/ac-core/src/background/tests.rs",
    "crates/ac-core/src/bin/fake_agent.rs",
];

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// `(path relative to the repo with /, line number, line)` of every shipped line of Rust.
fn shipped_lines() -> Vec<(String, usize, String)> {
    let root = repo();
    let mut files = Vec::new();
    rust_files(&root.join("crates/ac-core/src"), &mut files);
    rust_files(&root.join("src-tauri/src"), &mut files);
    let mut out = Vec::new();
    for file in files {
        let rel = file
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if TEST_ONLY_FILES.contains(&rel.as_str()) {
            continue;
        }
        let text = fs::read_to_string(&file).unwrap();
        for (n, line) in without_test_items(&text) {
            out.push((rel.clone(), n, line));
        }
    }
    out
}

/// Drops each item that follows a `#[cfg(test)]` attribute: up to its `;`, or to the brace that closes it.
/// ponytail: braces are counted without parsing strings; good enough for this code base, a parser if it ever misleads.
fn without_test_items(text: &str) -> Vec<(usize, String)> {
    let mut kept = Vec::new();
    let mut skipping = false;
    let mut depth = 0i32;
    let mut opened = false;
    for (i, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        if !skipping && trimmed.starts_with("#[cfg(test)]") {
            skipping = true;
            depth = 0;
            opened = false;
            continue;
        }
        if skipping {
            if !opened && trimmed.starts_with("#[") {
                continue;
            }
            for c in line.chars() {
                match c {
                    '{' => {
                        depth += 1;
                        opened = true;
                    }
                    '}' => depth -= 1,
                    _ => {}
                }
            }
            if (opened && depth <= 0) || (!opened && trimmed.ends_with(';')) {
                skipping = false;
            }
            continue;
        }
        kept.push((i + 1, line.to_string()));
    }
    kept
}

/// Every shipped `(file, pattern)` that matches one of `patterns`.
fn uses(patterns: &[&'static str]) -> BTreeSet<(String, &'static str)> {
    let mut found = BTreeSet::new();
    for (file, _, line) in shipped_lines() {
        let code = line.split("//").next().unwrap_or("");
        for p in patterns {
            if code.contains(p) {
                found.insert((file.clone(), *p));
            }
        }
    }
    found
}

const NETWORK: &[&str] = &[
    "TcpStream::connect",
    "TcpListener::bind",
    "UdpSocket::bind",
    ".connect(",
    "tokio::net::",
    "reqwest",
    "ureq",
    "hyper::",
];

/// Where the shipped code may open a socket, and why (S-HD-2).
const NETWORK_ALLOWED: &[(&str, &str, &str)] = &[
    (
        "crates/ac-core/src/team/http.rs",
        "TcpListener::bind",
        "the agents' tool server, bound to 127.0.0.1",
    ),
    (
        "crates/ac-core/src/hosts/ports.rs",
        "TcpListener::bind",
        "picks a free 127.0.0.1 port for an SSH forward",
    ),
    (
        "crates/ac-core/src/monitor/info.rs",
        "UdpSocket::bind",
        "route lookup for the primary IP; sends no packet",
    ),
    (
        "crates/ac-core/src/monitor/info.rs",
        ".connect(",
        "UDP connect only selects a route; sends no packet",
    ),
    (
        "crates/ac-core/src/pgclient/connect.rs",
        ".connect(",
        "the PostgreSQL server the user added",
    ),
];

// S-HD-2
#[test]
fn network_apis_are_allow_listed() {
    let found = uses(NETWORK);
    let allowed: BTreeSet<(String, &str)> = NETWORK_ALLOWED
        .iter()
        .map(|(file, p, _)| (file.to_string(), *p))
        .collect();
    let unexpected: Vec<_> = found.difference(&allowed).collect();
    assert!(
        unexpected.is_empty(),
        "network use not on the allow-list of S-HD-2 (add it with a reason only if it is loopback, a user's host, or sends nothing): {unexpected:?}"
    );
    let stale: Vec<_> = allowed.difference(&found).collect();
    assert!(
        stale.is_empty(),
        "allow-list entries no longer used, remove them: {stale:?}"
    );
}

// S-HD-2
#[test]
fn test_items_are_left_out() {
    let text = "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn b() { TcpStream::connect(x) }\n}\nfn c() {}\n";
    let kept: Vec<_> = without_test_items(text)
        .into_iter()
        .map(|(_, l)| l)
        .collect();
    assert_eq!(kept, ["fn a() {}", "fn c() {}"]);
    let one = "#[cfg(test)]\nuse std::net::TcpStream;\nfn d() {}\n";
    let kept: Vec<_> = without_test_items(one)
        .into_iter()
        .map(|(_, l)| l)
        .collect();
    assert_eq!(kept, ["fn d() {}"]);
}

/// Every shipped `(file:line)` whose code (comments cut) satisfies `hit`.
fn lines_where(hit: impl Fn(&str) -> bool) -> Vec<String> {
    shipped_lines()
        .into_iter()
        .filter(|(_, _, line)| hit(line.split("//").next().unwrap_or("")))
        .map(|(file, n, _)| format!("{file}:{n}"))
        .collect()
}

// S-HD-3
#[test]
fn process_starts_use_the_helper() {
    let commands = lines_where(|code| code.contains("Command::new("));
    assert!(
        commands
            .iter()
            .all(|at| at.starts_with("crates/ac-core/src/proc.rs:")),
        "start processes through proc::cmd, which hides the console window: {commands:?}"
    );
    assert_eq!(
        commands.len(),
        1,
        "proc::cmd is the one constructor: {commands:?}"
    );
    let ptys = lines_where(|code| code.contains("CommandBuilder::new("));
    assert!(
        !ptys.is_empty()
            && ptys
                .iter()
                .all(|at| at.starts_with("crates/ac-core/src/pty.rs:")),
        "terminals start only in pty.rs (ConPTY has no window of its own): {ptys:?}"
    );
}

// S-HD-3
#[test]
fn helper_sets_create_no_window() {
    let text = fs::read_to_string(repo().join("crates/ac-core/src/proc.rs")).unwrap();
    assert!(text.contains("const CREATE_NO_WINDOW: u32 = 0x0800_0000;"));
    let body = &text[text.find("pub fn cmd(").expect("proc::cmd")..];
    let body = &body[..body.find("\n}\n").unwrap()];
    assert!(
        body.contains("Command::new(program)")
            && body.contains("c.creation_flags(CREATE_NO_WINDOW);"),
        "{body}"
    );
}

// S-HD-3
#[test]
fn no_symbolic_links() {
    let made = lines_where(|code| {
        [
            "fs::symlink_file(",
            "fs::symlink_dir(",
            "fs::symlink(",
            "CreateSymbolicLink",
        ]
        .iter()
        .any(|p| code.contains(p))
            || (code.contains("mklink") && !code.contains("/J"))
    });
    assert!(
        made.is_empty(),
        "a symbolic link needs Developer Mode or an administrator; use a junction (mklink /J): {made:?}"
    );
}

// S-AC-14: the only sign-in is `LoginService::account_login`, which chooses its own folder. No command takes a folder to
// sign in to (`login_open` took any folder, or the CLI's own default for none) or registers one to sign in to later
// (`account_add` took any existing folder, `~/.claude` too).
#[test]
fn no_command_signs_in_a_folder_the_caller_names() {
    let found = lines_where(|code| {
        [
            "login_open",
            "fn account_add(",
            "accounts::account_add,",
            "login.open(",
        ]
        .iter()
        .any(|p| code.contains(p))
    });
    assert!(
        found.is_empty(),
        "a command signs in to a folder its caller names: {found:?}"
    );
    let login = fs::read_to_string(repo().join("crates/ac-core/src/login.rs")).unwrap();
    let shipped: Vec<_> = without_test_items(&login)
        .into_iter()
        .filter(|(_, line)| {
            let code = line.split("//").next().unwrap_or("");
            code.contains("fn open(") || code.contains("fn open_command(")
        })
        .map(|(n, _)| format!("crates/ac-core/src/login.rs:{n}"))
        .collect();
    assert!(
        shipped.is_empty(),
        "LoginService::open signs in to the folder its caller names: {shipped:?}"
    );
}

// S-AC-2: every shipped file that starts a `claude` or `codex` process is in the account matrix
// (`crates/ac-core/tests/account_matrix.rs`, `SPAWN_PATHS`), so a new spawn path cannot skip the one account environment.
#[test]
fn every_cli_spawn_is_in_the_account_matrix() {
    let spawning: BTreeSet<String> = shipped_lines()
        .into_iter()
        .filter(|(_, _, line)| {
            let code = line.split("//").next().unwrap_or("");
            [
                "find_cli(",
                "pty_program(",
                "LineProcess::spawn(",
                "LineProcess::spawn_removing_env(",
                "LineProcess::spawn_with_tail(",
            ]
            .iter()
            .any(|p| code.contains(p))
                && !code.contains("fn find_cli(")
        })
        .map(|(file, _, _)| file)
        .collect();
    let matrix = fs::read_to_string(repo().join("crates/ac-core/tests/account_matrix.rs"))
        .expect("the account matrix (crates/ac-core/tests/account_matrix.rs)");
    let block = &matrix[matrix
        .find("const SPAWN_PATHS")
        .expect("the matrix's list of spawn paths, `SPAWN_PATHS`")..];
    let block = &block[..block.find("\n];").expect("the end of `SPAWN_PATHS`")];
    let listed: BTreeSet<String> = regex::Regex::new(r#""(crates/[^"]+\.rs)""#)
        .unwrap()
        .captures_iter(block)
        .map(|found| found[1].to_owned())
        .collect();
    assert_eq!(
        spawning, listed,
        "the files that start a CLI (left) and the account matrix's spawn paths (right) differ: add the new path to the \
         matrix, with the rows that start it"
    );
}

// S-AC-14: System default's login folders are found in one place, `AccountService::primary_dir` (`accounts.rs`), which a
// testing build answers only for a folder the test named. No other shipped file reads the home folder (`USERPROFILE`,
// `HOME`, a `home_dir()`) and names `.claude`, `.claude.json` or `.codex`, so no other code can reach the real ones; the
// two that need System default's folder ask `primary_dir`.
#[test]
fn home_folders_resolve_in_one_place() {
    const ONE_PLACE: &str = "crates/ac-core/src/accounts.rs";
    let reads_home =
        regex::Regex::new(r#"var(_os)?\(\s*"(USERPROFILE|HOME)"\s*\)|home_dir\("#).unwrap();
    // a string that names one of the folders: ".codex", "~/.claude", ".claude.json"
    let names_folder = regex::Regex::new(r#""[^"]*\.(claude|codex)\b[^"]*""#).unwrap();
    let (mut reading, mut naming) = (BTreeSet::new(), BTreeSet::new());
    for (file, _, line) in shipped_lines() {
        let code = line.split("//").next().unwrap_or("");
        if reads_home.is_match(code) {
            reading.insert(file.clone());
        }
        if names_folder.is_match(code) {
            naming.insert(file);
        }
    }
    assert!(
        reading.contains(ONE_PLACE) && naming.contains(ONE_PLACE),
        "the guard must find the one place: {reading:?} {naming:?}"
    );
    let elsewhere: Vec<_> = reading
        .intersection(&naming)
        .filter(|file| *file != ONE_PLACE)
        .collect();
    assert!(
        elsewhere.is_empty(),
        "these files find a CLI folder from the home folder themselves; ask AccountService::primary_dir: {elsewhere:?}"
    );
    for file in [
        "crates/ac-core/src/team/mod.rs",
        "crates/ac-core/src/usage_analytics.rs",
    ] {
        assert!(
            shipped_lines()
                .iter()
                .any(|(f, _, line)| f == file && line.contains("primary_dir(")),
            "{file} finds System default's folder through primary_dir"
        );
    }
}

// S-AC-8: there is no per-session account. Nothing moves one session to another account: no core operation, no
// `SessionService::set_account`, no command.
#[test]
fn no_per_session_account_remains() {
    let found = lines_where(|code| {
        [
            "switch_session_account",
            "set_account(",
            "session_set_account",
        ]
        .iter()
        .any(|p| code.contains(p))
    });
    assert!(
        found.is_empty(),
        "a session can still be moved to another account: {found:?}"
    );
}

// S-VI-8
#[test]
fn notice_keys_are_translated() {
    let literal = regex::Regex::new(r#""(notice\.[a-z0-9_.]+)(?:"|\|)"#).unwrap();
    let translation =
        regex::Regex::new(r#"(?m)^\s*"(notice\.[a-z0-9_.]+)":\s*"([^"\r\n]+)""#).unwrap();
    let keys: BTreeSet<String> = shipped_lines()
        .iter()
        .flat_map(|(_, _, line)| {
            let code = line.split("//").next().unwrap_or("");
            literal
                .captures_iter(code)
                .map(|capture| capture[1].to_owned())
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        !keys.is_empty(),
        "the guard must find the shipped notice keys"
    );
    let root = repo().join("ui/src/i18n");
    let mut missing = Vec::new();
    for language in ["vi", "en"] {
        let mut dictionaries = fs::read_to_string(root.join(format!("{language}.ts"))).unwrap();
        for entry in fs::read_dir(root.join("settings")).unwrap() {
            let path = entry.unwrap().path();
            if path.to_string_lossy().ends_with(&format!(".{language}.ts")) {
                dictionaries.push_str(&fs::read_to_string(path).unwrap());
            }
        }
        let translated: BTreeSet<_> = translation
            .captures_iter(&dictionaries)
            .filter(|capture| !capture[2].trim().is_empty() && capture[2] != capture[1])
            .map(|capture| capture[1].to_owned())
            .collect();
        for key in keys.difference(&translated) {
            missing.push(format!("{language}: {key}"));
        }
    }
    assert!(missing.is_empty(), "untranslated notices: {missing:?}");
}

// S-VI-14
#[test]
fn old_app_name_is_gone() {
    let root = repo();
    let mut old: BTreeSet<String> = uses(&["Agent Console"])
        .into_iter()
        .map(|(file, _)| file)
        .collect();
    let mut directories = vec![root.join("ui/src")];
    while let Some(directory) = directories.pop() {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                directories.push(path);
            } else if path.extension().is_some_and(|extension| {
                matches!(
                    extension.to_str(),
                    Some(
                        "ts" | "tsx"
                            | "js"
                            | "jsx"
                            | "mts"
                            | "mjs"
                            | "css"
                            | "html"
                            | "json"
                            | "svg"
                    )
                )
            }) && !path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .contains(".test.")
                && fs::read_to_string(&path).unwrap().contains("Agent Console")
            {
                old.insert(path.strip_prefix(&root).unwrap().display().to_string());
            }
        }
    }
    for file in ["src-tauri/tauri.conf.json", "ui/index.html"] {
        if fs::read_to_string(root.join(file))
            .unwrap()
            .contains("Agent Console")
        {
            old.insert(file.to_owned());
        }
    }
    let config: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join("src-tauri/tauri.conf.json")).unwrap())
            .unwrap();
    assert_eq!(config["identifier"], "com.agentconsole.app");
    assert!(old.is_empty(), "old product name in shipped code: {old:?}");
}
