# M4 — Chat with Claude Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A chat-mode session runs a real Claude Code process in its worktree. You can send, queue, steer and stop messages and answer permission requests, and the transcript and state survive restarts.

**Architecture:** The adapter is split in two halves:
- A **pure half**, `agents/claude.rs`: `parse_line` and the `encode_*` functions, replay-tested against `fixtures/protocol/*.jsonl`.
- A **thin process half**, `ClaudeHandle` over a generic `LineProcess`.

`ChatRuntime` (implements `SessionRuntime`) owns one `AgentHandle` per session. It turns every `Inbound` into:
- transcript rows (`SessionService::append_event`),
- state transitions (`SessionService::set_state_input`),
- `CoreEvent`s.

It also owns the message queue and the permission deadlines.

The UI renders the persisted transcript, plus the not-persisted streaming draft, through `useTranscript` and the chat components.

**Tech Stack:** Rust (std threads for process I/O, tokio timers for deadlines, serde_json, rusqlite), React 19 + TypeScript, zustand, react-markdown + remark-gfm, Vitest + Testing Library. A small `fake-agent` binary replays fixtures so runtime tests need no real CLI.

**Spec:** `docs/product/SPEC.md` §6 (S-CH-1…9), `docs/architecture/ARCHITECTURE.md` §4–§6 and §8, `docs/architecture/PROTOCOLS.md` §1, `docs/product/AUDIT.md` (Chat section, bugs 1 and 6).

## Global Constraints

- Claude spawn command, exactly: `claude -p --input-format stream-json --output-format stream-json --verbose --permission-mode manual --permission-prompt-tool stdio --include-partial-messages [--model <m>] [--resume <agent_ref>]`. Without `--permission-prompt-tool stdio` the CLI denies every prompt by itself.
- The handshake `{"type":"control_request","request_id":…,"request":{"subtype":"initialize"}}` is the first line written.
- Env `CLAUDE_CONFIG_DIR=<account.config_dir>` when the session's account has a `config_dir` (ARCHITECTURE §8.3). cwd = worktree path.
- Spawn every process with `CREATE_NO_WINDOW` (§8.4). On stop/sleep/app exit, kill the whole process tree (§8.5).
- `permission_timeout_secs` default **600** (Settings). The core decides auto-deny; the UI only shows the countdown (§5.3).
- Persist every `AgentEvent` except `AssistantDelta` and `RateLimit` (§5.1).
- `ac-core` never imports tauri. Every new IPC command gets a `FakeApi` implementation in the same task. Every string goes through `t()` with keys in both `vi.ts` and `en.ts`.
- No new dependency beyond ARCHITECTURE §1. Image attachments need base64: write a 20-line encoder (`agents/b64.rs`) instead of adding a crate.
- Fixtures committed to the repo never contain the user's home folder name, emails, thinking signatures or the `initialize` response payload.
- `Notice` texts that start with `notice.` are i18n keys. The UI renders `t(text)`; any other text is shown as is.

## Consumed from earlier milestones (exact names)

| From | Name |
|---|---|
| M0 | `Core` (`crates/ac-core/src/lib.rs`), `Db::open_in_memory()`, `EventSink`, `CoreEvent`, `RecordingSink::new()/events()`, `NullSink`, `SettingsService::get() -> Result<Settings>` |
| M0 (UI) | `Api`, `FakeApi` (`emit`, `calls`, `nextFolder`), `defaultSeed()`, `renderWithApi(ui, api?)` → `{ api, user }`, `useApi()`, `currentApi()`, `t()/useT()`, `useHotkey(combo, handler, opts)`, `useOverlayStore`, `useUi`, `Icon` |
| M1 | `testing::TestRepo` |
| M2 | `SessionService::get(&self, id: &str) -> Result<Session>`, `SessionService::append_event(&self, session_id: &str, event: AgentEvent) -> Result<TranscriptItem>` (persists, bumps `last_seq`, emits `TranscriptAppended`), `SessionService::set_state_input(&self, session_id: &str, input: StateInput) -> Result<Session>` (applies `next_state`, persists, emits `SessionChanged`), `SessionService::rename_from_first_message(&self, session_id: &str, text: &str) -> Result<Option<(String, String)>>` (renames title and branch while `auto_named`, appends the rename Notice itself, returns `(old, new)` branch when it renamed), `sessions::state::StateInput` (incl. `ProcessExited { code, terminal }`), `SessionRuntime`, `agents/event.rs` (`AgentEvent`, `PermissionDecision`, M2-T03), `useSessions`, `useTranscript` (`load`, `fetch`, `append`), `wireStores` (`ui/src/state/wire.ts`), `ChatView({ sessionId? })` with header, seed session ids `s-run`, `s-wait`, `s-perm` (`req-1`), `s-sleep` |
| M3 | `RuntimeRouter` (`crates/ac-core/src/sessions/router.rs`, built in `Core::open`) with `TerminalRuntime` for `mode == terminal`; `TerminalRuntime::start` and `PtySpec.env` |

These names are final; if the code you find differs, stop and write a `> BLOCKED:` line (AGENTS.md rule 5).

## Review Focus

1. **The agent CLI is missing or not logged in.** Expect state Error with a readable message, not a session stuck in Starting. Test `spawn_missing_program_sets_error` in M4-T05.
2. **The user answers a permission at the moment auto-deny fires.** Exactly one answer reaches the CLI; the second call returns "already answered". Test `answer_after_auto_deny_is_rejected` in M4-T07.
3. **A message is sent to a Sleeping or Exited session.** The process wakes (resume) and then the message is sent. Test `send_to_sleeping_session_wakes_it` in M4-T06.
4. **The CLI writes garbage, partial or non-UTF-8 lines.** They are ignored and the reader keeps going. Tests `garbage_lines_are_ignored` (M4-T03) and `lossy_utf8_line_does_not_kill_reader` (M4-T04).
5. **The process crashes mid-turn.** The session goes to Error, pending permissions are resolved as auto-denied, and queued messages are kept. Test `process_crash_sets_error_and_keeps_queue` in M4-T05.

---

### Task M4-T01: Spike — record protocol fixtures (interrupt / steer / deny / image / partial)

Manual, live task: it needs `claude` and `codex` logged in. The deliverables are the script and the new fixture files. No production code.

**Files:**
- Create: `tools/record-fixture.mjs`
- Create: `fixtures/protocol/claude-deny.jsonl`, `claude-interrupt.jsonl`, `claude-steer.jsonl`, `claude-image.jsonl`, `claude-partial.jsonl`, `codex-deny.jsonl`, `codex-interrupt.jsonl`, `codex-steer.jsonl`
- Modify: `docs/architecture/PROTOCOLS.md` (replace every "verify in the M4 spike" with what was observed)

**Interfaces:**
- Produces: CLI `node tools/record-fixture.mjs --agent claude|codex --scenario permission|deny|interrupt|steer|image|partial --out fixtures/protocol/<name>.jsonl [--model <m>]`. Output line format is identical to the existing fixtures: `{"_dir":"host->cli"|"cli->host","msg":{…}}`.

- [x] **Step 1: Write the script.** Generalise the two drive scripts used on 2026-11-16 (Node `child_process.spawn` without `shell: true`; line-buffered stdout parsing).
  - It creates a temp git repo (`git init -b main` + one commit), runs the agent with cwd = that repo, and drives the scenario:

  | Scenario | Claude | Codex |
  |---|---|---|
  | permission | prompt "Create a file named hello.txt containing the word hi. Use the Write tool. Do nothing else.", answer allow | same prompt, answer `accept` |
  | deny | same prompt, answer deny with message "not now" | answer `decline` |
  | interrupt | prompt "Run the shell command `ping -n 30 127.0.0.1` and report the result.", allow the Bash prompt, then 3 s later send `control_request` `interrupt` | same prompt, 3 s after `turn/started` send `turn/interrupt` |
  | steer | prompt "Run `ping -n 8 127.0.0.1`, then say done.", allow, and right after the first `tool_use` write a second `user` line "Also create bye.txt containing bye." | after `turn/started` send `turn/steer` with `expectedTurnId` |
  | image | content blocks `[text "What colour is this image? One word.", image base64 of a generated 8×8 red PNG]` | `localImage` with the same PNG written to the temp repo |
  | partial | claude only: prompt "Say hello in five words." (the spawn already has `--include-partial-messages`) | – |

  - It stops at `result` (Claude) or `turn/completed` (Codex), plus a 120 s safety timeout.
  - Sanitise before writing:
    - drop `system/hook_*`, `mcpServer/*`, `hook/*`, `remoteControl/*` lines;
    - replace the Claude `initialize` control_response payload with `{"_note":"initialize payload removed"}`;
    - set the Codex `initialize` result to `{"userAgent":"<redacted>"}`;
    - replace every `"signature"` value with `"<redacted>"`;
    - replace the temp repo path with `C:\work` and `os.homedir()` with `C:\Users\me`, by walking parsed JSON strings, not by regex on raw text;
    - replace emails with `<redacted-email>`;
    - truncate base64 image data to its first 16 chars + `…`.

- [x] **Step 2: Record all eight files.**

  Run: `node tools/record-fixture.mjs --agent claude --scenario deny --out fixtures/protocol/claude-deny.jsonl` (and the other seven).
  Expected: each file ends with a `result` line (Claude) or a `turn/completed` line (Codex).

- [x] **Step 3: Verify the recorded content.**

  Run, from Git Bash:
  ```bash
  grep -c '"behavior": "deny"' fixtures/protocol/claude-deny.jsonl            # ≥1
  grep -c '"is_error": true' fixtures/protocol/claude-deny.jsonl              # ≥1 (tool_result of the denied tool)
  grep -c '"subtype": "interrupt"' fixtures/protocol/claude-interrupt.jsonl   # 1 host->cli line
  grep -c '"type": "result"' fixtures/protocol/claude-interrupt.jsonl         # ≥1 after it
  grep -c '"role": "user", "content": "Also create' fixtures/protocol/claude-steer.jsonl  # 1
  grep -c '"type": "stream_event"' fixtures/protocol/claude-partial.jsonl     # ≥3
  grep -c '"text_delta"' fixtures/protocol/claude-partial.jsonl               # ≥1
  grep -c '"method": "turn/steer"' fixtures/protocol/codex-steer.jsonl        # 1, and no "error" reply for its id
  grep -c '"method": "turn/interrupt"' fixtures/protocol/codex-interrupt.jsonl # 1, and turn/completed status "interrupted"
  grep -c '"decision": "decline"' fixtures/protocol/codex-deny.jsonl          # 1
  grep -ci "$(basename "$HOME")\|@gmail\|@outlook" fixtures/protocol/*.jsonl  # 0 for every file
  ```

- [x] **Step 4: Update PROTOCOLS.md.** For each "verify in the M4 spike" note, write what the fixtures show:
  - the interrupt reply and the `result.subtype` after an interrupt;
  - whether a mid-turn `user` line was taken by the running turn (`queued_turn_count`);
  - the exact image block accepted;
  - the `stream_event` shape (`event.type` values `message_start` with `message.id`, `content_block_delta` with `delta.type == "text_delta"`).

- [ ] **Step 5: Commit**

  ```bash
  git add tools/record-fixture.mjs fixtures/protocol docs/architecture/PROTOCOLS.md
  git commit -m "test(M4-T01): record claude/codex protocol fixtures for deny, interrupt, steer, image, partial"
  ```

---

### Task M4-T02: Accounts (Claude/Codex + config folder → env)

