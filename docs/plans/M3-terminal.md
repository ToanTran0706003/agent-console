# M3 — Terminal Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Terminal-mode sessions run `claude`, `codex` or a shell in a real PTY inside their worktree. Their state follows output activity, a BEL marks them unread, and process exit is recorded. The Terminal tab shows a full xterm.js terminal for every session: for chat-mode sessions it is a plain shell in the worktree.

**Architecture:**
- `PtyManager` (`crates/ac-core/src/pty.rs`) owns ConPTY processes keyed by string. For each key it keeps:
  - a 256 KiB output backlog;
  - one replaceable subscriber.
- `TerminalRuntime` implements `SessionRuntime`. It reports state back through a `RuntimeReporter`, which `SessionService` implements. Two pure pieces make it testable without a PTY:
  - `ActivityTracker` turns output timing into Busy / Idle / Bell;
  - `terminal_command` picks the program to run.
- `RuntimeRouter` (core) dispatches on `session.mode`: terminal → `TerminalRuntime`, chat → `NoopRuntime` until M4.
- The UI attaches with `pty_open(session_id, cols, rows, Channel)`. That command attaches to a live PTY, or spawns one when none is running, so the same call is also "Restart".

**Tech Stack:** `portable-pty`, tokio, Tauri `ipc::Channel`, `@xterm/xterm` + `@xterm/addon-fit`, Vitest.

**Spec:** `docs/product/SPEC.md` §7 (S-TM-1..3) and S-SB-6 (state on cards). `docs/architecture/PROTOCOLS.md` §3. `docs/architecture/ARCHITECTURE.md` §4.0, §4.1, §6.1 (`pty_open`, `pty_write`, `pty_resize`) and §8 rules 3–5.

## Global Constraints

- `ac-core` does not depend on tauri. The Channel lives only in `src-tauri/src/commands/pty.rs`, which wraps it in a closure.
- Processes:
  - spawn with cwd = `session.cwd`;
  - env always includes `TERM=xterm-256color`; M4 adds the account env through the same `PtySpec.env`;
  - on Windows, use `CREATE_NO_WINDOW`; ConPTY via `portable-pty` already avoids a console window;
  - kill the whole process tree on `kill` and on app exit (rule 5).
- Commands (PROTOCOLS §3):
  - Claude: `claude`, plus `--resume <agent_ref>` when waking a session that has one.
  - Codex: `codex`.
  - Blank: `pwsh.exe` when it is on PATH, otherwise `powershell.exe`.
  - `settings.claude_path` / `settings.codex_path`, when set, replace the program name.
- State from activity:
  - output within the last **2 s** → Working;
  - 2 s of silence → WaitingInput;
  - byte `0x07` → unread;
  - NeedsPermission is never inferred.
- PTY keys: terminal-mode session → `<session_id>`; the shell on a chat-mode session's Terminal tab → `<session_id>:shell`. One helper decides this (`terminal_key`).
- Output reaches the UI as UTF-8 strings. Never split a multi-byte character across two chunks (Vietnamese output).
- xterm options: scrollback 10 000, copy on select, Ctrl+V paste, fit on resize (S-TM-1).
- Run `npm run check` before every commit. One commit per task: `feat(M3-Tnn): …`.

### Design decision on the PTY API

This replaces the `on_data` argument suggested earlier.
- `open(key, spec, hooks)` spawns the process, with `PtyHooks { on_bytes, on_exit }` for the runtime.
- `subscribe(key, on_data) -> backlog` attaches the UI.

The split exists because a terminal-mode session starts at create time, before any UI is listening, and its first output must not be lost.

### Amendments to shared docs

Apply them in the task named, editing ARCHITECTURE in the same commit.

1. **M3-T02:** add `RuntimeReporter` to ARCHITECTURE §4.0:
   `pub trait RuntimeReporter: Send + Sync { fn report(&self, session_id: &str, input: StateInput); fn bell(&self, session_id: &str); fn exited(&self, session_id: &str, code: Option<i32>); }`
   `SessionService` implements it: `exited` appends `AgentEvent::Exited { code }`, then applies `ProcessExited`.
2. **M3-T02:** `RuntimeRouter` lives in `crates/ac-core/src/sessions/router.rs`, not in `src-tauri`, because `Core::open` builds it. `Core` gains `pub pty: Arc<PtyManager>` and `pub terminal: Arc<TerminalRuntime>`.
3. **M3-T03:** `pty_open` attaches when a PTY is running and spawns otherwise. There is no separate restart command.

## Review Focus

Most likely first.

1. **A multi-byte UTF-8 character split across two reads** (Vietnamese `đ`, `ữ`, emoji) must arrive intact, never as `�`. Test: `utf8_stream_joins_split_char` (M3-T01).
2. **The UI attaching after the process has already printed** (a terminal session started at create time) must see that earlier output. Test: `subscribe_returns_backlog` (M3-T01).
3. **Output that keeps streaming for minutes** (a long build) must keep the session Working, not flicker to WaitingInput every 2 s. Busy is reported once per busy period, Idle once per silence. Tests: `tracker_reports_transitions_once` (M3-T02) and `tracker_idle_after_two_seconds` (M3-T02).
4. **A program that exits immediately** (e.g. `claude` not installed) must leave the session in Error with the exit code shown, not stuck in Starting. The Terminal tab offers Restart. Tests: `missing_program_reports_error` (M3-T02) and `exited_banner_and_restart` (M3-T04).
5. **A chat-mode session's Terminal tab** must open a plain shell, never a second agent, and must not change the session's state. Test: `chat_session_terminal_tab_is_a_shell_and_keeps_state` (M3-T03).

