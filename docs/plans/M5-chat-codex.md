# M5 — Chat with Codex Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A chat session with agent Codex works exactly like a Claude one: send, queue, steer, stop, permissions, resume, transcript. This works because `codex app-server` is plugged in behind the same `AgentHandle` that M4 built.

**Architecture:** M4 already owns every behaviour above the handle: `ChatRuntime`, the queue, deadlines and the UI. M5 adds only two things:
- **A pure JSON-RPC adapter**, `agents/codex.rs`: `parse_line` plus encoders, replay-tested against `fixtures/protocol/codex-*.jsonl`.
- **`CodexHandle`** over M4's `LineProcess`. It keeps request ids, the thread id and the active turn id.

`spawn_agent(AgentKind::Codex, …)` stops returning the `Invalid("codex chat arrives in M5")` error. No UI task: the composer, transcript and permission card are agent-neutral. The only UI work is the placeholder agent name, already parameterised in M4-T09.

**Tech Stack:** Rust (serde_json, std threads via `LineProcess`), M4's `fake-agent` replayer for process tests, opt-in live tests behind `AC_LIVE=1`.

**Spec:** `docs/product/SPEC.md` §6 (S-CH-*), `docs/architecture/PROTOCOLS.md` §2, `docs/architecture/ARCHITECTURE.md` §5.

## Global Constraints

- Spawn `codex app-server`. cwd = worktree, env `CODEX_HOME=<account.config_dir>` when set (`account_env` from M4-T02), `CREATE_NO_WINDOW`, tree kill on shutdown.
- The `thread/start` params are exactly `{"cwd": <worktree>, "approvalPolicy": "untrusted", "sandbox": "workspace-write"}`. Do **not** send `"ephemeral": true`: that was only for the probe, and real sessions must be resumable. With `--model`, add `"model"`. Resume uses `thread/resume` `{"threadId": agent_ref}` (plus `cwd`, `approvalPolicy`, `sandbox`).
- `UserInput` text items must carry `"text_elements": []`. The server rejects them without it.
- Approval replies use `{"decision": "accept" | "decline"}` only. `acceptForSession` and `cancel` are not used in v1.
- `item/permissions/requestApproval` needs a permissions-profile answer, which v1 does not support. Reply with a JSON-RPC error `{"code": -32601, "message": "agent-console does not support permission profiles"}` and append `Notice { text: "notice.codex_permissions_unsupported" }`. Never leave a server request unanswered: the turn would hang.
- Codex has no deny reason field. Deny with a reason = reply `decline`, then `turn/steer` with the text `Denied: <reason>`.
- Same rules as M4: `ac-core` has no tauri, no new dependencies, and the live tests are `#[ignore]` unless `AC_LIVE=1`.

## Consumed from earlier milestones (exact names)

| From | Name |
|---|---|
| M4-T02 | `Account`, `account_env(&Account)` |
| M4-T03 | `Inbound`, `Attachment` (+ `from_path`), `ts_to_rfc3339`, `AgentEvent`, `fixtures::{fixture_path, cli_to_host, host_to_cli}` |
| M4-T04 | `AgentHandle`, `SpawnOptions`, `InboundFn`, `spawn_agent`, `LineProcess`, binary `fake-agent` (`AC_FAKE_FIXTURE`, `AC_FAKE_LOG`, `AC_FAKE_ARGS_LOG`, `AC_FAKE_CRASH_AFTER`) |
| M4-T05…T07 | `ChatRuntime` (`start`, `send`, `interrupt`, `answer_permission`, `sleep`, `wake`, `set_test_program`), test helper `rt()` in `tests/common/mod.rs` |
| M2-T03 | `AgentEvent`, `PermissionDecision` (`agents/event.rs`) |
| M4-T01 | fixtures `codex-deny.jsonl`, `codex-interrupt.jsonl`, `codex-steer.jsonl`, script `tools/record-fixture.mjs` |

## Review Focus