> NOTE (17/11): done. The Rust core (AccountService, account_env, Account/Provider bindings, Core.accounts, the terminal's account env) came first; then the four `src-tauri` commands (`commands/accounts.rs`), `Api`/`TauriApi`/`FakeApi` and the seed accounts. `account_add` runs off the async workers because it looks at the config folder on disk. Every account command resolves with the whole list, so there is no `accounts-changed` event: a UI that edits accounts (M9-T02) replaces its list with each answer. No UI uses accounts yet.
> DEVIATION (17/11): `fake.accounts.test.ts` has 8 cases, the plan's one plus the seed, the logged calls, the per-provider default and label rules, `setDefault` and `remove` edge cases, and copies. The fake's `accountRemove` also clears `account_id` on sessions that used the account (the core's `ON DELETE SET NULL`).

- [x] Core Step 1: Write the three Rust account tests and terminal_env_uses_account_folder.
- [x] Core Step 2: Run the Rust tests and observe missing Account/Provider/AccountService/account_env/terminal_env compile errors.
- [x] Core Step 3: Implement AccountService, account_env, model types and Core/TerminalRuntime wiring.
- [x] Core Step 4: Regenerate bindings and pass the three account tests plus terminal_env_uses_account_folder.

**Files:**
- Create: `crates/ac-core/src/accounts.rs`
- Modify: `crates/ac-core/src/model.rs` (add `Provider`, `Account`), `crates/ac-core/src/lib.rs` (`Core.accounts: Arc<AccountService>`), `crates/ac-core/src/sessions/terminal.rs` (terminal sessions get the account env too, see below), `src-tauri/src/commands/accounts.rs`, `src-tauri/src/main.rs` (register), `ui/src/ipc/{api.ts,tauri.ts,fake.ts,seed.ts}`
- Test: `crates/ac-core/src/accounts.rs` (unit), `ui/src/ipc/fake.accounts.test.ts`

**Interfaces:**
- Consumes: `Db`, table `accounts` (ARCHITECTURE §3).
- Produces:
  - `pub enum Provider { Claude, Codex }` (serde `"claude"|"codex"`)
  - `pub struct Account { id: String, provider: Provider, label: String, config_dir: Option<String>, is_default: bool }`
  - `pub struct AccountService` with `new(db: Arc<Db>) -> Self`, `list(&self) -> Result<Vec<Account>>`, `get(&self, id: &str) -> Result<Account>`, `add(&self, provider: Provider, label: &str, config_dir: Option<&str>) -> Result<Account>`, `remove(&self, id: &str) -> Result<()>`, `set_default(&self, id: &str) -> Result<Vec<Account>>`, `default_for(&self, provider: Provider) -> Result<Option<Account>>`
  - `pub fn account_env(acc: &Account) -> Vec<(String, String)>`
  - `TerminalRuntime::set_accounts(&self, a: Arc<AccountService>)` (`OnceLock`, called by `Core::open`); `TerminalRuntime::start` adds `account_env` of the session's account (else the provider's default; nothing for Blank) to `PtySpec.env`. Pure helper `pub fn terminal_env(agent: AgentKind, account: Option<&Account>) -> Vec<(String, String)>` with unit test `terminal_env_uses_account_folder`.
  - Commands `accounts_list`, `account_add(provider, label, config_dir)`, `account_remove(id)`, `account_set_default(id)`, each returning `Vec<Account>`
  - TS `Api.accountsList()`, `accountAdd(provider, label, configDir: string | null)`, `accountRemove(id)`, `accountSetDefault(id)`, all `Promise<Account[]>`

- [x] **Step 1: Write the failing tests**

  ```rust
  #[test] fn add_validates_label_and_folder() {
      let s = svc();
      assert!(s.add(Provider::Claude, "  ", None).is_err());                          // empty label
      assert!(s.add(Provider::Claude, "p1", Some("C:/definitely/missing")).is_err()); // folder must exist
      let dir = tempfile::tempdir().unwrap();
      let a = s.add(Provider::Claude, "p1", Some(dir.path().to_str().unwrap())).unwrap();
      assert!(a.is_default);                                                          // first per provider becomes default
      assert!(s.add(Provider::Claude, "p1", None).is_err());                          // label unique per provider
      assert!(s.add(Provider::Codex, "p1", None).is_ok());                            // other provider ok
  }
  #[test] fn set_default_keeps_one_per_provider() {
      let s = svc(); let a = s.add(Provider::Claude, "a", None).unwrap(); let b = s.add(Provider::Claude, "b", None).unwrap();
      let list = s.set_default(&b.id).unwrap();
      assert_eq!(list.iter().filter(|x| x.provider == Provider::Claude && x.is_default).count(), 1);
      assert_eq!(s.default_for(Provider::Claude).unwrap().unwrap().id, b.id);
      s.remove(&b.id).unwrap();
      assert_eq!(s.default_for(Provider::Claude).unwrap().unwrap().id, a.id);         // default moves to the remaining one
  }
  #[test] fn account_env_maps_provider_to_variable() {
      let mut a = Account { id: "1".into(), provider: Provider::Claude, label: "x".into(), config_dir: Some("D:\\cfg".into()), is_default: true };
      assert_eq!(account_env(&a), vec![("CLAUDE_CONFIG_DIR".into(), "D:\\cfg".into())]);
      a.provider = Provider::Codex; assert_eq!(account_env(&a), vec![("CODEX_HOME".into(), "D:\\cfg".into())]);
      a.config_dir = None; assert!(account_env(&a).is_empty());
  }
  ```

  ```ts
  test('fake accounts add, default, remove', async () => {
    const api = new FakeApi(defaultSeed());
    const a = await api.accountAdd('claude', 'profile 1', null);
    expect(a.find(x => x.label === 'profile 1')).toBeTruthy();
    const id = a.find(x => x.label === 'profile 1')!.id;
    expect((await api.accountSetDefault(id)).filter(x => x.provider === 'claude' && x.is_default)).toHaveLength(1);
    expect((await api.accountRemove(id)).some(x => x.id === id)).toBe(false);
  });
  ```

- [x] **Step 2: Run to verify they fail**

  Run: `cargo test -p ac-core --all-features accounts` → FAIL (`cannot find type AccountService`). Run: `npm --prefix ui test -- src/ipc/fake.accounts.test.ts` → FAIL (`api.accountAdd is not a function`).

- [x] **Step 3: Implement** `AccountService` and `account_env` in `accounts.rs`, the four commands, the `Api` methods, the `TauriApi` mappings, and the `FakeApi` (in-memory list; same rules, folder check skipped). Seed: one Claude account "Claude" and one Codex account "Codex", both default, `config_dir: null`. Field names over IPC stay snake_case like every other type (ARCHITECTURE §9); only command arguments are camelCase, and only inside `tauri.ts`.

- [x] **Step 4: Regenerate bindings and run the tests**

  Run: `cargo test -p ac-core --all-features export_bindings && cargo test -p ac-core --all-features accounts && npm --prefix ui test -- src/ipc/fake.accounts.test.ts` → PASS.

- [x] **Step 5: Full check** — `npm run check` → all green.

- [x] **Step 6: Commit** — `git commit -m "feat(M4-T02): accounts with config folder env mapping"`

---

### Task M4-T03: `claude.rs` — pure parse/encode, fixture replay tests


> DEVIATION: ClaudeParseState adds a private session_started flag to implement the recording NOTE: repeated system/init emits SessionStarted only once per process.

> NOTE (M4-T01 recordings, 16/11): read the new fixtures before writing tests. (1) `claude-interrupt.jsonl`: the interrupt `result` has `subtype:"error_during_execution"`, `is_error:true` and no `result` text — map it to `TurnCompleted` only (no `Error` event) when the turn was interrupted by us / `subtype=="error_during_execution"` without text, so "ends with TurnCompleted" holds. (2) `system/init` repeats on every turn: emit `SessionStarted` only the first time (or make it idempotent downstream). (3) The Windows shell tool is named `PowerShell`, not only `Bash`.

**Files:**
- Modify: `crates/ac-core/src/agents/mod.rs` (from M2-T03; add `Inbound`, `Attachment`, `ts_to_rfc3339`)
- Create: `crates/ac-core/src/agents/claude.rs` (pure part only), `crates/ac-core/src/agents/b64.rs`, `crates/ac-core/src/agents/fixtures.rs` (`#[cfg(any(test, feature = "testing"))]`)
- Test: unit tests in `claude.rs` and `b64.rs`

**Interfaces:**
- Consumes: `AgentEvent` and `PermissionDecision` from `agents/event.rs` (M2-T03). Do not redefine them.
- Produces:
  - `pub enum Inbound { Event(AgentEvent), PermissionAsk { request_id: String, tool: String, input: serde_json::Value } }`
  - `pub enum Attachment { Image { path: PathBuf, media_type: &'static str }, File { path: PathBuf } }` and `Attachment::from_path(p: &str) -> Result<Attachment>`. Images are png/jpg/jpeg/gif/webp, matched case-insensitively. Fails when the path is not an existing file.
  - `pub fn ts_to_rfc3339(unix_secs: i64) -> String` (UTC, seconds precision, `Z` suffix)
  - `#[derive(Default)] pub struct ClaudeParseState { msg_blocks: HashMap<String, usize>, stream_msg: Option<String> }`
  - `pub fn parse_line(line: &str, st: &mut ClaudeParseState) -> Vec<Inbound>`
  - `pub fn encode_initialize(request_id: &str) -> String`, `encode_user(text: &str, attachments: &[Attachment]) -> Result<String>`, `encode_permission(request_id: &str, decision: &PermissionDecision, original_input: &Value) -> String`, `encode_interrupt(request_id: &str) -> String`. All encoders return one JSON line **without** the trailing newline.
  - `pub fn b64_encode(bytes: &[u8]) -> String`
  - test-only: `fixtures::fixture_path(name: &str) -> PathBuf`, `fixtures::cli_to_host(name: &str) -> Vec<String>` (the `msg` of each `cli->host` row re-serialised), `fixtures::host_to_cli(name: &str) -> Vec<Value>`

Algorithm `parse_line`, not determined by the signature:
- Invalid JSON returns `[]`.
- `assistant` lines: for each content block, take `n = st.msg_blocks[message.id]` (then increment it); `id = format!("{message.id}:{n}")`. Block types: `text` → `AssistantText`; `thinking` → `Thinking { summary: None }`; `tool_use` → `ToolStarted`. The thinking and text blocks of one message arrive on separate lines, which is why the counter lives in the state.
- `stream_event`: `message_start` sets `st.stream_msg = message.id`; `content_block_delta` with `delta.type == "text_delta"` → `AssistantDelta { id: st.stream_msg, delta: delta.text }`. The UI clears the draft when an `AssistantText` whose id starts with `"{draft id}:"` arrives.
- `user` lines with `tool_result` blocks → `ToolFinished { ok: !is_error.unwrap_or(false), output_preview }`. `output_preview` is the first 400 chars of `content`: a string, or the concatenated text blocks.
- `result` → `TurnCompleted { duration_ms, input_tokens: usage.input_tokens, output_tokens: usage.output_tokens, cost_usd: total_cost_usd }`, followed by `Error { message: result }` when `is_error`.

- [x] **Step 1: Write the failing tests** (values taken from `fixtures/protocol/claude-stream-json-permission.jsonl`; line numbers are 0-based rows of the file)

  ```rust
  fn ev(lines: &[String], i: usize, st: &mut ClaudeParseState) -> Vec<Inbound> { parse_line(&lines[i], st) }
  // cli_to_host() keeps only cli->host rows: index 0 = file row 2 (control_response) … index 10 = file row 13 (result); 11 rows in total
  #[test] fn init_emits_session_started() {
      let l = cli_to_host("claude-stream-json-permission.jsonl"); let mut st = Default::default();
      assert!(ev(&l, 0, &mut st).is_empty());                               // control_response ack ignored
      assert_eq!(ev(&l, 1, &mut st), vec![Inbound::Event(AgentEvent::SessionStarted {
          agent_ref: "71d3acf6-6e2e-4c8a-96a6-a90e239fcd4b".into(), model: Some("claude-haiku-5-5".into()) })]);
  }
  #[test] fn tool_use_then_permission_then_result() {
      let l = cli_to_host("claude-stream-json-permission.jsonl"); let mut st = Default::default();
      let all: Vec<Inbound> = l.iter().flat_map(|x| parse_line(x, &mut st)).collect();
      let kinds: Vec<&str> = all.iter().map(kind_name).collect();   // kind_name: test helper → snake_case variant name, "permission_ask" for PermissionAsk
      assert_eq!(kinds, ["session_started","tool_started","rate_limit","permission_ask","tool_finished","thinking","assistant_text","turn_completed"]);
      match &all[1] { Inbound::Event(AgentEvent::ToolStarted { id, name, input }) => {
          assert_eq!(id, "toolu_019aB53i9BacAtZmbRrkhrEh"); assert_eq!(name, "Write"); assert_eq!(input["file_path"], "C:\\work\\hello.txt"); } _ => panic!() }
      assert_eq!(all[2], Inbound::Event(AgentEvent::RateLimit { window: "seven_day".into(), used_percent: 82.0, resets_at: Some("2026-11-17T19:00:00Z".into()) }));
      match &all[3] { Inbound::PermissionAsk { request_id, tool, input } => {
          assert_eq!(request_id, "1bba100b-5007-4d3b-b0c4-22a95212c02d"); assert_eq!(tool, "Write"); assert_eq!(input["content"], "hi"); } _ => panic!() }
      match &all[4] { Inbound::Event(AgentEvent::ToolFinished { id, ok, output_preview }) => {
          assert_eq!(id, "toolu_019aB53i9BacAtZmbRrkhrEh"); assert!(*ok); assert!(output_preview.starts_with("File created successfully at: C:\\work\\hello.txt")); } _ => panic!() }
      assert!(matches!(&all[5], Inbound::Event(AgentEvent::Thinking { id, summary: None }) if id == "msg_011Ch6jDFDpSPYyS3QXzTEHi:0"));
      assert!(matches!(&all[6], Inbound::Event(AgentEvent::AssistantText { id, text }) if id == "msg_011Ch6jDFDpSPYyS3QXzTEHi:1" && text.starts_with("Created `hello.txt`")));
      assert_eq!(all[7], Inbound::Event(AgentEvent::TurnCompleted { duration_ms: Some(6083), input_tokens: Some(4), output_tokens: Some(260), cost_usd: Some(0.00840861) }));
  }
  #[test] fn error_result_adds_error_event() {
      let out = parse_line(r#"{"type":"result","is_error":true,"result":"boom","duration_ms":1}"#, &mut Default::default());
      assert!(matches!(out.last(), Some(Inbound::Event(AgentEvent::Error { message })) if message == "boom"));
  }
  #[test] fn stream_deltas_use_message_id() {
      let mut st = Default::default();
      parse_line(r#"{"type":"stream_event","event":{"type":"message_start","message":{"id":"msg_X"}}}"#, &mut st);
      assert_eq!(parse_line(r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hel"}}}"#, &mut st),
          vec![Inbound::Event(AgentEvent::AssistantDelta { id: "msg_X".into(), delta: "Hel".into() })]);
  }
  #[test] fn garbage_lines_are_ignored() {
      let mut st = Default::default();
      for l in ["", "not json", "{", r#"{"type":"system","subtype":"thinking_tokens"}"#, r#"{"type":"system","subtype":"hook_started"}"#, r#"{"type":"assistant"}"#] {
          assert!(parse_line(l, &mut st).is_empty(), "{l}"); }
  }
  #[test] fn encoders_match_fixture() {
      let h = host_to_cli("claude-stream-json-permission.jsonl");
      let j = |s: String| serde_json::from_str::<Value>(&s).unwrap();
      assert_eq!(j(encode_initialize("init1")), h[0]);
      assert_eq!(j(encode_user("Create a file named hello.txt containing the word hi. Use the Write tool. Do nothing else.", &[]).unwrap()), h[1]);
      assert_eq!(j(encode_permission("1bba100b-5007-4d3b-b0c4-22a95212c02d", &PermissionDecision::Allow, &json!({"file_path":"C:\\work\\hello.txt","content":"hi"}))), h[2]);
      let d = j(encode_permission("r", &PermissionDecision::Deny { reason: None }, &json!({})));
      assert_eq!(d["response"]["response"], json!({"behavior":"deny","message":"Denied by user"}));
      let d = j(encode_permission("r", &PermissionDecision::Deny { reason: Some("not now".into()) }, &json!({})));
      assert_eq!(d["response"]["response"]["message"], "not now");
      assert_eq!(j(encode_interrupt("i1")), json!({"type":"control_request","request_id":"i1","request":{"subtype":"interrupt"}}));
      assert!(!encode_user("x", &[]).unwrap().contains('\n'));
  }
  #[test] fn encode_user_keeps_unicode_and_attachments() {
      let dir = tempfile::tempdir().unwrap();
      let png = dir.path().join("a.PNG"); std::fs::write(&png, [0x89, b'P', b'N', b'G']).unwrap();
      let md = dir.path().join("notes.md"); std::fs::write(&md, "x").unwrap();
      let atts = [Attachment::from_path(png.to_str().unwrap()).unwrap(), Attachment::from_path(md.to_str().unwrap()).unwrap()];
      let v: Value = serde_json::from_str(&encode_user("Sửa lỗi đơn hàng", &atts).unwrap()).unwrap();
      let c = &v["message"]["content"];
      assert_eq!(c[0]["type"], "text");
      assert!(c[0]["text"].as_str().unwrap().starts_with("Sửa lỗi đơn hàng"));
      assert!(c[0]["text"].as_str().unwrap().contains(&format!("@{}", md.display())));
      assert_eq!(c[1], json!({"type":"image","source":{"type":"base64","media_type":"image/png","data":"iVBORw=="}}));
      assert!(Attachment::from_path("C:/missing.png").is_err());
  }
  #[test] fn b64_rfc4648_vectors() {
      for (i, o) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")] {
          assert_eq!(b64_encode(i.as_bytes()), o); }
  }
  ```

  Add one replay test per M4-T01 fixture that asserts only the structure:
  - `claude-deny.jsonl` contains a `ToolFinished { ok: false }`;
  - `claude-partial.jsonl` contains ≥1 `AssistantDelta`, and an `AssistantText` whose id starts with that delta's id + `:`;
  - `claude-interrupt.jsonl` ends with `TurnCompleted`;
  - parsing every fixture never panics.

- [x] **Step 2: Run to verify they fail** — `cargo test -p ac-core --all-features agents::claude` → FAIL (`cannot find function parse_line`).

- [x] **Step 3: Implement** the signatures above. `encode_user`:
  - no attachments → `content` is the plain string;
  - with attachments → `content` is an array: one text block (the text, then `\n@<abs path>` per File), then one image block per Image (base64 of the file bytes).

- [x] **Step 4: Run to verify they pass** — `cargo test -p ac-core --all-features agents` → PASS. `cargo test -p ac-core --all-features export_bindings` regenerates `AgentEvent.ts`.

- [x] **Step 5: Full check** — `npm run check`.

- [ ] **Step 6: Commit** — `git commit -m "feat(M4-T03): claude stream-json parser and encoders with fixture replay tests"`

---

### Task M4-T04: Claude process — `AgentHandle` (spawn, read/write, kill tree) + `fake-agent`

> NOTE (17/11): CEO fixed the `lossy_utf8_line_does_not_kill_reader` harness (backslash cmd path; leading "x" so `type` does not treat FF FE as a BOM).

> NOTE (17/11): LineProcess, ClaudeHandle, AgentHandle/SpawnOptions/InboundFn/spawn_agent and fake-agent are implemented. The fake skips subsequent Claude host user rows so the steer fixture completes without an injected user line, and logs argv as a JSON array to AC_FAKE_ARGS_LOG. taskkill /T /F /PID is denied in this sandbox ("ERROR: Access denied"); Child::kill fallback passes the exit test, but CEO must verify tree kill outside the sandbox. fmt, workspace clippy and cargo check -p agent-console pass. Existing git clone tests also fail with Git sh.exe CreateFileMapping Win32 error 5.


**Files:**
- Create: `crates/ac-core/src/agents/process.rs`, `crates/ac-core/src/bin/fake_agent.rs`
- Modify: `crates/ac-core/src/agents/mod.rs` (`AgentHandle`, `SpawnOptions`, `InboundFn`, `spawn_agent`), `crates/ac-core/src/agents/claude.rs` (`ClaudeHandle`), `crates/ac-core/Cargo.toml` (`[[bin]] name = "fake-agent" path = "src/bin/fake_agent.rs"`)
- Test: `crates/ac-core/tests/claude_process.rs`

**Interfaces:**
- Consumes: M4-T02 `Account`, `account_env`; M4-T03 everything.
- Produces:
  - `pub type InboundFn = Arc<dyn Fn(Inbound) + Send + Sync>`
  - `pub trait AgentHandle: Send` with exactly ARCHITECTURE §5.2's five methods
  - `pub struct SpawnOptions { session_id: String, cwd: PathBuf, account: Option<Account>, resume_ref: Option<String>, model: Option<String>, program: Option<PathBuf>, extra_env: Vec<(String, String)> }`. `program: None` means the configured CLI path or `"claude"`/`"codex"` on PATH; `extra_env` exists for tests.
  - `pub fn spawn_agent(kind: AgentKind, opts: SpawnOptions, on_inbound: InboundFn) -> Result<Box<dyn AgentHandle>>`. `Blank` returns `Err(CoreError::Invalid("blank sessions have no agent"))`; `Codex` returns `Err(CoreError::Invalid("codex chat arrives in M5"))` until M5-T02.
  - `pub struct LineProcess` with:
    - `spawn(program: &Path, args: &[String], cwd: &Path, env: &[(String, String)], on_line: Box<dyn FnMut(String) + Send>, on_exit: Box<dyn FnOnce(Option<i32>) + Send>) -> Result<LineProcess>`
    - `write_line(&self, line: &str) -> Result<()>` (appends `\n`)
    - `kill_tree(&mut self)`
    - `pid(&self) -> u32`
  - `pub struct ClaudeHandle` (implements `AgentHandle`) and `ClaudeHandle::spawn(opts: SpawnOptions, on_inbound: InboundFn) -> Result<ClaudeHandle>`.
  - Binary `fake-agent`:
    - reads the fixture named by env `AC_FAKE_FIXTURE` (absolute path) and walks its rows in order;
    - `cli->host` rows: prints `msg` as one line and flushes;
    - `host->cli` rows: reads stdin lines until one has the same `type` (Claude rows) or the same `method`/`id`-presence shape (Codex rows), and appends every line it read to the file named by env `AC_FAKE_LOG` when set;
    - after the last row it exits 0. When env `AC_FAKE_CRASH_AFTER=<n>` is set, it exits 3 after printing n rows.

Process details:
- `LineProcess` builds its command with `proc::cmd(program)` (M0-T04; adds `CREATE_NO_WINDOW`), then sets stdin, stdout and stderr to piped.
- One thread reads stdout with `read_until(b'\n')` + `String::from_utf8_lossy`, so a bad byte never stops the reader.
- One thread logs stderr lines at `tracing::debug!`.
- Writes go through `Mutex<ChildStdin>`.
- `kill_tree` runs `taskkill /T /F /PID <pid>` (also `CREATE_NO_WINDOW`), then waits on the child.
- `on_exit` fires once, from the stdout thread at EOF, after `child.wait()`.
- `ClaudeHandle` keeps `pending: Arc<Mutex<HashMap<String, Value>>>` (request_id → original input), filled when parsing a `PermissionAsk`. `answer_permission` looks it up; an unknown id returns `Err(CoreError::NotFound)`. `on_exit` sends `Inbound::Event(AgentEvent::Exited { code })`.

- [x] **Step 1: Write the failing tests** (`tests/claude_process.rs`; `fake()` builds `SpawnOptions` with `program = Some(env!("CARGO_BIN_EXE_fake-agent").into())` and `extra_env = [("AC_FAKE_FIXTURE", fixture_path(name)), ("AC_FAKE_LOG", log path)]`)

  ```rust
  #[test] fn replays_permission_fixture_end_to_end() {
      let (tx, rx) = std::sync::mpsc::channel(); let log = tempfile::NamedTempFile::new().unwrap();
      let mut h = ClaudeHandle::spawn(fake("claude-stream-json-permission.jsonl", log.path()), Arc::new(move |i| { tx.send(i).unwrap(); })).unwrap();
      h.send("Create a file named hello.txt containing the word hi. Use the Write tool. Do nothing else.", &[]).unwrap();
      let ask = recv_until(&rx, |i| matches!(i, Inbound::PermissionAsk { .. }));          // helper with 10 s timeout
      let Inbound::PermissionAsk { request_id, .. } = ask else { unreachable!() };
      h.answer_permission(&request_id, &PermissionDecision::Allow).unwrap();
      recv_until(&rx, |i| matches!(i, Inbound::Event(AgentEvent::TurnCompleted { .. })));
      recv_until(&rx, |i| matches!(i, Inbound::Event(AgentEvent::Exited { code: Some(0) })));
      let sent: Vec<Value> = read_lines(log.path());                                          // what the handle wrote
      assert_eq!(sent[0]["request"]["subtype"], "initialize");
      assert_eq!(sent[2]["response"]["response"]["behavior"], "allow");
      assert_eq!(sent[2]["response"]["request_id"], "1bba100b-5007-4d3b-b0c4-22a95212c02d");
  }
  #[test] fn unknown_permission_id_is_rejected() { /* spawn as above, answer_permission("nope", Allow) → Err(NotFound) */ }
  #[test] fn crash_reports_exit_code() {
      // AC_FAKE_CRASH_AFTER=2 → receives Exited { code: Some(3) } within 10 s
  }
  #[test] fn lossy_utf8_line_does_not_kill_reader() {
      // fixture written to a temp file: one cli->host row whose msg is a string containing "\u{FFFD}" written as raw bytes 0xFF 0xFE
      // via a tiny LineProcess on `cmd /c type <file>`; assert on_line got 2 lines and on_exit fired
  }
  #[test] fn missing_program_is_an_error() {
      let mut o = fake("claude-stream-json-permission.jsonl", Path::new("x")); o.program = Some("C:/nope/claude.exe".into());
      assert!(ClaudeHandle::spawn(o, Arc::new(|_| {})).is_err());
  }
  #[test] fn kill_tree_ends_the_process() {
      // spawn fake-agent with the steer fixture (it blocks on stdin), kill_tree(), then Exited arrives within 5 s
  }
  ```

- [x] **Step 2: Run to verify they fail** — `cargo test -p ac-core --all-features --test claude_process` → FAIL (`ClaudeHandle` not found / `CARGO_BIN_EXE_fake-agent` not defined).

- [x] **Step 3: Implement** `LineProcess`, `fake_agent.rs`, `ClaudeHandle`, `spawn_agent`. Spawn args come from PROTOCOLS §1. `send(text, attachments)` and `steer(text, attachments)` both write `encode_user`; the queue-versus-steer difference lives in `ChatRuntime`. `interrupt` writes `encode_interrupt(format!("int-{n}"))`. `shutdown` = `kill_tree`.

- [ ] **Step 4: Run to verify they pass** — `cargo test -p ac-core --all-features --test claude_process` → PASS (6 tests).

- [ ] **Step 5: Full check** — `npm run check`.

- [ ] **Step 6: Commit** — `git commit -m "feat(M4-T04): claude process handle, line process with tree kill, fake-agent replayer"`

---

### Task M4-T05: `ChatRuntime` — transcript, state machine, events, resume, sleep/wake

> NOTE (review fixes, 17/11): replaced the global lifecycle mutex with per-session operation/handle locks and a separate callback/state lock. Registry and callback locks are released before stdin writes or shutdown; shutdown takes the handle in a separate statement. All runtime mutexes recover poison. Regression tests cover a blocked handle while both sessions' callbacks continue, poison recovery, crash queue retention/no queued stdin write, and exclusive reopening of AC_FAKE_LOG after sleep, and eventual handle release after natural exit. Exited handles are reaped on a blocking worker with a generation check. M4-T06/T07 now use the inherent APIs; the temporary FutureChatApi scaffolding was removed without changing existing assertions.
> NOTE (17/11): done. The core part came first (ChatRuntime, QueueStore, the Core runtime, resume); then `session_sleep` / `session_wake` in `commands/sessions.rs`, `Api.sessionSleep/sessionWake` with `TauriApi` and `FakeApi`, the Sleep / Wake item of `SessionMenu` and the i18n keys.
> DEVIATION (17/11): two small core accessors outside the file list: `Core::sleep_session(id)` and `Core::wake_session(id)` (`lib.rs`), and `TerminalRuntime::sleep(id)` (`sessions/terminal.rs`); the commands call the accessors, not `ChatRuntime` directly. The menu offers Sleep and Wake on terminal sessions too (the seed has a sleeping terminal session), and `ChatRuntime::sleep/wake` know only chat handles: for a terminal session `sleep` would mark it Sleeping with its PTY still running, and `wake` would start a stream-json agent in it (or fail for Blank). The accessors pick the runtime by `session.mode`: a terminal session sleeps by reporting `Slept` and then killing its PTY (the exit that follows is recorded and leaves it Sleeping), and wakes with `TerminalRuntime::start`. Tests: `terminal_runtime.rs`, 3 cases (RED: `no method named sleep_session found for struct Core`).
> NOTE (17/11): `menu.sleep` is "Cho ngủ" / "Sleep" and `menu.wake` is "Đánh thức" / "Wake", the wording of M4-T09's `header.sleep` / `header.wake`. The menu offers Sleep in Starting, Working, NeedsPermission and WaitingInput, Wake in Sleeping and Exited, and nothing in Error or Done (M4-T09's header offers Wake in Error too). `FakeApi.sessionSleep` / `sessionWake` exist for it: Sleep is `sleeping` at once; Wake is `starting` and, 300 ms later, `waiting_input` unless the session was put to sleep or removed meanwhile.
> NOTE (17/11, known limit): waking a *terminal* session from the menu while its Terminal tab is open starts a new PTY that the open view is not attached to (`ptyOpen` is what subscribes a view). The view stays as it was until the tab or the session is opened again. The banner's Restart is not affected; it calls `ptyOpen` itself.