---

### Task M3-T01: `PtyManager` (open, write, resize, kill, stream)

**Files:**
- Create: `crates/ac-core/src/pty.rs`
- Modify: `crates/ac-core/Cargo.toml` (add `portable-pty`), `crates/ac-core/src/lib.rs` (`pub mod pty;`)
- Test: unit tests in `pty.rs` for the pure parts; `crates/ac-core/tests/pty.rs` for real processes (Windows)

**Interfaces:**
- Consumes: nothing from earlier milestones.
- Produces:
  - `pub struct PtySpec { pub program: String, pub args: Vec<String>, pub cwd: PathBuf, pub env: Vec<(String, String)>, pub cols: u16, pub rows: u16 }`
  - `pub struct PtyHooks { pub on_bytes: Box<dyn Fn(&[u8]) + Send>, pub on_exit: Box<dyn FnOnce(Option<i32>) + Send> }` with `PtyHooks::none()`.
  - `PtyManager`:
    - `pub fn new() -> Arc<PtyManager>`
    - `pub fn open(&self, key: &str, spec: PtySpec, hooks: PtyHooks) -> Result<()>`. Errors when the key is already alive. Spawns a reader thread: bytes → `on_bytes` → `Utf8Stream` → backlog + subscriber. On EOF it waits for the child, then calls `on_exit(code)`.
    - `pub fn subscribe(&self, key: &str, on_data: Box<dyn Fn(String) + Send>) -> Result<String>`. Returns the backlog and replaces any previous subscriber.
    - `pub fn write(&self, key: &str, data: &str) -> Result<()>`
    - `pub fn resize(&self, key: &str, cols: u16, rows: u16) -> Result<()>`
    - `pub fn kill(&self, key: &str) -> Result<()>`. Kills the process tree; `on_exit` still fires once.
    - `pub fn is_alive(&self, key: &str) -> bool`
    - `pub fn kill_all(&self)`
  - Pure helpers:
    - `pub struct Utf8Stream { pending: Vec<u8> }` with `push(&mut self, bytes: &[u8]) -> String`. Emits the complete UTF-8 prefix; carries up to 3 trailing bytes over to the next push; invalid sequences become `U+FFFD`.
    - `pub struct Backlog { cap: usize, buf: String }` with `push(&mut self, s: &str)` (drops from the front at a char boundary to stay ≤ `cap`) and `snapshot(&self) -> String`. `BACKLOG_CAP = 256 * 1024`.

- [x] **Step 1: Write the failing tests**

```rust
// unit (pty.rs)
#[test] fn utf8_stream_joins_split_char() {
    let mut u = Utf8Stream::default(); let b = "xđy".as_bytes(); // đ = C4 91
    assert_eq!(u.push(&b[..2]), "x"); assert_eq!(u.push(&b[2..]), "đy");
}
#[test] fn utf8_stream_replaces_invalid() { let mut u = Utf8Stream::default(); assert_eq!(u.push(&[0x61, 0xff, 0x62]), "a\u{fffd}b"); }
#[test] fn backlog_caps_at_char_boundary() {
    let mut b = Backlog::new(10); b.push("đđđđđđ"); // 12 bytes
    let s = b.snapshot(); assert!(s.len() <= 10 && s.chars().all(|c| c == 'đ'));
}
// integration (tests/pty.rs) — helper: collect(m, key) subscribes into Arc<Mutex<String>>
#[test] fn runs_command_and_reports_exit() {
    let m = PtyManager::new(); let (tx, rx) = std::sync::mpsc::channel();
    m.open("k", PtySpec { program: "cmd.exe".into(), args: vec!["/c".into(), "echo hello".into()], cwd: std::env::temp_dir(), env: vec![], cols: 80, rows: 24 },
        PtyHooks { on_bytes: Box::new(|_| {}), on_exit: Box::new(move |c| { tx.send(c).unwrap(); }) }).unwrap();
    assert_eq!(rx.recv_timeout(Duration::from_secs(10)).unwrap(), Some(0));
    assert!(m.subscribe("k", Box::new(|_| {})).unwrap().contains("hello")); // subscribe_returns_backlog
    assert!(!m.is_alive("k"));
}
#[test] fn write_reaches_the_process() {
    let m = PtyManager::new(); let out = collect_after_open(&m, "w", "powershell.exe",
        &["-NoProfile", "-Command", "$l = [Console]::ReadLine(); Write-Output \"got:$l\""]);
    m.write("w", "abc\r\n").unwrap();
    wait_until(Duration::from_secs(10), || out.lock().unwrap().contains("got:abc"));
}
#[test] fn kill_fires_on_exit_once_and_open_twice_errors() {
    let m = PtyManager::new(); let n = Arc::new(AtomicUsize::new(0)); let n2 = n.clone();
    let spec = || PtySpec { program: "cmd.exe".into(), args: vec![], cwd: std::env::temp_dir(), env: vec![], cols: 80, rows: 24 };
    m.open("x", spec(), PtyHooks { on_bytes: Box::new(|_| {}), on_exit: Box::new(move |_| { n2.fetch_add(1, SeqCst); }) }).unwrap();
    assert!(m.open("x", spec(), PtyHooks::none()).is_err());
    m.resize("x", 120, 40).unwrap(); m.kill("x").unwrap();
    wait_until(Duration::from_secs(10), || n.load(SeqCst) == 1); assert!(!m.is_alive("x"));
}
```