1. **A server request is never left unanswered.** That includes unknown approval methods and `item/permissions/requestApproval`; an unanswered request blocks the turn forever. Test `unknown_server_request_gets_error_reply` in M5-T01 and `permissions_request_is_refused_with_notice` in M5-T02.
2. **Steer when no turn is active.** Codex rejects `turn/steer` without a matching `expectedTurnId`, so the handle falls back to `turn/start`. Test `steer_without_active_turn_starts_a_turn` in M5-T02.
3. **Token counts.** `TurnCompleted` must carry the turn's sum of `tokenUsage.last`, not the thread-cumulative `total`. Test `turn_completed_sums_last_usage` in M5-T01: expected 49651/49 on the fixture.
4. **JSON-RPC error replies to our own requests** (bad thread id on resume, steer race) become `Error` events in the transcript, not silent drops. Test `error_reply_becomes_error_event` in M5-T01.

---

### Task M5-T01: `codex.rs` — pure JSON-RPC parse/encode, fixture replay tests


> NOTE (M4-T01 recordings, 16/11): emit `FileChanged` only when the `fileChange` item has `status=="completed"`; `codex-deny.jsonl` shows a declined item that still lists its changes. Interrupt reply is `{}` then `turn/completed` with status `interrupted`; steer reply is `{turnId}`. `codex` on Windows is a `.cmd` shim (spawn via `cmd /c` or resolve the .cmd), and a non-default empty `CODEX_HOME` hangs commands.

**Files:**
- Create: `crates/ac-core/src/agents/codex.rs` (pure part only)
- Modify: `crates/ac-core/src/agents/mod.rs` (`pub mod codex;`)
- Test: unit tests in `codex.rs`

**Interfaces:**
- Produces:
  - `#[derive(Default)] pub struct CodexParseState { pub thread_id: Option<String>, pub active_turn: Option<String>, items: HashMap<String, Value>, turn_in: u64, turn_out: u64, pub reject_now: Vec<String> }`
  - `pub fn parse_line(line: &str, st: &mut CodexParseState) -> Vec<Inbound>`
  - `pub fn encode_request(id: u64, method: &str, params: Value) -> String`
  - `pub fn encode_notification(method: &str) -> String`
  - `pub fn encode_response(id: &str, result: Value) -> String`
  - `pub fn encode_error(id: &str, code: i64, message: &str) -> String`
  - `pub fn user_input(text: &str, attachments: &[Attachment]) -> Value`
  - `pub fn window_name(mins: u64) -> String`

Field notes:
- `encode_response` and `encode_error` take the id as a string because `Inbound::PermissionAsk.request_id` is a string. The string is written back as a JSON **number** when it parses as an integer, else as a JSON string. The server's ids are numbers (`"id":0`).
- `reject_now` holds request ids that the process half must answer with `encode_error` immediately. These are `item/permissions/requestApproval` and any unknown server request.
- `user_input` returns `[{"type":"text","text":…,"text_elements":[]}]`, followed by `{"type":"localImage","path":…}` per Image. File attachments are appended to the text as `\n@<path>`, same as Claude.

Algorithm `parse_line` (JSON-RPC classification by fields, not by `jsonrpc`). Invalid JSON returns `[]`. Then:

| Message shape | Action |
|---|---|
| reply: has `id`, no `method`, has `result.thread.id` | set `thread_id`; emit `SessionStarted { agent_ref: thread.id, model: result.model }` |
| reply with `result.turn.id` | set `active_turn` |
| reply with `error` | emit `Error { message: error.message }` |
| any other reply | ignored |
| server request: has `id` and `method`, method `item/fileChange/requestApproval` or `item/commandExecution/requestApproval` | `PermissionAsk { request_id: id.to_string(), tool: "Edit" \| "Bash", input }`. `input` = the stored `items[params.itemId]` reduced to `{"changes": [...]}` or `{"command": "..."}` (raw params if the item is unknown) |
| any other server request | push to `reject_now`, plus `Notice { text: "notice.codex_permissions_unsupported" }` when the method is `item/permissions/requestApproval` |
| `turn/started` | set `active_turn = turn.id`; reset `turn_in`, `turn_out` |
| `item/started`, item type `commandExecution` | store the item; emit `ToolStarted { id, name: "Bash", input: {"command": item.command} }` |
| `item/started`, item type `fileChange` | store the item; emit nothing |
| `item/completed`, `agentMessage` with non-empty text | `AssistantText { id, text }` |
| `item/completed`, `reasoning` | `Thinking { id, summary: first item.summary[*].text if any }` |
| `item/completed`, `commandExecution` | `ToolFinished { id, ok: exitCode == Some(0), output_preview: first 400 chars of aggregatedOutput }` |
| `item/completed`, `fileChange` | one `FileChanged { id: "{item.id}:{i}", path, kind: change.kind.type, diff: Some(change.diff) }` per change |
| `item/agentMessage/delta` | `AssistantDelta { id: params.itemId, delta: params.delta }` |
| `thread/tokenUsage/updated` | `turn_in += last.inputTokens`, `turn_out += last.outputTokens`, emit nothing |
| `account/rateLimits/updated` | one `RateLimit` per present window among `primary` and `secondary`: `window: window_name(windowDurationMins)`, `used_percent: usedPercent`, `resets_at: ts_to_rfc3339(resetsAt)` |
| `turn/completed` | `TurnCompleted { duration_ms: turn.durationMs, input_tokens: Some(turn_in), output_tokens: Some(turn_out), cost_usd: None }`; when `turn.status == "failed"`, also `Error { message: turn.error.message }`. Clear `active_turn` |
| `error` notification | `Error { message: params.error.message or params.message }` |
| anything else | `[]` |

