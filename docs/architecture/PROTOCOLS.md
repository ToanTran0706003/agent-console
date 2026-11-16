# Agent protocols

Measured on 2026-11-16 against `claude 2.1.325` and `codex-cli 0.166.0` on Windows 11. The recorded traffic is in `fixtures/protocol/` (each line is `{"_dir": "host->cli" | "cli->host", "msg": {...}}`, private paths replaced with `C:\work`). Adapter unit tests replay these files; when a CLI update changes the protocol, record a new fixture with `tools/record-fixture.mjs` (M4 task) and fix the parser until the replay test passes.

## 1. Claude Code (chat mode)

### Spawn

```
claude -p --input-format stream-json --output-format stream-json --verbose
       --permission-mode manual --permission-prompt-tool stdio
       [--include-partial-messages] [--model <model>] [--resume <agent_ref>]
```

- cwd = worktree path. Env `CLAUDE_CONFIG_DIR=<account.config_dir>` when the account has one.
- Without `--permission-prompt-tool stdio` the CLI denies every prompt on its own (observed: `{"type":"system","subtype":"permission_denied",...}`). It is required.
- One JSON object per line on stdin and stdout, UTF-8.

### Host → CLI

| Purpose | Line |
|---|---|
| handshake (send first) | `{"type":"control_request","request_id":"<id>","request":{"subtype":"initialize"}}` |
| user message / start a turn | `{"type":"user","message":{"role":"user","content":"<text>"}}` |
| answer a permission: allow | `{"type":"control_response","response":{"subtype":"success","request_id":"<cli request_id>","response":{"behavior":"allow","updatedInput":<the request's input, unchanged>}}}` |
| answer a permission: deny | same, with `"response":{"behavior":"deny","message":"<reason or 'Denied by user'>"}` |
| stop the running turn | `{"type":"control_request","request_id":"<id>","request":{"subtype":"interrupt"}}` (verify in the M4 spike; record `claude-interrupt.jsonl`) |

Attachments: images go as content blocks (`[{"type":"text","text":...},{"type":"image","source":{"type":"base64","media_type":"image/png","data":...}}]`); other files are referenced by absolute path inside the text (`@C:\path\file.md`). Verify in the M4 spike.

Steer vs queue: writing a `user` line while a turn runs makes the CLI take it at its next step (the `result` line carries `queued_turn_count`). **Steer** = write it immediately. **Queue** = the app keeps it in `queued_messages` and writes it after the next `result`. The M4 spike records `claude-steer.jsonl` to confirm.

### CLI → host (lines the adapter must handle; everything else is ignored)

| Line | Maps to |
|---|---|
| `{"type":"system","subtype":"init","session_id":…,"model":…}` | `SessionStarted { agent_ref: session_id, model }` |
| `{"type":"assistant","message":{"id":…,"content":[{"type":"text","text":…}]}}` | `AssistantText { id: message.id + ":" + index, text }` |
| content block `{"type":"thinking",…}` | `Thinking { id, summary: None }` (thinking text is often empty; never show the signature) |
| content block `{"type":"tool_use","id","name","input"}` | `ToolStarted { id, name, input }` |
| `{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id","content","is_error"?}]}}` | `ToolFinished { id: tool_use_id, ok: !is_error, output_preview: first 400 chars }` |
| `{"type":"control_request","request_id","request":{"subtype":"can_use_tool","tool_name","input",…}}` | `Inbound::PermissionAsk { request_id, tool: tool_name, input }` |
| `{"type":"control_response",…}` | ignored (ack of our requests) |
| `{"type":"rate_limit_event","rate_limit_info":{"rateLimitType":"seven_day","utilization":0.82,"resetsAt":1794942000,…}}` | `RateLimit { window: rateLimitType, used_percent: utilization*100, resets_at: RFC 3339 of resetsAt (unix seconds) }` |
| `{"type":"stream_event",…}` (only with `--include-partial-messages`) | `AssistantDelta` for `content_block_delta` / `text_delta` |
| `{"type":"result","duration_ms",…,"total_cost_usd"?,"usage"?, "is_error"?}` | `TurnCompleted { … }`; if `is_error` also `Error { message: result text }` |
| `{"type":"system","subtype":"hook_*"}`, `thinking_tokens`, others | ignored |
| process exit | `Exited { code }` |

## 2. Codex (chat mode)

### Spawn

```
codex app-server
```