- [x] **Step 2: Run them and confirm they fail**

Run: `cargo test -p ac-core --all-features pty` and `cargo test -p ac-core --all-features --test pty`
Expected: compile error ``cannot find type `Utf8Stream` ``.

- [x] **Step 3: Implement `pty.rs`**
  - Per-key entry: `{ master, writer, child killer, backlog: Mutex<Backlog>, subscriber: Mutex<Option<Box<dyn Fn(String)+Send>>>, alive: AtomicBool }` in `Mutex<HashMap<String, Arc<Entry>>>`.
  - Reader thread: 8 KiB reads.
  - Tree kill on Windows: `taskkill /T /F /PID <pid>`, spawned with `CREATE_NO_WINDOW`; then `child.kill()` as a fallback.

> DEVIATION: portable-pty 0.9 enables ConPTY's INHERIT_CURSOR, so open sends the initial cursor-position response before a UI subscribes (M3-T04 later keeps the query itself away from viewers: see the bug note there). A second thread polls the original Child every 10 ms, waits for its exit, and closes the master while the reader drains output; otherwise ConPTY can keep EOF pending. Retaining the original Child also avoids WinChildKiller::kill's inverted success check. Public interfaces are unchanged.

- [x] **Step 4: Run the tests and confirm they pass**

Run: `cargo test -p ac-core --all-features pty && cargo test -p ac-core --all-features --test pty`
Expected: 3 + 3 passed.

Verified: 3 pure tests and 4 Windows process tests passed (including a separate subscribe_returns_backlog). Core clippy with -D warnings and workspace fmt check passed. The full offline core suite is blocked only by git_basics::default_branch_prefers_origin_head: Git sh.exe CreateFileMapping fails with Win32 error 5 in this sandbox. project_scan and worktree suites were run separately and passed.

- [x] **Step 5: `npm run check`, then commit**

> DEVIATION: the worker assignment requires offline core Rust checks only and forbids git writes. npm run check and the commit are left to the CEO; ROADMAP.md is untouched. taskkill /T /F reports Access denied in this sandbox, so the passing kill test exercises the child-handle fallback; process-tree termination still needs verification outside the sandbox.

```bash
git add crates/ac-core
git commit -m "feat(M3-T01): PtyManager with UTF-8-safe streaming and backlog"
```

---

### Task M3-T02: `TerminalRuntime` (agent/shell command, activity state, BEL, exit)

**Files:**
- Create: `crates/ac-core/src/sessions/terminal.rs`, `crates/ac-core/src/sessions/router.rs`
- Modify:
  - `crates/ac-core/src/sessions/runtime.rs` (add `RuntimeReporter`)
  - `crates/ac-core/src/sessions/mod.rs` (`impl RuntimeReporter for SessionService`)
  - `crates/ac-core/src/lib.rs`: `Core::open` builds `PtyManager`, `TerminalRuntime` and `RuntimeRouter`, passes the router to `SessionService::new`, then calls `terminal.set_reporter(sessions.clone())`.
  - `docs/architecture/ARCHITECTURE.md` (amendments 1 and 2)
- Test: unit tests in `terminal.rs`; integration `crates/ac-core/tests/terminal_runtime.rs`

**Interfaces:**
- Consumes:
  - `PtyManager`, `PtySpec`, `PtyHooks` (M3-T01)
  - `SessionRuntime`, `StateInput`, `SessionService::{append_event, set_state_input, mark_unread, get}` (M2-T03/T04)
  - `Settings.claude_path`, `Settings.codex_path`
- Produces:
  - `pub trait RuntimeReporter: Send + Sync { fn report(&self, session_id: &str, input: StateInput); fn bell(&self, session_id: &str); fn exited(&self, session_id: &str, code: Option<i32>); }`
  - `pub enum Activity { Busy, Idle, Bell }`
  - `pub struct ActivityTracker` with:
    - `new(idle_after: Duration)`
    - `on_bytes(&mut self, now: Instant, bytes: &[u8]) -> Vec<Activity>`: `Busy` only on the idle→busy edge; `Bell` for each chunk containing `0x07`.
    - `tick(&mut self, now: Instant) -> Option<Activity>`: `Idle` once, when busy and `now - last_bytes >= idle_after`.
    - `pub const IDLE_AFTER: Duration = Duration::from_secs(2);`
  - `pub fn terminal_command(agent: AgentKind, resume_ref: Option<&str>, which: impl Fn(&str) -> bool) -> (String, Vec<String>)`
  - `pub fn terminal_key(session: &Session) -> String` (`id` for terminal mode, `id + ":shell"` for chat mode)
  - `TerminalRuntime`:
    - `pub fn new(pty: Arc<PtyManager>, settings: Arc<SettingsService>) -> Arc<TerminalRuntime>`
    - `pub fn set_reporter(&self, r: Arc<dyn RuntimeReporter>)` (`OnceLock`)
    - `impl SessionRuntime`:
      - `start` spawns `terminal_command(...)` under key `session.id` and reports `Spawned`.
      - `on_bytes` → tracker:
        - `Busy` → `report(UserSent)` (Starting/WaitingInput → Working);
        - `Idle` → `report(Agent(&TurnCompleted{all None}))` (Working → WaitingInput);
        - `Bell` → `bell`.
      - `on_exit` → `exited(code)`.
      - A single ticker thread calls `tick` every 500 ms for all live trackers.
      - `stop` → `pty.kill(id)`; `is_running` → `pty.is_alive(id)`.
    - `pub fn open_shell(&self, session: &Session, cols: u16, rows: u16) -> Result<()>`: chat-mode Terminal tab; key `id:shell`; uses `terminal_command(Blank, …)`; **no hooks**, so the state is never touched.
  - `RuntimeRouter`:
    - `pub fn new(terminal: Arc<dyn SessionRuntime>, chat: Arc<dyn SessionRuntime>) -> RuntimeRouter`
    - `impl SessionRuntime`: dispatches on `session.mode`. `stop` and `is_running` are keyed by id: it tries both runtimes.
  - `impl RuntimeReporter for SessionService`:
    - `report` → `set_state_input`;
    - `bell` → `mark_unread` unless the session is focused;
    - `exited` → `append_event(Exited { code })`, then `set_state_input(ProcessExited { code, terminal: true })`.