`window_name`: 300 → `"five_hour"`, 10080 → `"seven_day"`, any other value n → `"{n}m"`. This keeps Codex usage windows comparable with Claude's `rateLimitType` in M7's status bar.

- [x] **Step 1: Write the failing tests**

  ```rust
  const F: &str = "codex-app-server-turn.jsonl";
  #[test] fn replay_permission_turn() {
      let mut st = CodexParseState::default();
      let all: Vec<Inbound> = cli_to_host(F).iter().flat_map(|l| parse_line(l, &mut st)).collect();
      let kinds: Vec<&str> = all.iter().map(kind_name).collect();   // same helper as M4-T03 (move it to fixtures.rs)
      assert_eq!(kinds, ["session_started","thinking","permission_ask","file_changed","rate_limit","rate_limit","turn_completed"]);
      assert_eq!(all[0], Inbound::Event(AgentEvent::SessionStarted { agent_ref: "01a1e4aa-a550-7443-916f-f463151a6e61".into(), model: Some("gpt-6.1-sol".into()) }));
      assert!(matches!(&all[1], Inbound::Event(AgentEvent::Thinking { id, summary: None }) if id == "rs_0317081b808786f0016afb0d007ba087d0b51a75f8b992d353"));
      match &all[2] { Inbound::PermissionAsk { request_id, tool, input } => {
          assert_eq!(request_id, "0"); assert_eq!(tool, "Edit");
          assert_eq!(input["changes"][0]["path"], "C:\\work\\hello2.txt"); } _ => panic!() }
      assert_eq!(all[3], Inbound::Event(AgentEvent::FileChanged { id: "exec-abe536e5-95e5-4f58-8951-24270d8f4bcb:0".into(),
          path: "C:\\work\\hello2.txt".into(), kind: "add".into(), diff: Some("hi\n".into()) }));
      assert_eq!(all[4], Inbound::Event(AgentEvent::RateLimit { window: "seven_day".into(), used_percent: 16.0, resets_at: Some("2026-11-20T08:07:53Z".into()) }));
      assert!(st.active_turn.is_none());
      assert_eq!(st.thread_id.as_deref(), Some("01a1e4aa-a550-7443-916f-f463151a6e61"));
  }
  #[test] fn turn_completed_sums_last_usage() {
      let mut st = CodexParseState::default();
      let last = cli_to_host(F).iter().flat_map(|l| parse_line(l, &mut st)).last().unwrap();
      assert_eq!(last, Inbound::Event(AgentEvent::TurnCompleted { duration_ms: Some(17066), input_tokens: Some(49651), output_tokens: Some(49), cost_usd: None }));
  }
  #[test] fn active_turn_tracks_reply_and_started() {
      let mut st = CodexParseState::default(); let l = cli_to_host(F);
      for x in &l[..5] { parse_line(x, &mut st); }       // cli->host rows up to and including file row 8 (turn reply)
      assert_eq!(st.active_turn.as_deref(), Some("01a1e4aa-a70e-7f30-8ca8-309423937ee3"));
  }
  #[test] fn empty_agent_message_and_noise_are_ignored() {
      let mut st = CodexParseState::default();
      for l in ["", "nope", r#"{"method":"thread/status/changed","params":{}}"#, r#"{"method":"account/updated","params":{}}"#,
                r#"{"method":"mcpServer/startupStatus/updated","params":{}}"#,
                r#"{"method":"item/completed","params":{"item":{"type":"agentMessage","id":"m","text":""}}}"#] {
          assert!(parse_line(l, &mut st).is_empty(), "{l}"); }
  }
  #[test] fn unknown_server_request_gets_error_reply() {
      let mut st = CodexParseState::default();
      let out = parse_line(r#"{"id":7,"method":"item/permissions/requestApproval","params":{}}"#, &mut st);
      assert_eq!(st.reject_now, vec!["7".to_string()]);
      assert_eq!(out, vec![Inbound::Event(AgentEvent::Notice { text: "notice.codex_permissions_unsupported".into() })]);
      parse_line(r#"{"id":8,"method":"some/new/request","params":{}}"#, &mut st);
      assert_eq!(st.reject_now, vec!["7".to_string(), "8".to_string()]);
  }
  #[test] fn error_reply_becomes_error_event() {
      let out = parse_line(r#"{"id":4,"error":{"code":-32600,"message":"thread not found"}}"#, &mut Default::default());
      assert_eq!(out, vec![Inbound::Event(AgentEvent::Error { message: "thread not found".into() })]);
  }
  #[test] fn command_execution_maps_to_bash_tool() {
      let mut st = CodexParseState::default();
      let s = parse_line(r#"{"method":"item/started","params":{"item":{"type":"commandExecution","id":"c1","command":"dir"}}}"#, &mut st);
      assert_eq!(s, vec![Inbound::Event(AgentEvent::ToolStarted { id: "c1".into(), name: "Bash".into(), input: json!({"command":"dir"}) })]);
      let a = parse_line(r#"{"id":1,"method":"item/commandExecution/requestApproval","params":{"itemId":"c1"}}"#, &mut st);
      assert!(matches!(&a[0], Inbound::PermissionAsk { tool, input, .. } if tool == "Bash" && input["command"] == "dir"));
      let f = parse_line(r#"{"method":"item/completed","params":{"item":{"type":"commandExecution","id":"c1","command":"dir","exitCode":1,"aggregatedOutput":"x"}}}"#, &mut st);
      assert_eq!(f, vec![Inbound::Event(AgentEvent::ToolFinished { id: "c1".into(), ok: false, output_preview: "x".into() })]);
  }
  #[test] fn failed_turn_adds_error() {
      let out = parse_line(r#"{"method":"turn/completed","params":{"turn":{"id":"t","status":"failed","error":{"message":"quota"},"durationMs":5}}}"#, &mut Default::default());
      assert!(matches!(out.last(), Some(Inbound::Event(AgentEvent::Error { message })) if message == "quota"));
  }
  #[test] fn encoders_match_fixture() {
      let h = host_to_cli(F); let j = |s: String| serde_json::from_str::<Value>(&s).unwrap();
      assert_eq!(j(encode_notification("initialized")), h[1]);
      assert_eq!(j(encode_response("0", json!({"decision":"accept"}))), h[4]);
      assert_eq!(j(encode_request(3, "turn/start", json!({"threadId":"01a1e4aa-a550-7443-916f-f463151a6e61",
          "input": user_input("Create a file named hello2.txt containing the word hi. Do nothing else.", &[])}))), h[3]);
      assert_eq!(j(encode_error("7", -32601, "no"))["id"], json!(7));
      assert_eq!(j(encode_response("abc", json!({})))["id"], json!("abc"));
  }
  #[test] fn window_names() { assert_eq!(window_name(300), "five_hour"); assert_eq!(window_name(10080), "seven_day"); assert_eq!(window_name(60), "60m"); }
  ```

  Add one structural replay test per M4-T01 fixture:
  - `codex-deny.jsonl` has a `PermissionAsk` and **no** `FileChanged` after it;
  - `codex-interrupt.jsonl` ends with `TurnCompleted`, and `active_turn` is `None` afterwards;
  - `codex-steer.jsonl` parses without an `Error` event.

  Row index math, when you read the fixture: `host_to_cli(F)` = file rows 0, 2, 3, 6, 18 → indexes 0…4.

