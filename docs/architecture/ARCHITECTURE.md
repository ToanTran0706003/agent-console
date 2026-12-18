# Architecture

Status: decided 2026-11-16. Changing anything in this file is a design change: update this file first, in its own commit, then the code.

## 1. Stack

| Layer | Choice | Version floor | Why |
|---|---|---|---|
| Desktop shell | Tauri 2 | `tauri = "2"` | Rust backend + system WebView2, small installer |
| Backend language | Rust (edition 2021) | rustc 1.96 | user decision |
| Async runtime | tokio (`full`) | 1.x | process I/O, timers |
| Storage | SQLite via `rusqlite` (`bundled`) + `rusqlite_migration` | rusqlite 0.32+ | one file, no server |
| PostgreSQL client | `tokio-postgres` | 0.7 | asynchronous server connections on the core runtime |
| PostgreSQL row stream | `futures-util` (`default-features = false`) | 0.3 | polls `tokio-postgres`'s row stream so a run drops rows past its cap instead of holding them; already in the graph through `tokio-postgres` (user approved 18/11) |
| PostgreSQL TLS adapter | `postgres-native-tls` | 0.5 | connects the PostgreSQL driver to the native TLS backend |
| Native TLS | `native-tls` | 0.2 | uses the Windows certificate store for verified PostgreSQL connections |
| PostgreSQL credentials | `keyring` (`windows-native`) | 3 | stores saved passwords in Windows Credential Manager |
| Git | the `git` CLI through `std::process::Command` | git 2.40+ | worktrees, porcelain output; no libgit2 |
| PTY | `portable-pty` | 0.8+ | ConPTY on Windows |
| Local terminal host | `termplex-host` workspace binary and library | | Windows named pipe and bounded frames using existing `tokio`, `serde`, `serde_json` and `windows-sys` dependencies |
| Rust → TS types | `ts-rs` | 10+ | one source of truth for IPC types |
| Errors | `thiserror` in `ac-core`, `anyhow` only inside tests/tools | | |
| Logging | `tracing` + `tracing-subscriber` + `tracing-appender` (daily file in app data dir, keep 7) | `tracing-appender = "0.2"` | `AC_LOG` overrides the default `info` level |
| Regex | `regex` | 1.x | user-supplied ticket patterns (M8) |
| IDs | `uuid` v7 (time-ordered) as `String` for ids; feature `v4` for team tokens (S-TEAM-5; getrandom is already in the graph through v7). Approved by CEO 19/11/2026 (user approved M10 in full). | | sortable |
| Time | `chrono` (UTC, RFC 3339 strings over IPC) | | |
| Frontend | React 19 + TypeScript 5 (strict) + Vite | | user decision |
| UI state | `zustand` | 5.x | small, no boilerplate |
| Terminal view | `@xterm/xterm` + `@xterm/addon-fit` + `@xterm/addon-search` 0.16 + `@xterm/addon-web-links` 0.12 | 5.x | the two addons: user-approved exception 18/11 (S-TM-4 find bar, Ctrl+click links) |
| Terminal GPU renderer (lazy chunk only) | `@xterm/addon-webgl` | 0.19.0 | CEO-approved 18/11 22:18, lazy, only when GPU rendering is on (Settings › Terminal › GPU rendering, terminal.4): the release that pairs with `@xterm/xterm` 6.0.0, browser WebGL2 only, loaded by `import()` so it is not in the main chunk |
| SQL editor (DB view, lazy chunk only) | `@codemirror/state` 6.7.6, `view` 6.43.15, `commands` 6.11.1, `language` 6.13.1, `autocomplete` 6.20.4, `search` 6.7.2, `lang-sql` 6.10.0 | 6.x | user-approved exception 18/11 (CEO 20:03, S-DB-6) |
| Diff view | own component over unified diff text (no library) | | |
| Markdown | `react-markdown` + `remark-gfm` | | document viewer, ledger preview |
| Frontend tests | Vitest + @testing-library/react + @testing-library/user-event + @testing-library/jest-dom + jsdom | | |
| Package manager | npm (pnpm is not installed on the dev machine) | npm 11 | |
| Tauri plugins | `tauri-plugin-single-instance` (registered first: a second launch brings the running window back instead of opening the same data folder twice), `tauri-plugin-dialog` (folder/file pickers), `tauri-plugin-window-state` (size/position); the tray icon is Tauri's own `tray-icon` feature (`src-tauri/src/tray.rs`), not a plugin | 2.x | nothing else; clipboard uses `navigator.clipboard`; pasting files or an image uses `attachments_from_clipboard` (Win32 clipboard + WIC through the `windows` crate, one process-wide COM MTA via `CoIncrementMTAUsage`, never a per-call CoUninitialize); toasts go through WinRT in `src-tauri/src/notify.rs` (the notification plugin left ~3 handles per toast, PERF.md) |
| Windows API | `windows-sys` (`SetThreadExecutionState`, `CREATE_NO_WINDOW`, job objects; feature `Win32_UI_Shell` for `SHFileOperationW`, CEO approved 18/11, already in the workspace graph); features `Win32_System_SystemInformation` (GlobalMemoryStatusEx) and `Win32_Storage_FileSystem` (GetDiskFreeSpaceExW) for team admission (S-TEAM-8). Approved by CEO 19/11/2026 (user approved M10 in full). Feature `Win32_System_Performance` (PDH: per-core CPU, network rates) for the resource monitor (S-VM-3, §13). Approved by CEO 19/11/2026, user: 'cứ thêm'. Feature `Win32_System_ProcessStatus` (`K32GetProcessMemoryInfo`: the working set of each process in a session's job) for per-session usage (S-VM-4, §13). CEO ruling D2 (19/11/2026), allowed because windows-sys 0.61.2 has no `JOBOBJECT_MEMORY_USAGE_INFORMATION` (proved in M11-T05 Step 0). | 0.59+ | keep-awake, no console flash, process-tree cleanup, Discard to the Recycle Bin |
| Test helpers | `tempfile` (dev-dependency) | 3.x | temp git repos |

No other dependency without a line in this table. Before adding one, update this table.

## 2. Repository layout

```
agent-console/
  Cargo.toml                  workspace: members = ["crates/ac-core", "src-tauri"]
  crates/ac-core/             all backend logic; no tauri dependency; fully unit-testable
    src/lib.rs
    src/error.rs              CoreError (thiserror), Result<T>
    src/ids.rs                new_id() -> String (uuid v7)
    src/model.rs              every type that crosses IPC (#[derive(TS)] export to ui/src/bindings)
    src/events.rs             EventSink trait (how core pushes events out)
    src/db/mod.rs             Db (connection, migrations, typed queries)
    src/db/migrations/        0001_init.sql, 0002_….sql
    src/pgclient/mod.rs       PgClient: saved connections and on-demand server client cache
    src/pgclient/model.rs     database client IPC types and structured errors
    src/pgclient/connect.rs   URI parsing, input validation, PostgreSQL driver and TLS
    src/pgclient/schema.rs    schema browser catalog queries and DDL
    src/pgclient/secrets.rs   Windows Credential Manager and in-memory test store
    src/pgclient/test_cluster.rs   private PostgreSQL cluster for tests
    src/git/mod.rs            run_git(), GitError, repo detection
    src/git/worktree.rs       add/remove/list worktrees, branch naming
    src/git/status.rs         porcelain v2 parser
    src/git/diff.rs           diff text per file
    src/hosts/mod.rs          Host detection (local, WSL distros; M11: ssh, docker), command wrapping
    src/hosts/exec.rs         host_argv, sh_quote (M11)
    src/projects.rs           ProjectService (add/scan/group/clone/create/remove)
    src/names.rs              creature names, slugify, branch names
    src/sessions/mod.rs       SessionService (create/delete/list/update, state machine)
    src/sessions/state.rs     SessionState transitions (pure)
    src/sessions/queue.rs     queued messages
    src/sessions/runtime_chat/mod.rs   ChatRuntime: one agent process per chat session (start, send, queue,
                                       sleep and wake, the agent's events into the transcript)
    src/sessions/runtime_chat/asks.rs  what the agent asks the user (permissions, questions): tokens, deadline
                                       timers, answers, cancellation when the agent stops
    src/pty.rs                PtyManager
    src/agents/mod.rs         AgentKind, AgentHandle trait, spawn()
    src/agents/event.rs       AgentEvent (normalized)
    src/agents/claude.rs      Claude Code stream-json adapter (parse + encode + process)
    src/agents/codex.rs       Codex app-server adapter (JSON-RPC parse + encode + process)
    src/accounts.rs           Account (provider + config dir env)
    src/account_history.rs    shared history: junctions into System default's folder (S-AC-15)
    src/shell_wrappers.rs     `claude` / `codex` wrappers and the choice's pointer files for terminals (S-AC-2)
    src/usage.rs              UsageTracker (rate-limit snapshots per account)
    src/ledger/               ticket ledger feature (M8)
    src/meeting/              AI meeting room (M12, §14): its own types, moderator, runtime, service
    tests/                    integration tests using temp git repos and fixtures
  src-tauri/                  thin shell: commands, event bridge, plugins, packaging
    src/main.rs
    src/state.rs              AppState { core services }
    src/commands/*.rs         one file per area, each fn = #[tauri::command]
    src/commands/db.rs        saved PostgreSQL connections and schema browser IPC
    src/bridge.rs             TauriSink -> app.emit(...); Coalescing paces every window event (S-RS-1): text deltas
                              merged per message every 16 ms, a burst once per 16 ms with snapshots merged, a drop
                              answered by one window-resync (one `window-events` message per bridge flush, carrying an
                              ordered WindowEvent[]; the thread queues 10 000)
    tauri.conf.json
    capabilities/default.json
  ui/                         React app (Vite root)
    src/main.tsx
    src/app/App.tsx           layout shell
    src/bindings/             GENERATED by ts-rs. Never edit by hand.
    src/ipc/api.ts            interface Api (every command), typed
    src/ipc/tauri.ts          Api implementation over @tauri-apps/api invoke/listen
    src/ipc/fake.ts           in-memory FakeApi with seed data (browser dev + tests)
    src/ipc/index.ts          picks tauri.ts inside Tauri, fake.ts otherwise
    src/state/*.ts            zustand stores
    src/i18n/{index.ts,vi.ts,en.ts}
    src/styles/{tokens.css,base.css}
    src/features/<area>/      components + tests, one folder per area
  fixtures/protocol/          recorded CLI traffic (sanitised) used by adapter tests
  docs/
```

Rule: **`ac-core` never imports tauri.** Everything the UI can do is a method on a core service; `src-tauri/src/commands` only converts arguments and calls it.

Large files (18/11/2026):

- **`runtime_chat` is split.** The asks have their own state: the `pending` map, its tokens and its timers. They were about
  a fifth of the file's code, and the rest of the runtime only calls into them.
- **`claude.rs` and `codex.rs` stay whole.** Each is one CLI's wire protocol: about 700 lines of code, with about 600
  lines of tests beside it. A new message kind changes the parser, the encoder and the handle together, so splitting
  each file into parse, encode and handle would spread one change over three files.

## 3. Data model (SQLite, `0001_init.sql`)

All ids are TEXT (uuid v7). All times are TEXT RFC 3339 UTC. Booleans are INTEGER 0/1. JSON columns are TEXT.

```sql
CREATE TABLE projects (
  id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE, root_path TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('repo','group','folder')),
  color TEXT NOT NULL, hidden INTEGER NOT NULL DEFAULT 0, sort INTEGER NOT NULL DEFAULT 0,
  config_json TEXT NOT NULL DEFAULT '{}', created_at TEXT NOT NULL);
CREATE TABLE repos (
  id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  name TEXT NOT NULL, path TEXT NOT NULL UNIQUE, default_branch TEXT NOT NULL);
-- As rebuilt by `0019_hosts_remote.sql` (M11-T14); 0001 allowed only 'local' and 'wsl' and had neither `target` nor `work_root`.
-- Ids: `local`, `wsl:<distro>`, `ssh:<alias>`, `docker:<container>`.
CREATE TABLE hosts (
  id TEXT PRIMARY KEY, kind TEXT NOT NULL CHECK (kind IN ('local','wsl','ssh','docker')),
  name TEXT NOT NULL, distro TEXT, enabled INTEGER NOT NULL DEFAULT 1,
  target TEXT,      -- ssh: the alias; docker: the container name (`hosts::valid_target`); NULL for local and wsl
  work_root TEXT);  -- the absolute POSIX folder on the host that holds its worktrees; NULL for this computer
-- M11-T17 replaces project_hosts (0019) with a path for each repository on each host (S-VM-10).
CREATE TABLE repo_hosts (
  repo_id TEXT NOT NULL REFERENCES repos(id) ON DELETE CASCADE,
  host_id TEXT NOT NULL REFERENCES hosts(id) ON DELETE CASCADE,
  repo_path TEXT NOT NULL, PRIMARY KEY (repo_id, host_id));
CREATE TABLE accounts (
  id TEXT PRIMARY KEY, provider TEXT NOT NULL CHECK (provider IN ('claude','codex')),
  label TEXT NOT NULL, config_dir TEXT, is_default INTEGER NOT NULL DEFAULT 0);
CREATE TABLE worktrees (
  id TEXT PRIMARY KEY, repo_id TEXT NOT NULL REFERENCES repos(id) ON DELETE CASCADE,
  path TEXT NOT NULL UNIQUE, branch TEXT NOT NULL, base_ref TEXT NOT NULL, created_at TEXT NOT NULL);
CREATE TABLE sessions (
  id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  worktree_id TEXT REFERENCES worktrees(id) ON DELETE SET NULL,
  host_id TEXT NOT NULL REFERENCES hosts(id),
  account_id TEXT REFERENCES accounts(id) ON DELETE SET NULL,
  parent_id TEXT REFERENCES sessions(id) ON DELETE SET NULL,
  title TEXT NOT NULL, creature TEXT NOT NULL, auto_named INTEGER NOT NULL DEFAULT 1,
  agent TEXT NOT NULL CHECK (agent IN ('claude','codex','blank')),
  mode TEXT NOT NULL CHECK (mode IN ('chat','terminal')),
  state TEXT NOT NULL, work_status TEXT NOT NULL DEFAULT 'in_progress',
  note TEXT NOT NULL DEFAULT '', pinned INTEGER NOT NULL DEFAULT 0,
  ticket TEXT, agent_ref TEXT,          -- claude session_id / codex thread id, for resume
  last_seq INTEGER NOT NULL DEFAULT 0, seen_seq INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
CREATE TABLE transcript (
  session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  seq INTEGER NOT NULL, at TEXT NOT NULL, event_json TEXT NOT NULL,
  PRIMARY KEY (session_id, seq));
CREATE TABLE queued_messages (
  id TEXT PRIMARY KEY, session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  position INTEGER NOT NULL, text TEXT NOT NULL, attachments_json TEXT NOT NULL DEFAULT '[]');
CREATE TABLE settings (key TEXT PRIMARY KEY, value_json TEXT NOT NULL);
CREATE TABLE usage_snapshots (
  account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE, window TEXT NOT NULL,
  used_percent REAL NOT NULL, resets_at TEXT, observed_at TEXT NOT NULL,
  PRIMARY KEY (account_id, window));
```

Unread = `last_seq > seen_seq` (sessions that are not currently open). `last_seq` increments on every transcript row; opening a session sets `seen_seq = last_seq`.

Ledger tables are added by M8 in `0002_ledger.sql` (see the M8 plan).

Migration `0012_db_client.sql` adds the saved PostgreSQL connections and their query history.
Saved passwords live in Windows Credential Manager under `agent-console:db:<id>`.

```sql
CREATE TABLE db_connections (
  id TEXT PRIMARY KEY NOT NULL, name TEXT NOT NULL, host TEXT NOT NULL,
  port INTEGER NOT NULL CHECK (port BETWEEN 1 AND 65535),
  "database" TEXT NOT NULL, username TEXT NOT NULL,
  sslmode TEXT NOT NULL CHECK (sslmode IN ('disable','prefer','require','verify-ca','verify-full')),
  color TEXT NOT NULL, write_enabled INTEGER NOT NULL DEFAULT 0, agent_access INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL, last_used_at TEXT);
CREATE TABLE db_query_history (
  id TEXT PRIMARY KEY NOT NULL, connection_id TEXT NOT NULL REFERENCES db_connections(id) ON DELETE CASCADE,
  sql TEXT NOT NULL, source TEXT NOT NULL CHECK (source IN ('user','agent')),
  session_id TEXT REFERENCES sessions(id) ON DELETE SET NULL, started_at TEXT NOT NULL,
  duration_ms INTEGER, rows INTEGER, error TEXT);
CREATE INDEX db_query_history_connection_started ON db_query_history (connection_id, started_at);
```

## 4. Core types (`crates/ac-core/src/model.rs`, exported with ts-rs)

Names below are binding: tasks in every milestone use exactly these.

```rust
pub enum ProjectKind { Repo, Group, Folder }                   // serde: "repo" | "group" | "folder"
pub struct Project { id, name, root_path, kind: ProjectKind, color: String, hidden: bool, sort: i64, repos: Vec<Repo>, config: ProjectConfig }
pub struct Repo { id, project_id, name, path, default_branch }
pub struct ProjectConfig { branch_prefix: BranchPrefix, ticket_pattern: Option<String>, ledger: Option<LedgerConfig> /* M8 */ }
pub struct LedgerConfig { path: String, template: String }
pub enum BranchPrefix { None, GitUsername, Custom(String) }   // default GitUsername
// Settings.default_branch_prefix: BranchPrefix = GitUsername; SettingsPatch.default_branch_prefix: Option<BranchPrefix> (M9-T01)
// Settings.ui_scale: u16 = 100 (serde default for older settings); SettingsPatch.ui_scale: Option<u16>.
// Allowed percentages: 80, 90, 100, 110, 125, 150. Api.setZoom(factor) applies webview zoom at startup and on changes.
pub enum HostKind { Local, Wsl, Ssh, Docker }                  // serde: "local" | "wsl" | "ssh" | "docker" (Ssh, Docker: M11-T14)
pub struct Host { id, kind: HostKind, name, distro: Option<String>, enabled: bool, target: Option<String> /* ssh alias or docker container */, work_root: Option<String> }
pub struct HostPatch { enabled: Option<bool>, work_root: Option<Option<String>> }   // Some(None) (JSON null) clears the folder (M11-T14)
pub enum Provider { Claude, Codex }
pub struct Account { id, provider: Provider, label, config_dir: Option<String>, is_default: bool }
pub struct Worktree { id, repo_id, path, branch, base_ref }
pub enum AgentKind { Claude, Codex, Blank }
pub enum SessionMode { Chat, Terminal }
pub enum SessionState { Starting, Working, NeedsPermission, WaitingInput, Error, Done, Sleeping, Exited }
pub enum WorkStatus { Todo, InProgress, InReview, Done }
pub struct Session { id, project_id, worktree: Option<Worktree>, cwd: String, host_id, account_id: Option<String>, parent_id: Option<String>,
  title, creature, auto_named: bool, agent: AgentKind, mode: SessionMode, state: SessionState, work_status: WorkStatus,
  note, pinned: bool, ticket: Option<String>, unread: bool, created_at, updated_at }
pub struct CreateSessionInput { project_id, repo_id: Option<String>, worktree_id: Option<String>, host_id: Option<String>, name: Option<String>,
  base_ref: Option<String>, branch: Option<String>, agent: AgentKind, mode: SessionMode, account_id: Option<String>,
  parent_id: Option<String>, note: Option<String> }
pub struct SessionPatch { title: Option<String>, note: Option<String>, pinned: Option<bool>, work_status: Option<WorkStatus> }
pub struct TranscriptItem { seq: i64, at: String, event: AgentEvent }
pub struct QueuedMessage { id, session_id, position: i64, text, attachments: Vec<String> }
pub enum PermissionDecision { Allow, Deny { reason: Option<String> } }
pub struct UsageSnapshot { account_id, provider: Provider, window: String, used_percent: f64, resets_at: Option<String> }
pub struct GitFileStatus { path, index: char, worktree: char, renamed_from: Option<String> }   // porcelain v2 XY
pub struct GitStatus { branch, upstream: Option<String>, ahead: i64, behind: i64, files: Vec<GitFileStatus>, review: Option<CommitReview> }
pub struct CommitReview { head: Option<String>, branch_ref: Option<String>, tree: String }
pub struct CommitResult { commit: String, matches_review: bool, differing_paths: Vec<String> }
```

### 4.0 Session runtime seam

`SessionService` (M2) owns sessions in the DB and the worktree; it does not know how agents run. It holds `runtime: Arc<dyn SessionRuntime>`:

```rust
pub trait SessionRuntime: Send + Sync {
  fn start(&self, session: &Session) -> Result<()>;          // spawn the agent or PTY for this session
  fn stop(&self, session_id: &str) -> Result<()>;            // kill the process, keep the session
  fn is_running(&self, session_id: &str) -> bool;
}
```

M2 ships `NoopRuntime` (does nothing, used by tests and until M3). M3 adds `TerminalRuntime` and `RuntimeRouter` (`crates/ac-core/src/sessions/router.rs`, built by `Core::open`, dispatches on `session.mode`); M4 plugs `ChatRuntime` into the router. `Core` exposes `pub pty: Arc<PtyManager>` and `pub terminal: Arc<TerminalRuntime>`. `Core::open` passes the router to `SessionService::new`, then calls `terminal.set_reporter(sessions.clone())`.

Runtimes report back through this seam in `sessions/runtime.rs`:

```rust
pub trait RuntimeReporter: Send + Sync {
  fn report(&self, session_id: &str, input: StateInput<'_>);
  fn bell(&self, session_id: &str);
  fn exited(&self, session_id: &str, code: Option<i32>);
}
```

`SessionService` implements it: `report` applies `set_state_input`; `bell` marks unread unless the session is focused; `exited` appends `AgentEvent::Exited { code }`, then applies `StateInput::ProcessExited { code, terminal: true }`.

`Session.cwd` is the worktree path, or the project's `root_path` for folder projects, which have no worktree. Runtimes use it as the process working directory.

A session can join an existing worktree via `CreateSessionInput.worktree_id`. The core verifies the project, repo, and host, and uses the worktree's repo when `repo_id` is omitted. It links to the existing row and uses its branch and working directory. Joining clears pending first-message branch renames for every session using that worktree. Session titles can still be auto-named. Team workers have exclusive worktrees.

Sessions that share a worktree use the workspace key `wt:<id>`. Only deletion of the final session can remove the worktree and its registration. Every persisted reference counts, including live, sleeping, and completed or exited sessions, because those sessions still have the worktree as their working directory. Automatic workspace cleanup keeps shared worktrees.

`SessionService::mark_read(id)` sets `seen_seq = last_seq`. `set_focused(id: Option<String>)` tracks the focused session; while it is focused, `append_event` keeps `seen_seq = last_seq`. `open(id)` marks read and focuses the session.

### 4.1 Session state machine (`sessions/state.rs`, pure function)

```rust
pub fn next_state(current: SessionState, ev: &StateInput) -> SessionState
pub enum StateInput<'a> { Spawned, Agent(&'a AgentEvent), UserSent, UserStopped, Slept, Woke, ProcessExited { code: Option<i32>, terminal: bool /* session mode, keeps next_state pure */ }, MarkedDone }
```

| From | Input | To |
|---|---|---|
| any | `Spawned` | Starting |
| Starting / WaitingInput / Done | `UserSent` | Working |
| Starting | `Agent(SessionStarted)` | WaitingInput |
| Starting / WaitingInput / Working | `Agent(PermissionRequested / QuestionAsked)` or `InteractiveWait` | NeedsPermission |
| NeedsPermission | `Agent(PermissionResolved)` | Working |
| Working / NeedsPermission | `Agent(TurnCompleted)` | WaitingInput |
| Working / NeedsPermission | `UserStopped` | WaitingInput |
| any except Exited | `Agent(Error)` | Error |
| Error | `UserSent` | Working |
| any | `Slept` | Sleeping |
| Sleeping | `Woke` | Starting |
| any except Sleeping | `ProcessExited` | Exited (code 0 and mode terminal) / Error (otherwise) |
| any | `MarkedDone` | Done |

Every other pair leaves the state unchanged. UI colour per state (reference-app vocabulary): Working = amber spinner, NeedsPermission and WaitingInput-after-a-turn-the-user-has-not-seen = orange, Error = red, Done = green, Sleeping / Exited / Starting = grey ring.

## 5. Agent adapters

### 5.1 Normalized events (`agents/event.rs`, exported with ts-rs, `#[serde(tag = "type", rename_all = "snake_case")]`)

```rust
pub enum AgentEvent {
  SessionStarted { agent_ref: String, model: Option<String> },
  UserMessage { text: String, attachments: Vec<String>, steered: bool },
  AssistantText { id: String, text: String },
  AssistantDelta { id: String, delta: String },               // not persisted; UI-only streaming
  Thinking { id: String, summary: Option<String> },
  ToolStarted { id: String, name: String, input: serde_json::Value },
  ToolFinished { id: String, ok: bool, output_preview: String },
  FileChanged { id: String, path: String, kind: String, diff: Option<String> },
  PermissionRequested { request_id: String, tool: String, input: serde_json::Value, reason: Option<String>, deadline: String },
  PermissionResolved { request_id: String, decision: PermissionDecision, auto: bool },
  TurnCompleted { duration_ms: Option<u64>, input_tokens: Option<u64>, output_tokens: Option<u64>, cost_usd: Option<f64> },
  RateLimit { window: String, used_percent: f64, resets_at: Option<String> },
  Notice { text: String },                                    // system lines: steered, stopped, compacted, ledger hints… (not "branch renamed": the first-message branch rename, S-CW-9, posts no notice)
  Error { message: String },
  Exited { code: Option<i32> },
}
```

*M16 (23/11/2026, §20.2):* `Unknown { raw: String }` is read-only (a row that does not parse; never appended), and
`PermissionResolved` / `QuestionResolved` gain `#[serde(default)] app_closed: bool`. Rows are decoded with
`AgentEvent::decode`, never `serde_json::from_str(..)?`.

*M31 (T02a):* `LimitReached` (§17.3) gains `#[serde(default)] message: Option<String>`, the CLI's own words about the
limit (Claude: the `result` text; Codex: `turn.error.message`). The runtime keeps the limit on the session
(`sessions.limit_json`) from that event until the next turn starts, and the turn's toast is `NotifyKind::Limit`.

*M31 (T02b):* `Inbound::TurnFailed` comes right before the `TurnCompleted` of a turn that failed (Claude: an error
`result` that is neither a limit nor the interrupted shape; Codex: a `failed` turn that is not a limit).
`Session.queue_hold: Option<QueueHold>` (`limit` | `failed` | `stopped`, memory only) is why the queue waits
(S-CH-20): set by `LimitReached`, `TurnFailed`, an `Error`, an exit other than 0 that the app did not cause, and the
user's Stop while something is queued (T07); lifted by a message the user sends, Steer now, `session_queue_resume` and
Clear all. While it is set, the turn's end sends nothing.

*M31 (T03a):* `Exited` gains `#[serde(default)] stderr_tail: Option<String>` (S-CH-8): the last lines the agent wrote on
stderr, at most `STDERR_TAIL_MAX_CHARS` (8192) characters, from a whole line where it can
(`agents/process.rs`, `StderrTail`; `LineProcess::spawn_with_tail`). Only on an exit with a code other than 0 that the
app did not cause: a clean exit, and an end the app asked for (`kill_tree`: Stop's forced end, Sleep, quit), carry none.
The tail is shown to the user and never logged above debug.

Persistence rule: every event except `AssistantDelta` and `RateLimit` is appended to `transcript`; `RateLimit` updates `usage_snapshots`.

### 5.2 Handle

```rust
pub trait AgentHandle: Send {
  fn send(&mut self, text: &str, attachments: &[String]) -> Result<()>;   // start a turn
  fn steer(&mut self, text: &str, attachments: &[String]) -> Result<()>;  // inject into the running turn
  fn interrupt(&mut self) -> Result<()>;                                  // stop the running turn, keep the session
  fn answer_permission(&mut self, request_id: &str, decision: &PermissionDecision) -> Result<()>;
  fn shutdown(&mut self);
}
pub type InboundFn = Arc<dyn Fn(Inbound) + Send + Sync>;
pub fn spawn_agent(kind: AgentKind, opts: SpawnOptions, on_inbound: InboundFn) -> Result<Box<dyn AgentHandle>>;
pub struct SpawnOptions { session_id: String, cwd: PathBuf, resume_ref: Option<String>, model: Option<String>,
  program: Option<PathBuf> /* override the CLI path (settings, tests' fake agent) */,
  env: Vec<(String, String)> /* accounts::agent_env: the launch settings, then the account's folder last (S-AC-2) */ }
```

Each adapter is split into **pure** functions (unit-tested against `fixtures/protocol/*.jsonl`) and a thin process wrapper:

- `claude::parse_line(line: &str, st: &mut ClaudeParseState) -> Vec<Inbound>` where `Inbound = Event(AgentEvent) | PermissionAsk { request_id, tool, input }`
- `claude::encode_user(text) -> String`, `claude::encode_permission(request_id, &decision, original_input) -> String`, `claude::encode_interrupt(request_id) -> String`, `claude::encode_initialize(request_id) -> String`
- `codex::parse_message(line: &str, st: &mut CodexParseState) -> Vec<Inbound>`
- `codex::encode_request(id, method, params) -> String`, `codex::encode_response(id, result) -> String`

Protocol details and the exact commands are in [PROTOCOLS.md](PROTOCOLS.md).

### 5.3 Permission timeout

`sessions/runtime_chat/asks.rs`. When a `PermissionAsk` arrives the core emits `PermissionRequested` with `deadline = now + settings.permission_timeout_secs` (default 600). A tokio timer answers `Deny { reason: Some("auto-denied: no answer before deadline") }` and emits `PermissionResolved { auto: true }` if the user has not answered. The UI only shows the countdown; it never decides.

## 6. IPC contract

### 6.1 Commands (`#[tauri::command]`, all `async`, errors are user-facing strings unless a structured error is specified)

| Command | Args | Returns | Milestone |
|---|---|---|---|
| `app_info` | – | `AppInfo { version, data_dir, git_version: Option<String>, claude_version: Option<String>, codex_version: Option<String>, unclean_exit: Option<UncleanExit> }` (`unclean_exit`, M31-T12: the run mark the last run left, `crash::begin_run` at this start; S-RS-27) | M0 |
| `settings_get` | – | `Settings` | M0 |
| `settings_set` | `patch: SettingsPatch` | `Settings` | M0 |
| `background_import` | `path: String` (absolute OS path) | `Result<Settings, BackgroundError>` (structured core error) | P2 BG-R3 |
| `background_clear` | – | `Result<Settings, String>` | P2 BG-R3 |
| `projects_list` | – | `Vec<Project>` | M1 |
| `project_scan_folder` | `path` | `ScanResult { kind: ScanKind, repos: Vec<ScannedRepo> }` (`ScanKind` = `Repo` \| `MultiRepo` \| `NoGit`) | M1 |
| `project_add` | `input: AddProjectInput { path, mode: AddMode }` (`AddMode` = `Repo` \| `Group` \| `Separate` \| `Folder`) | `Vec<Project>` | M1 |
| `project_clone` | `url, dest_dir` | `Project` | M1 |
| `project_create` | `name, parent_dir` | `Project` | M1 |
| `project_update` | `id, patch: ProjectPatch { name?, color?, hidden?, sort?, config? }` | `Project` | M1 |
| `project_remove_preview` | `id` | `ProjectRemovalPreview` (review token and affected session, queue and transcript counts) | M33-T15 |
| `project_remove` | `id`, `token` | `ProjectRemovalResult` (commits reviewed rows before stopping runtimes; preserves repository folders) | M33-T15 |
| `project_dir_list` | `project_id: String, rel_dir: String` (`""` = project root) | `Vec<FileEntry { name, path, kind: dir\|file, ignored }>`; same ordering and traversal guard as `files_list`, rooted at the project folder; unknown project is an error | S-SE-5 (repo.25a) |
| `repo_branches` | `repo_id` | `Vec<String>` (local + remote-tracking, default first) | M2 |
| `session_branch_plan` | `input: CreateSessionInput` | `Option<BranchPlan { branch, exists, checked_out_at: Option<String>, free_name, local_branch: Option<String> }>` (what `session_create` would do about the branch; `None` when there is nothing to decide; S-CW-10) | M2 |
| `hosts_list` | – | `Vec<Host>` | M1 |
| `hosts_detect` | – | `Vec<Host>` (adds newly found WSL distros as disabled) | M1 |
| `hosts_add_ssh` | `alias` | `Host` (id `ssh:<alias>`, enabled, no work folder). The alias must match `^[A-Za-z0-9][A-Za-z0-9._@-]{0,63}$` (`hosts::valid_target`); an alias that is already a host is an error. Nothing is run or contacted | M11-T14 |
| `hosts_add_docker` | `container` | `Host` (id `docker:<container>`; the same name rule and duplicate check) | M11-T14 |
| `host_update` | `id, patch: HostPatch { enabled?, work_root? }` | `Host`. `work_root`: an absolute POSIX path of at most 4096 bytes with no `..` segment, no control character and not the root, or `null` to clear it. This computer takes no work folder and cannot be disabled. All of the patch or none of it | M11-T14 |
| `host_remove` | `id` | `()`. Deletes the configured host row and closes its app-managed forwards. Refuses the local computer and hosts referenced by sessions or projects | M11-T21 |
| `ssh_aliases` | – | `Vec<String>` (the `Host` names of `~/.ssh/config` only: no wildcard, no `Include`; `[]` when there is no file) | M11-T14 |
| `accounts_list` / `account_remove` | … | `Vec<Account>` | M4 |
| `account_select` | `provider, id: Option<String>` | `Vec<Account>`. The one way the selection changes (`Core::select_account`, S-AC-2); `None` is System default. A signed-out Claude or Codex account is `AccountSignedOut` and the selection stays (S-AC-17) | M30-T05a |
| `accounts_env_warning` | – | `Vec<String>`: the names (never the values) of `ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`, `CLAUDE_CODE_OAUTH_TOKEN` and `AWS_BEARER_TOKEN_BEDROCK` that the app's own environment has (`accounts::inherited_auth_vars`). Settings › Accounts › Claude warns about each (S-AC-17) | M30-T05a |
| `account_login_code` | `request_id, code` | `()`. Writes the code (trimmed; one line of at most 512 characters, no control character) and a newline to the input of the running Claude sign-in of `request_id`, which stays open until that CLI ends (`LoginService::account_login_code`, S-AC-7). `NotFound` when no Claude sign-in of that id runs; a Codex sign-in has no input. The code is never logged or kept | M30-T05b |
| `account_rename` / `account_add_isolated` | `id, label` / `provider, label` | `Vec<Account>` (the new account is the provider's one with that label) | M10 |
| `account_switch_answer` | `ask_id, restart: Vec<String>, always_restart: bool` | `()`. The answer to the `account-switch-ask` of that id: the listed sessions in `restart` restart in place (the terminal's sleep, not a user stop, then its start, which resumes, S-AC-16); none is Keep as is. `always_restart` ("Don't ask again") sets `accounts.running_claude` to `restart`. An ask a newer Claude switch replaced, or one answered already, is `NotFound` and changes nothing (`Core::account_switch_answer`) | M30-T04b |
| `session_restart_on_choice` | `session_id` | `Session`. A running local Codex terminal (not a team member's) restarts in place on the Codex choice: the thread it runs (the newest rollout of its folder written since its PTY started that no other live session holds, in the folder the launch uses, `codex_thread::find_thread`) is recorded as `agent_ref`, then it starts with `codex resume <thread>`; with no thread it starts fresh and the transcript says so (S-AC-16, `Core::restart_on_choice`). Any other session is `Invalid`; one that no longer runs is returned as it is | M30-T04c |
| `auth_status` | `provider, config_dir: Option<String>` | `AuthStatus { state, method, email, plan }` (S-AC-5; starts the CLI, off the async workers). `config_dir` is `None` (System default) or a listed account's folder of `provider`; any other folder is `NotFound` and starts nothing (`Core::auth_status`, S-AC-14) | M10, M30-T01a |
| `sessions_list` | – | `Vec<Session>` | M2 |
| `session_create` | `input: CreateSessionInput` | `Session` | M2 |
| `session_update` | `id, patch: SessionPatch` | `Session` | M2 |
| `session_delete` | `id, delete_branch: bool, local_files: Option<LocalOnlyFiles>, expected_proof: Option<BranchMergeProof>` | `SessionDeleteResult { branch_deleted, branch_kept }`. The reviewed proof is required for branch deletion. A worktree with local-only files is refused (`worktree_has_local_files`, S-SB-7) when `local_files` is absent or changed. | M2, M32, M33 |
| `session_delete_preview` | `id` | `DeletePreview { local_files, broken, uncommitted, uncommitted_total, archive_failure?, branch_proof? }`. `local_files` lists worktree files Git would discard, `broken` indicates the worktree folder will stay, and up to 20 uncommitted paths are listed in Git order. `BranchMergeProof { target, base, result, branch_tip }` records the target ref, first parent, merge commit and source tip. | M32, M33 |
| `deletion_waive_archive` | `job_id, attempt` | `SessionDeleteResult`. Completes a confirmed archive waiver, retaining the reviewed branch proof in the journal. | M33 |
| `session_open` | `id` | `Vec<TranscriptItem>` (marks seen, focuses) | M2 |
| `session_mark_read` / `session_mark_unread` | `id` | `()` | M2 |
| `session_focus` | `id: Option<String>` | `()` (the session on screen; events for it stay read) | M2 |
| `tabs_get` | – | `TabsState` (every workspace that has tabs, its tabs in order, its active tab and last visit; the open workspace) | M28-T06 |
| `tabs_open` | `target: TabTarget` | `WorkspaceTabs` (the tab is added at the end of its session's workspace once, made active, and that workspace opened; at most 500 tabs). `kind: Terminal` with no target always adds a new terminal tab, numbered with the lowest number free in its workspace, keeping `shell` (M27-T01) | M28-T06, M27-T01 |
| `tabs_activate` | `id: Option<String>` | `Option<WorkspaceTabs>` (the tab's workspace, now open with that tab active; `None`: no workspace is open) | M28-T06 |
| `tabs_close` | `ids: Vec<String>` | `()` (unknown ids skipped; a workspace left with no tab is no longer open; a terminal tab's shell ends) | M28-T06 |
| `tabs_pin` / `tabs_move` | `id, pinned: bool` / `id, to: usize` | `WorkspaceTabs` (pinned tabs first; a move stays inside its group and its workspace) | M28-T06 |
| `term_open` | `tab_id, cols, rows, on_data: Channel<PtyChunk>` | `PtyAttach` (a terminal tab's view attaches to its shell, PTY key `tab:<tab id>`, started in the session's folder when none runs; `pty-lost` as for `pty_open`) | M27-T01 |
| `term_write` / `term_resize` | `tab_id, data: String` / `tab_id, cols, rows` | `()` (through the input route `term_open` recorded, no database) | M27-T01 |
| `term_ack` / `term_detach` | `tab_id, subscription: u32, units: u32` / `tab_id, subscription: u32` | `()` (as `pty_ack` / `pty_detach`; the shell runs on until its tab is closed) | M27-T01 |
| `term_running_work` | `tab_id` | `bool` (asked before the tab closes: its shell's job holds a process beside the shell, or cannot be read; `false` when no shell runs) | M27-T02 |
| `session_send` | `id, text, attachments: Vec<String>, steer: bool` | `SendOutcome` (`Sent` \| `Queued { queued: QueuedMessage }`) | M4 |
| `session_queue_list` / `session_queue_remove` / `session_queue_send_now` / `session_queue_clear` | `id`, `queued_id` | `Vec<QueuedMessage>` | M4 |
| `session_queue_resume` | `id` | `Vec<QueuedMessage>` | M31 |
| `session_stop` | `id` | `()` | M4 |
| `session_permission` | `id, request_id, decision: PermissionDecision` | `()` | M4 |
| `session_sleep` / `session_wake` | `id` | `Session` | M4 |
| `pty_open` | `session_id, cols, rows, on_data: Channel<PtyChunk>, restart: Option<bool>` | `PtyAttach { subscription: Option<u32> }` (starts nothing; `restart: true` runs `Core::restart_terminal` first. A chat session's shell still opens on its first view, S-TM-2. `None`: nothing to attach to, an owned remote session that is not running or a terminal session with no PTY since the app started) | M3, M21-T04a, M31-T09 |
| `pty_detach` | `session_id, subscription: u32` | `()`: ends that subscription only, never a newer view's; through the input route, no database | M21-T04a |
| `pty_ack` | `session_id, subscription: u32, units: u32` | `()`: xterm parsed `units` more UTF-16 units of that subscription's output; a view owing `FLOW_HIGH` (512 Ki) holds the program until it owes less than `FLOW_LOW` (128 Ki), one silent for `ACK_TIMEOUT` (5 s) is lost (`pty-lost`); through the input route, no database | M21-T04b |
| `pty_write` | `session_id, data: String` | `()` | M3 |
| `pty_resize` | `session_id, cols, rows` | `()` | M3 |
| `git_status` | `session_id` | `GitStatus` | M6 |
| `git_diff` | `session_id, path, staged: bool` | `String` (unified diff) | M6 |
| `git_stage` / `git_unstage` / `git_discard` | `session_id, paths: Vec<String>` | `GitStatus` | M6 |
| `git_commit` | `session_id, message, review: CommitReview` | `CommitResult` | M33-T14 |
| `git_commit_undo` | `session_id, commit, review: CommitReview` | `()` | M33-T14 |
| `files_list` | `session_id, dir` ("" is the folder itself) | `Vec<FileEntry { name, path, kind: dir\|file }>`: folders first, then files by name ignoring case, without `.git` and what git ignores | Files tab (S-DT-4) |
| `files_read` | `session_id, path` | `FileRead { path, size, body: text { text } \| binary \| too_large \| image { mime, data } }` (over 1 MB: not read; a NUL byte in the first 8 KB: binary; a PNG, JPEG, GIF, WebP, BMP or ICO by its first bytes and an `.svg` by its content: `image`, `data` in base64, over 20 MB not read: `too_large`) | Files tab (S-DT-7, S-DT-9) |
| `files_find` | `session_id, query` | `FileMatches { paths, truncated }`: paths containing the query, ignoring case, 300 at most | Files tab (S-DT-5) |
| `usage_list` | – | `Vec<UsageSnapshot>` | M7 |
| `open_in_editor` | `path` | `()` (runs `code <path>`) | M2 |
| `ledger_*` | see M8 plan | | M8 |
| `health_check` | – | `HealthReport { git: Option<String>, claude: Option<String>, codex: Option<String>, webview: Option<String> }` (configured agent paths; shell fills WebView2) | M9 |
| `logs_dir` | – | `String` (absolute OS path from `logging::logs_dir`; UI never joins paths) | M9 |

### 6.2 Events (core → UI, one `window-events` message per bridge flush)

The bridge sends one `window-events` message per flush; its payload is an ordered `WindowEvent[]` (`{ name, payload }`),
and the table below lists each name and payload. The UI listens once and dispatches in order. These events stay separate
(`DIRECT_EVENTS` in `ui/src/ipc/tauri.ts`): `window-resync`, `ui-ping`, `window-visible`, `pty-lost`,
`app://quit-requested`, `open-session`.

| Event name | Payload | Emitted when |
|---|---|---|
| `session-changed` | `Session` | any field of a session changes (state, title, unread, …) |
| `session-removed` | `{ id }` | session deleted |
| `transcript-appended` | `{ session_id, item: TranscriptItem }` | a persisted event was appended |
| `assistant-delta` | `{ session_id, id, delta }` | streaming text (not persisted); one event may carry several tokens, merged by the bridge |
| `queue-changed` | `{ session_id, items: Vec<QueuedMessage> }` | queue edited or drained |
| `usage-changed` | `UsageSnapshot` | new rate-limit info |
| `projects-changed` | `Vec<Project>` | project list changed |
| `account-switch-ask` | `SwitchAsk { id, account_label: Option<String>, sessions: Vec<SwitchAskSession { session_id, title, resumes }> }` | a Claude switch left running local Claude terminal sessions (team members excepted) on another account and `accounts.running_claude` is `ask` (S-AC-16). `account_label` is the new choice (`None`: System default); `resumes` is whether the restart finds the conversation. Never merged by the bridge; a newer switch replaces the question. |
| `term-ended` | `{ tab_id, code: Option<i32> }` | a terminal tab's shell ended, once per shell. The bridge preserves each exit and the window ignores exits for tabs it no longer has. |
| `pty-lost` | `{ subscription: u32 }` | a chunk of a terminal's output did not reach the view (its channel send failed): that subscription ended, once; the view opens again (S-RS-4) |
| `window-visible` | `bool` | Main window visibility changes: false on minimise or successful tray hide, true on restore or tray show (including a second launch); deduplicated across resize, focus and tray hooks (S-BG-8). |

PTY output does **not** go through events; it uses the `Channel<PtyChunk>` given to `pty_open` (`PtyChunk { data: String }`, UTF-8 lossy).

S-SE-5 (`git.3`): if refreshing the base fails, creation continues from the local ref and appends the existing
`AgentEvent::Notice { text: "notice.base_refresh_failed" }` to the session transcript, delivered through
`transcript-appended`. The UI owns the Vietnamese/English translation of this key. No new event or IPC type is added.
Successful refresh pins the fetched upstream commit before taking the worktree reservation lock, including when the
local branch is checked out; the checked-out branch is left untouched. Fetch has a 30-second timeout.

`EventSink` (core) mirrors this table: `fn emit(&self, ev: CoreEvent)` with `enum CoreEvent { SessionChanged(Session), SessionRemoved{id}, TranscriptAppended{session_id, item}, AssistantDelta{session_id,id,delta}, QueueChanged{session_id, items}, UsageChanged(UsageSnapshot), ProjectsChanged(Vec<Project>) }`. Tests use `RecordingSink` (a `Mutex<Vec<CoreEvent>>`).

### 6.3 Background scheme (`acbg`, S-BG-2)

The scheme is a local origin with full Tauri IPC rights: serve only the five supported image types; never add SVG, HTML, JavaScript, or any other scriptable type.

`background_import` and `background_clear` construct a core `BackgroundService` per call from the managed core's data directory and settings handle, and run disk work in `spawn_blocking`. They return the saved settings; the settings service emits `settings-changed` through the same sink as `settings_set` (no duplicate command emission). Clear is idempotent and preserves presentation preferences. Import errors serialize as `{ kind, message, limit, actual, width, height }`; `kind` is `invalid`, `not_found`, `unsupported`, `corrupt`, `too_big`, `too_many_pixels`, `io` or `save`; the four numeric fields are nullable `u32`.

The builder registers `register_asynchronous_uri_scheme_protocol("acbg", ...)`. On Windows, `convertFileSrc(file, "acbg")` produces `http://acbg.localhost/<name>`; wry 0.57.2 reverts this to `acbg://localhost/<name>` before invoking the handler. Only GET is accepted (otherwise 405), and the handler requires host `localhost` (otherwise 404). Method, host and name are checked before scheduling a blocking worker. The URI path loses exactly one leading `/`, then must pass `is_background_name` and equal the CURRENT `settings.background.file` (otherwise 404). `BackgroundService::serve` performs the current-file check while holding the background lock and builds the filesystem path from stored settings, never from request input. Missing `AppState` (including startup with only `StartupError`) returns 503. File reads and settings access run on a blocking worker; a serving panic returns 500.

A 200 response has exactly five headers: `Content-Type` (`image/png`, `image/jpeg`, `image/gif`, `image/webp`, `image/avif` from the stored extension), `Content-Length`, `X-Content-Type-Options: nosniff`, `Access-Control-Allow-Origin: *`, and `Cache-Control: private, max-age=31536000, immutable`. There is no Range support. 404/405/500/503 responses have empty bodies and disclose neither paths nor error details.

Before merge, a security reviewer must sign the method/current-name checks, headers and startup-error path. B4 remains a release-app check owned by the lead: prove both CSS `url()` and `fetch` work with `http://acbg.localhost/<name>` in the isolated test app described by the background spec §5.3.

## 7. Frontend structure

- `ipc/api.ts` declares `interface Api` with one method per command above (camelCase: `sessionSend(id, text, attachments, steer)`) and `on(event, handler): Unsubscribe`. Components never import `@tauri-apps/api` directly.
- `ipc/fake.ts` implements `Api` in memory with seed data that matches the mockup (Project A/B/C, sessions in every state). `npm run dev` without Tauri runs entirely on the fake, so every UI task can be built and tested in a browser.
- Stores (`state/`): `useProjects`, `useSessions` (map by id + selectors), `useTranscript` (per session, loaded on open, appended by events), `useUi` (current view, current session id, sidebar collapsed, dialogs open, palette open, theme, language), `useUsage`.
- Views: `chat` (one session), `grid` (Split view), `settings`. Exactly the mockup's `VIEWS = ["grid", "settings"]` plus the chat view.
- i18n: keyed strings (`t("composer.placeholder")`), Vietnamese default, English second; dictionaries are plain objects with identical keys; a test asserts both dictionaries have the same key set.
- Styling: CSS variables from `docs/design/DESIGN.md` tokens in `styles/tokens.css` (light default, `[data-theme="dark"]` overrides); one CSS file per feature folder; no CSS-in-JS, no Tailwind.

## 8. Rules that cut across everything

1. Never write to a user's repository except through an explicit user action: create worktree, delete worktree, stage/unstage/discard/commit. No automatic commits, ever.
2. Session deletion can run `git worktree remove` after the user reviews any local-only files Git would discard (S-SB-7). Unreadable worktree folders stay. Branch deletion requires a reviewed merge proof, an unchecked-out source and a ref transaction that verifies the target OID and matches the expected source tip. A retained branch comes with a reason. Project removal preserves repository and worktree folders.
3. Every spawned agent or helper process gets `cwd` = the session's worktree path and the environment of `accounts::agent_env`: the launch settings, then the selected account's `CLAUDE_CONFIG_DIR` / `CODEX_HOME` last (S-AC-2). Shells get `shell_wrappers::shell_env` and the `claude` / `codex` wrappers.
4. On Windows spawn with `CREATE_NO_WINDOW` (no console flashes).
5. On app exit, shut down every agent handle and PTY (kill the process tree).
6. Paths cross IPC as absolute OS strings. The UI never builds paths.

## 9. Amendments from the plan review (2026-11-16)

These are binding and override anything above that disagrees. They came from writing the milestone plans.

**Serialization**
- IPC field names are snake_case, exactly as the Rust fields (no `rename_all` on structs). Every enum uses `#[serde(rename_all = "snake_case")]` (`"multi_repo"`, `"needs_permission"`).
- Only Tauri command *argument* keys are camelCase, and that conversion lives in `ui/src/ipc/tauri.ts` and nowhere else.
- `i64` / `u64` fields carry `#[ts(type = "number")]`.
- `ProjectConfig` is `#[serde(default)]`.

**Processes**
- `crates/ac-core/src/proc.rs` `cmd(program) -> std::process::Command` applies `CREATE_NO_WINDOW`. Every child process goes through it, from M0-T04 on.

**Core**
- Every `Core` field is an `Arc<…>` (`Arc<Db>`, `Arc<SettingsService>`, …) so runtimes and services share them.
- Fields arrive per milestone: `db`, `settings` (M0); `projects`, `hosts` (M1); `sessions` (M2); `pty`, `terminal` (M3); `accounts`, `chat`, `queue`, `rt` (M4); `usage`, `power` (M7); `ledger` (M8).
- `ac-core` depends on tokio from M4-T05. `Core` owns a 2-worker multi-thread `Runtime` (`rt: Option<Arc<Runtime>>`); `impl Drop for Core` releases it with `shutdown_background()` so a `Core` can be dropped inside `#[tokio::test]`. Runtimes get a `Handle`.
- Late wiring between services uses `OnceLock` setters called by `Core::open`: `TerminalRuntime::set_reporter` (M3), `TerminalRuntime::set_accounts` (M4-T02), `ChatRuntime::set_usage` (M7-T03).
- Keep-awake is driven by `PowerSink`, an `EventSink` decorator that `Core::open` wraps around the given sink (M7-T04); the struct is `KeepAwakeGuard`, the settings enum stays `KeepAwake`.
- `Core::shutdown` stops running sessions, then `pty.kill_all()`, then releases keep-awake (M9-T04). Tests build a `Core` around a fake runtime with `Core::open_with_runtime` (feature `testing`).

**Model**
- `Session` gains `cwd: String`: the worktree path, or the project `root_path` for folder projects.
- `Settings` gains `default_branch_prefix: BranchPrefix` (M9-T01).
- `AppInfo` gains `default_ledger_template: String` (M8-T01).
- `AgentEvent` and `PermissionDecision` live in `agents/event.rs`, created in M2-T03. `PermissionDecision` is `#[serde(tag = "type", rename_all = "snake_case")]`: `{"type":"allow"}` / `{"type":"deny","reason":…}`.
- `GitError` has `Missing`, `Failed { args, stderr }` and `Invalid(String)`; `run_git_stdin(cwd, args, stdin)` sits next to `run_git` (M1-T01).
- `CoreEvent::TranscriptAppended` is added in M2-T04 (not M4).

**PTY**
- `PtyManager::open(key, spec, hooks)` plus `subscribe(key, on_data) -> backlog`, so output produced before the UI attaches is not lost.
- `pty_open` attaches to a live PTY or replays the last screen of an ended one; only `restart` starts one.

**Commands added or changed**

| Command | Owner |
|---|---|
| `session_mark_read(id)` | M2 |
| `session_focus(id)` | M2 |
| `session_delete(id, delete_branch, local_files, expected_proof)` → `SessionDeleteResult`, `session_delete_preview(id)` → `DeletePreview` | M2, M32, M33 |
| `open_in_editor` | M2-T08 (moved from M7) |
| `session_stop` stops the **running turn** (interrupt) and keeps the process | M4 |
| `session_sleep` / `session_wake` | M4 |
| `notify_test` | M7-T05 |
| `ui_set_open_session(id \| null)` | M7-T05 |
| `session_peek(id) -> SessionPeek { pending_permission: Option<PendingPermission>, last_agent_text: Option<String> }` (does not mark read) | M7-T01 |
| `open_folder` | M7-T06 |
| `health_check -> HealthReport` | M9-T03 |
| `ledger_draft`, `ledger_write`, `ledger_discard`, `ledger_badges`, `ledger_prior_for_text` | M8 |

**Events added**

| Event | Payload | Owner |
|---|---|---|
| `settings-changed` | `Settings` | M0 |
| `open-session` | `{ id }` | M7-T05. Windows toast clicks are unreliable, so focusing the window within 60 s of a toast opens that session. |
| `ledger-changed` | `LedgerBadge` | M8 |

**UI state**
- `useUi` (M0-T06) holds `settingsSection` / `openSettings(section)` (M7-T02 narrows the type), `dialog` (`{ kind: "addProject"; returnTo?: "createWorktree" }`), and `createDialog` / `openCreate(prefill)` / `closeCreate`.
- Overlay store: `useOverlayStore.getState().openOverlay(id)` / `closeOverlay(id)` / `anyOpen()`. Hotkey combos are lowercase (`"mod+n"`, `"escape"`, `"j"`).
- `context.tsx` exports `setCurrentApi` / `currentApi()`; stores call `currentApi()` for side effects. `ui/src/state/wire.ts` `wireStores(api)` (M2-T05) is the single place where stores subscribe to events.
- `renderWithApi(ui, api?)` returns `{ api, user, ...RenderResult }`, resets every store via `state/registry.ts` (M0-T05), and leaves the language at the default `vi`. Tests that assert English call `setLanguage("en")` in `beforeEach`.
- `FakeApi` test helpers: `readonly seed`, `nextFolder` (M0-T05), `failNext(method, message)` (M2-T05). Seed ids are fixed: projects `a`, `b`, `c` (M1-T03); sessions `s-a1`, `s-a3`, `s-run`, `s-wait`, `s-perm` (pending `req-1`), `s-sleep` (M2-T05); ledger project `l` and session `s-ticket` (M8-T03).
- `useUi.openSession(id)` (M2-T09): shows the chat view, closes any viewer, expands the session's project and loads its transcript through `useTranscript` (`ui/src/state/transcript.ts`: `bySession`, `load`, `fetch`, `append`; `subscribeTranscript` feeds it from `transcript-appended`). Leaving the chat view calls `sessionFocus(null)`; showing it again focuses the open session.
  > DEVIATION (17/11/2026, user decision): `useUi.chatTab` (`'chat' | 'terminal' | 'changes'`) and `setChatTab` are gone. A session shows only what it was created as (`session.mode`: the conversation with its message box, or its terminal). In their place: `useUi.viewer` (`{ kind: 'diff'; sessionId; group; path } | null`, `openViewer` / `closeViewer`), what takes the main area from the chat or terminal, and `useUi.detailsTab` (`'details' | 'changes'`, `setDetailsTab`, `openDetails(tab)`) for the Details pane. The git status the Changes tab, its count badge and the diff share lives in `useChanges` (`ui/src/state/changes.ts`: per session `{ status, error, loading, busy }`; `watchChanges(api, id)` keeps it fresh with one request and one 1 s `file_changed` timer however many views watch it). The plain shell a chat session had on its Terminal tab (core key `<id>:shell`, `sessions/terminal.rs`) is still supported by the core and no longer reachable from the UI.
  > DEVIATION (17/11/2026, user decision): the Details pane has a third tab, Files (`DetailsTab` = `'details' | 'changes' | 'files'`), and `Viewer` has a second kind, `{ kind: 'file'; sessionId; path }`, shown by `FilePage` (`features/files/`). What the tab knows of a session's folder (`dirs` read so far by path, `open` folders, `error`) lives in `useFiles` (`ui/src/state/files.ts`), so changing tab or session keeps the open folders. The core side is `ac_core::files` (`list_dir`, `read_file`, `find_files`; `crates/ac-core/src/files.rs`): it works on `Session.cwd` (the worktree, or the project's folder), asks git which entries are ignored with one `git check-ignore -z --stdin` per listing (it answers nothing outside a repository, and then nothing is hidden), takes the filter's candidates from one `git ls-files -z --cached --others --exclude-standard` (a walk of at most 50 000 files outside a repository), and checks every path with `git::diff::ensure_inside` plus a canonical-path check, so a symlink or junction cannot lead out of the folder. Nothing is cached in the core.
- `useSettings` (`ui/src/state/settings.ts`, M2-T06): `settings: Settings | null`, filled by `App` and kept by `settings-changed` (`wireStores`). Read settings from it; change them through `Api.settingsSet`.
- `statusVisual(s)` returns `'work' | 'attention' | 'fail' | 'done' | 'idle'` (`ui/src/features/sidebar/status.ts`, M2-T05).
- Flash toast lives in ONE file `ui/src/ui/flash.tsx` (exports `flash()`, `useFlash`, `Flash`); `flash.ts` + `Flash.tsx` cannot coexist on Windows (case-insensitive paths). Import from `"../ui/flash"`. (M0-T08, 16/11)

## 10. Slash commands (S-CH-10, decided 2026-11-17)

An amendment, binding like §9. The agent's own commands come from the agent; the app only lists them and sends the text unchanged. What each CLI offers is in [PROTOCOLS.md](PROTOCOLS.md) "Slash commands".

**Core**
- `model.rs`: `pub struct AgentCommand { name: String, description: String, argument_hint: Option<String>, aliases: Vec<String> }` (ts-rs). `name` has no slash; `argument_hint` is `None` when the agent gave an empty one.
- `Inbound` (§5.2) gains `Commands(Vec<AgentCommand>)`: the adapter's way to say "this is what the agent offers", next to `Event` and `PermissionAsk`. Claude sends it when the reply to its `initialize` arrives (names starting with `__` are dropped, a name listed twice is kept once, the agent's order is kept). Codex never does: its app-server has none.
- `ChatRuntime` keeps the last list of each session in memory (`commands(id) -> Vec<AgentCommand>`, `[]` when it never had one). The list outlives the process, so a sleeping session still has it; every new process (wake, restart of the app) sends it again and it replaces the old one. A change is announced with `CoreEvent::CommandsChanged { session_id, commands }`.
- Claude's `/compact` (`system/compact_boundary`) is `Notice { text: "notice.compacted" }`, `/clear` (`conversation_reset`) is `Notice { text: "notice.cleared" }`, and the new `session_id` that `/clear` brings is a new `SessionStarted`, so `agent_ref` follows it (§5.1, PROTOCOLS).

**IPC**

| Command | Args | Returns |
|---|---|---|
| `session_commands` | `id` | `Vec<AgentCommand>` (`[]` for a session that has none: Codex, or an agent not started since the app opened) |

| Event | Payload |
|---|---|
| `commands-changed` | `{ session_id, commands: Vec<AgentCommand> }` |

**UI**
- `Api.sessionCommands(id)`, `EventPayload["commands-changed"]`, a `FakeApi` that lists commands for Claude sessions and none for Codex ones.
- `useCommands` (`ui/src/state/commands.ts`): `bySession`, `set(id, list)`, `load(api, id)`; `wireStores` feeds it from `commands-changed`; the Composer loads it when it mounts.
- The Composer opens the list (`SlashMenu`, `role="listbox"`) while the text is `/` followed by letters and nothing else, so only the first word of the message can be a command. The textarea stays a `textbox` and says what it controls with `aria-controls`, `aria-activedescendant` and `aria-autocomplete="list"` while the list is open. The list is not an overlay of `overlay.ts`: the keys it takes (↑ ↓ Tab Enter Esc) are handled by the textarea itself, and every other shortcut works as before.

## 11. Accounts, sign-in and first run (S-AC-*, S-OB-*, decided 2026-11-17)

- **The app does not log anyone in.** `LoginService::account_login` runs the CLI's own sign-in hidden, only in a folder `AccountService::ensure_owned` accepts (S-AC-14), with the account's variable set last; a re-auth goes through a temporary folder (S-AC-4). Each CLI's sign-in link reaches the window when it is printed, and Claude's sign-in takes a pasted code on its input (`account_login_code`, S-AC-7). `auth::check` then asks who is logged in (`claude auth status`; Codex `account/read` with `login status` as the fallback). The UI re-reads a login's status on opening Settings › Accounts, and when the welcome flow opens; it never polls.
- **One resolver for the CLIs.** `proc::cli_argv` / `proc::cli` start a bare `claude` / `codex` the way the agent does (through `cmd.exe /D /C` on Windows); `health::detect_system`, `auth` and `login` use it. `proc::kill_tree` ends a child with what it started.
- **One choice.** Selecting an account (status bar, palette, Settings) goes through `Core::select_account`, and every launch reads it (S-AC-2). A switch releases idle chats, asks about running Claude terminals and marks running Codex terminals (S-AC-16). There is no per-session account (S-AC-8).
- **First run.** `Settings.onboarding_done` (off on a new install). `Core::open` turns it on when the install already has a project or an account (S-OB-2). The welcome dialog shows while it is off, and "Run setup again" in Settings › Accounts opens the same dialog at any time.
- **Accounts made by the app** live under `<data_dir>/accounts/<provider>-<id>`; `account_remove` deletes that folder (`accounts::forget_folder`), and only a folder directly under that root. Its history folders are junctions into System default's folder (`account_history`, S-AC-15); `forget_folder` unlinks them before it deletes.
- **Terminals follow the choice** (S-AC-2): `<data_dir>/shell` holds `current-claude` / `current-codex` (the selected folder's name under `accounts/`, empty for System default) and `bin/` with the `claude` / `codex` wrappers for cmd, PowerShell and Git Bash. A local shell gets `bin/` first on PATH and the `TERMPLEX_*` variables (`shell_wrappers::shell_env`); the wrapper reads the pointer at each run, and a folder the user set in the shell wins. Every change of `is_default` rewrites the pointers.

## 12. Agent team (S-TEAM-*, decided 2026-11-19)

### 12.1 Core layout
`crates/ac-core/src/team/`:
- `mod.rs`: `TeamService`, `TeamView`, `QueuedWorker`, `SpawnRequest`, `impl TeamOps`;
- `mcp.rs`: pure JSON-RPC, server name `ac_team`;
- `http.rs`: loopback endpoint and `Tokens`;
- `launch.rs`: `worker_mode`, `worker_branch`, `worker_name`, `write_files`, args;
- `hooks.rs`: Claude settings file, `map_hook`;
- `wait.rs`.

`crates/ac-core/src/admit.rs`: `admit`, `next_admissible`, `free_ram_mb`, `free_disk_gb`.

`Core.team: Arc<TeamService>`. `ChatRuntime` and `TerminalRuntime` hold `OnceLock<Weak<TeamService>>`.

### 12.2 Data
Migration `0017_team.sql`: `sessions.team_role TEXT CHECK IN ('lead','worker')`, `sessions.team_lead_id TEXT REFERENCES sessions(id) ON DELETE SET NULL`, partial index.
- `Session.team: Option<TeamRole>`, with `TeamRole = { role: "lead" } | { role: "worker", lead_id }`.
- `CreateSessionInput.team: Option<bool>` (a lead only; workers are created only by `TeamService` through `SessionService::create_worker`).

`Settings.team: TeamSettings { max_workers_per_session 4, max_workers_global 8, min_free_ram_mb 1536, min_free_disk_gb 5, token_budget 0 }`, `ProjectWorkflow.team_skip_spawn_confirm: bool`, `PendingPermission.risky: bool` (`sessions::peek::permission_risk`).

Queue and spawn requests live in memory only; they are lost on exit by design (U4: the lead sees it through `team_status`).

### 12.3 Endpoint contract
- Bind `127.0.0.1:0`, started at the first lead spawn.
- One request per connection; header ≤ 16 KiB, body ≤ 1 MiB; ≤ 64 connections and ≤ 16 in-flight requests per authenticated session (empty 503); at most 64 running handlers (503), a handler keeps its slot until it returns. A client disconnect releases both connection and per-session permits immediately, even while its blocking handler continues.
- `Host` must be `127.0.0.1:<port>`, and any `Origin` is refused.
- Bearer token: 64 hex characters, carries the lead flag, one per lead or worker session, revoked when its process exits.
- Routes:
  - `POST /mcp` (lead only; a worker token receives an empty 403);
  - `POST /hook/<sid>`, `POST /notify/<sid>` (the token must belong to `<sid>`);
  - otherwise 404/405.
- MCP replies are plain JSON (no SSE); notifications get 202.
- Per-session files live in `<data_dir>/team/<session_id>/` (`mcp.json`, `auth.txt`, `settings.json`). They are removed on exit and at app start.

### 12.4 Launch contract

| | Chat | Terminal |
|---|---|---|
| Claude lead | `--mcp-config <mcp.json>` (no `--strict-mcp-config`) | `--settings <settings.json> --mcp-config <mcp.json>` |
| Codex lead | `app-server` + `-c mcp_servers.ac_team.{url,bearer_token_env_var="AC_TEAM_TOKEN",default_tools_approval_mode="approve",tool_timeout_sec}` + env `AC_TEAM_TOKEN` | same + `-c notify=[curl…]` |
| Claude worker | existing adapter, `--permission-mode` from `worker_mode` | `--settings` (with PermissionRequest) `--permission-mode …`; `agents_launch.claude.args` ignored |
| Codex worker | `approvalPolicy`/sandbox from `worker_mode` | `-a/-s` from `codex_policy(worker_mode)` + notify; `agents_launch.codex.args` ignored |

- The hook and notify transport is the expanded absolute `<SystemRoot value>\System32\curl.exe` path resolved in Rust (`PathBuf`), quoted for Git Bash, with `-H @<auth file>`; never literal `%SystemRoot%`.
- A task is the first chat message, or a bracketed paste after the ready signal (Claude `SessionStart`, Codex first OSC `idle`).

### 12.5 IPC

| Command | Args | Returns |
|---|---|---|
| `team_view` | `lead_id` | `TeamView` |
| `team_requests` | – | `Vec<SpawnRequest>` |
| `team_spawn_answer` | `request_id, allow` | `()` |
| `team_stop_all` | `lead_id` | `u32` |
| `team_worker_retry` | `worker_id, agent: Option<AgentKind>` | `Session` |

`session_permission` now goes through `Core::answer_permission` (a held team hook first, then chat).

Event `team-changed: TeamView` = `CoreEvent::TeamChanged(TeamView)`.

New `AgentEvent::TaskStep { task_id, id, tool: Option<String>, text, ok: Option<bool> }`.

New notice keys: `notice.team_app_closed`, `notice.team_budget_80`, `notice.team_budget_paused`, `notice.team_trust`, `notice.team_worker_start_failed` (the text arrives as `notice.team_worker_start_failed|<handle>`; the part after `|` is the `{handle}` parameter), `notice.team_mcp_name_taken`, `notice.team_mcp_unreadable`.

### 12.6 UI
- `ui/src/features/team/`: `MeetingView`, `TeamStrip`, `TeamTile`, `TeamHeader`, `StopLeadDialog`, `members.ts`.
- `ui/src/features/needs/`: `NeedsQueue`, `needs.ts`.
- `ui/src/state/team.ts`: `useTeam`, fed by `team-changed` in `wire.ts`.
- `App.tsx` wraps the chat or terminal of a team lead or worker in `MeetingView`.
- §7 Views is unchanged: the meeting view lives inside the chat view, not as a new view.

## 13. VMs and resources (S-VM-*, decided 2026-11-19)

### 13.1 Core layout
New `crates/ac-core/src/monitor/`:
- `mod.rs`: the types of §13.2;
- `local.rs`: this computer: `GetSystemTimes`, `GlobalMemoryStatusEx`, `GetLogicalDrives` + `GetDiskFreeSpaceExW`, `GetTickCount64`;
- `pdh.rs`: PDH (windows-sys feature `Win32_System_Performance`, §1): per-core CPU, network rates;
- `info.rs`: host info, virtualization classification;
- `remote.rs`: the constant probe script; pure parsers for `/proc`, `df`, `ss` and docker;
- `service.rs`: `MonitorService`: a 5 s sampler thread, a 720-point ring, watch leases.

Remote exec: `crates/ac-core/src/hosts/exec.rs`; `hosts.rs` becomes `hosts/mod.rs`.

### 13.2 Types
ts-rs, in `monitor/mod.rs`, not `model.rs`:
```rust
pub struct Sample { pub at_ms: u64, pub cpu_pct: f32, pub ram_used_mb: u64, pub ram_total_mb: u64, pub swap_used_mb: u64, pub swap_total_mb: u64 }
pub struct DiskUsage { pub mount: String, pub free_gb: f32, pub total_gb: f32 }
pub struct HostSnapshot { pub host_id: String, pub state: HostState /* running|stopped|unreachable|unknown */, pub sample: Option<Sample>, pub per_core: Vec<f32>, pub disks: Vec<DiskUsage>, pub net_rx_bps: Option<u64>, pub net_tx_bps: Option<u64>, pub uptime_s: Option<u64>, pub alerts: Vec<Alert> }
pub enum Alert { HighCpu, LowRam, LowDisk }   // snake_case
pub struct SessionUsage { pub session_id: String, pub cpu_pct: f32, pub ram_mb: u64, pub processes: u32 }
pub struct HostInfo { pub os: String, pub kernel: Option<String>, pub cpu_model: Option<String>, pub cores: u32, pub ram_total_mb: u64, pub ip: Option<String>, pub virt: Virt, pub wsl_version: Option<String>, pub wslconfig: Option<WslConfig>, pub docker: Option<DockerInfo> }
pub enum HostState { Running, Stopped, Unreachable, Unknown }   // snake_case
pub enum Virt { BareMetal, HyperV, Vmware, VirtualBox, KvmQemu, Wsl2, Container, Unknown }   // snake_case
pub struct WslConfig { pub memory_mb: Option<u64>, pub processors: Option<u32>, pub swap_mb: Option<u64>, pub networking_mode: Option<String> }
pub struct DockerContainer { pub name: String, pub cpu_limit: Option<f32>, pub mem_limit_mb: Option<u64> }
pub struct DockerInfo { pub engine_cpus: Option<u32>, pub engine_mem_mb: Option<u64>, pub containers: Vec<DockerContainer> }
pub struct SignedIn { pub claude: Option<bool>, pub codex: Option<bool> }
pub struct Preflight { pub ok: bool, pub reachable: bool, pub git: Option<String>, pub claude: Option<String>, pub codex: Option<String>, pub signed_in: SignedIn, pub tmux: Option<String>, pub free_disk_gb: Option<f32>, pub reason: Option<String> }
pub struct ListeningPort { pub port: u16, pub address: String, pub process: Option<String> }
```
The fields of `HostState`, `Virt`, `WslConfig`, `DockerInfo` (with `DockerContainer`), `Preflight` (with `SignedIn`) and `ListeningPort` are planner-level: the task that adds each may refine them in its Interfaces block before its red tests. The `Virt` values are those of S-VM-5.

### 13.3 IPC
- `monitor_snapshot() -> Vec<HostSnapshot>`;
- `monitor_history(host_id) -> Vec<Sample>`;
- `monitor_sessions() -> Vec<SessionUsage>`;
- `host_info(host_id) -> HostInfo`;
- `monitor_watch(host_id) -> ()`: a 30 s lease.

Remote hosts (CEO ruling B in `docs/plans/M11-vm-resources.md`): `hosts_add_ssh(alias) -> Host`, `hosts_add_docker(container) -> Host`, `host_update(id, patch) -> Host`, `host_remove(id) -> ()`, `ssh_aliases() -> Vec<String>`, `host_preflight(id) -> Preflight`, `host_ports(id) -> Vec<ListeningPort>`, `port_forward(id, port) -> u16`, `port_forward_stop(id, port) -> ()`, `host_open_vscode(id, path) -> ()`, `session_reconnect(id) -> ()`.

T18 also exposes `host_quick_terminal(id, cols, rows, on_data: Channel<PtyChunk>) -> String`, returning an ephemeral
PTY key. Api (`hostQuickTerminal`), Tauri and FakeApi support it. Output streams through `on_data`; existing `pty_write`,
`pty_resize` and `pty_kill` accept the key. This opens a direct interactive shell at the validated host work root, with no
durable Session, worktree or tmux server. T22 owns the host-panel renderer and controls, along with the create host picker,
host chip and reconnect controls. The backend reconnect IPC is available; viewing a remote terminal alone stays offline.

Repository mappings: `host_repo_path(id, repo_id) -> Option<String>` and
`host_set_repo_path(id, repo_id, path: Option<String>) -> ()` (null clears the mapping).
`repo_branches(repo_id, host_id: Option<String>) -> Vec<String>` uses the local repository when
`host_id` is absent or `local`; otherwise it requires the selected host's enabled state, usable work root
and repository mapping. `session_branch_plan(input)` uses the same remote prerequisites.

`Host` (`model.rs`) gains kinds `ssh` and `docker`, and the fields `target` and `work_root` (M11-T14).

No new event: the UI pulls every 5 s, only while visible (`window-visible` + `document.hidden`).

### 13.4 Remote exec rules
- Everything goes through `host_argv`, with no exception: the probe process of M11-T06 gets its argv from it too (M11-T15 deleted the private builder). `host_argv` checks the row again at every call (target, distro, folder, NUL), refuses the local host, and refuses a target with `@-` in it.
- WSL: `wsl.exe -d D --exec …`; with a folder `C`: `wsl.exe -d D --exec sh -c 'cd -- "$1" || exit 97; shift; exec "$@"' sh C program args…` (`--cd` is not a guard: a missing folder is no error, PROTOCOLS). Docker: `docker exec -w C name …` (no shell).
- SSH: `ssh.exe -o BatchMode=yes -o ConnectTimeout=8 -o ServerAliveInterval=10 -o ServerAliveCountMax=3 -o ControlMaster=no -o ControlPath=none -- alias <each arg single-quoted>`. The subprocess owns its connection and exits with code 255 after 30 seconds of link silence. SSH hosts must use a POSIX login shell (sh/bash/dash/zsh); words containing a backslash are refused.
- A host target (SSH alias, container name) must match `^[A-Za-z0-9][A-Za-z0-9._@-]{0,63}$`.
- The probe script is a constant; user or agent text is never spliced into a script.

Remote Terminal lifecycle (T18):
- Each durable session uses a tmux session named `ac-<last8>` (last eight hexadecimal digits of its UUID) and an isolated
  socket named `ac-<full-session-UUID>`. Every tmux operation selects that socket and uses an exact session target;
  a new server ignores user tmux configuration. Launch checks preflight and persisted ownership before creating and
  attaching the workload. Reconnect checks existence and attaches only; it never creates a replacement workload.
- `worktrees.remote_repo_path` persists ownership of remote worktrees. Recovery uses this marker rather than a host
  label: owned remote sessions become `disconnected` and never auto-attach. SSH exit 255 means disconnected.
- Remote deletion stops the owned workload before removing its worktree, requires the expected worktree path under
  `work_root` and retains the remote Git confinement guards. Host removal refuses references from sessions or repository
  mappings; changing `work_root` is refused while persisted remote worktrees use it. Host updates and launches are fenced
  against each other, and deletion is fenced against shutdown.
- Shutdown closes local transports and jobs only, without remote tmux cleanup; the durable remote workload stays alive.
  Quick-terminal transports are ephemeral and close with the app. T18 has no live-host verification; real WSL/SSH/Docker
  verification remains for T24, and the remaining renderer work is T22.

## 14. AI meeting room (S-MEET-*, decided 2026-11-20)

A meeting is its own durable aggregate: not a `Session`, not a `TeamRole`. It has no worktree, branch, terminal, MCP endpoint or lead/worker role, and §12 is untouched. It always has two peers, Claude and Codex. No new dependency (§1 is unchanged).

### 14.1 Core layout
New `crates/ac-core/src/meeting/`. M12-T02 declares every file in `mod.rs` (the later files start as one-line stubs), so no later task edits `mod.rs`:
- `model.rs`: the types of §14.2 (ts-rs; like §13.2 they live in their module, not in the crate's `model.rs`);
- `moderator.rs`: pure `next_action`; `prompt.rs`: pure `build_prompt`; `messages.rs`: post and deliver; `budget.rs`: `level`, `usage`;
- `evidence.rs`: the evidence and staging folders, caps, safe names, the local-drive rule, `read_source`;
- `runtime.rs`: `MeetingRuntime` (preflight, run one turn) and the real runtime: one CLI process per turn, in a `JobGuard`, the CLI conversation resumed from the peer's `cli_ref`;
- `service.rs`: `MeetingService`; `recovery.rs`: pause, restart, resume, retry; `minutes.rs`; `export.rs`; `handoff.rs`.

`crates/ac-core/src/db/meeting.rs` holds every SQL statement of the meeting tables.

`Core::meeting()` creates the service on first use (a `OnceLock`, the pattern of `Core::monitor()`); `Core::shutdown` and `Drop` stop it only if it exists. `agents/{claude,codex}.rs` gain `spawn_read_only` (§14.6); an ordinary session keeps its code path and arguments.

### 14.2 Types
ts-rs, in `meeting/model.rs` (snake_case; a `u64` is `#[ts(type = "number")]`; paths are `String`):
```rust
pub enum MeetingState { Ready, Running, AwaitingUser, Paused, Stopped, WritingMinutes, Finished }
pub struct MeetingPeer { pub agent: AgentKind /* Claude and Codex, once each; the agent is the peer's id */, pub role: String, pub model: Option<String> }
pub struct CreateMeetingInput { pub project_id: String, pub repo_id: Option<String>, pub problem: String, pub peers: Vec<MeetingPeer>, pub attachments: Vec<String>, pub round_limit: Option<u32>, pub token_budget: Option<u64> }
pub struct Meeting { pub id: String, pub project_id: Option<String>, pub repo_path: String, pub head_commit: Option<String>, pub problem: String, pub peers: Vec<MeetingPeer>, pub state: MeetingState, pub round: u32, pub round_limit: u32, pub extra_round_queued: bool, pub rev: u64, pub token_budget: u64, pub tokens_used: Option<u64>, pub peer_usage: Vec<MeetingPeerUsage>, pub warned_80: bool, pub pause_reason: Option<String> /* a notice key */, pub minutes: Option<MeetingMinutes>, pub handoff_session_id: Option<String>, pub attachments: Vec<MeetingAttachment>, pub created_at: String, pub updated_at: String }
pub struct MeetingTurn { pub id: String, pub meeting_id: String, pub seq: u64, pub agent: AgentKind, pub role: String, pub model: Option<String>, pub round: u32, pub kind: TurnKind /* analysis | critique | minutes */, pub status: TurnStatus /* queued | running | complete | interrupted | failed */, pub wait: Option<QueueReason> /* why a `queued` turn waits (`admit.rs`); the UI shows the `team.queue.*` text */, pub attempt: u32, pub text: String, pub tokens: Option<u64>, pub denials: Vec<MeetingDenial>, pub error: Option<String>, pub started_at: Option<String>, pub finished_at: Option<String> }
pub enum MeetingTarget { All, Peer { agent: AgentKind } }   // serde tag "target"
pub struct MeetingMessage { pub id: String, pub meeting_id: String, pub seq: u64, pub target: MeetingTarget, pub text: String, pub attachments: Vec<MeetingAttachment>, pub state: MessageState /* queued | delivered | unanswered */, pub delivered_round: Option<u32>, pub created_at: String }
pub struct MeetingMinutes { pub turn_id: String, pub author: AgentKind, pub status: MinutesStatus /* draft | final | failed */, pub source_round: u32, pub incomplete_discussion: bool }
pub struct MeetingPage { pub turns: Vec<MeetingTurn>, pub messages: Vec<MeetingMessage>, pub next_before_seq: Option<u64> }
```
`MeetingPeerUsage`, `MeetingAttachment`, `MeetingDenial` (M12-T02) and `ExportLabels` (M12-T12) are listed in the plan. A citation preview is the existing `FileRead`. The minutes text is the `minutes` turn's `text`; `Meeting` carries only its state, so events stay small.

### 14.3 State machine
| From | Event | To |
|---|---|---|
| `ready` | Start, preflight ok (HEAD recorded) | `running` (round 1) |
| `ready` | Start, preflight fails | `ready` with an inline error; no CLI started |
| `running` | both turns of the round complete, round below the limit (or an extra round is queued) | `running` (round + 1; queued messages are delivered first) |
| `running` | both complete, round at the limit | `awaiting_user` |
| `awaiting_user` | One more round | `running` (limit + 1) |
| `running`, `awaiting_user`, `paused`, `stopped` | Finish(author) | `writing_minutes` (a running round is interrupted first) |
| `running`, `writing_minutes` | Stop now | `stopped` |
| `running`, `writing_minutes` | token limit reached, a peer fails or times out, a prompt over 128 KiB, an answer at 1 MiB, app restart | `paused` with `pause_reason` |
| `paused`, `stopped` | Resume (preflight and limit checked again) | `running` or `writing_minutes`: only the unfinished turns run |
| `writing_minutes` | minutes valid | `finished` |
| `writing_minutes` | minutes failed | `paused` (`notice.aim_minutes_failed`); Finish again retries |
| `finished` | anything except export, link a hand-off, delete | refused |

Each round runs both peers in parallel (each through `admit`); a round closes when both turns are `complete`. A turn is unique per `(meeting, agent, round, kind)` once complete; a retry is a new row with `attempt + 1`. A turn that starts after Stop or after a pause is discarded: every dispatch carries the meeting's in-memory generation, which Stop and every pause advance.

### 14.4 Data
Migration `<next free number>_meeting.sql`: the next free number at merge time (0020 or later at the time of writing), appended at the end of `migrations()`: the schema version is the entry's position, so a new entry never goes before an existing one. Tables `meetings`, `meeting_peers` (holds the resume reference `cli_ref`, never sent over IPC), `meeting_turns`, `meeting_messages`, `meeting_attachments`; `projects(id)` and the hand-off `sessions(id)` are `ON DELETE SET NULL`. A deleted project leaves history, evidence and export available and blocks new turns and hand-off. A partial unique index allows one complete turn per `(meeting, agent, round, kind)`.

Files: `<data_dir>/meetings/<meeting_id>/evidence/` (delivered copies, readable by the peers) and `.../staged/` (copies not yet due: the files given at creation until Start, a message's files until it is delivered), never inside a repository. They go with the meeting; folders without a row are removed the first time the service is created.

### 14.5 IPC
| Command | Args | Returns |
|---|---|---|
| `meeting_create` | `input: CreateMeetingInput` | `Meeting` |
| `meeting_list` | – | `Vec<Meeting>` |
| `meeting_get` | `id` | `Meeting` |
| `meeting_page` | `id, before_seq: Option<u64>, limit: u32` (at most 100) | `MeetingPage` |
| `meeting_start`, `meeting_stop`, `meeting_resume`, `meeting_round` | `id` | `Meeting` |
| `meeting_message` | `id, target: MeetingTarget, text, attachments: Vec<String>` | `MeetingMessage` |
| `meeting_budget` | `id, limit: u64` | `Meeting` |
| `meeting_finish` | `id, author: AgentKind` | `Meeting` |
| `meeting_export` | `id, destination: String, labels: ExportLabels` | `()` |
| `meeting_source` | `id, path: String` | `FileRead` |
| `meeting_link_handoff` | `id, session_id` | `Meeting` |
| `meeting_delete` | `id` | `()` |

Events: `meeting-changed: Meeting` = `CoreEvent::MeetingChanged(Meeting)` (`Meeting.rev` rises with every saved change; the UI drops an older one) and `meeting-delta: { meeting_id, turn_id, delta }` = `CoreEvent::MeetingDelta { .. }`, merged per `(meeting_id, turn_id)` every 30 ms by `bridge.rs` `Coalescing`, like `assistant-delta` (two peers stream at once; the window thread queues 10 000 messages). Notice keys are `notice.aim_*`, in `noticeText` form (`notice.aim_peer_failed|<agent>`).

### 14.6 Read-only enforcement
- `ClaudeHandle::spawn_read_only` and `CodexHandle::spawn_read_only` build their own arguments from the tables M12-T01a/T01b write to PROTOCOLS.md; they ignore the session's permission mode and `agents_launch.*.args`.
- Every permission ask, question and elicitation is answered "deny" inside the adapter and recorded (`MeetingDenial`); none reaches the user, so no turn waits.
- Claude: no `--allow-dangerously-skip-permissions`; the mechanism (restricted tool set, disallowed write tools, plan mode or none) is the one T01a measured. Codex: sandbox `read-only` and approval `never` on `thread/start`, `thread/resume` and every `turn/start`; the Windows sandbox is the user's own setting, as for an M10 worker.
- A CLI that cannot be put in this state fails `MeetingRuntime::preflight`. There is no fallback to an editable mode.
- Repository, attachment, answer and message text enters a prompt only inside a fence named by the turn id, and never reaches a command line or a path.
- Blind round 1 is a prompt-level guarantee (S-MEET-3): the other peer's current-round text is in no prompt and no file the app gives a peer.

### 14.7 UI
`ui/src/features/meeting/`, `ui/src/state/meeting.ts` (fed by `meeting-changed` and `meeting-delta`, subscribed after the view is first opened), a new view `"meeting"` (`View` in `state/ui.ts` gains it next to `"db"`; it is rendered lazily by `App.tsx`) with a sidebar button and a Ctrl K action, i18n keys `aim.*` in fragments `ui/src/i18n/settings/aim<nn>.{vi,en}.ts`. It does not reuse `features/team/MeetingView` (the M10 lead/worker view).

## 15. Ubuntu hosts: recovery & safety (S-UB-*, decided 2026-11-21)

Plan: `docs/plans/M13-ubuntu-hosts.md` (CEO rulings 21/11/2026). No new dependency: §1 is unchanged. `ssh-keygen.exe` is Windows OpenSSH, found the way `ssh.exe` is.

### 15.1 Core layout
- `crates/ac-core/src/recovery/mod.rs`: `RecoveryService` (lost sessions, session restore, team restore). `Core::recovery()` creates it on first use, with the `OnceLock` pattern of `Core::monitor()`.
- `crates/ac-core/src/hosts/`:
  - `gate.rs`: `HostGate`. It runs at most 4 one-shot remote commands per host, `Priority::User` before `Background`, and skips a background read that has gone stale. It also holds `ops_log` (target `ac::ops`).
  - `boot.rs`: `BootId`, `BootVerdict`, `windows_boot_part()` (M13-T01 chooses the source).
  - `health.rs`: `HEALTH_SCRIPT`, `parse_health`, `read_now`.
  - `conversation.rs`: `FIND_CONVERSATION_SCRIPT`, `find_conversation`, `valid_conversation_id`.
  - `reboot.rs`: `reboot_check`, `parse_sudo_l`, the reboot runner and its follow.
  - `maintenance.rs`: the pure state machine `step` and `held(host_id)`.
  - `watchdog.rs`: `SCAN_SCRIPT`, `SIGNAL_SCRIPT`, the rules, `owner_of`, the limits, the actions.
  - `sshkey.rs`: create, list and delete a key; `INSTALL_SCRIPT`.
- `crates/ac-core/src/settings_blocks/hosts_ops.rs`: `auto_reconnect` (default on) and `watchdog` (the rules and the per-host off list). `settings_blocks/terminal.rs` gains `select_without_shift` (default on).
- IPC commands live in `src-tauri/src/commands/ubuntu.rs`.

### 15.2 Data
M13 takes one migration, with the next free number when M13-T02 runs.
- `host_boots(host_id, boot_id, read_at)`.
- `sessions` gains `boot_id`, `lost_boot_id`, `lost_reason` (`host_rebooted|wsl_restarted|wsl_stopped|app_stopped`), `lost_dismissed`, `ram_limit_mb`, `cpu_limit_pct`, `team_ram_limit_mb` and `team_cpu_limit_pct`.
- `team_pending(id, lead_id, kind worker|message, worker_id, ord, payload, created_at)`. `TeamService` writes it through, and deletes a row only after the start or the delivery succeeded. Delivery is at most once (T10, CEO ruling 22/11): a row is marked handed off when the first byte can reach the agent (a Terminal worker's paste write, a chat agent's stdin write) and goes back to pending only when no byte was written; any other unconfirmed delivery is `delivery_uncertain` and is never sent again by itself.

### 15.3 Types
ts-rs, each in the module that owns it. The fields are planner-level: a task may refine them in its Interfaces block before its red tests.
```rust
pub struct HostHealth { pub read_at_ms: u64, pub boot_id: Option<String>, pub os: Option<String>, pub reboot_required: Option<bool>, pub reboot_packages: Vec<String>, pub updates: Option<u32>, pub security_updates: Option<u32>, pub failed_units: Option<Vec<String>>, pub disks: Vec<DiskUsage> }   // HostSnapshot.health
pub enum LostReason { HostRebooted, WslRestarted, WslStopped, AppStopped }
pub struct LostEntry { pub session_id: String, pub host_id: String, pub team_lead_id: Option<String>, pub reason: LostReason, pub found_at: String, pub conversation: Option<bool> }
pub enum RestoreOutcome { Restored, AlreadyRunning, NoConversation, Waiting, Failed { reason: String } }
pub struct RestoreResult { pub session_id: String, pub outcome: RestoreOutcome }
pub enum MemberOutcome { Restored, Queued, NotRestored { reason: String }, LeftStopped }
pub struct TeamRestoreReport { pub lead_id: String, pub members: Vec<(String, MemberOutcome)>, pub queue_restored: u32, pub queue_total: u32, pub messages_delivered: u32, pub messages_total: u32 }
pub enum ScrollOp { Up, Down, Top, Bottom, Exit }
pub struct ScrollState { pub in_copy_mode: bool, pub alternate: bool }
pub struct ReconnectPlan { pub attempt: u32, pub next_in_s: u32 }   // Session.reconnect, not persisted
pub enum RebootPermission { Root, Sudo, SudoNeedsPassword, Denied, Unknown }
pub struct DirtyWorktree { pub session_id: Option<String>, pub path: String, pub uncommitted: u32, pub not_on_remote: Option<u32> }
pub struct RebootCheck { pub host_id: String, pub allowed: bool, pub reason: Option<String>, pub permission: RebootPermission, pub sudoers_hint: Option<String>, pub sessions: Vec<String>, pub working: Vec<String>, pub live_tmux: u32, pub dirty: Vec<DirtyWorktree>, pub reboot_required: Option<bool>, pub updates: Option<u32>, pub security_updates: Option<u32>, pub checked_at_ms: u64 }
pub enum WaitMode { AfterTurns { max_wait_min: u32 }, Now { confirmed_cut: u32 } }
pub enum Phase { Waiting, Sending, Following, Back, NotRebooted, NotBack, Cancelled, Failed }
pub struct Maintenance { pub host_id: String, pub phase: Phase, pub mode: WaitMode, pub working: Vec<String>, pub waited_s: u32, pub since_send_s: Option<u32>, pub error: Option<String> }
pub struct ProcInfo { pub pid: u32, pub ppid: u32, pub uid: u32, pub start_ticks: u64, pub rss_mb: u64, pub cpu_pct: f32, pub elapsed_s: u64, pub comm: String, pub args: String }
pub struct Finding { pub rule: Rule, pub pids: Vec<u32>, pub session_id: Option<String>, pub first_seen_ms: u64 }
pub struct WatchdogReport { pub host_id: String, pub ok: bool, pub procs: Vec<ProcInfo>, pub owner: Vec<(u32, String)>, pub findings: Vec<Finding> }
pub struct SessionLimits { pub ram_mb: Option<u32>, pub cpu_pct: Option<u32> }
pub enum WatchTarget { Process { pid: u32 }, Session { session_id: String } }
pub enum WatchAction { Freeze, Continue, Stop, ForceStop }
pub struct ActReport { pub signalled: Vec<u32>, pub skipped_changed: Vec<u32>, pub refused: Vec<u32>, pub still_alive_after_stop: Option<bool> }
pub struct SshKey { pub name: String, pub path: String, pub public_key: String, pub fingerprint: String, pub install_command: String, pub config_snippet: String, pub used_by: Vec<String> }
```
`HostState` gains `NoData` (S-UB-13).

### 15.4 IPC
Every command has a FakeApi implementation.
- Recovery:
  - `lost_list() -> Vec<LostEntry>`;
  - `lost_dismiss(session_ids) -> ()`;
  - `lost_restore(session_ids, fresh_agent) -> Vec<RestoreResult>`;
  - `team_restore(lead_id) -> TeamRestoreReport`;
  - `team_pending_discard(lead_id) -> ()`.
- Terminal and resilience:
  - `session_scroll(id, op, lines) -> ScrollState`;
  - `session_clear_history(id) -> ()`;
  - `session_reconnect_stop(id) -> ()`;
  - `monitor_reopen(host_id) -> ()`.
- Reboot:
  - `reboot_check(host_id) -> RebootCheck`;
  - `reboot_start(host_id, typed_name, mode) -> Maintenance`;
  - `reboot_cancel(host_id) -> ()`;
  - `reboot_status(host_id) -> Option<Maintenance>`.
- Watchdog and limits:
  - `watchdog_report(host_id) -> WatchdogReport`;
  - `watchdog_act(host_id, target, action) -> ActReport`;
  - `session_set_limits(id, limits) -> Session`;
  - `team_set_limits(lead_id, limits) -> Session`.
- SSH keys:
  - `ssh_key_create(name, alias, host_name, user) -> SshKey`;
  - `ssh_key_list() -> Vec<SshKey>`;
  - `ssh_key_delete(name) -> ()`;
  - `ssh_key_install_terminal(target, name, cols, rows, on_data: Channel<PtyChunk>) -> String`: an ephemeral PTY key, like `host_quick_terminal`.

There is no new event. The UI pulls as in §13.3, and a changed session arrives as `session-changed`.

### 15.5 Rules
- **Scripts.** Every remote script is a constant sent through `host_argv` (§13.4): `HEALTH_SCRIPT`, `FIND_CONVERSATION_SCRIPT`, the reboot check, `SCAN_SCRIPT`, `SIGNAL_SCRIPT` and `INSTALL_SCRIPT`. Paths, ids, pids, start times and public keys are only `$1…`. Every one-shot remote command passes through `HostGate`; terminal attaches do not.
- **Data from a host.** A conversation id from a host must be a UUID before it enters a launch argv. A signal goes only to a pid whose start time and command line equal the core's last scan and that belongs to the SSH user. Never pid 1, never with `sudo`.
- **Reboot.** It exists only for SSH hosts, never for this computer, a WSL distro or a container (CEO ruling Q1). It needs the typed host name to match, and runs only as root or with `sudo -n`. The app never sends a password and never edits sudoers. The follow loop uses `Instant`; no host time is compared with the Windows clock.
- **Nothing acts by itself.** On this computer the only watchdog action is Stop, the existing session stop. Freezing Windows processes is not built, and no windows-sys feature is added (Q2). M13 has no automatic restore (Q5) and no automatic watchdog action, and the limits only warn.
- **SSH keys** (Q3, Q4).
  - The key is an ed25519 key without a passphrase in `<data_dir>/ssh/`. It is refused and deleted unless only the current user (plus SYSTEM and Administrators) can read it.
  - The app never writes `~/.ssh/config` (Copy only) and reads no `.ssh` file other than the M11 alias list.
  - The password install runs ssh in an app PTY, where the user types into ssh's own prompt; PTY input is never logged.
- **Logs.** An `ops_log` line holds the time, host id, session id, action and a fixed outcome key. It never holds a password, key material, typed text, a command line or terminal output.
- **Stopped distros.** A stopped WSL distro is started only by an explicit Khôi phục (S-UB-3).

## 16. Ubuntu host operations (S-OPS-*, decided 2026-11-22)

Plan: `docs/plans/M14-ubuntu-ops.md`. No new dependency: §1 is unchanged. Every program M14 runs is already on the machine: `wsl.exe` and `netstat.exe` on Windows; `sh`, `git`, `tar`, `du`, `find`, `ss`, `rm`, `stat`, `id`, `timeout` (used when present), `apt-get` and `sudo` on the host. Windows free space uses `GetDiskFreeSpaceExW`, whose windows-sys feature §1 already lists.

### 16.1 Core layout
- `crates/ac-core/src/ops/`. `Core::ops()` creates `OpsService` on first use, with the `OnceLock` pattern of `Core::monitor()`.
  - `mod.rs`: `OpsService`; the guard `guard(host, distro, kind) -> OpSlot` (the busy check of S-UB-8 through `hosts::maintenance::working_on`, the host's holds, and one operation per host or distro); the jobs table (`OpJob`, in memory); the seam `OpsRunner` (`ProcRunner` in production, `RecordingRunner` in tests).
  - `wsl.rs`: the distro list, `start`, `stop`, `export`, `import`, `clone`, `valid_distro_name`.
  - `backup.rs`: the work backup (`WORK_BACKUP_SCRIPT`), `backup_need` (pure), the backup list and delete, the start-up sweep.
  - `provision.rs`: `PROVISION_CHECK_SCRIPT` (read-only), `PROVISION_SCRIPT` (the install, in a PTY), `ProvisionKey`.
  - `placement.rs`: `rank_hosts`, pure.
  - `devservers.rs`: `parse_ss_ltnp` and `parse_netstat_ano` (pure). On this computer a port's session is the one whose job holds its pid (`proc::JobUsage.pids`). On a WSL or SSH host `remote_rows` matches the pid of `ss -ltnHp` only against `hosts::watchdog::session_tree`: the `owner_of` list of the host's last watchdog scan, while that scan is at most two scan periods old. `DevServerCache` keeps a host's listing for 20 s; after that a request reads again only while the host is watched or runs a session.
  - `disk.rs`: `DISK_SCAN_SCRIPT` (read-only), `CLEANUP_SCRIPT`, the item check.
- `crates/ac-core/src/admit.rs`: `QueueReason` gains `HighCpu` (S-OPS-10). `Load` gains `high_cpu: Option<bool>`, where `None` never blocks.
- `crates/ac-core/src/hosts/maintenance.rs` (M13-T14) gains `hold_for_op(host_id) -> HoldGuard` (RAII; `held(host_id)` is true while a guard lives; holds are process-wide, keyed by host id) and `working_on(host_id, sessions, queued_leads) -> Vec<String>`.
- `crates/ac-core/src/hosts/watchdog.rs` (M13-T16) gains `History.scanned` (the time of the host's last good scan) and `session_tree(db, host, now)` for S-OPS-11.
- IPC commands live in `src-tauri/src/commands/ops.rs`.

### 16.2 Data
M14 takes one migration, `0024_host_ops.sql`.
- `backups(id, host_id NULL ON DELETE SET NULL, host_name, kind work|distro, reason manual|before_stop|before_reboot|before_cleanup, path, bytes, complete, created_at, manifest JSON)`.
- `path` is absolute. A work backup is always a folder under `<data_dir>/backups/`. A distro export is a file there, or in a folder the user picked. Delete removes exactly the recorded path: a work folder only when it is under `<data_dir>/backups/`, an export file only when its size still equals `bytes`.
- Jobs, dev servers, disk scans and placement are in memory only.

### 16.3 Types
ts-rs, each in the module that owns it. Structs are camelCase on the wire, enums snake_case.
```rust
pub enum OpKind { Reboot, DistroStart, DistroStop, DistroExport, DistroImport, DistroClone, Backup, DiskScan, Cleanup, Provision }   // Reboot: the M13 reboot (S-UB-7), for backup_need
pub enum JobPhase { Running, Done, Failed, Cancelled }
pub struct OpJob { pub id: String, pub kind: OpKind, pub host_id: Option<String>, pub distro: Option<String>, pub phase: JobPhase, pub bytes_done: Option<u64>, pub elapsed_s: u32, pub error: Option<String>, pub backup_id: Option<String> }
pub struct Busy { pub working: Vec<String>, pub op_running: Option<OpKind>, pub held: bool }   // CoreError::Busy payload
pub enum DistroState { Running, Stopped, Installing, Unknown }
pub struct Distro { pub name: String, pub state: DistroState, pub version: Option<u8>, pub is_default: bool, pub host_id: Option<String>, pub sessions: u32, pub working: u32 }
pub enum BackupKind { Work, Distro }
pub enum BackupReason { Manual, BeforeStop, BeforeReboot, BeforeCleanup }
pub enum BackupNeed { None, Offered, Required }
pub struct WorktreeBackup { pub path: String, pub session_id: Option<String>, pub patch_bytes: u64, pub untracked_files: u32, pub skipped_files: Vec<String>, pub bundle_commits: u32, pub status_skipped: Option<String> }   // `git_config_unsafe`: git was not run there, and such a backup never counts as Required
pub struct Backup { pub id: String, pub host_id: Option<String>, pub host_name: String, pub kind: BackupKind, pub reason: BackupReason, pub path: String, pub bytes: u64, pub complete: bool, pub created_at: String, pub worktrees: Vec<WorktreeBackup> }
pub enum ProvisionKey { Git, Tmux, WorkRoot, GitIdentity, Claude, Codex, ClaudeSignedIn, CodexSignedIn, Disk, Apt, Sudo }
pub enum ItemState { Ready, Missing, Unknown }
pub struct ProvisionItem { pub key: ProvisionKey, pub state: ItemState, pub detail: Option<String>, pub fixable: bool, pub copy_command: Option<String> }
pub struct ProvisionReport { pub host_id: String, pub ready: bool, pub items: Vec<ProvisionItem> }
pub enum PlacementBlock { Disabled, Stopped, Offline, NoReading, PreflightFailed, NoRepoMapping, Held, Alert }
pub struct HostChoice { pub host_id: String, pub cpu_pct: Option<f32>, pub free_ram_mb: Option<u64>, pub free_disk_gb: Option<f32>, pub blocked: Option<PlacementBlock>, pub suggested: bool }
pub struct DevServer { pub host_id: String, pub port: u16, pub address: String, pub pid: Option<u32>, pub program: Option<String>, pub session_id: Option<String> }
pub enum CleanupCategory { BuildOutput, NodeModules, UserCache, NpmCache, CargoCache, Trash, OldTmp }
pub struct BigItem { pub path: String, pub kb: u64, pub category: Option<CleanupCategory>, pub session_id: Option<String> }
pub struct DiskReport { pub host_id: String, pub ok: bool, pub complete: bool, pub scanned_at: String, pub top: Vec<BigItem>, pub cleanable: Vec<BigItem>, pub cleanable_kb: u64 }
pub struct CleanupItem { pub path: String, pub category: CleanupCategory }
pub enum SkipReason { Outside, Kind, Link, Missing, Owner, Recent, Tracked, Failed, NotReached }
pub struct SkippedItem { pub item: BigItem, pub reason: SkipReason }
pub struct CleanupReport { pub host_id: String, pub complete: bool, pub deleted: Vec<BigItem>, pub skipped: Vec<SkippedItem>, pub freed_kb: u64 }
```

### 16.4 IPC
Every command has a FakeApi implementation. A long action returns an `OpJob`, and the UI polls `ops_jobs` every 1 s while a job is on screen. There is no new event.
- Jobs: `ops_jobs() -> Vec<OpJob>`; `ops_job_cancel(id) -> ()`.
- WSL:
  - `wsl_distros() -> Vec<Distro>`;
  - `wsl_start(name) -> ()`;
  - `wsl_stop(name, confirmed_sessions: u32, backup_id: Option<String>) -> ()`;
  - `wsl_export(name, folder: Option<String>) -> OpJob`;
  - `wsl_import(name, tar_path, folder: Option<String>) -> OpJob`;
  - `wsl_clone(source, name) -> OpJob`.
- Backups:
  - `backup_need(host_id, action: OpKind) -> BackupNeed`;
  - `backup_create(host_id, reason) -> OpJob`;
  - `backup_list() -> Vec<Backup>`;
  - `backup_delete(id) -> ()`.
- Provision:
  - `provision_check(host_id) -> ProvisionReport`;
  - `provision_terminal(host_id, items: Vec<ProvisionKey>, cols, rows, on_data: Channel<PtyChunk>) -> String`: an ephemeral PTY key, like `host_quick_terminal`.
- Placement: `placement_suggest(agent: AgentKind, repo_id: String) -> Vec<HostChoice>`.
- Dev servers: `dev_servers(host_id) -> Vec<DevServer>`; this computer is `local`. The UI asks every 20 s while it shows a host's dev servers, through one reader per host.
- Disk:
  - `disk_scan(host_id) -> OpJob`;
  - `disk_report(host_id) -> Option<DiskReport>`;
  - `disk_cleanup(host_id, items: Vec<CleanupItem>, confirmed_kb: u64, backup_id: Option<String>) -> CleanupReport`.

### 16.5 Rules
- **Seam.** Every process of `ops/` starts through `OpsRunner`. In production that is `proc::cmd` with `CREATE_NO_WINDOW` (local `wsl.exe`, `netstat.exe`), or `host_argv` plus `HostGate` (remote one-shots). The one exception is the dev server listing of a WSL or SSH host, which reuses the M11 port listing (`hosts::ports::run_listing_with`: the constant `ss -ltnHp` through `host_argv` and `HostGate`). Tests inject a recording runner, so no test starts `wsl.exe`, reads `~/.ssh` or touches a real distro. A grep test keeps `wsl.exe` out of every `ops/` file except `wsl.rs`, and out of `wsl.rs` except through the runner.
- **Scripts.** Every remote script is a `const` sent through `host_argv` (§13.4): `PROVISION_CHECK_SCRIPT`, `PROVISION_SCRIPT`, `WORK_BACKUP_SCRIPT`, `DISK_SCAN_SCRIPT` and `CLEANUP_SCRIPT`. Paths, item keys, refs and names are only `$1…`. `PROVISION_SCRIPT` accepts only the keys `git`, `tmux` and `work_root`.
- **WSL argv.** A distro name must pass `valid_distro_name` (`^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$`) and must be in the current `wsl.exe -l -v` list (stop, start, export, clone source), or must not be in it (import, clone target). Windows paths are `PathBuf`s; an argument never starts with `-`. Never `--shutdown`, never `--unregister` (the live test's own clean-up of an `ac-test-*` distro it created is the one exception), and never `--import` over an existing name.
- **Destructive actions** (`wsl_stop`, `disk_cleanup`, `provision_terminal`):
  - `guard(host_id)` must pass: no agent working (S-UB-8) and no other operation on that host or distro.
  - The confirmed count or size must equal the core's own fresh value.
  - `backup_need` is honoured: `Required` needs a complete backup of that host from the last 10 minutes.
  - A `HoldGuard` is held for the whole run.
- **Never.** No reboot or stop of this computer. No automatic action of any kind. No write to `~/.ssh` or to any `.ssh` file. No `sudo` outside the user's own typing in the provision PTY. No `rm` outside `CLEANUP_SCRIPT`.
- **Logs.** Each action writes `ops_log` (§15.5) with a fixed action key (`wsl_stop`, `wsl_export`, `backup_create`, `cleanup`, …) and a fixed outcome key. Counts and sizes may be logged; paths, command lines, typed text and terminal output may not.
- **Holds and jobs end with the app.** A running job's process sits in a `JobGuard`. At start-up, an incomplete backup or export is deleted and its row removed. A failed or cancelled import removes its folder, and a distro it registered (believed impossible; M14-T01 proves it) is reported, never unregistered by the app.

## 17. Switch agent in a session (S-SW-*, decided 2026-11-23)

Plan: `docs/plans/M15-agent-switch.md`. No new dependency: §1 is unchanged. A switch is a change of the session's *current agent pointers*; the session row, its worktree and its transcript stay. Chat sessions only; `ac-core` keeps no tauri.

### 17.1 Core layout
- `crates/ac-core/src/agent_switch/`. M15-T02 declares every file in `mod.rs` (later files start as one-line stubs), so no later task edits `mod.rs`:
  - `model.rs`: the types of §17.3 (ts-rs, in the module, like §14.2);
  - `brief.rs`: **pure** `build_brief(input: &BriefInput, labels: &HandoffLabels) -> Brief`; no I/O, no clock, no process. `BriefInput` holds the transcript slice, the git facts and the target; the same input gives the same bytes;
  - `mode.rs`: **pure** `map_mode(mode: PermissionMode, to: AgentKind, last_on_target: Option<PermissionMode>) -> (PermissionMode, bool /* changed */)`;
  - `limits.rs`: **pure** `limit_actions(hit: &LimitHit, ctx: &LimitContext) -> Vec<LimitAction>` (accounts, their auth and usage, the catalog, the other agent's readiness are inputs);
  - `facts.rs`: `brief_input(core, session_id, target) -> BriefInput`: reads the transcript, `git diff --stat <base>...HEAD` and `git status` through the existing `git` module (no new git code path beyond one `diff --stat` call);
  - `service.rs`: `SwitchService`: preview, switch, delivery bookkeeping, scheduled sends, the switch-back offer, the single timer;
  - `schedule.rs`: the scheduled-send store and the due check (pure `due(now, rows) -> Vec<id>`).
- `crates/ac-core/src/db/agent_switch.rs` holds every SQL statement of §17.2.
- `Core.switch: Arc<SwitchService>` is created in `Core::open` (not lazily: persisted scheduled sends and offers must fire after a restart). Its timer is one tokio task that sleeps until the next due time, **at most 60 s at a time** (a wall-clock check that survives Windows sleep), and does nothing when no row is due.
- `sessions/runtime_chat/mod.rs` gains `switch_to(id, plan: SwitchPlan)`: `sleep_then` (the pattern of `Core::switch_session_account`), swap the pointers, spawn with `resume_ref` or none, wait for **ready** (Claude: the `initialize` reply; Codex: the `thread/start` or `thread/resume` reply), then write the brief through the delivery hook. It also exposes `deliver_once(id, item: DeliveryItem)` used by the brief and the scheduled send.
- `agents/claude.rs` and `agents/codex.rs`: `parse_line` / `parse_message` emit `AgentEvent::LimitReached` from the fields of PROTOCOLS "Usage limits" (M15-T01). A turn that ends with a recognised limit emits `LimitReached` and `TurnCompleted`, never `Error`. Nothing else in the adapters changes.
- IPC commands live in `src-tauri/src/commands/agent_switch.rs`.

### 17.2 Data
M15 takes one migration, with the next free number when M15-T02 runs (0024 is the highest on `main` at M15-T00; M12, M13 and M14 may take more), appended at the end of `migrations()`.
```sql
-- Parked conversations: one row per (session, agent, account) that is NOT the current one.
-- The current conversation stays in sessions.agent / agent_ref / account_id / model / effort / permission_mode.
CREATE TABLE session_conversations (
  session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  agent TEXT NOT NULL CHECK (agent IN ('claude','codex')),
  account_key TEXT NOT NULL,             -- accounts.id, or '' for System default
  agent_ref TEXT,                        -- Claude session_id / Codex thread id; NULL after a failed resume
  model TEXT, effort TEXT, permission_mode TEXT,
  left_seq INTEGER NOT NULL,             -- transcript seq when the session switched away (S-SW-7 "since")
  left_at TEXT NOT NULL,
  limited_until TEXT,                    -- the reset time of the limit it left with, if any
  remind_on_reset INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (session_id, agent, account_key));
CREATE TABLE handoffs (
  id TEXT PRIMARY KEY, session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  from_agent TEXT NOT NULL, to_agent TEXT NOT NULL, account_changed INTEGER NOT NULL DEFAULT 0,
  resumed INTEGER NOT NULL, text TEXT NOT NULL, est_tokens INTEGER NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('pending','handed_off','delivered','uncertain')),
  created_at TEXT NOT NULL, sent_at TEXT);
CREATE TABLE scheduled_sends (
  id TEXT PRIMARY KEY, session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  agent TEXT NOT NULL, account_key TEXT NOT NULL, text TEXT NOT NULL, attachments_json TEXT NOT NULL DEFAULT '[]',
  due_at TEXT NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('pending','handed_off','delivered','uncertain','cancelled')),
  created_at TEXT NOT NULL, sent_at TEXT);
CREATE UNIQUE INDEX scheduled_sends_one_pending ON scheduled_sends(session_id) WHERE state = 'pending';
ALTER TABLE sessions ADD COLUMN limit_json TEXT;          -- the current agent's LimitHit, NULL when none
ALTER TABLE sessions ADD COLUMN switch_back TEXT CHECK (switch_back IN ('claude','codex'));   -- the S-SW-15 offer
```
- `sessions.agent` stays the **current** agent (the CHECK already allows both). A switch writes the parked row and the new pointers in **one transaction**, before any process starts.
- Delivery (S-SW-8, the M13-T10 rule of §15.2): a `handoffs` / `scheduled_sends` row is `pending` until the first byte is written, then `handed_off`, then `delivered` when the agent confirms the turn (Claude: the first CLI line of that turn; Codex: the `turn/start` reply). `handed_off` goes back to `pending` only when the write returned an error before any byte. A process exit while `handed_off`, and every `handed_off` row found at start-up, becomes `uncertain`. Nothing ever moves `uncertain` back.
- At start-up: `scheduled_sends` `pending` with `due_at` in the past fire once (S-SW-14); `handed_off` → `uncertain`.

### 17.3 Types
ts-rs, in `agent_switch/model.rs` (snake_case; times are RFC 3339 strings; a `u32`/`u64` is `#[ts(type = "number")]`). Planner-level: a task may refine fields in its Interfaces block before its red tests.
```rust
pub struct SwitchTarget { pub agent: AgentKind /* claude | codex */, pub account_id: Option<String> /* None: the stored one, else the provider's selected */ }
pub struct HandoffLabels { pub original_request: String, pub done_by: String /* "Đã làm ({agent})" */, pub changes: String, pub next_step: String, pub since_other: String /* "Trong lúc đó {agent} đã làm" */, pub ran: String /* "Đã chạy {n} lệnh, sửa {m} file" */,
  pub uncommitted: String /* "Chưa commit: {staged} đã stage, {changed} đã sửa, {untracked} chưa theo dõi" (M15-T04) */ }
pub enum SwitchBlock { Working, AskOpen, Starting, TerminalSession, TeamMember, SameConversation, NotInstalled, NotSignedIn }
pub struct HandoffPreview { pub target: SwitchTarget, pub account_label: Option<String>, pub resume: bool, pub brief: String, pub est_tokens: u32, pub truncated: bool,
  pub mode_from: PermissionMode, pub mode_to: PermissionMode, pub mode_changed: bool, pub blocked: Option<SwitchBlock>, pub old_agent_limited: bool }
pub struct SwitchAgentInput { pub target: SwitchTarget, pub brief: String /* as confirmed; "" sends nothing; ≤ 64 KiB */, pub remind_on_reset: bool }
pub enum SwitchResult { Switched { session: Session, handoff_id: Option<String> }, ResumeFailed { session: Session }, Refused { block: SwitchBlock } }   // serde tag "kind"
pub enum DeliveryState { Pending, HandedOff, Delivered, Uncertain }
pub struct Handoff { pub id: String, pub session_id: String, pub from_agent: AgentKind, pub to_agent: AgentKind, pub account_changed: bool, pub resumed: bool, pub text: String, pub est_tokens: u32, pub state: DeliveryState, pub created_at: String, pub sent_at: Option<String> }
pub struct LimitHit { pub agent: AgentKind, pub window: Option<String>, pub model: Option<String>, pub resets_at: Option<String>, pub observed_at: String }
pub struct NearLimit { pub window: String, pub used_percent: f64, pub resets_at: Option<String> }
pub enum ScheduledState { Pending, HandedOff, Delivered, Uncertain, Cancelled }
pub struct ScheduledSend { pub id: String, pub session_id: String, pub agent: AgentKind, pub due_at: String, pub state: ScheduledState, pub preview: String /* first 200 characters */ }
pub struct SwitchState { pub switched: bool, pub limit: Option<LimitHit>, pub near_limit: Option<NearLimit>, pub scheduled: Option<ScheduledSend>, pub switch_back: Option<AgentKind> }
pub enum LimitAction { SwitchAccount { account_id: String, label: String }, SwitchModel { model: String, display: String }, SwitchAgent { agent: AgentKind }, Wait { at: String } }   // serde tag "kind"
pub struct LimitNotice { pub hit: LimitHit, pub actions: Vec<LimitAction> /* in S-SW-12 order */ }
```
- `Session` (`model.rs`) gains `switch: SwitchState` (`#[serde(default)]`). `near_limit` lives in memory only (set by `ChatRuntime` when a `RateLimit` of the session's own process reaches 90 %, cleared by a lower reading or a new reset time); the rest is read from the tables above.
- `AgentEvent` (§5.1) gains two persisted variants:
  - `LimitReached { window: Option<String>, model: Option<String>, resets_at: Option<String>, message: Option<String> }` (`message` since M31-T02a);
  - `AgentSwitched { from: AgentKind, to: AgentKind, account_changed: bool, handoff_id: Option<String>, est_tokens: Option<u32> }` (the divider of S-SW-5).
- `StateInput::Agent(LimitReached)` changes nothing by itself; the `TurnCompleted` after it gives WaitingInput (§4.1 is unchanged).

### 17.4 IPC
Every command has a FakeApi implementation in the task that adds it.
| Command | Args | Returns |
|---|---|---|
| `handoff_preview` | `id, target: SwitchTarget, labels: HandoffLabels` | `HandoffPreview` (no side effect: no row, no process, no write) |
| `session_switch_agent` | `id, input: SwitchAgentInput` | `SwitchResult` |
| `handoff_get` | `handoff_id` | `Handoff` |
| `handoff_send` | `handoff_id` | `Handoff` (only a `pending` one; any other state is refused) |
| `limit_actions` | `id` | `Option<LimitNotice>` (`None` when the session has no limit) |
| `scheduled_send_create` | `id` | `ScheduledSend` (the core picks the unanswered message and the reset time; refused without a reset time or with one pending) |
| `scheduled_send_cancel` | `scheduled_id` | `()` |
| `switch_back_dismiss` | `id` | `Session` |

The model action of S-SW-12 uses the existing `session_set_model_settings` (S-MD-1). There is no new event: changes arrive as `session-changed` (with `Session.switch`) and `transcript-appended` (the two new `AgentEvent` variants). Notice keys: `notice.sw_mode_mapped|<from>|<to>`, `notice.sw_scheduled_cancelled`, `notice.sw_scheduled_sent_late`, `notice.sw_delivery_uncertain`, `notice.sw_resume_failed`.

### 17.5 Rules
- **Never by itself.** No code path switches an agent, an account or a model, or sends a scheduled message, without a click recorded as a row (`handoffs`, `scheduled_sends`). The timer only sends rows the user created and only sets the `switch_back` offer.
- **Turn boundary.** `session_switch_agent` and `scheduled_send` delivery re-check the state inside the runtime lock: Starting, Working, NeedsPermission or an open ask refuses (`SwitchBlock`). A scheduled send that comes due while a turn runs waits for the turn's end.
- **Brief content.** `build_brief` reads `UserMessage`, `AssistantText`, `ToolStarted` (name only, for counts), `FileChanged` (path only), `LimitReached`, `AgentSwitched` and `TurnCompleted`. It never reads `ToolFinished.output_preview`, `Thinking`, tool inputs, attachments or anything outside the database and the worktree's git output.
- **Accounts.** A switch never writes a CLI's login files and never copies conversation files; history is shared by junctions (S-AC-15).
- **Team, terminal, meeting.** `SwitchBlock::TeamMember` for any session with `Session.team`; `TerminalSession` for `mode = terminal`. `meeting/` is untouched.

### 17.6 UI
`ui/src/features/switch/`: `AgentMenu` (header pill menu, card menu group, palette action), `SwitchDialog`, `SwitchDivider`, `HandoffViewer`, `LimitNotice`, `NearLimitNotice`, `ScheduledSendBar`, `SwitchBackNotice`. No new store: `Session.switch` arrives with `useSessions`; the dialog calls `handoffPreview` when it opens. i18n keys `sw.*` in fragments `ui/src/i18n/settings/sw<nn>.{vi,en}.ts` (glob-merged), one per UI task.

## 18. Database client, batch 1 (S-DB-10..17, decided 2026-11-23)

Plan: `docs/plans/M17-db-batch1.md`. No new dependency.

### 18.1 Layout
- **Rust:** `pgclient/catalog.rs` (new: one read-only round trip per database), `pgclient/export.rs` (Markdown; the export
  registers under a tab id so `db_cancel` stops it and the `.part` file is deleted), `pgclient/run.rs` (`BUFFERS` with
  `ANALYZE`; the prod check before any statement), `pgclient/mod.rs` (environment, duplicate, status, role check on save).
- **UI:** `ui/src/state/dbWorkspace.ts` (the one store of DB view state; persisted to `localStorage` `ac.db.workspace`
  through `persistable`), `features/db/plan/planModel.ts`, `features/db/grid/copyFormats.ts`, `RowStore` in
  `features/db/resultPaging.tsx`, `features/db/catalog.ts` (`useDbCatalog`, `catalogFilter`, `schemaMarkdown`),
  `features/db/ask/`. `App.tsx` keeps `DbView` mounted (`hidden`, `inert`) after its first open.

### 18.2 Data
Migration `0025_db_environment.sql`: `ALTER TABLE db_connections ADD COLUMN environment TEXT NOT NULL DEFAULT 'none' CHECK
(environment IN ('none','dev','staging','prod'))`. The workspace is not in SQLite.

### 18.3 Types (`pgclient/model.rs`, ts-rs)
`DbEnvironment { None, Dev, Staging, Prod }` on `DbConnection` and `DbConnectionInput`; `DbRoleCheck { Safe, Unsafe {
superuser, can_write }, Unchecked { kind } }`; `DbSaveOutcome { connection, role }`; `DbConnectionStatus { Connected,
Idle, Failed { kind } }`, `DbConnectionState { id, status }`; `DbCatalog`, `DbCatalogSchema`, `DbCatalogRelation`,
`DbCatalogColumn`, `DbCatalogForeignKey`; `DbExportFormat::Markdown`; `DbErrorKind::{ProdConfirm, UnsafeRole}`.

### 18.4 IPC (`src-tauri/src/commands/db.rs`)
| Command | Args | Returns |
|---|---|---|
| `db_connection_save` (changed) | `input, accept_unsafe_role: bool` | `DbSaveOutcome` |
| `db_connection_duplicate` | `id, name` (localized by caller) | `DbConnection` (password copied inside the core) |
| `db_connection_status` | – | `Vec<DbConnectionState>` (client cache only, no network) |
| `db_catalog` | `connection_id, database` | `DbCatalog` |
| `db_run` (changed) | `…, prod_confirm: Option<String>` | `DbRun` |
| `db_export` (changed) | `tab_id, connection_id, database, sql, format, path` | `DbExportDone` |

### 18.5 Rules
- The prod check runs in the core on every run path: a `Prod` connection's run whose statements are not all reads is
  refused with `ProdConfirm` unless `prod_confirm` equals the target `database` argument, before any statement.
- No row value, password, connection string or error detail is persisted by the UI; the agent message of S-DB-17 holds
  schema, SQL, error and plan, never rows.
- The catalog read is the only query the app sends by itself, read-only, on connect, on opening a database, on Làm mới and
  after a run that changes the schema.

## 19. Work experience (S-UX-*, decided 2026-11-23)

Plan: `docs/plans/M18-work-ux.md`. No new dependency; toast click activation from the Action Center needs approval of
`tauri-plugin-deep-link` and is not built.

### 19.1 Layout
- **Rust:** `notify_rules.rs` (`toast_text`, `in_quiet_hours`), `src-tauri/src/notify.rs` (Tag = session id, Group
  `session`, `History.Remove`, `SuppressPopup`, audio, `request_user_attention`, `set_overlay_icon` with a count drawn in
  code), `git/clone_progress.rs`, `git/hunk.rs`, `team/terminal_send.rs`, `team/merge.rs`, `cost_days.rs`.
- **UI:** `ui/src/ui/shortcutLabel.ts`, `features/palette/{fuzzy,sessionCommands,recent}.ts`,
  `features/chat/{history,appCommands}.ts`, `features/chat/TranscriptFind.tsx`, `features/terminal/TerminalDrawer.tsx`,
  `features/create/CreateSteps.tsx`, `features/changes/{ReviewAll.tsx,reviewComments.ts}`,
  `features/team/MergeWorkerDialog.tsx`, `features/statusbar/CostChip.tsx`, `app/ToastReturnPill.tsx`,
  `features/settings/primitives/useDefault.ts`.

### 19.2 Data
Two migrations (next free numbers): `sessions.last_activity_at`, `sessions.last_text` (≤ 140 chars, whole messages
only); `cost_days (day, session_id, first_usd, last_usd, PRIMARY KEY (day, session_id))`. The first message is a row of
`queued_messages` with a delivery state, not a new table.

### 19.3 Types (ts-rs)
`CreateSessionInput.first_message: Option<String>`; `QueuedMessage.delivery: QueueDelivery { Pending, HandedOff,
Uncertain }`; `CreateStep { kind: CreateStepKind { Worktree, Setup, Agent }, state: CreateStepState { Running, Done,
Skipped, Failed { tail } } }`; `CloneProgress { phase: ClonePhase, percent, stalled }`; `Session.last_activity_at`,
`Session.last_text`; `QuietHours { from, to }` in the notifications block; `SettingsDefaults`; `CostToday { usd,
sessions, without_cost }`; `HunkRef { path, header, hash }`; `MergeOutcome`, `MergeRefusal`.

### 19.4 IPC
| Command / tool | Args | Returns |
|---|---|---|
| `session_create` (changed) | `input, progress: Channel<CreateStep>` | `Session` |
| `project_clone` (changed) | `clone_id, url, dest_dir, progress: Channel<CloneProgress>` | `Project` |
| `project_clone_cancel` | `clone_id` | `()` |
| `settings_defaults` | – | `SettingsDefaults` |
| `cost_today` | – | `CostToday` |
| `git_stage_hunk` | `session_id, hunk: HunkRef, unstage: bool` | `()` |
| `team_merge_worker` | `lead_id, worker_id, expected_head` | `MergeOutcome` |
| MCP `team_diff` (lead only) | `worker` | `{ stat, patch, truncated }` |
| event `toast-focus` (replaces the focus-time `open-session`) | `session_id` | – |

### 19.5 Rules
- The first message and a team paste to a Terminal worker follow the at-most-once rule of §15.2.
- Clone cancel deletes the destination only when the clone created it; merge runs only on a clean, idle lead worktree with
  the head the dialog showed, and aborts on conflict; hunk staging re-reads the diff and touches the index only.
- Toast text is set through the XML DOM (never string-built), request text ≤ 120 chars, controls stripped.
- Hints that name a key read the live binding (`useShortcutLabel`); a test forbids hard-coded key text in UI code.

## 20. Stability and performance (M16, decided 2026-11-23)

No new module: each fix sits where the defect is. Plan: `docs/plans/M16-stability-performance.md` (decisions D1–D9).

### 20.1 Error codes (S-GL-13)
- `crates/ac-core/src/error.rs`: `ErrorCode` (ts-rs, snake_case). Generic codes, one per `CoreError` kind: `io`,
  `database`, `git`, `not_found`, `conflict`, `invalid`, `process`, `timeout`, `internal`; specific codes for each
  distinct user-facing message (`project_name_taken`, `folder_exists`, `path_outside_worktree`, … the M16-T08a
  inventory). `CoreError::Coded { code, detail }`, `CoreError::code()`, `CoreError::coded(code, detail)`.
- Wire format (D5): commands keep `Result<T, String>`; every `CoreError` becomes `"[<code>] <detail>"` through
  `ac_core::error::ipc_error`, used by `src-tauri/src/commands/mod.rs::blocking` and every other `CoreError` → `String`
  in `commands/*.rs`. Structured errors that exist (`DbError`) are unchanged.
- UI: `ui/src/ipc/errorText.ts` `describeError(e) -> { code, title, detail }`; titles from `error.code.<code>` keys via an
  exhaustive `Record<ErrorCode, Key>`; `errorText(e)` returns the title; `ErrorState` copies title + code + detail.

### 20.2 Transcript
- `session_open(id, limit: Option<u32>) -> TranscriptPage`: the newest `limit` rows (default 200), extended back to the
  oldest unresolved `PermissionRequested` / `QuestionAsked`; marks read and focuses as before. Older pages:
  `session_transcript_page` (existing), now in `Api` as `sessionTranscriptPage`.
- `AgentEvent::Unknown { raw }` (§5.1): `AgentEvent::decode(json)` maps a parse failure to it (raw cut at 2 KiB);
  `append_event` refuses it.
- Restart (S-CH-14): `sessions/hooks/lifecycle.rs` closes open requests with `PermissionResolved { decision: Deny,
  auto: true, app_closed: true }` / `QuestionResolved { answers: None, auto: true, app_closed: true }` and appends
  `Notice { text: "notice.turn_interrupted_app_closed" }`, in the start-up transaction, before any auto-resume.
- UI store: pages, `retain(id)`, `KEEP_TRANSCRIPTS = 3`, deltas flushed once per animation frame, `groupIncremental`
  reusing the blocks before the last closed turn.

### 20.3 Events
| Event | Payload | Emitted when |
|---|---|---|
| `session-changed` | `Session` | *changed:* from an append only when a field other than `updated_at` changed, or `updated_at` alone after 30 s (`ACTIVITY_EMIT_EVERY`); every other path as before |
| `lost-changed` | `null` | the lost-session rows changed (start-up detection, dismiss, restore, stop record); once per operation |
| `app://quit-requested` | `RunningWork` | a quit needs confirmation; once per ask generation |

`CoreEvent` gains `LostChanged`. PTY output (§6.2 note) is batched in `pty.rs`: the first read after ≥ 16 ms of quiet is
sent at once, later reads are joined until 16 ms or 64 KiB.

### 20.4 Commands
| Command | Args | Returns |
|---|---|---|
| `app_quit` | `force: bool` | `()` (not forced: asks through the gate; forced: exits) |
| `app_quit_pending` | – | `Option<RunningWork>` |
| `app_quit_cancel` | – | `()` |
| `app_restart` | – | never returns (`AppHandle::restart`) |
| `team_budget_set` | `lead_id, budget: Option<u64>` | `TeamView` (`None` follows Settings › Team; `Some(0)` = none) |
| `ledger_draft` | `session_id, fresh: bool` | `DraftResult` (*changed:* reuses an unsent draft unless `fresh`) |
| `session_open` | `id, limit: Option<u32>` | `TranscriptPage` (*changed*, §20.2) |

Each has a FakeApi implementation in the task that adds or changes it.

### 20.5 Rules
- **Quit gate** (`src-tauri/src/quit.rs`): close button without tray-hide, Alt+F4 and tray Quit call `request_quit`;
  `decide_quit(force, confirm_close_running, Core::running_work(), shutting_down)`; Windows ending the session exits.
  `shutdown` runs once.
- **Tokens** (D3): Claude `TurnCompleted.input_tokens` = input + cache creation + cache read; no backfill.
- **Per-team budget:** `settings` row `team.budget:<lead_id>` (u64 JSON), deleted with the lead; else
  `settings.team.token_budget`.
- **Risk** (S-TEAM-16): `sessions/peek.rs` `git_risky(args)` + the extended regex; a deny-list (D4).
- **Ledger draft** (D6): `claude -p --output-format json --max-turns 1 --tools "" --strict-mcp-config [--model
  <source_control.ledger_model>]`, fixed, not user-editable; input `useful_lines` ≤ 40 000 chars; the file stays in the
  project's main folder.
- **Team wait** (D8): `TeamSignal` (Mutex + Condvar) instead of the 500 ms poll; `WAIT_CAP` 600 s when the launch sets
  Claude `MCP_TOOL_TIMEOUT=660000` and Codex `tool_timeout_sec = 660` for the team server, else 50 s; `WaitReport`
  ≤ 8 000 chars.
- **Drafts:** zustand `persist` (bundled in `zustand`), key `ac.unsent.v1`, text only (D7).
- **Tests:** `testing::TestDir` panics on a folder it cannot remove; `scripts/cargo-test-tmp.mjs` runs the Rust tests
  with `TMP`/`TEMP` in `target/test-tmp/<run>` and fails on leftovers (D9: nothing outside that root is deleted).

## 21. Desktop hardening and images in chat (S-HD-*, S-IMG-*, decided 2026-11-25)

Plan: `docs/plans/M19-desktop-hardening.md`. No new dependency, feature, plugin or capability.

- **Backup before migrating (S-HD-1).** `db::migrate` reads `user_version`; for a file database with 0 < version <
  latest it calls `db/backup.rs::backup_before_migration`, which runs `VACUUM INTO ?1` (the target path bound as a
  parameter) into `<data dir>\db-backups\agent-console-v<from>-<yyyymmdd-HHMMss>.db`. A failed copy returns an error
  and `to_latest` is not called. After a successful migration `prune_backups` keeps the three newest. `Db::init` gets the
  file path (`None` in memory).
- **Source guards (S-HD-2, S-HD-3).** `crates/ac-core/tests/source_guards.rs` reads `crates/ac-core/src` and
  `src-tauri/src` as text, ignores test code (`tests/`, test-only files, and every `#[cfg(test)]` item, found by
  counting braces), and checks:
  network APIs only at allow-listed `(file, pattern)` pairs with reasons; `Command::new(` only in `proc.rs`,
  `CommandBuilder::new(` only in `pty.rs`; `proc::cmd` sets `CREATE_NO_WINDOW`; no symbolic-link creation (junctions
  allowed). `ui/src/noNetwork.test.ts` does the same for `fetch`/`XMLHttpRequest`/`WebSocket`/`EventSource`/`sendBeacon`.
- **Stored caps (S-HD-4).** `agents::cap::cap_event` caps each JSON string of `ToolStarted.input` at 64 KiB
  (`cap_json`) and `FileChanged.diff` at 512 KiB (`cap_text`), marker `… [+N]`. It runs once, in
  `SessionService::append_event_after_commit`, the one place a transcript row is written, so every source is capped
  before the row is stored or emitted (it is not idempotent, so nowhere else).
- **Storage (S-HD-5).** `storage.rs`: `Core::storage_info()` sums the db file and its `-wal`, the `db-backups` folder,
  and reads the data drive's free space with `admit::free_disk_bytes`. `Core::storage_compact()` refuses with
  `storage_space` when free < db size, else runs `PRAGMA wal_checkpoint(TRUNCATE); VACUUM; PRAGMA
  wal_checkpoint(TRUNCATE);` holding the one connection lock (other services wait). Commands `storage_info` and
  `storage_compact` sit in `commands/app.rs`; the UI is Settings › Advanced › App data.
- **Chat images (S-IMG-3).** `Core::chat_image(session_id, path)` → `chat_image::read(path, roots, named)`: a plain
  absolute path (no `..`); a regular file, not a link or reparse point (checked before and, with
  `FILE_FLAG_OPEN_REPARSE_POINT`, after opening); ≤ 20 MB; `chat_mime` (`files::image_mime` ∩ {png, jpeg, gif, webp},
  by content); and, after `fs::canonicalize` on both sides, under a root (the session's `cwd`, its worktree, `<data
  dir>\pasted`) or equal to an absolute path the session's own transcript names (a `UserMessage.attachments` entry or a
  `Read` tool's `input.file_path`). A missing file is `image_missing` only when the session could show that path, else
  `image_refused`. Returns base64; the UI makes a `blob:` URL (no new scheme, no asset protocol).
  `Attachment::from_path` classifies by the same `chat_mime`.
- **Open and reveal (S-IMG-4).** Commands `open_file` / `reveal_file(session_id, path)` call `Core::chat_image_open` /
  `chat_image_reveal`, which run the full S-IMG-3 read first, then `open::open_file` (Explorer with the path; only
  picture names png/jpg/jpeg/gif/webp, never a folder) / `open::reveal_file` (Explorer with
  `raw_arg('/select,"<path>"')`), both through `proc::cmd`.
- **UI.** `features/chat/images/useChatImage.ts`: `ImageCache` of blob URLs, ≤ 64 entries or 96 MB, on-screen entries
  pinned, `revokeObjectURL` on eviction. `useVisible.ts`: one shared `IntersectionObserver` (128 px margin).
  `ChatPictures.tsx`: sent attachments, Read pictures and local Markdown images; `ImageTile.tsx` (56 / 80 px);
  `viewer.ts` (`useImageViewer`) and `ImageViewerDialog.tsx`, which wraps `features/files/ImageView.tsx` (given `url`,
  `inDialog`).

## 22. Identity and layout (S-VI-*, decided 2026-11-26)

Plan: `docs/plans/M20-new-look.md`. Rules `docs/design/DESIGN.md`, values `docs/design/DESIGN_SYSTEM.md`, words
`docs/design/GLOSSARY.md`, reference images `docs/design/identity/`. No new dependency, plugin or capability; the only new
files are the Inter and JetBrains Mono woff2 subsets and their OFL licences. Look v2 (18/12/2026, S-VI-17, M39) returns to Geist in the next interface because it now ships a Vietnamese subset. Bundling its variable latin, latin-ext and vietnamese woff2 subsets and OFL licence is a follow-up. Until then the default stack uses installed Geist or the system fallbacks. Inter remains bundled and available in the font picker. No font package or settings migration is added.

- **Tokens.** One set in `ui/src/styles/tokens.css`, semantic names only (the plan's Appendices A and G), dark and light. The
  legacy names banned in `tokens.test.ts` stay banned. A colour literal lives only in `tokens.css`, the terminal palette
  (`features/terminal/theme.ts`), the project palette (`features/sidebar/colors.ts`) and the fakes (`ipc/seed.ts`,
  `ipc/preview.ts`).
- **New UI pieces.** `ui/src/ui/StateGlyph.tsx` (one shape per `StatusVisual`), `ui/src/ui/PromptLine.tsx` (host ·
  folder · branch, used by Chat, Terminal and New session), `ui/src/features/chat/TurnReceipt.tsx`,
  `ui/src/features/details/overlay.ts` (`detailsOverlays(windowWidth, sidebarWidth)`) and
  `ui/src/features/terminal/links.ts` (the `file:line` link provider).
- **Model.** `features/chat/group.ts` gains `ReceiptBlock`. `SidebarPrefs` gains `hosts_collapsed` and `CleanupSettings`
  gains `enabled: Option<bool>`; both use serde defaults, so no migration. `TerminalSettings` gains
  `defaults_version` (T23: two untouched defaults are upgraded once on read). `Session` gains `state_guessed` (T24;
  never stored).
- **IPC.** Two new commands, and no new event.
  - `open_in_editor_at` opens terminal links. Nothing is executed.
    - On this computer the path must resolve inside the session's worktree or be an existing absolute file.
    - On a WSL, SSH or Docker host it follows the rules of `vscode_remote_uri`.
  - `fonts_installed` lists the installed fonts with their monospace and Vietnamese flags (GDI, in `src-tauri`).
- **Settings.** `SETTINGS_GROUPS` becomes `["start", "app", "agents", "git", "machines", "about", "repositories"]`. A
  moved row keeps its stored block and key.
- **Name.** The displayed name is `APP_NAME` ("Termplex") in `ui/src/app/constants.ts` and `src-tauri/src/notify.rs`,
  and `productName` in `tauri.conf.json`. The identifier `com.agentconsole.app` and every name on disk stay.
- **Words.** `i18n.test.ts::vi_strings_follow_the_glossary` and `source_guards.rs::notice_keys_are_translated` keep the
  wording and the core's notice keys in line with the glossary.

## 23. Session tabs in the title bar (S-SH-4, decided 2026-12-01)

Plan: `docs/plans/M20-new-look.md`, task M20-T27 (phase 1 of the tab model: one tab per session), then
`docs/plans/M28-ui-parity.md`, task M28-T06 (tabs per workspace, in the core), then task M27-T01 (terminal tabs, in the
core). No new dependency, plugin or capability.

- **Data.** Migration `0027_open_tabs.sql` made `open_tabs(session_id, position, focused)` and `0028_open_tabs_pinned.sql`
  added `pinned`. Migration `0029_workspace_tabs.sql` (M28-T06) replaces it with tabs per **workspace**:
  - `workspace_tabs(id TEXT PRIMARY KEY, session_id REFERENCES sessions ON DELETE CASCADE, kind IN ('session','file','diff'),
    target, position, pinned)`. `target` is the file's path or the diff's target, as the UI writes it, and is NULL exactly
    for a session tab. One row per session, kind and target. Every tab goes with its session.
  - The UI's targets (M28-T08, `viewerItem` / `viewerOf` in `ui/src/state/ui.ts`): a **file** tab's target is the file's path
    relative to the session's folder (`/`-separated, as `files_read` takes it); a **diff** tab's is `<group>:<path>`, where
    `<group>` is the Changes group it was opened from (`staged`, `changes` or `untracked`; it never holds a colon, so the first
    colon splits) and `<path>` the file's path as `git_status` gives it. The diff view follows the file to another group
    (`reconcile`) without changing the target, so one diff tab per group the user opened it from.
  - `open_workspaces(workspace_key TEXT PRIMARY KEY, active_tab REFERENCES workspace_tabs ON DELETE SET NULL, last_visit,
    is_current)`, with a unique partial index on `is_current = 1`: at most one workspace is open.
  - A tab's workspace is **not stored**: it follows from its session (`tabs.rs`, `KEYS`): `wt:<worktree id>` when the
    session's worktree row exists, else `dir:<project id>@<host id>` for a folder project (its sessions share it), else
    `s:<session id>`. A tab can never sit in the wrong workspace, and when a worktree row goes its session's tabs follow
    the session to `s:<id>`.
  - The upgrade turns each `open_tabs` row whose session exists into a session tab with the same position and pin, gives each
    key one `open_workspaces` row, makes the old focused tab's workspace the open one with that tab active, and drops
    `open_tabs` (an older build refuses a newer database before it reads any table, so keeping it would not help a
    downgrade). The S-HD-1 copy made before 0029 runs is the way back.
  - Migration `0030_terminal_tabs.sql` (M27-T01) rebuilds `workspace_tabs` (SQLite cannot alter a CHECK: new table, copy
    with the same ids and rowids, drop, rename, the unique index again; foreign keys are off during migrations, and
    `open_workspaces.active_tab` names the table, so every active tab still points at its row). `kind` also takes
    `'terminal'`, and a nullable `shell` column is added, set only on a terminal tab
    (`CHECK (shell IS NULL OR kind = 'terminal')`). A terminal tab's `target` is its number, so the target rule is unchanged.
- **Terminal tabs** (M27-T01). A plain shell of the workspace, "Terminal n", without a new session or worktree.
  - It belongs to a session of the workspace like every tab (the one the UI opens it from), so its workspace follows from
    `KEYS` and it goes with its session. A session on an SSH host or in a container is refused (`local_host_required`). A
    session on a WSL host (M27-T08b) runs `hosts::exec::wsl_terminal_argv`: `wsl.exe -d <distro> --exec sh -c <CWD_GUARD> sh
    <cwd> sh -c <LOGIN_SHELL>`, the user's login shell in the session's folder, only while the distro runs (`wsl_ready`;
    else `remote_terminal_refused` and the view offers the start). A live `wsl.exe` always counts as running work.
  - `tabs_open({ session_id, kind: Terminal, target: None, shell })` always adds a new tab, `target` = the lowest number no
    terminal tab of the **workspace** holds (across the sessions of a folder workspace), as the reference app does
    (reference: src/renderer/src/store/terminals/tabs/creation/terminal-tab-draft.ts:69-70,86). A target is refused.
  - `shell` is one of `TAB_SHELLS` (`sessions/hooks/spawn.rs`: `pwsh`, `powershell`, `cmd`, `git-bash`, `wsl`), checked by
    the core: an unknown id, or one not installed here, is refused (`invalid`, naming it) before the tab is made. None is
    the default shell of Settings › Terminal. The shell choice UI comes later.
  - The shell: `TerminalRuntime::attach_tab` starts it on `term_open` with PTY key `tab:<tab id>`, in the session's `cwd`
    (worktree or folder), with the spec of a chat session's shell (`open_shell`; `spawn::tab_command_spec`), the tab's own
    shell replacing the program when it names one. A second view attaches to the same shell. Keys, sizes, acks and
    detaches go through the input route of `tab:<id>`, with no database.
  - Ends: `tabs_close` ends each closed terminal tab's shell; a session's deletion ends its terminal tabs' shells before
    its folder is removed (`stop_then`) and again when it is forgotten. The runtime knows each started shell's session
    (`tab_shells`). A `term_open` that finds its tab gone once the shell started ends that shell.
  - Restart: the row stays and no shell starts at launch; the first `term_open` starts a fresh one in the same folder.
- **Types.** `TabKind { Session, File, Diff, Terminal }`, `TabRef { id, kind, session_id, target, pinned, shell? }`,
  `TabTarget { session_id, kind, target, shell? }`, `WorkspaceTabs { key, tabs, active, last_visit }` and
  `TabsState { workspaces, current }`, in `model.rs`.
- **Core.** `Core::tabs_get()` lists the workspaces in the order of their first tab, each with its tabs by `position`
  (pinned first). `tabs_open`, `tabs_activate`, `tabs_close`, `tabs_pin` and `tabs_move` each change one workspace in one
  transaction; there is no whole-state write. A new tab takes the place after the last one; a pin or a move reorders a
  workspace's tabs within the places they already hold. There is no event: the UI is the one writer.
- **IPC.** The six commands run through `blocking`, like `session_focus`. `Api.tabsGet()`, `tabsOpen`, `tabsActivate`,
  `tabsClose`, `tabsPin` and `tabsMove` have a `FakeApi` that computes the same keys from its seed. `term_open` runs
  through `blocking` (it may start a shell); `term_write`, `term_resize`, `term_ack`, `term_detach` and `term_running_work` (M27-T02) do not (no
  database). `Api.termOpen`, `termWrite`, `termResize`, `termAck`, `termDetach` and `termRunningWork` have a `FakeApi` whose
  terminal tabs number like the core's and whose shells (PTY `tab:<id>` in `ptyList`) end with their tab or session; a
  `ping ` line keeps a fake shell busy until Ctrl C.
- **UI** (M28-T07). `ui/src/state/tabs.ts` (`useTabs`) holds `workspaces` (each with its tabs, active tab and order of use,
  `recent`, which only this run knows) and `current`, the open workspace; `tabs`, `pinned` and `recent` are the open
  workspace's session tabs for the strip, with stable references. Each action (`open`, `closeMany`, `pin`, `move`) changes
  this copy at once and queues its one core call; the calls run one after the other, and a failed one is shown and followed by
  a fresh `tabsGet`. A session whose tab the core has not returned yet is in `opening`: its workspace is known from the answer,
  which opens it unless the user has opened another session since. `load` reads before anything is drawn from it and reopens
  the workspace that was open. `useUi.openSession` opens the session's workspace at its tab; `useUi.closeTab` shows the
  workspace's tab used before it, else a neighbour, else the home screen. The strip keeps each workspace's scroll position.
  `strip` is the open workspace's tabs of every kind (M28-T08). `useUi.viewer` is the file or diff tab on screen (null while
  the session's own tab is): `openViewer` opens one over the open session, `openTab` shows any tab (a strip click, start-up,
  the tab that takes over from a closed one), and `closeViewer` / `closeFileTabs` close file and diff tabs, which sleeps no
  session. `openSession` shows the session's own tab and keeps its file tabs.
  `ui/src/features/tabs/` holds the strip (`SessionTabs`, `SessionTab`, `FileTab`), the tab menu (`TabMenu`), pointer reordering
  (`reorder.ts`), the close entry points (`closing.ts`) and the tab keys (`tabKeys.ts`). Bulk close uses the same Sleep flow
  as the sidebar (`features/sidebar/bulkSleep.tsx`). The palette's `tab` mode handles the `+` search.
- **Cost.** Each tab selects only primitives of its session, so a streaming session does not draw the strip again; a
  `Profiler` test pins it. Nothing is written on an agent event.
- **Later phases** (not built): bar and tab details, several tabs per session, splits, layout and scrollback restore,
  agents that survive a quit.