- [x] **Step 1: Write the failing tests**

```rust
// unit
#[test] fn terminal_command_per_agent() {
    assert_eq!(terminal_command(AgentKind::Claude, None, |_| true), ("claude".into(), vec![]));
    assert_eq!(terminal_command(AgentKind::Claude, Some("abc"), |_| true), ("claude".into(), vec!["--resume".into(), "abc".into()]));
    assert_eq!(terminal_command(AgentKind::Codex, Some("abc"), |_| true), ("codex".into(), vec![]));
    assert_eq!(terminal_command(AgentKind::Blank, None, |p| p == "pwsh.exe").0, "pwsh.exe");
    assert_eq!(terminal_command(AgentKind::Blank, None, |_| false).0, "powershell.exe");
}
#[test] fn tracker_reports_transitions_once() {
    let t0 = Instant::now(); let mut a = ActivityTracker::new(IDLE_AFTER);
    assert_eq!(a.on_bytes(t0, b"x"), vec![Activity::Busy]);
    for i in 1..20 { assert!(a.on_bytes(t0 + Duration::from_millis(500 * i), b"y").is_empty()); assert_eq!(a.tick(t0 + Duration::from_millis(500 * i)), None); }
}
#[test] fn tracker_idle_after_two_seconds() {
    let t0 = Instant::now(); let mut a = ActivityTracker::new(IDLE_AFTER); a.on_bytes(t0, b"x");
    assert_eq!(a.tick(t0 + Duration::from_millis(1999)), None);
    assert_eq!(a.tick(t0 + Duration::from_secs(2)), Some(Activity::Idle));
    assert_eq!(a.tick(t0 + Duration::from_secs(5)), None);
    assert_eq!(a.on_bytes(t0 + Duration::from_secs(6), b"z"), vec![Activity::Busy]);
}
#[test] fn tracker_bell() { let mut a = ActivityTracker::new(IDLE_AFTER); assert_eq!(a.on_bytes(Instant::now(), b"a\x07"), vec![Activity::Busy, Activity::Bell]); }
#[test] fn terminal_key_by_mode() {
    assert_eq!(terminal_key(&mk_session("s", SessionMode::Terminal)), "s"); assert_eq!(terminal_key(&mk_session("s", SessionMode::Chat)), "s:shell"); }
// integration (tests/terminal_runtime.rs): Core::open on a temp dir + TestRepo project, RecordingSink
#[test] fn blank_terminal_session_runs_and_exits() {
    let (core, _sink, p) = test_core_with_repo();
    let s = core.sessions.create(CreateSessionInput { project_id: p.id, agent: AgentKind::Blank, mode: SessionMode::Terminal, ..Default::default() }).unwrap();
    assert!(core.terminal.is_running(&s.id));
    wait_until(Duration::from_secs(15), || core.sessions.get(&s.id).unwrap().state == SessionState::WaitingInput); // prompt printed, then silence
    core.pty.write(&s.id, "exit\r\n").unwrap();
    wait_until(Duration::from_secs(15), || core.sessions.get(&s.id).unwrap().state == SessionState::Exited);
    let items = core.sessions.open(&s.id).unwrap();
    assert!(items.iter().any(|i| matches!(i.event, AgentEvent::Exited { code: Some(0) })));
}
#[test] fn missing_program_reports_error() {
    let (core, _sink, p) = test_core_with_repo();
    core.settings.set(SettingsPatch { claude_path: Some(Some("definitely-not-a-program-xyz.exe".into())), ..Default::default() }).unwrap();
    let s = core.sessions.create(CreateSessionInput { project_id: p.id, agent: AgentKind::Claude, mode: SessionMode::Terminal, ..Default::default() }).unwrap();
    wait_until(Duration::from_secs(10), || core.sessions.get(&s.id).unwrap().state == SessionState::Error);
}
#[test] fn bell_marks_unread() {
    let (core, _sink, p) = test_core_with_repo();
    let s = core.sessions.create(CreateSessionInput { project_id: p.id, agent: AgentKind::Blank, mode: SessionMode::Terminal, ..Default::default() }).unwrap();
    core.sessions.mark_read(&s.id).unwrap();
    core.pty.write(&s.id, "Write-Host \"`a\"\r\n").unwrap();
    wait_until(Duration::from_secs(10), || core.sessions.get(&s.id).unwrap().unread);
}
```

- [x] **Step 2: Run them and confirm they fail**

Run: `cargo test -p ac-core --all-features sessions::terminal` and `cargo test -p ac-core --all-features --test terminal_runtime`
Expected: compile error ``cannot find type `ActivityTracker` ``.

- [x] **Step 3: Implement** `terminal.rs`, `router.rs`, the reporter impl and the `Core::open` wiring.
  - If spawning fails (e.g. the program is missing), `start` must still end in Error: call `exited(None)`. With `terminal: true` and no code, `next_state` gives Error. Also append an `Error { message }` event with the spawn error.
  - Apply amendments 1 and 2.

- [x] **Step 4: Run the tests and confirm they pass**

Run: `cargo test -p ac-core --all-features sessions::terminal && cargo test -p ac-core --all-features --test terminal_runtime`
Expected: 5 + 3 passed.

- [ ] **Step 5: `npm run check`, then commit**

> DEVIATION (M3-T02 worker): the assignment requires offline Rust checks and forbids git writes, so npm run check, the commit and ROADMAP updates are left to the CEO. Five unit tests and seven terminal integration tests pass (the four extra cases cover reporter focus, both agent-path overrides, the hook-free chat shell and router dispatch). The full core run is blocked only by existing Git clone tests: git_basics::default_branch_prefers_origin_head and project_clone_create::{clone_local_repo, clone_refuses_a_taken_project_name_before_cloning}, all with sh.exe CreateFileMapping / Win32 error 5 in this sandbox. No tests were weakened or skipped.

```bash
git add crates/ac-core docs/architecture/ARCHITECTURE.md
git commit -m "feat(M3-T02): TerminalRuntime with activity state, BEL unread, exit handling"
```

---

### Task M3-T03: `pty_open` (Channel), `pty_write`, `pty_resize` + FakeApi

> DEVIATION (17/11): the counts in Step 4 differ because the files already held cases. `terminal_runtime.rs` ran 7 and now runs 11: the plan's two plus `attach_replays_the_backlog_to_a_later_viewer` and `write_and_resize_use_the_sessions_own_key`. `fake.pty.test.ts` has 4 cases: the plan's one plus the logged arguments, the order of `ptyExit`'s events, and restart after an exit.
> DEVIATION (17/11): `attach` goes a little beyond the four steps. The subscriber and the backlog share one lock, so output that arrives while the backlog is being sent waits for it (the subscribe call alone is atomic, but the backlog is delivered after it returns). A `Conflict` from the start step is ignored: two attaches racing (React's dev double mount) both find the PTY dead and the loser only finds it running. ARCHITECTURE §9 already carries amendment 3 ("`pty_open` attaches to a live PTY, or restarts an exited one"), so that file is untouched.

**Files:**
- Create: `src-tauri/src/commands/pty.rs`, `ui/src/ipc/fake.pty.test.ts`
- Modify:
  - `crates/ac-core/src/sessions/terminal.rs`: add `attach`.
  - `crates/ac-core/src/model.rs`: `PtyChunk { data: String }` with `#[derive(TS)]`.
  - `src-tauri/src/main.rs` (register the commands)
  - `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts`
  - `docs/architecture/ARCHITECTURE.md` (amendment 3)