- [x] **Step 2: Run to verify they fail** — `cargo test -p ac-core --all-features agents::codex` → FAIL (`cannot find function parse_line in module codex`).
- [x] **Step 3: Implement** the signatures and the algorithm table above.
- [x] **Step 4: Run to verify they pass** — `cargo test -p ac-core --all-features agents` → PASS (Claude tests too).
- [x] **Step 5: Full check** — `npm run check`.
- [ ] **Step 6: Commit** — `git commit -m "feat(M5-T01): codex app-server JSON-RPC parser and encoders with fixture replay tests"`

---

### Task M5-T02: Codex process — `CodexHandle`, approvals, startup usage, wire into `spawn_agent`

> NOTE (17/11): `codex_session_runs_through_chat_runtime` is `#[ignore]`d until M4-T07 forwards PermissionAsk into NeedsPermission; M4-T07 must remove that ignore (and the Claude one).

**Files:**
- Modify: `crates/ac-core/src/agents/codex.rs` (`CodexHandle`), `crates/ac-core/src/agents/mod.rs` (`spawn_agent` Codex arm), `crates/ac-core/src/bin/fake_agent.rs` (M4-T04 matches Claude rows by `type`; add the Codex shape here: a `host->cli` row matches a stdin line with the same `method`, or the same `id` presence for replies)
- Test: `crates/ac-core/tests/codex_process.rs`, plus `crates/ac-core/tests/chat_runtime.rs` (one Codex case)