> NOTE (17/11, core verification): chat_runtime: 6 passed + 1 ignored as planned for M4-T07; sessions::queue: 1 passed; terminal_runtime: 7 passed; claude_process: 8 passed. Workspace clippy (all targets/features), fmt check and cargo check -p agent-console pass offline. The full Rust suite with --no-fail-fast only fails the three existing git clone tests (git_basics::default_branch_prefers_origin_head and project_clone_create::{clone_local_repo,clone_refuses_a_taken_project_name_before_cloning}): Git sh.exe CreateFileMapping / Win32 error 5 in this sandbox. CEO must rerun those outside the sandbox; process-tree kill still needs the M4-T04 outside-sandbox verification. No Cargo.toml/dependency changes or commit by this worker.

> DEVIATION: rt and the test-local FutureChatApi adapters live in tests/chat_runtime.rs, because tests/common/mod.rs is outside this worker's allowed files. The adapters use the plan's testing-only handle hook so the ignored final-API test compiles before M4-T06/T07; their inherent methods will take precedence when those tasks land. The ignored permission test observes the WaitingInput transition in RecordingSink and checks the expected transcript before any Exited item, because fake-agent exits at fixture EOF. One extra streaming test proves AssistantDelta is emitted but neither deltas nor RateLimit are persisted. terminal_runtime.rs only configures the fake chat program in its existing setup; assertions and non-agent terminal programs are unchanged.