- Test: `crates/ac-core/tests/terminal_runtime.rs` (add a case), `ui/src/ipc/fake.pty.test.ts`

**Interfaces:**
- Consumes: `TerminalRuntime`, `PtyManager`, `SessionService::get` (M3-T02).
- Produces:
  - Core: `TerminalRuntime::attach(&self, session: &Session, cols: u16, rows: u16, on_data: Box<dyn Fn(String) + Send>) -> Result<()>`:
    1. `key = terminal_key(session)`.
    2. If not alive: terminal mode → `start(session)`; chat mode → `open_shell(session, cols, rows)`.
    3. `resize`.
    4. `subscribe`: the backlog is sent through `on_data` first.
  - Core: `TerminalRuntime::write(&self, session: &Session, data: &str)` and `resize(&self, session: &Session, cols, rows)`, keyed by `terminal_key`.
  - Tauri commands:
    - `pty_open(session_id: String, cols: u16, rows: u16, on_data: tauri::ipc::Channel<PtyChunk>)`: the closure calls `on_data.send(PtyChunk { data })` and ignores send errors once the UI is gone.
    - `pty_write(session_id: String, data: String)`
    - `pty_resize(session_id: String, cols: u16, rows: u16)`
  - `Api`:
    - `ptyOpen(sessionId: string, cols: number, rows: number, onData: (data: string) => void): Promise<void>`. `tauri.ts` creates `new Channel<PtyChunk>()` with `onmessage = c => onData(c.data)`.
    - `ptyWrite(sessionId: string, data: string): Promise<void>`
    - `ptyResize(sessionId: string, cols: number, rows: number): Promise<void>`
  - `FakeApi`: `ptyOpen` stores `onData`, then sends `"fake shell\r\n> "`. `ptyWrite` echoes the data (`\r` → `\r\n> `). `fakeApi.ptyExit(sessionId, code)` emits `session-changed` with state `exited` and `transcript-appended` with `{type:'exited', code}`, for tests.