**Interfaces:**
- Produces: `pub struct CodexHandle` (implements `AgentHandle`), `CodexHandle::spawn(opts: SpawnOptions, on_inbound: InboundFn) -> Result<CodexHandle>`.

Internals, not determined by the signature:
- **State** is `Arc<Mutex<CodexParseState>>`, shared by the reader thread and the handle, plus `next_id: AtomicU64` starting at 1.
- **Startup**, written in `spawn`, in this order:
  1. `initialize` (id 1, `clientInfo.name = "agent-console"`, version `env!("CARGO_PKG_VERSION")`);
  2. `initialized`;
  3. `thread/start` or `thread/resume` (id 2; params per Global Constraints);
  4. `account/rateLimits/read` (id 3, params `null`).

  The reply to id 3 is `{"rateLimits": {...}}`. Map it like `account/rateLimits/updated`, by remembering that id 3 is the rate-limit read: `parse_line` gets `st.pending_rate_read = Some(3)` and maps a reply only when its id matches **and** `result.rateLimits` is present (the recorded fixture reuses id 3 for its `turn/start` reply). Add this field to `CodexParseState` in this task, plus a unit test `rate_limit_read_reply_maps_to_rate_limit` in `codex.rs`.

  Messages are written immediately, without waiting for replies: the server processes stdin in order.
- **Reader:** after each `parse_line`, the reader drains `st.reject_now` and writes `encode_error(id, -32601, "agent-console does not support this request")` for each id, then forwards every `Inbound` to `on_inbound`. `on_exit` → `Exited { code }`.
- **`send(text, atts)`:** `turn/start` with `threadId` and `user_input`, plus `model` when set. When `thread_id` is not known yet, wait for it: up to 30 s, polling the state every 50 ms (`// ponytail: polling; a Condvar if startup latency matters`). Error `"Codex did not start a thread"` after that.
- **`steer(text, atts)`:** when `active_turn` is `Some(t)`, send `turn/steer` `{threadId, input, expectedTurnId: t}`; otherwise behave like `send`.
- **`interrupt()`:** `turn/interrupt` `{threadId, turnId: active_turn}`. No active turn means Ok and nothing is written.
- **`answer_permission(id, decision)`:** `encode_response(id, {"decision": "accept" | "decline"})`. For `Deny { reason: Some(r) }`, also `steer("Denied: " + r, &[])`. `ChatRuntime`'s own single-answer guard (M4-T07) still applies; the handle does not keep a pending map because Codex ids are only meaningful to the server.
- **`shutdown()`:** `kill_tree`.
- **`spawn_agent`:** `Codex` → `CodexHandle::spawn`. The program default is `"codex"`; args are `["app-server"]`.