> NOTE (M3-T02, 17/11): `TerminalRuntime::start` currently passes `None` for `--resume` because the runtime cannot read `Session.agent_ref` yet. When this task adds agent_ref access, also pass it to `terminal_command` (helper already supports `--resume <ref>` and is tested).

**Files:**
- Create: `crates/ac-core/src/sessions/runtime_chat.rs`, `crates/ac-core/src/sessions/queue.rs` (`QueueStore`, moved here from M4-T06 because `ChatRuntime::new` takes it)
- Modify:
  - `crates/ac-core/Cargo.toml`: `tokio = { version = "1", features = ["full"] }` (first use of tokio in `ac-core`).
  - `crates/ac-core/src/model.rs`: `QueuedMessage`.
  - `crates/ac-core/src/sessions/mod.rs`: add `set_agent_ref(&self, id: &str, agent_ref: &str) -> Result<()>` and `agent_ref(&self, id: &str) -> Result<Option<String>>`
  - `crates/ac-core/src/lib.rs`: `Core.chat: Arc<ChatRuntime>`, `Core.queue: Arc<QueueStore>`, and `Core.rt: Option<Arc<tokio::runtime::Runtime>>` built in `Core::open` with `Builder::new_multi_thread().worker_threads(2).enable_all()`. `impl Drop for Core` takes it and, when `Arc::try_unwrap` succeeds, calls `shutdown_background()`: dropping a `Runtime` inside `#[tokio::test]` would otherwise panic. Test `core_drops_inside_tokio_test` (a `#[tokio::test]` that opens and drops a `Core`).
  - `crates/ac-core/src/sessions/router.rs` + `Core::open` (the `RuntimeRouter` from M3-T02 gets `ChatRuntime` as its `chat` runtime instead of `NoopRuntime`)
  - `ui/src/features/sidebar/SessionMenu.tsx` (replace the `// M4 adds Sleep/Wake here` comment from M2-T08: "Sleep" for Starting/Working/NeedsPermission/WaitingInput, "Wake" for Sleeping/Exited; calls `api.sessionSleep` / `api.sessionWake`) + `SessionMenu.test.tsx` case `sleep_wake_item_follows_state`
  - `ui/src/i18n/{vi.ts,en.ts}` (`menu.sleep`, `menu.wake`)
  - `src-tauri/src/commands/sessions.rs`: `session_sleep`, `session_wake`
  - `ui/src/ipc/{api.ts,tauri.ts,fake.ts}`
- Test: `crates/ac-core/tests/chat_runtime.rs`