- [x] **Step 1: Write the failing tests**

```rust
#[test] fn chat_session_terminal_tab_is_a_shell_and_keeps_state() {
    let (core, _sink, p) = test_core_with_repo();
    let s = core.sessions.create(CreateSessionInput { project_id: p.id, agent: AgentKind::Claude, mode: SessionMode::Chat, ..Default::default() }).unwrap();
    let before = core.sessions.get(&s.id).unwrap().state;
    let out = Arc::new(Mutex::new(String::new())); let o2 = out.clone();
    core.terminal.attach(&s, 80, 24, Box::new(move |d| o2.lock().unwrap().push_str(&d))).unwrap();
    assert!(core.pty.is_alive(&format!("{}:shell", s.id)));
    core.terminal.write(&s, "echo shell-ok\r\n").unwrap();
    wait_until(Duration::from_secs(10), || out.lock().unwrap().contains("shell-ok"));
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(core.sessions.get(&s.id).unwrap().state, before);
}
#[test] fn attach_after_exit_restarts() {
    let (core, _sink, p) = test_core_with_repo();
    let s = core.sessions.create(CreateSessionInput { project_id: p.id, agent: AgentKind::Blank, mode: SessionMode::Terminal, ..Default::default() }).unwrap();
    core.terminal.stop(&s.id).unwrap(); wait_until(Duration::from_secs(10), || !core.pty.is_alive(&s.id));
    core.terminal.attach(&core.sessions.get(&s.id).unwrap(), 80, 24, Box::new(|_| {})).unwrap();
    assert!(core.pty.is_alive(&s.id));
}
```

```ts
test('FakeApi pty echoes writes and can simulate exit', async () => {
  const api = new FakeApi(defaultSeed()); const got: string[] = []; const id = api.sessions[0].id;
  await api.ptyOpen(id, 80, 24, d => got.push(d)); await api.ptyWrite(id, 'ls\r');
  expect(got.join('')).toContain('fake shell'); expect(got.join('')).toContain('ls');
  const seen: string[] = []; api.on('session-changed', s => seen.push(s.state)); api.ptyExit(id, 1); expect(seen).toContain('exited');
});
```

- [x] **Step 2: Run them and confirm they fail**

Run: `cargo test -p ac-core --all-features --test terminal_runtime` and `npm --prefix ui test -- src/ipc/fake.pty.test.ts`
Expected: ``no method named `attach` `` / `api.ptyOpen is not a function`.

- [x] **Step 3: Implement** `attach`/`write`/`resize` in core, the three commands, and the `Api`/`TauriApi`/`FakeApi` methods. Regenerate the bindings. Apply amendment 3.

- [x] **Step 4: Run the tests and confirm they pass**
Expected: Rust 5 passed in `terminal_runtime`; UI 1 passed.

- [x] **Step 5: `npm run check`, then commit** with `feat(M3-T03): pty_open/pty_write/pty_resize over Channel + FakeApi`.

---

### Task M3-T04: `TerminalView` (xterm, fit, paste, exited → Restart)

> NOTE (M3-T03, 17/11): what `Api.ptyOpen/ptyWrite/ptyResize` do in the real core, which the component has to live with:
> - `ptyOpen` rejects with the spawn error when the program cannot start (a missing `claude`). The core has then already recorded `Exited { code: null }` and moved the session to Error, so the banner shows; flash `errorText(e)` for the reason.
> - `ptyOpen` on a session whose PTY is dead starts it again (Spawned → Starting). Mounting `TerminalView` on an Exited session therefore restarts it, and the banner only stays when the exit happens while the view is open or the restart fails.
> - `ptyWrite` and `ptyResize` reject once the PTY has exited, and a resize sent right after mounting can reach the core before `ptyOpen` has made the PTY. Ignore both errors.
> - The shell of a chat-mode session has no hooks (its state must stay untouched), so its exit is not reported: no `exited` item, no banner. Mounting the tab again starts a new shell.
> - `FakeApi.ptyOpen` accepts any session id without looking it up. `fakeApi.ptyExit(id, code)` appends the `exited` item, then moves the state (as the core does) and is not in `calls`.

> NOTE (M2-T09, 17/11): `ChatView` renders `<div class="chat-slot" data-testid="terminal-slot" />` (a flex column, `min-height: 0`) only while the Terminal tab is selected, so mounting `<TerminalView />` inside it gives the mount-while-selected behaviour. A terminal session opens on that tab (`openSession` picks it by `session.mode`); `ChatView` reads the session from `useSessions`, so tests load that store first.
> DEVIATION (17/11/2026, user decision): a chat-mode session no longer has a Terminal tab, so the plain shell this plan gives it (key `<id>:shell`, `terminal_key`, `open_shell`, the "chat-mode session's Terminal tab" rule and its test) has no UI entry point. The core support and its tests stay as they are; `TerminalView` is mounted only for a terminal-mode session. S-TM-2 says so.