- [x] **Step 1: Write the failing tests** (`fake()` as in M4-T04, `program = fake-agent`)

  ```rust
  #[test] fn replays_codex_turn_end_to_end() {
      let (tx, rx) = channel(); let log = NamedTempFile::new().unwrap();
      let mut h = CodexHandle::spawn(fake("codex-app-server-turn.jsonl", log.path()), Arc::new(move |i| { tx.send(i).unwrap(); })).unwrap();
      recv_until(&rx, |i| matches!(i, Inbound::Event(AgentEvent::SessionStarted { .. })));
      h.send("Create a file named hello2.txt containing the word hi. Do nothing else.", &[]).unwrap();
      let Inbound::PermissionAsk { request_id, .. } = recv_until(&rx, |i| matches!(i, Inbound::PermissionAsk { .. })) else { unreachable!() };
      h.answer_permission(&request_id, &PermissionDecision::Allow).unwrap();
      recv_until(&rx, |i| matches!(i, Inbound::Event(AgentEvent::TurnCompleted { .. })));
      let sent = read_lines(log.path());
      assert_eq!(sent[0]["method"], "initialize"); assert_eq!(sent[1]["method"], "initialized");
      assert_eq!(sent[2]["method"], "thread/start");
      assert_eq!(sent[2]["params"], json!({"cwd": opts_cwd(), "approvalPolicy": "untrusted", "sandbox": "workspace-write"}));
      assert!(sent.iter().any(|m| m["method"] == "turn/start" && m["params"]["input"][0]["text_elements"] == json!([])));
      assert!(sent.iter().any(|m| m["id"] == json!(0) && m["result"]["decision"] == "accept"));
  }
  #[test] fn resume_uses_thread_resume() { /* resume_ref = Some("t-1") → AC_FAKE_LOG row 2 method "thread/resume", params.threadId "t-1" */ }
  #[test] fn startup_reads_rate_limits() { /* AC_FAKE_LOG contains method "account/rateLimits/read" */ }
  #[test] fn deny_with_reason_declines_then_steers() {
      // codex-deny.jsonl; answer Deny{reason:Some("read only")} → log has {"result":{"decision":"decline"}} followed by turn/steer (or turn/start if the turn already ended) whose input text is "Denied: read only"
  }
  #[test] fn steer_without_active_turn_starts_a_turn() {
      // after SessionStarted and before any turn: steer("x") → log has turn/start, no turn/steer
  }
  #[test] fn interrupt_sends_turn_interrupt_with_active_turn() {
      // codex-interrupt.jsonl; after turn/started arrives: interrupt() → log has turn/interrupt with turnId == the fixture's turn id
  }
  #[test] fn permissions_request_is_refused_with_notice() {
      // temp fixture: init reply, thread reply, then cli->host {"id":5,"method":"item/permissions/requestApproval","params":{}}, then a host->cli row expecting an error reply
      // → log has {"id":5,"error":{"code":-32601,…}}; inbound has Notice "notice.codex_permissions_unsupported"
  }
  ```

  In `tests/chat_runtime.rs` add `codex_session_runs_through_chat_runtime`. It uses M4-T05's `rt()` helper order with Codex: `Core::open`, add the project, `set_test_program(Codex, fake-agent, codex-app-server-turn.jsonl)` **before** `sessions.create(CreateSessionInput { name: Some("t".into()), agent: Codex, mode: Chat, .. })` (create starts it; `name: Some` avoids a rename Notice), waits until `agent_ref` is set (Codex announces the thread before any message, unlike Claude), then send → NeedsPermission → `answer_permission` Allow → WaitingInput. It asserts the transcript kinds are:

  `["session_started","user_message","thinking","permission_requested","permission_resolved","file_changed","turn_completed"]`

  and that `agent_ref` = `01a1e4aa-a550-7443-916f-f463151a6e61`.

- [x] **Step 2: Run to verify they fail** — `cargo test -p ac-core --all-features --test codex_process` → FAIL (`CodexHandle` not found). The chat_runtime Codex case fails with `codex chat arrives in M5`.
- [x] **Step 3: Implement** the internals above.
- [ ] **Step 4: Run to verify they pass** — `cargo test -p ac-core --all-features --test codex_process --test chat_runtime` → PASS.
- [ ] **Step 5: Full check** — `npm run check`.
- [ ] **Step 6: Commit** — `git commit -m "feat(M5-T02): codex app-server handle with approvals, steer fallback and startup usage"`

---

### Task M5-T03: Live tests for both adapters + PROTOCOLS.md update

Opt-in tests against the real CLIs. They catch protocol drift that fixtures cannot. They run only with `AC_LIVE=1`; CI and `npm run check` skip them.