**Interfaces:**
- Consumes: `SessionService` (M2 + the two methods above), `AccountService`, `SettingsService`, `spawn_agent`, `InboundFn`, `StateInput`, `EventSink`.
- Produces:
  - `pub struct QueueStore` with `new(db: Arc<Db>)`, `push(&self, session_id: &str, text: &str, attachments: &[String]) -> Result<QueuedMessage>`, `list(&self, session_id: &str) -> Result<Vec<QueuedMessage>>`, `remove(&self, session_id: &str, id: &str) -> Result<()>`, `pop_front(&self, session_id: &str) -> Result<Option<QueuedMessage>>`, `clear(&self, session_id: &str) -> Result<()>`. Position = previous max + 1; `list` is ordered by position. Unit test `queue_store_orders_and_pops` (below, in M4-T06's test block) is written and run in this task.
  - `pub struct ChatRuntime` with `new(sessions: Arc<SessionService>, accounts: Arc<AccountService>, settings: Arc<SettingsService>, queue: Arc<QueueStore>, sink: Arc<dyn EventSink>, rt: tokio::runtime::Handle) -> Arc<ChatRuntime>` (`rt` = `Core.rt`'s handle)
  - `impl SessionRuntime for ChatRuntime` (`start`, `stop`, `is_running`)
  - `pub fn sleep(&self, id: &str) -> Result<Session>`, `pub fn wake(&self, id: &str) -> Result<Session>`
  - `#[cfg(any(test, feature = "testing"))] pub fn set_test_program(&self, kind: AgentKind, program: PathBuf, extra_env: Vec<(String, String)>)`
  - private `fn on_inbound(self: &Arc<Self>, session_id: &str, inbound: Inbound)`
  - Commands `session_sleep(id) -> Session`, `session_wake(id) -> Session`; TS `Api.sessionSleep(id)`, `Api.sessionWake(id)`

Inbound routing (`on_inbound`):

| Inbound | Action |
|---|---|
| `Event(AssistantDelta)` | `sink.emit(CoreEvent::AssistantDelta)` only |
| `Event(RateLimit)` | `tracing::debug!` only. `// ponytail: usage snapshots arrive in M7-T03 (UsageTracker hooks this arm)` |
| `Event(SessionStarted{agent_ref,..})` | `set_agent_ref`, `append_event`, `set_state_input(Agent(&ev))` |
| `Event(Exited{code})` | `append_event`, `set_state_input(ProcessExited { code, terminal: false })` unless the session is Sleeping; drop the handle; resolve pending asks as auto-denied (M4-T07 fills this in) |
| `Event(TurnCompleted)` | `append_event`, `set_state_input`, then drain one queued message (M4-T06 fills this in) |
| any other `Event` | `append_event` + `set_state_input(Agent(&ev))` |
| `PermissionAsk` | M4-T07 |

Lifecycle:
- `start(session)`:
  1. ignores `agent == Blank` (Err);
  2. builds `SpawnOptions` (account = `session.account_id` or the provider's default; `resume_ref = agent_ref(id)`);
  3. `set_state_input(Spawned)`;
  4. calls `spawn_agent`. On error: `append_event(Error { message: "notice.cli_missing" if not found, else the error text })` + `set_state_input(Agent(&error))`.
- `stop` = shutdown the handle, keep the session; the Exited event follows.
- `sleep` = `set_state_input(Slept)` first, then shutdown.
- `wake` = `set_state_input(Woke)`, then `start`.

- [x] **Step 1: Write the failing tests** (helper `rt(fixture)` in `tests/common/mod.rs`, in this order: `Core::open` on a temp data dir with `RecordingSink`; add a `TestRepo` project; **then** `core.chat.set_test_program(Claude, env!("CARGO_BIN_EXE_fake-agent"), [AC_FAKE_FIXTURE=…])`; **then** `core.sessions.create(CreateSessionInput { name: Some("t".into()), agent: Claude, mode: Chat, .. })`. `create` already calls `runtime.start`, so the test program must be set first. `name: Some("t")` makes the session not auto-named, so no rename Notice appears in the transcript. `rt_auto(fixture)` is the same with `name: None`, for the rename test)

  ```rust
  #[tokio::test] async fn first_turn_persists_transcript_and_states() {
      let (core, sink, s) = rt("claude-stream-json-permission.jsonl").await;
      // `create` inside rt() already started it
      assert_eq!(core.sessions.get(&s.id).unwrap().state, SessionState::Starting);
      core.chat.send(&s.id, "Create a file named hello.txt containing the word hi. Use the Write tool. Do nothing else.", vec![], false).unwrap(); // M4-T06 API; until then call the handle via a test hook
      wait_state(&core, &s.id, SessionState::NeedsPermission).await;   // polls ≤10 s
      let req = pending_request_id(&core, &s.id);                         // reads the last PermissionRequested from the transcript
      core.chat.answer_permission(&s.id, &req, PermissionDecision::Allow).unwrap();
      wait_state(&core, &s.id, SessionState::WaitingInput).await;
      assert_eq!(core.sessions.agent_ref(&s.id).unwrap().as_deref(), Some("71d3acf6-6e2e-4c8a-96a6-a90e239fcd4b"));
      let kinds = transcript_kinds(&core, &s.id);
      assert_eq!(kinds, ["user_message","session_started","tool_started","permission_requested","permission_resolved","tool_finished","thinking","assistant_text","turn_completed"]);
      assert!(sink.events().iter().any(|e| matches!(e, CoreEvent::TranscriptAppended { .. })));
      assert!(!transcript_kinds(&core, &s.id).contains(&"rate_limit"));
  }
  ```

  Order the tasks so this test compiles in M4-T05: write it against the final API and mark it `#[ignore = "enabled in M4-T07"]`. In M4-T05 itself, prove the routing with these:
  - `start_without_send_stays_starting`;
  - `spawn_missing_program_sets_error`: program `C:/nope.exe` → state Error, transcript has `Error { message: "notice.cli_missing" }`;
  - `sleep_then_wake_resumes_with_agent_ref`: after the fixture's `system/init`, `sleep` → state Sleeping and `is_running == false`; `wake` → the next spawn's args contain `--resume 71d3acf6-6e2e-4c8a-96a6-a90e239fcd4b`. Assert via `AC_FAKE_LOG` plus an `AC_FAKE_ARGS_LOG` env that the fake writes its argv to;
  - `process_crash_sets_error_and_keeps_queue`: `AC_FAKE_CRASH_AFTER=2` → state Error and transcript ends with `Exited { code: Some(3) }`. The queue part is asserted in M4-T06.

  `AC_FAKE_ARGS_LOG` already exists (M4-T04): the fake writes its arguments (without argv[0]) as a JSON array of strings; parse it with `serde_json` in the test.

- [x] **Step 2: Run to verify they fail** — `cargo test -p ac-core --all-features --test chat_runtime` → FAIL (`ChatRuntime` not found).

- [x] **Step 3: Implement** `ChatRuntime`, the two `SessionService` methods, the router entry, `session_sleep` / `session_wake` commands, `Api` + `TauriApi` + `FakeApi`. In the fake: `sessionSleep` sets state `sleeping` and emits `session-changed`; `sessionWake` sets `starting`, then `waiting_input` after 300 ms.
  - [x] Core: ChatRuntime, QueueStore/QueuedMessage, Core-owned two-worker tokio Runtime, router wiring, agent_ref persistence/access and terminal resume.
  - [x] src-tauri commands, UI SessionMenu Sleep/Wake, ipc and i18n (separate worker).

- [x] **Step 4: Run to verify they pass** — `cargo test -p ac-core --all-features --test chat_runtime` → PASS (5 tests incl. `core_drops_inside_tokio_test`, + 1 ignored); `cargo test -p ac-core --all-features sessions::queue` → PASS (1).

- [x] **Step 5: Full check** — `npm run check`.

- [x] **Step 6: Commit** — `git commit -m "feat(M4-T05): chat runtime routes agent events to transcript, state and events; sleep/wake with resume"`

---

### Task M4-T06: Send / queue / steer / stop + rename on first message

> NOTE (17/11): done. The core part came first; then the src-tauri commands `session_send`, `session_stop`, `session_queue_list`, `session_queue_remove`, `session_queue_send_now` and `session_queue_clear`, `Api` / `TauriApi` / `FakeApi`, and `queue-changed` in `EventPayload`. Every queue command resolves with the whole queue, so a UI never merges one. `session_permission` is M4-T07's.
> DEVIATION (17/11): two small core accessors in `runtime_chat.rs`, `ChatRuntime::queue_remove(id, queued_id)` and `queue_clear(id)`: `QueueStore::remove` / `clear` alone announce nothing, and ARCHITECTURE §6.2 says `queue-changed` goes out when the queue is edited, so the commands go through the runtime (it takes the session's operation lock and calls `emit_queue`, like `queue_send_now`). Test `queue_remove_and_clear_announce_the_new_queue` in `chat_send.rs` (RED: `no method named queue_remove found for struct Arc<ChatRuntime>`; GREEN: 9 cases in the file). `session_queue_list` reads the store directly.
> DEVIATION (17/11): `fake.send.test.ts` has 10 cases, the plan's one plus the rest of what the fake does. The fake follows the core where the UI can see it: a steer into a working turn is preceded by `notice.steered`; `sessionStop` appends `notice.stopped`, moves to `waiting_input`, appends `turn_completed` and then sends the next queued message (the real CLI answers an interrupt with a `result`, which drains the queue); a stop on a session that runs no turn does nothing; a message to a sleeping session wakes it; a seeded working session (`s-run`) has no timer, so its turn only ends on Stop. An internal send (the drain, send now) is not in `calls`, so `calls.at(-1)` stays the last thing a component asked for.

- [x] Core Step 1: add all planned Rust send tests in `tests/chat_send.rs`, plus selective queue-send-now coverage; retain the existing QueueStore unit test from M4-T05.
- [x] Core Step 2: observe the missing SendOutcome/send/interrupt/queue_send_now/QueueChanged compiler errors before implementation. QueueStore was already implemented and tested in M4-T05.
- [x] Core Step 3: implement SendOutcome, QueueChanged, validation, rename, send/queue/steer/interrupt/wake, and one-message-per-turn queue draining.
- [x] Core Step 4: send tests and QueueStore unit test pass; SendOutcome.ts is generated by ts-rs.

> DEVIATION: publish the outgoing transcript/state before writing stdin, and drain on a blocking worker instead of the stdout reader. This prevents immediate replies from overtaking UserSent and keeps stdout draining during blocked writes. Keep a queued row until its write succeeds (also for queue_send_now), rather than pop/remove before send, so a crash or write/validation failure cannot discard it. A drain is tied to the process generation that completed the turn. Send tests derive temporary replay files from the recorded fixtures, use explicit protocol gates, and isolate permission traffic; the recordings and fake-agent implementation are unchanged.

> NOTE (M4-T01 recordings, 16/11): `fake-agent` replaying `claude-steer.jsonl` blocks on the fixture's second `host->cli` `user` row; the fake must consume host rows it is waiting for (or skip host rows) so the queue/steer test can finish. In the real CLI a mid-turn `user` line is absorbed by the running turn (one `result`, `queued_turn_count` 0).

**Files:**
- Modify: `crates/ac-core/src/sessions/runtime_chat.rs`, `crates/ac-core/src/model.rs` (`SendOutcome`), `src-tauri/src/commands/sessions.rs`, `ui/src/ipc/{api.ts,tauri.ts,fake.ts}`
- Test: `crates/ac-core/tests/chat_send.rs`, `crates/ac-core/src/sessions/queue.rs` (unit), `ui/src/ipc/fake.send.test.ts`

**Interfaces:**
- Produces:
  - Uses `QueueStore` from M4-T05.
  - `pub enum SendOutcome { Sent, Queued { queued: QueuedMessage } }` (serde tag `"type"`)
  - `ChatRuntime::send(&self, id: &str, text: &str, attachments: Vec<String>, steer: bool) -> Result<SendOutcome>`
  - `ChatRuntime::interrupt(&self, id: &str) -> Result<()>`
  - `ChatRuntime::queue_send_now(&self, id: &str, queued_id: &str) -> Result<Vec<QueuedMessage>>`
  - Commands: `session_send(id, text, attachments, steer) -> SendOutcome`, `session_stop(id) -> ()` (= `interrupt`: stops the running turn, keeps the process; the header's Sleep kills it), `session_queue_list(id)`, `session_queue_remove(id, queued_id)`, `session_queue_send_now(id, queued_id)`, `session_queue_clear(id)`, each queue command returning `Vec<QueuedMessage>`
  - TS: `Api.sessionSend(id, text, attachments, steer): Promise<SendOutcome>`, `sessionStop(id)`, `sessionQueueList/Remove/SendNow/Clear`

Rules (`send`):
1. Validation:
   - empty text with no attachments → `Err(Invalid("empty message"))`;
   - each attachment goes through `Attachment::from_path` (error message names the path);
   - `agent == Blank` → Err.
2. `rename_from_first_message(id, text)` is called on every send. It is a no-op once `auto_named` is false.
   > DEVIATION (17/11/2026, user decision "Không tự đổi tên nhánh", S-CW-9): the call renames the **title** only (`-> Result<()>`, see the M2 plan); the interface line above (`-> Result<Option<(String, String)>>`, "renames title and branch") and the test `first_message_renames_auto_named_session` below are superseded: `first_message_renames_an_auto_named_session_but_never_its_branch` asserts the branch is what it was. A message with no words (an attachment alone) names nothing.
3. Branch on the session's state:
   - **Working / NeedsPermission and `steer == false`** → `QueueStore::push`, emit `QueueChanged`, return `Queued`.
   - **No handle** (Sleeping / Exited / Error with a dead process) → `wake` first.
   - **`steer == true` while Working** → `append_event(Notice { text: "notice.steered" })`, then the steer path below.
4. Send:
   - `append_event(UserMessage { text, attachments, steered: steer })`;
   - `handle.steer(..)` when steering, else `handle.send(..)`;
   - `set_state_input(UserSent)`;
   - return `Sent`.

On `TurnCompleted`, after the state update: `pop_front` → emit `QueueChanged` → `send(text, attachments, false)`. One message per finished turn.

`interrupt`:
- `handle.interrupt()`;
- `append_event(Notice { text: "notice.stopped" })`;
- `set_state_input(UserStopped)`.

`queue_send_now` = remove + `send(.., steer: true)`.

FakeApi `sessionSend`:
- `working` → push to the queue and emit `queue-changed`;
- otherwise append a `user_message` item, set state `working`, and after 800 ms append `assistant_text` "Received: <text>" + `turn_completed`, set `waiting_input`, then drain one queued message.

- [x] **Step 1: Write the failing tests**

  ```rust
  #[test] fn queue_store_orders_and_pops() {
      // written and run in M4-T05 (QueueStore lives there)
      let q = QueueStore::new(Arc::new(Db::open_in_memory().unwrap())); seed_session(&q, "s1");
      let a = q.push("s1", "one", &[]).unwrap(); q.push("s1", "two", &[]).unwrap();
      assert_eq!(q.list("s1").unwrap().iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), ["one","two"]);
      assert_eq!(q.pop_front("s1").unwrap().unwrap().id, a.id);
      q.clear("s1").unwrap(); assert!(q.pop_front("s1").unwrap().is_none());
  }
  #[tokio::test] async fn enter_while_working_queues_and_drains_after_turn() {
      // fixture claude-steer.jsonl (from M4-T01); first send → Working; second send(steer=false) → Queued; QueueChanged emitted with 1 item;
      // after TurnCompleted: queue empty and transcript has the second UserMessage with steered == false
  }
  #[tokio::test] async fn ctrl_enter_steers_with_notice() {
      // claude-steer.jsonl; second send(steer=true) → Sent; transcript contains Notice "notice.steered" immediately before UserMessage { steered: true }
  }
  #[tokio::test] async fn interrupt_sends_control_request_and_waits_for_input() {
      // claude-interrupt.jsonl; after first ToolStarted call interrupt(); AC_FAKE_LOG contains {"request":{"subtype":"interrupt"}}; state ends WaitingInput; Notice "notice.stopped" persisted
  }
  #[tokio::test] async fn send_to_sleeping_session_wakes_it() {
      // start, receive init, sleep(), then send("hi") → AC_FAKE_ARGS_LOG shows a second spawn with --resume; state Working
  }
  #[tokio::test] async fn first_message_renames_auto_named_session() {
      // creature-named session; rt_auto(); send("Fix rounding in order total please") → title "Fix rounding in order" (first_words(text, 4)); second send does not rename again
  }
  #[test] fn send_rejects_empty_and_missing_attachment() {
      // send("", []) → Err containing "empty"; send("x", ["C:/missing.png"]) → Err containing "C:/missing.png"
  }
  #[tokio::test] async fn process_crash_sets_error_and_keeps_queue() {
      // AC_FAKE_CRASH_AFTER on the steer fixture after the first ToolStarted; one queued message pending → state Error, queue still has 1 item
  }
  ```

  ```ts
  test('fake send queues while working and drains after the echo', async () => {
    vi.useFakeTimers(); const api = new FakeApi(defaultSeed()); const id = idOfWaitingSession(api);
    expect((await api.sessionSend(id, 'a', [], false)).type).toBe('sent');
    expect((await api.sessionSend(id, 'b', [], false)).type).toBe('queued');
    expect(await api.sessionQueueList(id)).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(800);
    expect(await api.sessionQueueList(id)).toHaveLength(0);
  });
  ```

- [x] **Step 2: Run to verify they fail** — `cargo test -p ac-core --all-features --test chat_send` and `cargo test -p ac-core --all-features sessions::queue` → FAIL (`no method named send`). UI test → FAIL (`sessionSend` not a function).

- [x] **Step 3: Implement** the signatures and rules above. Remove the `#[ignore]` from `first_turn_persists_transcript_and_states` only in M4-T07.

- [x] **Step 4: Run to verify they pass** — the commands from Step 2 → PASS.

- [x] **Step 5: Full check** — `npm run check`.

- [x] **Step 6: Commit** — `git commit -m "feat(M4-T06): send, queue, steer, interrupt and first-message rename for chat sessions"`

---

### Task M4-T07: Permissions — forward, deadline, auto-deny, `session_permission`

> NOTE (17/11): done. The core part came first; then the `session_permission` command (off the async workers: it writes to the agent's pipe), `Api.sessionPermission`, `TauriApi` (`requestId` is the camelCase argument) and `FakeApi`. The core answers "This request was already answered" for a request that is gone (answered, auto-denied, or never asked); the fake throws the same text, so a UI test sees what the real app shows.
> DEVIATION (17/11): `FakeApi.sessionPermission` also lets the turn finish: 800 ms after the answer the agent says "Done." (allow) or "Understood, I will not run it." (deny), appends `turn_completed` and waits for input, then sends the next queued message, like a turn started by `sessionSend`. Without it the browser demo of `s-perm` would stay `working` for ever. The plan only has it append `permission_resolved` and move to `working`; both still hold right after the call. `FakeApi.sessionStop` resolves the pending requests first, as auto-denied with the reason `stopped` (the core's `cancel_pending`), then the notice. `fake.permission.test.ts` has 6 cases.

- [x] Core Step 1: add all five planned permission tests, simultaneous-answer coverage, stopped/sleeping/exited cleanup, and Codex decline plus reason steering; remove both chat_runtime permission ignores.
- [x] Core Step 2: observe missing answer_permission compiler errors and both un-ignored runtime permission tests timing out before forwarding is implemented.
- [x] Core Step 3: implement PendingAsk, settings-based deadlines (tests use one second), forwarding, atomic single-answer claiming, auto-deny, and stopped-request cleanup without writing an answer to the process.
- [x] Core Step 4: permission and runtime tests pass, including both formerly ignored Claude/Codex tests.

> DEVIATION: persist PermissionResolved and its state before the stdin write so a fast tool result cannot precede its resolution, while releasing callback/pending locks before I/O. Deadline writes run on blocking workers; a per-request token prevents an old timer answering a later request that reuses the same id. stop resolves pending requests before shutdown as well, covering immediate stop/wake before the old exit callback arrives.

> NOTE (core verification, 17/11): all 30 chat tests pass on three consecutive full-suite runs (233 passed, 3 known sandbox failures each run). QueueStore tests, generated bindings, workspace clippy with all targets/features and -D warnings, cargo fmt check, and cargo check -p agent-console pass offline. The full Rust suite still hits the known sandbox Git sh.exe CreateFileMapping / Win32 error 5 in git_basics::default_branch_prefers_origin_head and project_clone_create::{clone_local_repo,clone_refuses_a_taken_project_name_before_cloning}; no tests are skipped or weakened. CEO must verify three fully green runs outside the sandbox. Mixed UI/full-check/commit steps below remain unchecked.

> NOTE (17/11): remove `#[ignore]` from both `chat_runtime.rs` permission tests (Claude one and `codex_session_runs_through_chat_runtime`); they must pass in this task.

**Files:**
- Modify: `crates/ac-core/src/sessions/runtime_chat.rs`, `src-tauri/src/commands/sessions.rs`, `ui/src/ipc/{api.ts,tauri.ts,fake.ts}`
- Test: `crates/ac-core/tests/chat_permission.rs`

**Interfaces:**
- Produces:
  - `struct PendingAsk { original_input: Value, deadline: DateTime<Utc> }`, held in `ChatRuntime.pending: Mutex<HashMap<(String, String), PendingAsk>>`
  - `ChatRuntime::answer_permission(&self, id: &str, request_id: &str, decision: PermissionDecision) -> Result<()>`
  - Command `session_permission(id, request_id, decision) -> ()`; TS `Api.sessionPermission(id, requestId, decision: PermissionDecision): Promise<void>`

Rules:
- **On `PermissionAsk`:**
  1. `deadline = now + settings.permission_timeout_secs`;
  2. insert into `pending`;
  3. `append_event(PermissionRequested { request_id, tool, input, reason: None, deadline: rfc3339 })` + state;
  4. `rt.spawn(async move { sleep_until(deadline).await; runtime.resolve(id, req, Deny { reason: Some("auto-denied: no answer before deadline") }, auto = true) })`.
- **`resolve` (shared):**
  1. remove the entry from `pending`; if absent, return `Err(Invalid("This request was already answered"))`;
  2. `handle.answer_permission`;
  3. `append_event(PermissionResolved { request_id, decision, auto })` + state.

  The user path calls it with `auto = false`.
- **On `Exited` / `interrupt` / `sleep`:** every pending entry of that session is resolved with `auto = true`, reason `"stopped"`, without writing to the (dead or stopped) process.

FakeApi:
- `sessionPermission` appends `permission_resolved` and sets the state to `working`;
- the seed has one session in `needs_permission` with a `permission_requested` item whose deadline is now + 10 min.

- [x] **Step 1: Write the failing tests**

  ```rust
  #[tokio::test] async fn user_allow_resolves_and_turn_finishes() { /* remove the #[ignore] from M4-T05's first_turn_persists_transcript_and_states and run it here too */ }
  #[tokio::test] async fn deny_with_reason_reaches_cli() {
      // claude-deny.jsonl; answer Deny{reason:Some("not now")}; AC_FAKE_LOG contains {"behavior":"deny","message":"not now"}; PermissionResolved{auto:false}
  }
  #[tokio::test] async fn auto_deny_after_deadline() {
      // settings.permission_timeout_secs = 1; permission fixture; do not answer; within 5 s: PermissionResolved{auto:true, decision: Deny{reason: Some("auto-denied: no answer before deadline")}}
  }
  #[tokio::test] async fn answer_after_auto_deny_is_rejected() {
      // timeout 1 s, wait for auto deny, then answer_permission(.., Allow) → Err with "already answered"; AC_FAKE_LOG has exactly one control_response for that request_id
  }
  #[tokio::test] async fn deadline_is_in_the_event() {
      // PermissionRequested.deadline parses as RFC 3339 and is within [now+599 s, now+601 s] with the default 600
  }
  ```

- [x] **Step 2: Run to verify they fail** — `cargo test -p ac-core --all-features --test chat_permission` → FAIL.
- [x] **Step 3: Implement** the rules above.
- [x] **Step 4: Run to verify they pass** — `cargo test -p ac-core --all-features --test chat_permission --test chat_runtime` → PASS (the formerly ignored test included).
- [x] **Step 5: Full check** — `npm run check`.
- [x] **Step 6: Commit** — `git commit -m "feat(M4-T07): permission forwarding with deadline and single-answer guarantee"`

---

### Task M4-T08: UI transcript

> NOTE (M2-T09, 17/11): the chat tab is `<div class="chat-body" data-testid="chat-body"><p class="chat-empty">…</p></div>` in `ChatView`; replace the `<p>` with the transcript (and put the composer under it, M4-T09): `.chat-body` is a flex column with `min-height: 0`. `ChatHeader` has no Stop or Sleep yet; M4-T09 adds them next to the Details toggle (`.ch-details`). `useTranscript.append` ignores a `seq` it already has.

> NOTE (M2-T05, 17/11): `FakeApi.seed.transcripts` (`ipc/seed.ts`) holds only `s-perm`'s transcript: `session_started`, `user_message`, `assistant_text`, then `permission_requested` `req-1` (tool `Bash`, input `{"command":"git push"}`) whose `deadline` is 10 minutes after the seed was built. `FakeApi.sessionOpen(id)` returns `seed.transcripts[id] ?? []`; this task adds transcripts for the other seeded sessions.

> DEVIATION (17/11): dependencies `react-markdown` 10.1.0 and `remark-gfm` 4.0.1, the two ARCHITECTURE §1 lists and this plan names; nothing else installed. The agent's markdown renders without raw HTML. A link must not navigate the app window (there is no opener plugin), so a click on it copies the address (`session.copied`); an image would load from the network, so only its description shows. A code block's Copy puts the code on the clipboard without the line end markdown adds, and flashes `chat.copied`.
> DEVIATION (17/11): `groupTranscript` goes a little beyond the rules above, each for what a real transcript does. (1) A tool that waits for permission writes `tool_started`, `permission_requested`, `permission_resolved`, `tool_finished`: the finish (and a `file_changed` with the tool's id) joins the block its start is in, so the card sits between two halves of one group instead of a second group that only holds a tick. (2) The Windows shell tool `PowerShell` counts as a command next to `Bash`. (3) `turn_completed` ends a run of tools, so two turns are two groups. (4) A group with nothing to count (a finish whose start is not in the transcript) still names itself `tools.used` with its item count, so its button is never empty. (5) A `permission_resolved` with no request before it shows nothing.
> DEVIATION (17/11): the draft also ends on `turn_completed`, `error` and `exited`, not only on its final text (a stopped turn has none, and its draft would stay for ever), and `append` of a `seq` it already has still ends a matching draft. `noticeText` (in `group.ts`) translates `Error` messages that start with `notice.` too: `notice.cli_missing` arrives as an `Error`, not a `Notice`. Two keys beyond the table: `chat.copied`, and `notice.codex_permissions_unsupported` (M5-T02's notice has no key anywhere else).
> DEVIATION (17/11): `Thought` is a button only when the agent gave a summary (it usually does not: PROTOCOLS §1); otherwise it is a plain line, since a button that opens nothing is an empty promise to a screen reader. `permission` blocks are drawn by M4-T10; until then `Transcript` renders nothing for them.
> DEVIATION (17/11): the seed gets transcripts for `s-a1`, `s-a2` (ends in an error and an exit), `s-a3`, `s-run` and `s-wait`; `s-start` has not started and the two terminal sessions keep only their exits, so they stay empty. `s-run` holds exactly one fenced block and no inline code (the plan's test finds it with `findByRole('code')`); `s-wait` holds a table, inline code, a failed tool, a diff and a notice. Two existing tests counted on `s-run` having no transcript: `fake.pty.test.ts`'s exit case now uses `s-start`, and `ChatView.test.tsx`'s empty-state case opens `s-start`. The plan's `Transcript` test renders the component alone, which opens nothing, so the tests here load the store (`fetch` in `act`) first; `ChatView` gives `Transcript` a `key` per session so the scroll position and the open groups never carry over.
> DEVIATION (17/11): the preview of a failed tool is clamped to two lines (the whole text is its tooltip). Found in the real window: the CLI answers a tool that was stopped with a paragraph addressed to the model, and it filled the row.

**Files:**
- Modify: `ui/src/state/transcript.ts` (from M2-T09)
- Create: `ui/src/features/chat/group.ts`, `ui/src/features/chat/Transcript.tsx`, `MessageBubble.tsx`, `ToolRunGroup.tsx`, `ui/src/features/chat/chat.css`
- Modify: `ui/src/features/chat/ChatView.tsx` (renders `<Transcript sessionId>` in the Chat tab), `ui/src/i18n/{vi.ts,en.ts}`, `ui/src/ipc/seed.ts` (transcripts for every seeded session)
- Test: `ui/src/features/chat/group.test.ts`, `ui/src/features/chat/Transcript.test.tsx`

**Interfaces:**
- Consumes: `Api.sessionOpen(id): Promise<TranscriptItem[]>` (M2), events `transcript-appended`, `assistant-delta`.
- Produces:
  - `useTranscript` (M2-T09's store, extended): adds `drafts: Record<string, { id: string; text: string } | undefined>` and `delta(sessionId, id, delta)`; keeps `load(id, items)`, `fetch(api, id)`, `append(id, item)`. `append` of an `assistant_text` whose id starts with `${draft.id}:` — or equals `draft.id` (Codex uses the same item id for its deltas and the final text) — clears the draft. `transcript-appended` is already wired (M2-T09); add the `assistant-delta` listener in `ui/src/state/wire.ts`.
  - `type Block = { kind: 'user' | 'assistant' | 'thinking' | 'notice' | 'error'; item: TranscriptItem } | { kind: 'tools'; items: TranscriptItem[]; commands: number; edits: number; other: number; failed: number } | { kind: 'permission'; request: TranscriptItem; resolved?: TranscriptItem }`
  - `groupTranscript(items: TranscriptItem[]): Block[]`
  - `toolSummary(b, t): string`

`groupTranscript` rules:
- Consecutive `tool_started`, `tool_finished` and `file_changed` items form one `tools` block. Counts:
  - `tool_started` named `Bash` → `commands`;
  - `tool_started` named `Write` / `Edit` / `MultiEdit` / `NotebookEdit`, and every `file_changed` that has no matching tool id → `edits`;
  - any other `tool_started` → `other`;
  - `tool_finished` with `ok: false` → `failed`.
- `permission_requested` pairs with the later `permission_resolved` of the same `request_id`; the pair is one block at the request's position.
- `exited` becomes a `notice`. `session_started`, `turn_completed`, `rate_limit` and `assistant_delta` produce no block.

Components:
- **`Transcript`:**
  - user bubbles right, agent bubbles left;
  - `MessageBubble` renders Markdown with `react-markdown` + `remark-gfm`; every code block has a Copy button (`navigator.clipboard.writeText`) labelled `t('chat.copy')`;
  - `thinking` is a disclosure button `t('thinking.label')`;
  - `notice` is a centred grey line (rendered with `t(text)` when the text starts with `notice.`);
  - `error` is a red line;
  - the draft renders as a streaming agent bubble with `aria-busy="true"`.
- **`ToolRunGroup`:** a button with `aria-expanded` showing the summary; expanded, one row per tool (name, first line of input, ok/failed) and the diff in a `<pre>` for `file_changed`.
- **Scrolling:** auto-scroll when within 40 px of the bottom; otherwise show the pill `t('transcript.jump')`, which scrolls to the bottom and hides.
- **Look:** follow `docs/design/mockup.html` `.row.mine .bub` / `.row.other .bub` (20 px radius, 6 px grouped corners, 15 px text) and DESIGN.md tokens.

i18n keys (vi / en):

| Key | vi | en |
|---|---|---|
| `tools.ran` | `Đã chạy {n} lệnh` | `Ran {n} commands` |
| `tools.edited` | `sửa {n} file` | `edited {n} files` |
| `tools.used` | `dùng {n} công cụ` | `used {n} tools` |
| `tools.failed` | `{n} lỗi` | `{n} failed` |
| `thinking.label` | `Đã suy nghĩ` | `Thought` |
| `transcript.jump` | `Tới mới nhất` | `Jump to latest` |
| `chat.copy` | `Sao chép` | `Copy` |
| `notice.steered` | `Chen vào lượt đang chạy, không ngắt agent` | `Steered into the running turn` |
| `notice.stopped` | `Đã dừng lượt đang chạy` | `Stopped the running turn` |
| `notice.cli_missing` | `Không tìm thấy CLI của agent. Cài đặt rồi chọn đường dẫn trong Cài đặt › Agents.` | `Agent CLI not found. Install it, then set its path in Settings › Agents.` |

`toolSummary` joins the non-zero parts with ", " and capitalises the first letter (the en keys are already capitalised for the first part).

- [x] **Step 1: Write the failing tests**

  ```ts
  test('groups consecutive tools with counts', () => {
    const b = groupTranscript([user('hi'), tool('t1','Bash'), done('t1',true), tool('t2','Write'), done('t2',false), fileChanged('t3','a.ts'), assistant('m:0','ok'), turnDone()]);
    expect(b.map(x => x.kind)).toEqual(['user','tools','assistant']);
    expect(b[1]).toMatchObject({ commands: 1, edits: 2, other: 0, failed: 1 });
    expect(toolSummary(b[1] as any, enT)).toBe('Ran 1 commands, edited 2 files, 1 failed');
  });
  test('pairs permission request with resolution', () => {
    const b = groupTranscript([permReq('req-1'), tool('t1','Write'), permRes('req-1','allow')]);
    expect(b[0]).toMatchObject({ kind: 'permission', request: { event: { request_id: 'req-1' } }, resolved: { event: { request_id: 'req-1' } } });
  });
  test('renders markdown, notice keys and streaming draft', async () => {
    const { api } = renderWithApi(<Transcript sessionId="s-run" />);
    expect(await screen.findByRole('code')).toBeInTheDocument();                  // seed has a fenced block
    act(() => api.emit('assistant-delta', { session_id: 's-run', id: 'msg_D', delta: 'Hel' }));
    expect(screen.getByText('Hel').closest('[aria-busy="true"]')).not.toBeNull();
    act(() => api.emit('transcript-appended', { session_id: 's-run', item: textItem('msg_D:0', 'Hello') }));
    expect(screen.queryByText('Hel')).toBeNull(); expect(screen.getByText('Hello')).toBeInTheDocument();
  });
  test('tool group expands', async () => { /* click the summary button → aria-expanded="true", tool names visible */ });
  test('jump to latest appears when scrolled up', async () => { /* set scrollTop=0, scrollHeight=2000, clientHeight=500 on the list, fire scroll, append an item → the pill is visible; click → scrollTop === scrollHeight - clientHeight */ });
  ```

- [x] **Step 2: Run to verify they fail** — `npm --prefix ui test -- src/features/chat` → FAIL (modules missing).
- [x] **Step 3: Implement** the store, `group.ts`, the components and the CSS.
- [x] **Step 4: Run to verify they pass** — same command → PASS. Then look at the result: `npm --prefix ui run dev`, open a seeded session in light and dark, and compare with `docs/design/mockup.html` (chat of "UAT-95").
- [x] **Step 5: Full check** — `npm run check`.
- [x] **Step 6: Commit** — `git commit -m "feat(M4-T08): transcript view with tool grouping, markdown, streaming draft and jump to latest"`

---

### Task M4-T09: UI composer

> NOTE (M4-T05, 17/11): the header's Sleep / Wake buttons call `Api.sessionSleep` / `Api.sessionWake`, which already exist (`TauriApi`, `FakeApi`, and the menu's Sleep / Wake items as the example). Both resolve with the session; `FakeApi` moves it to `sleeping`, or to `starting` and then `waiting_input` after 300 ms, and announces each step with `session-changed`, so the header only has to read the state from `useSessions`. They work for terminal sessions too (`Core::sleep_session` / `wake_session` pick the runtime by mode). The menu offers neither in Error; the header's Wake also covers Error, which `ChatRuntime::wake` accepts (Spawned moves any state to Starting).

> DEVIATION (17/11): the message box keeps what was typed per session in a store of its own, `ui/src/state/unsent.ts` (`useUnsent`, a file the plan does not list). With local state, opening the Terminal tab or another session and coming back threw away a half-written message, and `ChatView` shows only the selected tab's slot. The Esc hotkey, the chips and Edit from a queue card read the same store.
> DEVIATION (17/11): the Esc hotkey is registered in `Composer`, not in `ChatView`: it needs to know the box is empty, and `Composer` exists only on the Chat tab, so Esc never stops the agent while the Terminal tab (where Esc belongs to the shell) is open. It is `enabled` exactly when the button is Stop, so it takes no Esc otherwise. Esc inside another field (the reason of a permission card, M4-T10) is left to that field. `ChatView` gives its two children distinct keys (`transcript-<id>`, `composer-<id>`): the same key on both made React keep the old session's transcript next to the new one (seen in the dev UI; the test `opening another session replaces the transcript and the box` fails without it).
> DEVIATION (17/11): a session in terminal mode, and a blank one, get no message box (the core's `send` would start a chat agent in a terminal session, or refuse a blank one); the header's Sleep / Wake and the hint line follow the plan. `QueueCards`' `onEdit` is `(text, attachments) => void`: Edit brings the files back too, and puts the text after what is already in the box instead of replacing it. A queued outcome is also added to the queue store from the command's answer (once, by id) so the cards show where nothing listens to `queue-changed`; `QueueCards` loads the queue when it mounts (a queue survives a restart). The box clears at once and gets its text back, in front of anything typed since, when the send fails (the plan clears after success). An Enter that confirms an IME composition (Telex, VNI) is not a send. The text is trimmed; white space alone cannot be sent.
> DEVIATION (17/11): outside the file list for a reason each: `ChatHeader.tsx` (the plan says `ChatView` for the header; the header is its own file since M2-T09) takes the Sleep / Wake button and puts the session the command resolves with into `useSessions`, so the button flips without waiting for the event; `ui/src/ui/Icon.tsx` gets the mockup's `send` arrow; `Composer.test.tsx` has 25 cases, the plan's ten plus IME, a failed send, Meta+Enter, trimming, attachments from the picker and from a drop, Edit's merge, queue events, a hint per state (the error one translated), Sleep / Wake per state, no box for terminal / blank sessions, drafts kept, and the regression above.
> NOTE (17/11): not seen in the real window: the native file picker (`pickFiles`) and a file dropped on the window (`onFileDrop`, Tauri's `onDragDropEvent`); both need the OS. `dragDropEnabled` is on by default for the window, so HTML5 drop events do not fire for files, which is why the drop goes through Tauri.

**Files:**
- Create: `ui/src/state/queue.ts`, `ui/src/features/chat/Composer.tsx`, `QueueCards.tsx`, `HintLine.tsx`, `ui/src/features/chat/composer.css`
- Modify:
  - `ui/src/features/chat/ChatView.tsx` (composer under the transcript; Esc hotkey; header Sleep/Wake button)
  - `ui/src/ipc/{api.ts,tauri.ts,fake.ts}` (`pickFiles`, `onFileDrop`)
  - `ui/src/state/wire.ts` (`queue-changed`)
  - `ui/src/i18n/{vi.ts,en.ts}`
- Test: `ui/src/features/chat/Composer.test.tsx`

**Interfaces:**
- Consumes: `sessionSend`, `sessionStop`, `sessionQueue*`, `sessionSleep`, `sessionWake`, `useHotkey`, `useSessions`.
- Produces:
  - `Api.pickFiles(): Promise<string[]>` (tauri-plugin-dialog `open({ multiple: true })`; the fake returns `this.nextPickedFiles`, default `[]`)
  - `Api.onFileDrop(handler: (paths: string[]) => void): () => void` (Tauri `getCurrentWebview().onDragDropEvent`, type `drop`; the fake exposes `dropFiles(paths)`)
  - `useQueue`: `{ bySession: Record<string, QueuedMessage[]>, set(sessionId, items), load(api, sessionId) }`
  - `<Composer sessionId />`, `<QueueCards sessionId onEdit={(text) => void} />`, `<HintLine sessionId />`

Behaviour (S-CH-4…8):
- **Input:** a `<textarea>` with an accessible name; placeholder `t('composer.placeholder', { agent })` where agent is "Claude Code" / "Codex".
  - Enter → `sessionSend(id, text, atts, false)`.
  - Ctrl+Enter or Meta+Enter → `sessionSend(.., true)`.
  - Shift+Enter → newline.
  - The input and chips clear after a successful send.
- **Attach:** a `<button type="button">` labelled `t('composer.attach')` → `pickFiles()`. Drop adds the paths too. Chips show the file name with a remove button labelled `t('composer.remove_attachment', { name })`.
- **Send / Stop:** one `<button type="button">`.
  - When the state is `working` or `needs_permission` and both the input and the attachments are empty: it is Stop (square icon, `aria-label=t('composer.stop')`, class `stop`) and calls `sessionStop`.
  - Otherwise it is Send (`aria-label=t('composer.send')`), disabled when there is nothing to send.
- **Esc:** registered in `ChatView` via `useHotkey('escape', …, { allowInInput: true })`. Calls `sessionStop` when the session is `working` / `needs_permission`, no overlay is open, and the composer is empty. The M0 hotkey guard already blocks overlays.
- **QueueCards:**
  - header `t('queue.header', { n })` + `t('queue.clear')`;
  - each card shows the text plus Steer now (`sessionQueueSendNow`), Edit (`sessionQueueRemove`, then put the text into the input), Delete (`sessionQueueRemove`);
  - dashed border per mockup `.qc`.
- **HintLine** (S-CH-8):
  - working → `t('hint.working')`;
  - needs_permission → `t('hint.permission')`;
  - error → `t('hint.error', { message })`, where message is the last error item;
  - otherwise nothing.
- **Header:**
  - Sleep button (`t('header.sleep')`) when the state is `working`, `needs_permission` or `waiting_input`;
  - Wake button (`t('header.wake')`) when it is `sleeping`, `exited` or `error`.

i18n keys (vi / en):

| Key | vi | en |
|---|---|---|
| `composer.placeholder` | `Nhắn cho {agent}…` | `Message {agent}…` |
| `composer.send` | `Gửi` | `Send` |
| `composer.stop` | `Dừng agent (Esc)` | `Stop the agent (Esc)` |
| `composer.attach` | `Đính kèm file` | `Attach files` |
| `composer.remove_attachment` | `Bỏ {name}` | `Remove {name}` |
| `hint.working` | `Enter xếp hàng · Ctrl+Enter chen vào lượt · Esc để dừng` | `Enter queues · Ctrl+Enter steers · Esc stops` |
| `hint.permission` | `Trả lời yêu cầu ở trên` | `Answer the request above` |
| `hint.error` | `{message} · Gửi tin nhắn để thử lại` | `{message} · Send a message to retry` |
| `queue.header` | `{n} tin nhắn đang chờ, gửi khi agent xong lượt` | `{n} queued, sent when the agent finishes its turn` |
| `queue.clear` | `Xoá hết` | `Clear all` |
| `queue.steer` | `Chen ngay` | `Steer now` |
| `queue.edit` | `Sửa` | `Edit` |
| `queue.delete` | `Xoá` | `Delete` |
| `header.sleep` | `Cho ngủ` | `Sleep` |
| `header.wake` | `Đánh thức` | `Wake` |

- [x] **Step 1: Write the failing tests** (seed sessions: `s-run` working, `s-wait` waiting_input)

  ```ts
  test('send_is_a_button_in_tab_order', async () => {
    renderWithApi(<ChatView sessionId="s-wait" />); const user = userEvent.setup();
    await user.click(screen.getByRole('textbox', { name: /message|nhắn/i }));
    await user.keyboard('hi'); await user.tab();
    expect(screen.getByRole('button', { name: 'Gửi' })).toHaveFocus();
  });
  test('enter sends, shift+enter adds a newline', async () => { /* type "a{Shift>}{Enter}{/Shift}b{Enter}" → api.calls has sessionSend('s-wait', 'a\nb', [], false); input empty */ });
  test('enter_queues_when_working and ctrl_enter steers', async () => {
    const { api } = renderWithApi(<ChatView sessionId="s-run" />); const user = userEvent.setup();
    await user.type(screen.getByRole('textbox'), 'later{Enter}');
    expect(api.calls.at(-1)).toEqual({ name: 'sessionSend', args: ['s-run', 'later', [], false] });
    expect(await screen.findByText('later')).toBeInTheDocument();                       // queue card
    await user.type(screen.getByRole('textbox'), 'now{Control>}{Enter}{/Control}');
    expect(api.calls.at(-1)).toEqual({ name: 'sessionSend', args: ['s-run', 'now', [], true] });
  });
  test('send_becomes_stop_when_working_and_empty', async () => {
    const { api } = renderWithApi(<ChatView sessionId="s-run" />);
    const stop = screen.getByRole('button', { name: 'Dừng agent (Esc)' }); await userEvent.click(stop);
    expect(api.calls.at(-1)?.name).toBe('sessionStop');
    await userEvent.type(screen.getByRole('textbox'), 'x');
    expect(screen.getByRole('button', { name: 'Gửi' })).toBeInTheDocument();
  });
  test('esc_stops_running_agent', async () => {
    const { api } = renderWithApi(<ChatView sessionId="s-run" />);
    await userEvent.keyboard('{Escape}');
    expect(api.calls.some(c => c.name === 'sessionStop' && c.args[0] === 's-run')).toBe(true);
  });
  test('esc does nothing when a dialog is open or the composer has text', async () => { /* useOverlayStore.getState().openOverlay('x') → Esc → no sessionStop; close; type 'a' → Esc → no sessionStop */ });
  test('attachments add, show and remove', async () => { /* api.nextPickedFiles=['C:\\w\\a.png']; click attach → chip "a.png"; api.dropFiles(['C:\\w\\b.md']) → chip "b.md"; click "Bỏ a.png" → only b.md; send → args[2] equals ['C:\\w\\b.md'] */ });
  test('queue card steer now, edit, delete, clear all', async () => { /* seed s-run queue 2 items; Steer now → sessionQueueSendNow; Edit → input value = text and sessionQueueRemove; Clear all → sessionQueueClear */ });
  test('hint line per state', () => { /* s-run → 'Enter xếp hàng · Ctrl+Enter chen vào lượt · Esc để dừng'; s-perm → 'Trả lời yêu cầu ở trên'; s-wait → no hint */ });
  test('header shows sleep or wake by state', () => { /* s-run → Cho ngủ → sessionSleep; s-sleep → Đánh thức → sessionWake */ });
  ```

- [x] **Step 2: Run to verify they fail** — `npm --prefix ui test -- src/features/chat/Composer.test.tsx` → FAIL.
- [x] **Step 3: Implement** the stores, components, Api methods (`pickFiles` and `onFileDrop` in `tauri.ts` only) and CSS (mockup `.compose`, `.qc`, `.qch`, `.catts`, `button.ib.stop`).
- [x] **Step 4: Run to verify they pass** — same command → PASS. In `npm --prefix ui run dev`, open a working session and try every key path once.
- [x] **Step 5: Full check** — `npm run check`.
- [x] **Step 6: Commit** — `git commit -m "feat(M4-T09): composer with attachments, send/stop, queue and steer, hint line, Esc stop"`

---

### Task M4-T10: UI permission card

> DEVIATION (17/11): the reason is sent with a Deny only. The protocol has no field for an Allow's (PROTOCOLS §1: `behavior: allow` carries the input, `deny` carries `message`), so a reason typed before Allow is dropped; the resolved line shows a reason for any decision that has one (a deny always, an allow only if some transcript holds one).
> DEVIATION (17/11): one key beyond the table, `perm.stopped` ("Đã dừng trước khi trả lời" / "Stopped before an answer"). Stop, Sleep and an exit make the core resolve every open request as `Deny { reason: "stopped" }, auto: true`; `perm.auto_denied` would say "Auto-denied after 10 min" for a request the user stopped after five seconds. An auto answer never repeats its own reason after the label. `min` is the deadline minus the time of the request, rounded, as the plan says; the countdown rounds up, so a started second still shows (`5:00` for the first second, never `4:59` at once).
> DEVIATION (17/11): the card's buttons are disabled while their answer is on its way, and so are the keys (a ref in `ChatView`), so a double click or a double key press cannot answer twice and flash "already answered". The keys are enabled only on the Chat tab (the Terminal tab is the shell's, and an `a` on the Changes tab must not allow anything); `pendingRequestId` (in `group.ts`) finds the newest request nobody answered. The countdown is a `role="timer"`. Allow is `--ok` green as DESIGN.md says ("green stays the colour of allow"), with dark text on the lighter dark-theme green for contrast.
> DEVIATION (17/11/2026, user decision): the keys A and D are enabled while the chat is on screen: `session.mode === "chat"` and no viewer open (`ChatView`); the tab test ("the keys do not answer from the Terminal or Changes tab") is now "...from behind a diff" in `ChatView.viewer.test.tsx`.
> NOTE (17/11, real window): once, on the desktop app (`tauri dev` with its own identifier `com.agentconsole.e2e`, so its data and WebView2 profile were separate; WebView2 driven through its remote-debugging port with real key presses) and the real `claude` 2.1.326 on a throwaway repo, `ANTHROPIC_MODEL=haiku` set (the model that answered was not checked), two short turns. Turn 1, "create hello.txt containing hi": Working at once, the card for `Write` (input `{content, file_path}` as indented JSON) after about 3 s, `A` allowed it, the turn ended about 2 s later and `hello.txt` held `hi`; transcript `user_message, session_started, thinking, tool_started, permission_requested, permission_resolved, tool_finished, assistant_text, turn_completed` (the group "Sửa 1 file" keeps its end, which came after the card, inside it). Turn 2, `ping -n 30 127.0.0.1`: the tool is `PowerShell` with a `command`; after `A` and 4 s of running, Esc left `notice.stopped`, then `tool_finished` (an error, with the CLI's own paragraph) and `turn_completed`, the state was "Chờ bạn" two seconds later and `PING.EXE` was gone. Sleep gave "Đang ngủ", Wake "Đang khởi động" (it stays Starting until the first message: the CLI sends `system/init` only then). Closing the window with the title-bar button ended the app and its `claude` child (checked by PID). Not tried: Esc while a request is still waiting (against the real CLI), the native file picker and a dropped file, Codex.
> DEVIATION (17/11, after the real run): the trap the real window showed, now fixed. After Enter the message box keeps the cursor, and S-CH-7 says A / D "work only when the chat has focus and no input is focused", so a card that appeared could not be answered from the keyboard without a click elsewhere (and Esc in the empty box would have stopped the agent). The spec decides the fix: the keys stay idle in an input (letting them work from the empty box would turn the first `a` or `d` of a message into an answer), so the **card takes the cursor**. `ChatView` (an effect on the newest unanswered request): when it appears while the cursor is in the message box and the box is empty (no text, no file), the card (`tabIndex=-1`, `data-request-id`, announced by its label, with the focus ring) gets the cursor. It takes it from nothing else: not from a box with something typed, not from another field, not from nowhere. When the request is answered (key, button or the core) and nothing else has the cursor, it goes back to the box. For `GRACE_MS` = 600 ms after the card took the cursor an A or D is not an answer: the user may have been about to type a message and the first letter must not allow a command. Tests in `PermissionCard.test.tsx` (the cursor moves; not from a typed box; the grace; it goes back, by key and by mouse; not when the user went elsewhere; no theft on opening a session), and the two safeguards were each made to fail on purpose. Seen in the dev UI with real key presses. Not seen again in the real window (that needs another model turn).
> DEVIATION (17/11): `PermissionCard.test.tsx` has 20 cases, the plan's six plus the card's content (command as is, other input as JSON), a deny with no or blank reason, a failed answer, buttons waiting for their answer, the latest of several requests, the Terminal and Changes tabs, Esc in the reason box, the card collapsing when the core resolves it, and the resolved variants including `stopped` and the reason of an allow.

**Files:**
- Create: `ui/src/features/chat/PermissionCard.tsx`, `ui/src/features/chat/permission.css`
- Modify: `ui/src/features/chat/Transcript.tsx` (renders `permission` blocks), `ui/src/features/chat/ChatView.tsx` (A/D hotkeys), `ui/src/i18n/{vi.ts,en.ts}`
- Test: `ui/src/features/chat/PermissionCard.test.tsx`

**Interfaces:**
- Consumes: `Block` of kind `permission`, `Api.sessionPermission`, `useHotkey`.
- Produces: `<PermissionCard sessionId request={TranscriptItem} resolved?={TranscriptItem} />`, `formatCountdown(msLeft: number): string` (`"m:ss"`, never negative).

Behaviour (S-CH-7):
- **Unresolved card:**
  - header `t('perm.needs', { agent, tool })`;
  - the input as monospace `<pre>`: a `command` string when present, else pretty JSON;
  - a reason `<input>` labelled `t('perm.reason')`;
  - Allow (`t('perm.allow')` + kbd A) and Deny (`t('perm.deny')` + kbd D);
  - countdown `t('perm.countdown', { mmss })`, updated every second from `request.event.deadline`.
  - Allow → `sessionPermission(id, request_id, { type: 'allow' })`.
  - Deny → `{ type: 'deny', reason: reasonOrNull }`.
- **Resolved card:** collapses to one line:
  - `t('perm.allowed')`, `t('perm.denied')` or `t('perm.auto_denied', { min })`;
  - then ` · <tool>` and ` · “<reason>”` when there is a reason.
  - `min` = the minutes of the deadline minus the request time, rounded.
- **A/D hotkeys** (`useHotkey('a' | 'd', …)` with default options, so they are blocked inside inputs and while overlays are open): act on the latest unresolved permission of the open session. Upper- and lower-case both work.

i18n keys (vi / en):

| Key | vi | en |
|---|---|---|
| `perm.needs` | `{agent} cần quyền chạy {tool}` | `{agent} needs access to {tool}` |
| `perm.reason` | `Lý do (không bắt buộc), gửi kèm câu trả lời…` | `Reason (optional), sent with your answer…` |
| `perm.allow` | `Cho phép` | `Allow` |
| `perm.deny` | `Từ chối` | `Deny` |
| `perm.countdown` | `Tự từ chối sau {mmss}` | `Auto-denies in {mmss}` |
| `perm.allowed` | `Bạn đã cho phép` | `Allowed by you` |
| `perm.denied` | `Bạn đã từ chối` | `Denied by you` |
| `perm.auto_denied` | `Tự từ chối sau {min} phút không trả lời` | `Auto-denied after {min} min` |

Look: mockup `.permcard` (1.5 px warn border, 14 px radius, `pre` on `--bg2`), `.preason`, `.pcd`.

- [x] **Step 1: Write the failing tests**

  ```ts
  test('formatCountdown', () => { expect(formatCountdown(299_000)).toBe('4:59'); expect(formatCountdown(-5)).toBe('0:00'); expect(formatCountdown(600_000)).toBe('10:00'); });
  test('allow sends decision; deny sends reason', async () => {
    const { api } = renderWithApi(<ChatView sessionId="s-perm" />); const user = userEvent.setup();
    await user.type(screen.getByRole('textbox', { name: /lý do/i }), 'chỉ đọc');
    await user.click(screen.getByRole('button', { name: /từ chối/i }));
    expect(api.calls.at(-1)).toEqual({ name: 'sessionPermission', args: ['s-perm', 'req-1', { type: 'deny', reason: 'chỉ đọc' }] });
  });
  test('countdown ticks', () => { /* vi.useFakeTimers, deadline = now + 300 s → 'Tự từ chối sau 5:00'; advance 1 s → '4:59' */ });
  test('a and d hotkeys act on the pending request', async () => {
    const { api } = renderWithApi(<ChatView sessionId="s-perm" />);
    await userEvent.keyboard('A');
    expect(api.calls.at(-1)).toEqual({ name: 'sessionPermission', args: ['s-perm', 'req-1', { type: 'allow' }] });
  });
  test('a is ignored while typing a reason or with an overlay open', async () => { /* focus reason input, press a → no sessionPermission; blur, open overlay, press a → none */ });
  test('resolved variants', () => { /* allow with reason → 'Bạn đã cho phép · Bash · “ok”'; auto → 'Tự từ chối sau 10 phút không trả lời · Bash' */ });
  ```

- [x] **Step 2: Run to verify they fail** — `npm --prefix ui test -- src/features/chat/PermissionCard.test.tsx` → FAIL.
- [x] **Step 3: Implement** the component, hotkeys, CSS and i18n keys.
- [x] **Step 4: Run to verify they pass** — same command → PASS. In the dev UI, check the card in both themes.
- [x] **Step 5: Full check** — `npm run check`.
- [x] **Step 6: Commit** — `git commit -m "feat(M4-T10): permission card with reason, countdown, A/D and answered states"`

---

## Milestone done when

- `npm run check` is green.
- `npm run tauri dev`: create a Claude chat session on a real repo, send a message, answer a permission, queue one message while it works, steer one, stop one with Esc, sleep and wake it (it resumes the same Claude session), and restart the app (the transcript is still there).
- ROADMAP M4 boxes are ticked.