- cwd = worktree path. Env `CODEX_HOME=<account.config_dir>` when the account has one.
- JSON-RPC 2.0 over stdio, one message per line. The `jsonrpc` field is optional in replies (the server omits it).
- Generate the full typed protocol for reference with `codex app-server generate-ts --out <dir>` (97 files at 0.166.0). Do not commit the generated files; read them when a field is unclear.

### Sequence

1. → `{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"agent-console","title":null,"version":"<app version>"},"capabilities":{"experimentalApi":false}}}`
2. ← `{"id":1,"result":{...}}` then → `{"jsonrpc":"2.0","method":"initialized"}`
3. → `thread/start` `{"cwd":"<worktree>","approvalPolicy":"untrusted","sandbox":"workspace-write"}` (resume: `thread/resume` `{"threadId": agent_ref}`) ← `{"result":{"thread":{"id":…}}}` → `SessionStarted { agent_ref: thread.id }`
4. → `turn/start` `{"threadId","input":[{"type":"text","text":…,"text_elements":[]}]}` (images: `{"type":"localImage","path":…}`) ← `{"result":{"turn":{"id":…}}}`; remember `turn.id` as the active turn.
5. steer → `turn/steer` `{"threadId","input":[…],"expectedTurnId":<active turn id>}`
6. stop → `turn/interrupt` `{"threadId","turnId":<active turn id>}`

### Server → host

| Message | Maps to |
|---|---|
| `item/started` / `item/completed` with `item.type == "agentMessage"` | `AssistantText { id: item.id, text: item.text }` on completed (skip empty text) |
| `item/agentMessage/delta` | `AssistantDelta` |
| `item.type == "reasoning"` (completed) | `Thinking { id, summary: first summary text if any }` |
| `item.type == "commandExecution"` started / completed | `ToolStarted { name: "Bash", input: {command} }` / `ToolFinished` |
| `item.type == "fileChange"` completed | one `FileChanged { path, kind: change.kind.type, diff }` per change |
| server **request** (has `id` and `method`) `item/commandExecution/requestApproval`, `item/fileChange/requestApproval`, `item/permissions/requestApproval` | `Inbound::PermissionAsk { request_id: id as string, tool: method, input: params }` |
| reply to an approval | → `{"id":<same id>,"result":{"decision":"accept"}}` or `"decline"`. Codex has no reason field: on Deny with a reason, also call `turn/steer` with `"Denied: <reason>"`. |
| `turn/completed` | `TurnCompleted { duration_ms: turn.durationMs }` |
| `thread/tokenUsage/updated` | keep last values; attach to the next `TurnCompleted` |
| `account/rateLimits/updated` `{"rateLimits":{"primary":{"usedPercent":16,"windowDurationMins":10080,"resetsAt":1795162073}}}` | one `RateLimit { window: window_name(windowDurationMins), used_percent, resets_at }` per present window (`primary`, `secondary`); see §4 |
| `error` notification or JSON-RPC error reply | `Error { message }` |
| `mcpServer/*`, `hook/*`, `remoteControl/*`, `account/updated`, `thread/status/changed` | ignored |

Startup usage: after `initialized`, call `account/rateLimits/read` once and map the result like `account/rateLimits/updated`.

## 3. Terminal mode (both agents and Blank Terminal)

PTY via `portable-pty`, cwd = worktree path, account env as above, `TERM=xterm-256color`.

| Agent | Command |
|---|---|
| Claude | `claude` (`--resume <agent_ref>` when waking a session that has one) |
| Codex | `codex` (`resume --last` is not used: sessions are per worktree, so start fresh) |
| Blank | the user's shell: `pwsh.exe` if found on PATH, else `powershell.exe` |

State in terminal mode: `Working` while bytes arrive within the last 2 s, `WaitingInput` after 2 s of silence, `NeedsPermission` is never inferred. A BEL byte (`0x07`) marks the session unread. On exit → `Exited { code }`.

## 4. Amendments from the plan review (2026-11-16)

**Claude**
- Content-block ids are `<message.id>:<n>`, where `n` counts the blocks within that message: `msg:0` thinking, `msg:1` text.

**Codex**
- Approval requests surface with the tool names the user knows. `fileChange` → `"Edit"`, `commandExecution` → `"Bash"`; any other request keeps its method name.
- Rate-limit windows are named by length so they line up with Claude's: `window_name(10080) = "seven_day"`, `window_name(300) = "five_hour"`, any other length → `"<n>m"`.
- `TurnCompleted` token counts sum the per-message `last` usage of the turn, not the thread total. On the fixture this gives 49651 in and 49 out.
- `thread/start` does **not** send `ephemeral: true`; sessions must stay resumable. The fixture was recorded with `ephemeral` and is still valid input.