> DEVIATION (17/11): the tests allow **every** permission request, not only the first. The real Codex asked three times for the one file (`Bash`, `Bash`, `Edit`), and an answer withheld leaves the turn waiting until the 180 s timeout; they assert that at least one was asked. They use the cheapest settings: `SpawnOptions.model` is `haiku` for Claude and `gpt-6-luna` for Codex (`model/list`: "Fast and affordable model for easier tasks"), overridable with `AC_LIVE_CLAUDE_MODEL` / `AC_LIVE_CODEX_MODEL`. The adapter sends no reasoning effort, so Codex runs at the one in the user's `config.toml` (`low` here); a test cannot lower it without a change to the adapter. The file is read as text with a UTF-8 or UTF-16 byte order mark tolerated (Windows PowerShell redirects write UTF-16); the content must still be `ok`.
> NOTE (17/11, run once): `AC_LIVE=1 cargo test -p ac-core --all-features --test live_agents -- --ignored --nocapture --test-threads=1`: 2 passed in 54 s. Claude `2.1.326`, model `claude-haiku-5-5`, one `Write` asked, 7 events. Codex `0.166.0`, model `gpt-6-luna`, `Bash`, `Bash`, `Edit` asked, 13 events, `RateLimit` from the startup read; this was the first time the adapter's spawn through `cmd /D /C codex app-server` met the real CLI, and it worked. Cleaned up afterwards: the temp repos go with `TestRepo`; Claude keeps the turn in `~/.claude/projects/<repo path>` (deleted) and Codex keeps the thread in its own store (removed with `thread/delete`). No parser change was needed, so no new fixture.

**Files:**
- Create: `crates/ac-core/tests/live_agents.rs`
- Modify: `docs/architecture/PROTOCOLS.md` (a "Verified with" line per agent: CLI version, date, and any field that changed), `AGENTS.md` (one row in the Commands table)

**Interfaces:**
- Consumes: `spawn_agent`, `SpawnOptions`, `testing::TestRepo`.
- Produces: tests `live_claude_permission_turn` and `live_codex_permission_turn`, each `#[ignore = "needs AC_LIVE=1 and a logged-in CLI"]`; both return early with a printed skip line when `std::env::var("AC_LIVE") != Ok("1")`.

Each test:
1. creates a `TestRepo`;
2. spawns the real agent (program `None`, account `None`) with cwd = the repo;
3. sends `Create a file named live.txt containing the word ok. Do nothing else.`;
4. allows the first `PermissionAsk`;
5. waits ≤ 180 s for `TurnCompleted`;
6. asserts that `live.txt` exists with content `ok` (trimmed), that a `SessionStarted` came first, and that no `Error` event arrived;
7. calls `shutdown()`.

Codex additionally asserts that at least one `RateLimit` event arrived, from the startup read.

- [x] **Step 1: Write the tests** (this is the red step for drift: they must pass against the installed CLIs, `claude` 2.1.325 and `codex-cli` 0.166.0 or newer)

  Run: `cargo test -p ac-core --all-features --test live_agents -- --ignored --nocapture` without `AC_LIVE` → both print `skipped: set AC_LIVE=1` and pass.

- [x] **Step 2: Run live**

  Run (PowerShell): `$env:AC_LIVE='1'; cargo test -p ac-core --all-features --test live_agents -- --ignored --nocapture`
  Expected: 2 passed. If either fails:
  - record the failing line;
  - fix the parser in `claude.rs` / `codex.rs` with a new fixture from `tools/record-fixture.mjs`, test first;
  - do not loosen the live assertion.

- [x] **Step 3: Update docs.**
  - PROTOCOLS.md §1 and §2: add `Verified with claude <version> / codex-cli <version> on <date> (AC_LIVE tests)`.
  - AGENTS.md Commands table: add a row `| Live agent tests (real CLIs, costs tokens) | $env:AC_LIVE='1'; cargo test -p ac-core --all-features --test live_agents -- --ignored --nocapture |`.

- [x] **Step 4: Full check** — `npm run check` (live tests stay ignored).
- [x] **Step 5: Commit** — `git commit -m "test(M5-T03): opt-in live tests for claude and codex adapters"`

---

## Milestone done when

- `npm run check` is green, and the live tests pass once on the developer machine.
- `npm run tauri dev`: create a Codex chat session, send a message, approve the file change, queue one message, steer one, stop one with Esc, sleep and wake it (`thread/resume`), and restart the app (the transcript is still there).
- ROADMAP M5 boxes are ticked.