> DEVIATION (17/11): **Paste.** Ctrl+V does not read the clipboard itself. Checked in the real window: `navigator.clipboard.readText()` never settled (4 s timeout, and `permissions.query` says `prompt`): WebView2 waits for a permission prompt. The key handler answers `false` for Ctrl+V and cancels nothing, so xterm does not send `^V` and the browser's own paste event runs; xterm turns it into input (bracketed for programs that ask, line ends as carriage returns). The plan's "Ctrl+V pastes clipboard text" test became one that checks the handler's answers and that `readText` is never called. Seen working in the app: a `paste` event on xterm's textarea reached the shell. Not seen: a real Ctrl+V key press (none could be injected into the window here); turning that key into the paste event is the browser's default action.
> DEVIATION (17/11): **Banner and Restart.** The banner shows only for a terminal-mode session, for the newest `exited` item of its transcript (not only when it is the last event: a failed start leaves an `error` item after it). A chat session's `exited` item is its agent's, and Restart would start a shell, not the agent. Restart also clears the screen (`term.reset()`: no mouse or alternate-screen mode survives the dead program) and focuses the terminal; mounting focuses it too. The plan's test rendered `mkSession({ state: 'exited' })`, a chat session, and loaded the transcript before `renderWithApi`, which resets every store: the test uses a terminal session and loads the transcript after rendering. It has 15 cases, not 6 (the two paste cases are one).
> DEVIATION (17/11): **Test setup.** Vitest 5 cannot `new` an arrow-function mock, so the xterm mocks in the test are `function`s. xterm cannot run in jsdom (no canvas, no `matchMedia` listeners), so `ui/src/test/setup.ts` (not in the file list) mocks `@xterm/xterm` and `@xterm/addon-fit` for every test file and stubs `ResizeObserver`; two `ChatView.test.tsx` cases that open the Terminal tab (one through `<App />`) failed without it, and `TerminalView.test.tsx` overrides it with a mock it can look into.
> DEVIATION (17/11): **Versions.** `@xterm/xterm` 6.0.0 and `@xterm/addon-fit` 0.11.0, the latest; ARCHITECTURE §1 gives 5.x as the floor.
> DEVIATION (17/11): **A bug found in the real window, fixed in the core** (outside the file list: `crates/ac-core/src/pty.rs`, `tests/terminal_runtime.rs`). The first key typed in a new terminal was lost: `echo hi` ran as `cho hi`. ConPTY starts every session with the cursor query `ESC[6n`. `PtyManager::open` answers it (`ESC[1;1R`) because no viewer may be attached yet, and xterm answers it again when it sees it, in the backlog it replays too. The second `ESC[1;1R` is read by the shell as the F3 key, which PSReadLine binds to "search for the next character typed". The reader thread now drops that query from the start of the first read, before it reaches the backlog and the viewers. RED: `the backlog still has the query: "\u{1b}[6n…` and `a_viewer_that_answers_every_query_…` timing out; GREEN: 13 cases in `terminal_runtime` and the unit test `startup_cursor_query_is_dropped_from_the_start_of_the_first_read_only`.
> NOTE (17/11, known limit): the same double answer can still happen for a query a program makes later (a TUI such as `claude` in a terminal-mode session asks for the cursor position, the device attributes, colours): re-attaching replays the raw backlog into a new xterm, which answers each query again, and the answers reach the live program as typing. Not met with PowerShell, and `claude`/`codex` were not started for this check. If stray input shows up after switching tabs on such a session, drop what `onData` emits while the first chunk after `ptyOpen` is being written.
> NOTE (17/11): app chords registered with `allowInInput` (Ctrl+N, and M7-T02's Ctrl+K) fire first (the listener is on the window, capture phase), but the key still reaches xterm, which also sends it to the shell as `^N` / `^K`. Not checked in the window. If it matters, add the chord to `TerminalView`'s key handler so it answers `false`.

**Files:**
- Create: `ui/src/features/terminal/TerminalView.tsx`, `ui/src/features/terminal/terminal.css`, `ui/src/features/terminal/TerminalView.test.tsx`
- Modify:
  - `ui/package.json` (add `@xterm/xterm`, `@xterm/addon-fit`)
  - `ui/src/features/chat/ChatView.tsx`: render `<TerminalView session={…}/>` in `terminal-slot`, mounted only while that tab is selected.
  - The i18n files
- Test: `TerminalView.test.tsx`

**Interfaces:**
- Consumes:
  - `Api.ptyOpen/ptyWrite/ptyResize` (M3-T03)
  - `useTranscript` (M2-T09): the last `exited` event gives the code
  - `useSessions`: the state `exited`/`error` shows the banner
- Produces: `export function TerminalView(props: { session: Session }): JSX.Element`
  - On mount:
    - create `Terminal({ scrollback: 10000, fontFamily: 'Cascadia Mono, Consolas, monospace', theme: from CSS variables })`;
    - load `FitAddon`; `open(div)`; `fit()`;
    - `api.ptyOpen(id, term.cols, term.rows, d => term.write(d))`.
  - `term.onData(d => api.ptyWrite(id, d))`.
  - A `ResizeObserver` on the container calls `fit()`, then `api.ptyResize(id, cols, rows)` (debounced 100 ms).
  - Copy on select: `term.onSelectionChange` → `navigator.clipboard.writeText(term.getSelection())` when it is non-empty.
  - Paste: `attachCustomKeyEventHandler` intercepts Ctrl+V → `navigator.clipboard.readText()` → `api.ptyWrite`; returns `false` so xterm does not also handle it.
  - When `session.state` is `exited` or `error` and the last transcript event is `exited`: a banner "Tiến trình đã thoát (mã N) · Khởi động lại / Process exited (code N) · Restart". The Restart button calls `ptyOpen` again and clears the banner.
  - On unmount: dispose the terminal. The PTY keeps running; re-mounting re-attaches and receives the backlog.

- [x] **Step 1: Write the failing tests**

```tsx
// vi.mock is hoisted above every import and const, so the mock object must be created with vi.hoisted
const term = vi.hoisted(() => ({ open: vi.fn(), write: vi.fn(), dispose: vi.fn(), loadAddon: vi.fn(), onData: vi.fn(), onSelectionChange: vi.fn(),
  getSelection: vi.fn(() => 'sel'), attachCustomKeyEventHandler: vi.fn(), cols: 120, rows: 30 }));
vi.mock('@xterm/xterm', () => ({ Terminal: vi.fn(() => term) }));
vi.mock('@xterm/addon-fit', () => ({ FitAddon: vi.fn(() => ({ fit: vi.fn() })) }));
beforeEach(() => { vi.clearAllMocks(); (globalThis as any).ResizeObserver = class { constructor(public cb: any) {} observe() {} disconnect() {} }; });

test('mount opens pty with fitted size and writes output', async () => {
  const s = mkSession({ id: 's1', mode: 'terminal' }); const { api } = renderWithApi(<TerminalView session={s} />);
  await waitFor(() => expect(api.calls.find(c => c.name === 'ptyOpen')?.args.slice(0, 3)).toEqual(['s1', 120, 30]));
  await waitFor(() => expect(term.write).toHaveBeenCalledWith(expect.stringContaining('fake shell')));
  expect(term.open).toHaveBeenCalled();
});
test('typing goes to ptyWrite', async () => { const { api } = renderWithApi(<TerminalView session={mkSession({ id: 's1' })} />);
  await waitFor(() => expect(term.onData).toHaveBeenCalled()); term.onData.mock.calls[0][0]('a');
  expect(api.calls.at(-1)).toMatchObject({ name: 'ptyWrite', args: ['s1', 'a'] }); });
test('copy on select', async () => { const w = vi.fn().mockResolvedValue(undefined); Object.assign(navigator, { clipboard: { writeText: w, readText: vi.fn() } });
  renderWithApi(<TerminalView session={mkSession({ id: 's1' })} />); await waitFor(() => expect(term.onSelectionChange).toHaveBeenCalled());
  term.onSelectionChange.mock.calls[0][0](); expect(w).toHaveBeenCalledWith('sel'); });
test('Ctrl+V pastes clipboard text', async () => { Object.assign(navigator, { clipboard: { writeText: vi.fn(), readText: vi.fn().mockResolvedValue('pasted') } });
  const { api } = renderWithApi(<TerminalView session={mkSession({ id: 's1' })} />); await waitFor(() => expect(term.attachCustomKeyEventHandler).toHaveBeenCalled());
  const handled = term.attachCustomKeyEventHandler.mock.calls[0][0]({ type: 'keydown', key: 'v', ctrlKey: true });
  expect(handled).toBe(false); await waitFor(() => expect(api.calls.at(-1)).toMatchObject({ name: 'ptyWrite', args: ['s1', 'pasted'] })); });
test('exited_banner_and_restart', async () => {
  const s = mkSession({ id: 's1', state: 'exited' }); useTranscript.getState().load('s1', [{ seq: 1, at: 't', event: { type: 'exited', code: 1 } } as TranscriptItem]);
  const { api, user } = renderWithApi(<TerminalView session={s} />);
  expect(await screen.findByText(/mã 1|code 1/)).toBeInTheDocument();
  await user.click(screen.getByRole('button', { name: /Khởi động lại|Restart/ }));
  expect(api.calls.filter(c => c.name === 'ptyOpen')).toHaveLength(2);
});
test('unmount disposes the terminal', () => { const { unmount } = renderWithApi(<TerminalView session={mkSession({ id: 's1' })} />); unmount(); expect(term.dispose).toHaveBeenCalled(); });
```

- [x] **Step 2: Run them and confirm they fail**

Run: `npm --prefix ui test -- src/features/terminal`
Expected: `Failed to resolve import "./TerminalView"`.

- [x] **Step 3: Implement**
  - `npm --prefix ui install @xterm/xterm @xterm/addon-fit`.
  - Implement `TerminalView` and import `@xterm/xterm/css/xterm.css` in `terminal.css`.
  - The xterm theme takes background, foreground and selection from `getComputedStyle(document.documentElement)` (tokens from M0-T06).

- [x] **Step 4: Run the tests and confirm they pass**

Run: `npm --prefix ui test -- src/features/terminal`
Expected: 6 passed.

- [x] **Step 5: `npm run check`, then commit**

```bash
git add ui
git commit -m "feat(M3-T04): TerminalView with xterm, fit, copy/paste, exited banner and restart"
```

---

## Milestone done when

- `npm run check` is green.
- In `npm run tauri dev`:
  - a "Blank Terminal" session opens a working PowerShell in its worktree, and the card shows a spinner while output flows and the idle ring after 2 s;
  - `exit` shows "Process exited (code 0) · Restart", and Restart works;
  - a chat-mode session's Terminal tab is a plain shell in the same folder;
  - Vietnamese text (`echo "Sửa lỗi đơn hàng"`) prints correctly.
- Tick M3-T01..T04 in `docs/plans/ROADMAP.md`.
