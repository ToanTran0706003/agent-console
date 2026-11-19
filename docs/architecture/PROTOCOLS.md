# Agent protocols

Measured on 2026-11-16 against `claude 2.1.325` and `codex-cli 0.166.0` on Windows 11 (slash commands: 2026-11-17, `claude 2.1.326`, same Codex). The recorded traffic is in `fixtures/protocol/` (each line is `{"_dir": "host->cli" | "cli->host", "msg": {...}}`, private paths replaced with `C:\work`). Adapter unit tests replay these files; when a CLI update changes the protocol, record a new fixture with `node tools/record-fixture.mjs` (usage in its header; it sanitises the traffic and refuses to write a file that still holds a private word) and fix the parser until the replay test passes.

## 1. Claude Code (chat mode)

### Spawn

```
claude -p --input-format stream-json --output-format stream-json --verbose
       --permission-mode <manual|acceptEdits|plan|bypassPermissions> --allow-dangerously-skip-permissions
       --permission-prompt-tool stdio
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
| stop the running turn | `{"type":"control_request","request_id":"<id>","request":{"subtype":"interrupt"}}` (verified, see "Observed in the M4 spike" below; `claude-interrupt.jsonl`) |

Attachments: images go as content blocks (`[{"type":"text","text":...},{"type":"image","source":{"type":"base64","media_type":"image/png","data":...}}]`, verified in `claude-image.jsonl`); other files are referenced by absolute path inside the text (`@C:\path\file.md`, not covered by any fixture).

Steer vs queue: a `user` line written while a turn runs is taken by the running turn at its next step (verified in `claude-steer.jsonl`: one `result`, `queued_turn_count` 0). **Steer** = write it immediately. **Queue** = the app keeps it in `queued_messages` and writes it after the next `result`.

### CLI → host (lines the adapter must handle; everything else is ignored)

| Line | Maps to |
|---|---|
| `{"type":"system","subtype":"init","session_id":…,"model":…}` | `SessionStarted { agent_ref: session_id, model }` (the CLI repeats it every turn with the same id, see below; a **different** id, which is what `/clear` produces, is a new `SessionStarted`) |
| `{"type":"assistant","message":{"id":…,"content":[{"type":"text","text":…}]}}` | `AssistantText { id: message.id + ":" + index, text }` |
| content block `{"type":"thinking",…}` | `Thinking { id, summary: None }` (thinking text is often empty; never show the signature) |
| content block `{"type":"tool_use","id","name","input"}` | `ToolStarted { id, name, input }` |
| `{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id","content","is_error"?}]}}` | `ToolFinished { id: tool_use_id, ok: !is_error, output_preview: first 400 chars }` |
| `{"type":"control_request","request_id","request":{"subtype":"can_use_tool","tool_name","input",…}}` | `Inbound::PermissionAsk { request_id, tool: tool_name, input }` |
| `{"type":"control_response","response":{"subtype":"success","response":{"commands":[…]}}}` | `Inbound::Commands(list)`: the reply to our `initialize` (see "Slash commands" below) |
| any other `{"type":"control_response",…}` | ignored (ack of our requests) |
| `{"type":"system","subtype":"compact_boundary","compact_metadata":{…}}` | `Notice { text: "notice.compacted" }` (`/compact`; the automatic compaction sends the same line) |
| `{"type":"conversation_reset","trigger":"clear","new_conversation_id":…}` | `Notice { text: "notice.cleared" }` (`/clear`) |
| `{"type":"rate_limit_event","rate_limit_info":{"rateLimitType":"seven_day","utilization":0.82,"resetsAt":1794942000,…}}` | `RateLimit { window: rateLimitType, used_percent: utilization*100, resets_at: RFC 3339 of resetsAt (unix seconds) }` |
| `{"type":"stream_event",…}` (only with `--include-partial-messages`) | `AssistantDelta` for `content_block_delta` / `text_delta` |
| `{"type":"result","duration_ms",…,"total_cost_usd"?,"usage"?, "is_error"?}` | `TurnCompleted { … }`; if `is_error` also `Error { message: result text }` (an interrupted turn is `is_error:true` with no `result` text, see below) |
| `{"type":"system","subtype":"hook_*"}`, `thinking_tokens`, others | ignored |
| process exit | `Exited { code }` |

### Observed in the M4 spike (claude 2.1.325, 2026-11-16)

All Claude fixtures except `claude-stream-json-permission.jsonl` were recorded with `--include-partial-messages --model haiku --safe-mode --setting-sources project` (so the developer's hooks, MCP servers and plugins stay out of the traffic).

- **Interrupt** (`claude-interrupt.jsonl`, sent 3 s after the tool was allowed). The CLI replies at once `{"type":"control_response","response":{"subtype":"success","request_id":"<id>","response":{"still_queued":[]}}}`, cancels the running tool and emits: `system/task_notification` (`status:"stopped"`), a `tool_result` with `is_error:true` ("The user doesn't want to proceed with this tool use…"), a `user` text block `[Request interrupted by user for tool use]`, then `result` with `subtype:"error_during_execution"`, `is_error:true`, `terminal_reason:"aborted_tools"`, `stop_reason:"tool_use"` and **no `result` text** (`errors` holds one diagnostic string). The process stays alive and takes the next `user` line (checked with an extra run that is not a fixture).
- **Steer** (`claude-steer.jsonl`). A `user` line written right after the first `tool_use` (before the `can_use_tool` request had even arrived) was taken by the running turn after the tool result: the model also created `bye.txt`, one `result` followed, `queued_turn_count` was 0. The CLI echoes nothing for the injected line. A non-zero `queued_turn_count` was never seen.
- **Deny** (`claude-deny.jsonl`). `{"behavior":"deny","message":"not now"}` reaches the model as a `tool_result` with `is_error:true` and `content:"not now"`. The model retried the same Write once, so this file holds two permission rounds; `result.permission_denials` lists both calls.
- **Image** (`claude-image.jsonl`). The array `[{"type":"text",…},{"type":"image","source":{"type":"base64","media_type":"image/png","data":…}}]` is accepted as is (8×8 red PNG, answer "Red"). The fixture cuts `data` to 16 characters + `…`.
- **Partial messages** (`claude-partial.jsonl`). `stream_event` lines have `event.type` `message_start` (`event.message.id` is the id of the `assistant` message that follows), `content_block_start`, `content_block_delta` (`delta.type`: `text_delta` {text}, `thinking_delta` {thinking, estimated_tokens}, `signature_delta`, `input_json_delta` {partial_json}), `content_block_stop`, `message_delta`, `message_stop`; each carries `api_message_id`. Per content block the order is start, deltas, the complete `assistant` line of that block, stop. A `can_use_tool` request can arrive before the `message_delta`/`message_stop` of the message that made the call.
- **`system/init` is repeated at the start of every turn** with the same `session_id` (checked with an extra two-turn run, not a fixture), so `SessionStarted` must be emitted once per process.
- Seen and ignored: `system/status`, `system/thinking_tokens`. On Windows the shell tool can be called `PowerShell` instead of `Bash`.
- **Verified with** `claude 2.1.326` on 2026-11-17 (`live_claude_permission_turn`, `AC_LIVE=1`, see AGENTS.md): `--model haiku` answered as `claude-haiku-5-5`; the prompt "Create a file named live.txt containing the word ok" gave one `Write` permission, Allow, `live.txt` = `ok`, and the events `session_started … turn_completed` (7 without the deltas) with no `Error`. No field changed since the fixtures (2.1.325).

### Permission mode (claude 2.1.326, 2026-11-17, `claude-mode.jsonl`, `claude-plan.jsonl`)

Recorded with `node tools/record-fixture.mjs --agent claude --scenario mode` (haiku, a throwaway repo).

- **Switch.** `{"type":"control_request","request_id":"<id>","request":{"subtype":"set_permission_mode","mode":"<mode>"}}` while the process runs. Accepted names: `default` (also `manual`), `acceptEdits`, `plan`, `bypassPermissions`, and `auto` / `dontAsk`, which the app does not offer. The answer is `{"type":"control_response","response":{"subtype":"success","request_id":"<id>","response":{"mode":"<mode>"}}}`: that, not the request, is when the mode is in force, and the app records it then.
- **Refusal.** `bypassPermissions` on a process started without `--allow-dangerously-skip-permissions` is `{"subtype":"error","request_id":"<id>","error":"Cannot set permission mode to bypassPermissions because the session was not launched with --dangerously-skip-permissions","error_code":"bypass_not_launched"}`. The flag only makes bypass possible; the mode is still `--permission-mode`. The app always passes it, so the error only comes back when something else forbids bypass (for example a managed policy), and is shown as a Notice. The ids of the app's requests are `mode-<n>`, which is how that error reply is told from the others.
- **Reports.** The CLI also says its mode in `{"type":"system","subtype":"init","permissionMode":"<mode>"}` (every turn) and in `{"type":"system","subtype":"status","status":null,"permissionMode":"<mode>"}`, which comes a request or a turn **late**: after `set_permission_mode default` the next status still said `acceptEdits`. They never run ahead of an answer, so the app takes all three (answer, status, init) as the mode and ignores the repeats; they are also how the app learns of a change the CLI makes itself: allowing `ExitPlanMode` leaves plan mode (`status` `permissionMode:"default"`, in `claude-plan.jsonl`).
- **Effect.** Under `bypassPermissions` a `Write` ran with no `can_use_tool` at all (`claude-mode.jsonl`). Whether `AskUserQuestion` still asks under bypass was not recorded.
- The reply to `initialize` carries `models` and `current_permission_mode` too (the models are used by the model picker).

### Slash commands (claude 2.1.326, 2026-11-17, `claude-commands.jsonl`)

Recorded with `node tools/record-fixture.mjs --agent claude --scenario commands …` (43 lines: initialize, a plain message, `/model haiku`, the project command `/greet world`, `/compact`, `/clear`). It runs without `--safe-mode` (safe mode switches custom commands and skills off) but with `--setting-sources project`, so the list holds the CLI's own entries and the throwaway repo's `.claude/commands/greet.md`, `.claude/commands/team/ping.md` and `.claude/skills/shout/SKILL.md`, nothing of the developer's. The recorder keeps only `commands` of the initialize reply: the rest holds the account (email, organisation), the model list, paths and the process id. The `/compact` summary that is fed back to the model is replaced by `<summary removed>`.

**The list.** The reply to `initialize` is `{"type":"control_response","response":{"subtype":"success","request_id":…,"response":{"commands":[…],"agents":[…],"models":[…],"account":{…},"pid":…,…}}}`. Each entry of `commands` is `{"name":"compact","description":"…","argumentHint":"<optional custom summarization instructions>","builtin":true,"aliases":["…"]}`:

| Field | Seen |
|---|---|
| `name` | without the slash; a namespaced command or a plugin skill has a colon (`team:ping`, `code-review:code-review`); `__remote-workflow` is internal (the adapter hides names that start with `__`) |
| `description` | one line, but not short: median 145 characters, longest 1 436 on the developer's own setup (skills); one contains a newline |
| `argumentHint` | always present, `""` when there is none (`"<name>"`, `"[on\|off]"`, `"[low\|medium\|high\|xhigh\|max] [--fix] …"`) |
| `builtin` | `true` for the CLI's own commands and bundled skills; absent for the project's, the user's and plugins' |
| `aliases` | only on some: `usage` → `["cost","stats"]`, `clear` → `["reset","new"]`, `code-review` → `["review"]`, `config` → `["settings"]` |

59 entries with `--setting-sources project`; 144 on the developer's own setup (user commands, plugin skills). One name can appear twice (`code-review`: a plugin skill and a bundled command), so the adapter keeps the first. The list is already the one for this mode: commands that need the terminal screen (`/help`, `/resume`, `/login`, …) are not in it. The reply comes once, right after the process starts.

**Running one.** A command is an ordinary `user` line whose text starts with the slash (`{"type":"user","message":{"role":"user","content":"/compact keep the word ok"}}`); the arguments follow the name. Nothing else is needed, and steering and queueing treat it as any other message. What comes back depends on the kind:

| Kind | Examples | Stream |
|---|---|---|
| **Local**: the CLI answers by itself, no model call | `/model`, `/usage` (`/cost`), `/context`, `/effort`, `/color`, `/rename`, `/mcp`, `/config`, `/output-style`, `/recap`, `/skill-doctor` | no `system/status`; one `assistant` line with `message.model: "<synthetic>"` and the output as a `text` block (Markdown: `/context` is a table), then `result` with `local_command: "<name>"`, `num_turns: 0`, `result` = the same text. The existing `AssistantText` mapping shows it as it is. |
| **Prompt**: a command or skill that is text for the model | project commands (`/greet world`, `/team:ping`), a project skill (`/shout`), the bundled `/doctor` (the other bundled skills, `/init`, `/simplify`… are of this kind by their descriptions; not run) | `system/status` `requesting`, then a normal turn (`assistant`, tools, permission asks), `result` with `num_turns` ≥ 1 and no `local_command`. The expanded prompt is never echoed. |
| **`/compact [instructions]`** | | `system/status` `compacting`, `system/status` with `compact_result:"success"`, `system/init`, `system/compact_boundary` with `compact_metadata {trigger:"manual"\|"auto", pre_tokens, post_tokens, cumulative_dropped_tokens, duration_ms}`, a `user` line whose `content` is the whole summary string (`isSynthetic:true`; ignored: it holds the conversation), a `user` line `<local-command-stdout>Compacted </local-command-stdout>` (`isReplay:true`), `result` with `local_command:"compact"` and `result:""`. The automatic compaction is expected to send the same `compact_boundary` with `trigger:"auto"` (the SDK's type has both values; never seen here). |
| **`/clear`** | | `{"type":"conversation_reset","new_conversation_id":…,"trigger":"clear",…}`, `system/background_tasks_changed`, `system/init` with a **new `session_id`**, `result` with `local_command:"clear"`. The conversation really restarts (asked afterwards what it was told before, the model did not know), so `agent_ref` must follow the new id or a later `--resume` brings the cleared conversation back. |
| A name the CLI knows but this mode cannot do | `/help`, `/focus`, `/fast` | the same synthetic answer as a local command, with the reason: `/help isn't available in this environment.`, `/focus isn't available here yet`, `Fast mode unavailable: Fast mode is not available in the Agent SDK` |
| A name nobody knows | `/nonexistent foo` | sent to the model as plain text; it answers that the command does not exist and lists the ones that do |

`/model <name>`, `/effort`, `/color` and `/rename` answer "… (this session only)" / "for this session only": they change the running process, so after Sleep and Wake (a new process with `--resume`) they are not known to apply again; not checked. `/rename` also emits `system/session_title_changed`, which the app ignores: its own title is the session's title. `/mcp` and `/config` without arguments print a one-line summary / usage instead of opening the picker. `/doctor` ran tools and ended with an `AskUserQuestion` permission ask, which arrives as the usual `can_use_tool` request.

### Questions and plan approval (claude 2.1.326, 2026-11-17, `claude-question.jsonl`, `claude-plan.jsonl`)

Recorded with `node tools/record-fixture.mjs --agent claude --scenario question` and `--scenario plan` (haiku; the recorder answers the first option). Both are ordinary `can_use_tool` control requests with `"requires_user_interaction":true`, so they arrive on the same path as a permission; the CLI gives no sign of giving up (the recordings answer at once), so the core arms its own deadline, as it does for permissions.

**`AskUserQuestion`** (`tool_name:"AskUserQuestion"`). `input.questions` is a list of `{question, header, multiSelect, options:[{label, description}]}`. The CLI's own prompt also lets the user type an answer of their own; the input has no field for that, so the adapter offers "Other" on every question. Reply: allow, `updatedInput` = the input **unchanged plus** `answers`, an object from the question text to the answer string:

```
{"type":"control_response","response":{"subtype":"success","request_id":"<cli request_id>","response":{"behavior":"allow","updatedInput":{"questions":[…as asked…],"answers":{"Which colour do you prefer?":"Red"}}}}}
```

Several picks of a multi-select question are joined with `, ` (`"Red, Blue"`); typed text goes in as it is. The model then reads `Your questions have been answered: "Which colour do you prefer?"="Red". You can now continue with these answers in mind.` and the `user` line that carries the `tool_result` also holds `tool_use_result.answers`. To refuse, `{"behavior":"deny","message":"The user declined to answer."}` (a deny, as for any tool: the model sees the message as an error result). The adapter answers a question whose input holds no readable question by showing it as a permission request, which can be denied.

**`ExitPlanMode`** (plan mode: `set_permission_mode` `plan`, or `--permission-mode plan`). The model writes its plan to a file (a `Write` permission ask for `~/.claude/plans/<name>.md`, with suggestions `setMode acceptEdits` and `addDirectories`), loads the tool with `ToolSearch` (`select:ExitPlanMode`, deferred tools), then calls it: `can_use_tool` with `input {plan:"<markdown>", planFilePath:"<path>"}` and no suggestions. Allow with `updatedInput` = the input unchanged: the CLI leaves plan mode (`system/status` `permissionMode:"default"`) and the model carries out the plan, asking for each write as usual. A deny is how the user asks for changes (the user's words as `message`); it was not recorded, and it is expected to keep plan mode and hand the message to the model, as for any denied tool. The app shows it as a permission card that prints `plan` whole, with "Approve plan" and "Revise the plan" on the two buttons.

### Subagents (claude 2.x, 2026-11-18, `claude-subagent.jsonl`)

The raw stream-json recording shows an `assistant` calling `Agent` (named `Task` in older CLIs) with `input {description, prompt, subagent_type}`. The adapter keeps the parent tool's `ToolStarted` and `ToolFinished`. The task events use the same `tool_use_id` as that row:

- `system/task_started {task_id, tool_use_id, description, subagent_type, is_backgrounded, …}` emits `TaskStarted` with the description, agent type, and background flag.
- `system/task_progress {task_id, tool_use_id, description, usage, …}` emits `TaskProgress` with the latest activity description.
- `system/task_updated {task_id, patch: {status, end_time}}` is ignored. `system/task_notification {task_id, tool_use_id, status, output_file, summary?, …}` emits `TaskFinished` with the status (`completed`, `failed`, or `stopped`) and optional summary. An unrecognized status maps to `failed`.

Only `task_started` lines with `task_type: "local_agent"` (a subagent) or `is_backgrounded: true` (a shell left running in the background, `task_type: "local_bash"`, no agent type) start a task; a foreground tool that is stopped also gets `task_started`/`task_notification` (`claude-interrupt.jsonl`) and stays a plain tool row. Progress and the notification count only for a started task. A task line without `tool_use_id` is ignored. Claude never sends file-change events, so the Changes tab does not refresh by itself for files a subagent edits (as for the main agent); Refresh reads them. Inner `assistant` and `user` lines carry a non-empty `parent_tool_use_id` and are omitted from the top-level transcript. The parent agent's lines have `parent_tool_use_id: null`. Subagent `control_request` permission asks still reach the user.

## 2. Codex (chat mode)

Codex collab and subagent tools require experimental features that the app leaves disabled.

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
5. steer → `turn/steer` `{"threadId","input":[…],"expectedTurnId":<active turn id>}` ← `{"result":{"turnId":<same id>}}`
6. stop → `turn/interrupt` `{"threadId","turnId":<active turn id>}` ← `{"result":{}}`, then `turn/completed` with `status:"interrupted"`

### Server → host

| Message | Maps to |
|---|---|
| `item/started` / `item/completed` with `item.type == "agentMessage"` | `AssistantText { id: item.id, text: item.text }` on completed (skip empty text) |
| `item/agentMessage/delta` | `AssistantDelta` |
| `item.type == "reasoning"` (completed) | `Thinking { id, summary: first summary text if any }` |
| `item.type == "commandExecution"` started / completed | `ToolStarted { name: "Bash", input: {command} }` / `ToolFinished` |
| `item.type == "fileChange"` completed with `item.status == "completed"` | one `FileChanged { path, kind: change.kind.type, diff }` per change (a declined item still lists its `changes`: no `FileChanged` for it) |
| server **request** (has `id` and `method`) `item/commandExecution/requestApproval`, `item/fileChange/requestApproval`, `item/permissions/requestApproval` | `Inbound::PermissionAsk { request_id: id as string, tool: method, input: params }` |
| reply to an approval | → `{"id":<same id>,"result":{"decision":"accept"}}` or `"decline"`. Codex has no reason field: on Deny with a reason, also call `turn/steer` with `"Denied: <reason>"`. |
| `turn/completed` | `TurnCompleted { duration_ms: turn.durationMs }` |
| `thread/tokenUsage/updated` | keep last values; attach to the next `TurnCompleted` |
| `account/rateLimits/updated` `{"rateLimits":{"primary":{"usedPercent":16,"windowDurationMins":10080,"resetsAt":1795162073}}}` | one `RateLimit { window: window_name(windowDurationMins), used_percent, resets_at }` per present window (`primary`, `secondary`); see §4 |
| `error` notification or JSON-RPC error reply | `Error { message }` |
| `mcpServer/*`, `hook/*`, `remoteControl/*`, `account/updated`, `thread/status/changed` | ignored |

Startup usage: after `initialized`, call `account/rateLimits/read` once and map the result like `account/rateLimits/updated`.

### Observed in the M4 spike (codex-cli 0.166.0, 2026-11-16)

- **Steer** (`codex-steer.jsonl`). `turn/steer` sent right after `turn/started` is accepted (reply `{"turnId":<the turn id>}`, no error). The steer text appears as a second `userMessage` item (`item/started` + `item/completed`) in the same turn, and one `turn/completed` (`completed`) ends it.
- **Interrupt** (`codex-interrupt.jsonl`, sent 3 s after `turn/started`, before the model used a tool). Reply `{}`, `thread/status/changed` → `idle`, then `turn/completed` with `status:"interrupted"`, `error:null`. What happens to a pending approval or a running command was not recorded.
- **Deny** (`codex-deny.jsonl`). `{"decision":"decline"}` → `serverRequest/resolved` → `item/completed` of the `fileChange` item with `status:"declined"` and its `changes` still listed → the model reports the refusal → `turn/completed` (`completed`). One approval round only.
- **Commands** (`codex-steer.jsonl`). A failed command completes as `commandExecution` `status:"failed"`, `exitCode:-1` (the first `pwsh` try here); the model retried with another command and a new approval request. Approval request ids run 0, 1, 2 in order.
- **Image** (checked with an extra run that is not a fixture). `{"type":"localImage","path":…}` next to the text item is accepted; the `userMessage` item echoes it as `{"type":"localImage","detail":null,"path":…}`; the model answered "Red".
- **Sandbox hang.** With `CODEX_HOME` pointing at a separately created account home, no sandboxed command ever returned (`codex sandbox cmd /c echo hello` timed out after 40 s; in a turn the command item stayed `inProgress` for 108 s, until the recorder gave up, with no error notification). With the default `~/.codex` the same commands finish in about 2 s. Cause not determined (probably the per-`CODEX_HOME` sandbox setup); it matters for accounts with a `config_dir` (M4-T02).
- On this machine `codex` on PATH is an npm shim (`codex.cmd`): Node's `spawn("codex")` without a shell fails with `ENOENT` (the recorder runs the shim's `codex.js` with `node`). Check how the Rust spawn resolves it.
- **Verified with** `codex-cli 0.166.0` on 2026-11-17 (`live_codex_permission_turn`, `AC_LIVE=1`, see AGENTS.md): the adapter's own spawn (`cmd /D /C codex app-server`) works, `thread/start` with `"model":"gpt-6-luna"` (`model/list`: "Fast and affordable model for easier tasks") answered with `model: gpt-6-luna`, and the startup `account/rateLimits/read` gave `RateLimit` events. **One small file took three approvals** (`Bash`, `Bash`, `Edit`: two commands, then the `fileChange`), and each has to be answered or the turn waits: never assume one request per turn. The reasoning effort is the one of the user's `config.toml` (the adapter sends none; it was `low`). `codex app-server` also has `thread/delete {threadId}` (see `codex app-server generate-ts`), which removes a test thread afterwards.

### Slash commands (codex-cli 0.166.0, 2026-11-17)

**Codex has no slash commands in the app-server protocol: no list, and no handling.** The TUI implements `/compact`, `/model`, `/review`… on its own side. `codex app-server generate-ts` lists 109 client requests; none lists commands or prompts (`skills/list` lists skills, below). Sent as the text of a `turn/start`, a slash line is an ordinary message: `/compact` was answered by the model with "There’s no active task to compact." and `/model` with "I’m GPT-6." (no error, no special item). So the adapter reports no commands and the composer shows its hint instead of a list.

The things the TUI's commands stand for exist as separate requests; none is wired in the app yet:

| Request | Result |
|---|---|
| `skills/list {"cwds":["<dir>"]}` | `{"data":[{"cwd","skills":[{"name","description","shortDescription"?,"scope":"repo"\|"user"\|…,"enabled","path","pluginId"}],"errors":[]}]}`; 37 skills on the developer's machine: the repo's `.codex/skills/*` and `.agents/skills/*` plus the user's and plugins' |
| a skill is run by an input item next to the text: `{"type":"skill","name":"shout","path":"<SKILL.md>"}` | answered "OK"; the `userMessage` item echoes both items |
| `thread/compact/start {"threadId"}` | `{}`, then a turn with one `contextCompaction` item (`item/started`, `item/completed`) and its `turn/completed` |
| `review/start`, `thread/goal/{set,get,clear}`, `thread/name/set`, `thread/fork`, `thread/shellCommand`, `model/list` | not tried |

Wiring them would mean turning the leading `/name` of a message into one of these requests (and `$name` / skill items for skills): a design of its own, since the text could no longer go through unchanged.

### Permission mode (codex-cli 0.166.0, 2026-11-17, `codex-mode.jsonl`)

Recorded with `node tools/record-fixture.mjs --agent codex --scenario mode`. Codex has no "switch" request: how freely it acts is `approvalPolicy` plus the sandbox, given on `thread/start` (`sandbox` is a kebab-case string) and on `turn/start` (`sandboxPolicy` is an object, `{"type":"workspaceWrite"}` or `{"type":"dangerFullAccess"}`). A `turn/start` override **stays in force for the following turns**, so the app states the policy on every turn rather than only when it changes.

| Mode | `approvalPolicy` | sandbox | Evidence |
|---|---|---|---|
| Ask before changes | `untrusted` | `workspace-write` | asks for every command and edit (`codex-mode.jsonl`, turn 2: `requestApproval` answered `accept`) |
| Accept edits | `on-request` | `workspace-write` | Codex's own "Auto" preset: the model asks only when it wants to leave the sandbox. No approval was asked in the probe; on the recording machine the Windows sandbox helper then failed, so commands failed (environment, not protocol) |
| Bypass | `never` | `danger-full-access` | `codex-mode.jsonl`, turn 1: the command ran with no approval request |
| Plan first | not available | | `item/tool/requestUserInput` needs `experimentalApi` and the plan collaboration mode, which the app does not use; the mode is refused for Codex |

The thread reports what it took in the `thread/start` result (`approvalPolicy`, `sandbox`), but nothing confirms a `turn/start` override, so the app counts a Codex mode as in force as soon as it is stored. It reaches the agent with the next `turn/start`: a turn already running keeps the policy it started with.

### Questions (codex-cli 0.166.0, 2026-11-17, `codex-question.jsonl`)

- **`item/tool/requestUserInput`** (server request; the id is a number and can be `0`). `params {threadId, turnId, itemId, questions:[{id, header, question, isOther, isSecret, options:[{label, description}] | null}], isBlocking, autoResolutionMs}`. Reply `{"id":<same id>,"result":{"answers":{"<question id>":{"answers":["<label or typed text>"]}}}}`. A question with `isSecret` is a password box; `isOther` means the user may type instead of picking.
- **When it can arrive.** Only when `initialize` sent `capabilities.experimentalApi:true` **and** the turn runs in the `plan` collaboration mode (`turn/start` `collaborationMode:{"mode":"plan","settings":{"model":…,"reasoning_effort":…,"developer_instructions":null}}`). In the default mode the model answers that it has no such tool. The app starts neither (`experimentalApi:false`, no collaboration mode), so today this request cannot reach it; the adapter handles it for the day the app opts in, and its tests replay the recording.
- **Refusing.** An empty `answers` object does not end the wait: the model keeps waiting. A JSON-RPC **error** reply (`{"id":…,"error":{"code":-32000,"message":"…"}}`) does; that is what a skipped or timed-out question sends.
- **`mcpServer/elicitation/request`** (an MCP server asks the user something; a form or a URL). It can only be refused for now: the reply is `{"id":…,"result":{"action":"decline","content":null,"_meta":null}}` and the transcript gets the notice `notice.codex_elicitation_declined`. Without a reply the turn hangs, so an unknown kind must never be left unanswered.
- The adapter's own approval requests under `untrusted` are not questions; see `item/*/requestApproval` above.

### Session controls (S-MD-1, S-PM-4, S-CX-1..2)

Implemented and tested offline against the schemas in `docs/research/feature-gaps-claude-codex.md`; synthetic exchanges are inline in `crates/ac-core/tests/agent_controls.rs`, not presented as new live recordings.

- **Models/effort:** Claude's initialize reply supplies `models[{value,displayName,supportedEffortLevels}]` (`claude-mode.jsonl` includes the catalog). Send `control_request` with `request:{subtype:"set_model",model}` or `{subtype:"apply_flag_settings",settings:{effortLevel}}`; keep each selection only on its matching successful reply. Spawn with the saved `--model`, reapply effort after initialize and before the first message. Codex calls `model/list` after initialize and uses `result.data[{model,displayName,supportedReasoningEfforts:[{reasoningEffort}],defaultReasoningEffort,isDefault}]`; model/effort go on each following `turn/start`, never `turn/steer`. Session model/effort are nullable; an unset choice starts with the CLI default.
- **Additional approvals:** Claude returns `permission_suggestions` unchanged as `updatedPermissions` alongside `behavior:"allow"` and the original `updatedInput`. Codex returns the supplied string `"acceptForSession"` or the complete supplied `{"acceptWithExecpolicyAmendment":{"execpolicy_amendment":[…]}}` as `result.decision`. These are offered only for the request that supplied them; an unavailable choice leaves it unanswered. `claude-deny.jsonl` and `codex-steer.jsonl` contain the real suggestion shapes.
- **Context:** after each Claude `result`, a worker sends `{subtype:"get_context_usage"}` (never a blocking write from the stdout reader); the nested control response supplies `totalTokens`, `maxTokens`, `percentage`. Codex notifications supply `tokenUsage.total.totalTokens` and `tokenUsage.modelContextWindow`; a missing or zero window yields no percentage. Both become `AgentEvent::ContextUsage`, persisted with the session. Compact is Claude user text `/compact` or Codex `thread/compact/start {threadId}`, allowed only in an idle running chat.
- **Cost:** `claude-commands.jsonl` proves `total_cost_usd` is cumulative: `/model` repeats the previous cost and `/clear` resets it. Store the last agent counter and add only its increase (or the new counter after a reset); retain the session total across Wake. Codex reports no cost in this protocol, so the UI shows unknown, not zero.

Not live-verified here: clearing a running model/effort override by sending JSON `null` (as used by the Default menu item). Non-null changes and all context replies are covered by offline synthetic exchanges based on the recorded research. No real CLI was run for these changes.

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

## 5. Account login and status (claude 2.1.326, codex-cli 0.166.0, 2026-11-17)

Measured on Windows 11 with throw-away login folders under `%TEMP%` (deleted afterwards). Nothing was logged out, the developer's own `~/.claude` and `~/.codex` were only asked for their status, and no model was called. Sanitised samples of every output below are the fixtures of the tests in `crates/ac-core/src/auth.rs`.

**Which folder.** Both CLIs honour their variable and write into the folder on first use: `CLAUDE_CONFIG_DIR=<dir>`, `CODEX_HOME=<dir>`. Claude creates a missing folder; Codex refuses it (`CODEX_HOME points to "…", but that path does not exist`, exit 1), so the app only signs in to a folder that exists and creates the ones it makes itself.

**Claude**

| Command | What it does |
|---|---|
| `claude auth status` | JSON on **stdout**, exit 0 when logged in and 1 when not. Keys: `loggedIn`, `authMethod` (`claude.ai`, `api_key`, `none`), `apiProvider`, `email`, `orgId`, `orgName`, `subscriptionType` (`max`, …), `planTier` (`max_20x`), `loginExpiresAt`, `configDirectory`, `projectsDirectory`, `apiKeySource` (the *name* of the variable, never the key). With `ANTHROPIC_API_KEY` in the environment it says `loggedIn: true, authMethod: "api_key"` even for an empty folder: a key in the environment beats a login, for the agent as well. |
| `claude auth login` | Prints an OSC 8 hyperlink with the sign-in URL and `Paste code here if prompted >`, opens the default browser and waits on a local callback. It ends by itself when the browser comes back; the prompt is the fallback for a code. Exit 0 when signed in. |

**Codex**

| Command | What it does |
|---|---|
| `codex login status` | One line on **stderr**: `Logged in using ChatGPT` (exit 0), `Not logged in` (exit 1), or a line about an API key that **shows the key masked** (`API key configured - sk-…***…`). No e-mail. The text is read and not kept. |
| `codex app-server`: `initialize`, `initialized`, `account/read {"refreshToken":false}` | `result.account` is `{"type":"chatgpt","email":…,"planType":"pro","workspaceName":null}`, `{"type":"apiKey"}` or `null`, beside `requiresOpenaiAuth` and a `workspaceRouting` object that is ignored. 0.3 to 1.8 s. This is the first choice (it names the person and the plan); `login status` is the fallback. |
| `codex login` | Starts a local server on port 1455, prints the sign-in URL on stderr and opens the browser. **One at a time**: the port. |
| `codex login --device-auth` | Prints `https://auth.openai.com/codex/device` and a one-time code and opens nothing: for a machine without a browser. The app does not offer it yet. |

**Windows.** Codex from npm is `codex.cmd`, which `CreateProcess("codex")` does not find. Version checks, status checks and the sign-in go through `cmd.exe /D /C codex …` (`proc::cli_argv`); a path from Settings is started as it is. Killing `cmd.exe` alone leaves `codex.exe` running and holding port 1455: every stop ends the tree (`taskkill /T /F`: `proc::kill_tree`, `PtyManager::kill`). Before this the About page and the first-run check reported Codex as missing on a machine that had it.

**No resume across login folders.** A conversation made under account A, resumed under account B: Claude `--resume <id>` answers `No conversation found with session ID: …`, Codex `thread/resume` answers `no rollout found for thread id …`. So a session cannot change account and keep its conversation: S-AC-8 clears the session's `agent_ref`, and the UI says "starts a new conversation" before it does.

**A session that follows the default.** `sessions.account_id` is `NULL` for a session that follows the provider's default. When the default moves, such a session would resume its conversation from a folder that does not have it, so `AccountService::set_default` first pins them to the old default (S-AC-9). Removing an account clears `agent_ref` of the sessions on it (the foreign key already sets their `account_id` to `NULL`).

**Codex sandbox and a separate `CODEX_HOME`, measured again.** §2 records commands that never returned under a separate `CODEX_HOME`. On 2026-11-17 `codex sandbox cmd /c echo hi` failed with the default `~/.codex` (`windows sandbox failed: orchestrator_helper_exit_nonzero`), printed in 1 s with `CODEX_HOME` under `AppData\Roaming`, and ran with a warning under `%TEMP%` (helper binaries are not created under a temp folder). So the hang is not a property of a separate `CODEX_HOME`: it follows the machine's sandbox set-up. Accounts the app makes live under its data folder (`accounts\codex-<id>`).

## Team MCP over HTTP (M10-T09 spike, 2026-11-19)

Measured with `claude 2.1.328` (`--model haiku`, answered as `claude-haiku-5-5`) and `codex-cli 0.166.0` (`gpt-6-luna`) on Windows 11, with the developer's normal login and config (we set no `CLAUDE_CONFIG_DIR` or `CODEX_HOME`; whatever the environment already had was kept). The child environment only lost `CLAUDE_CODE_*`, `CLAUDECODE`, `CLAUDE_PID`, `CLAUDE_AGENT_SDK_VERSION` and `ORCA_*`, so the run could not talk to the agent or terminal that started it. A scratch stdlib Python server on `127.0.0.1` (not in the repo) logged every request raw and answered the way `team::mcp` and `team::http` are planned to: MCP server `ac_team` with one tool `team_wait(worker: string, timeout_s: integer)` that replies after a set delay; bearer token required (64 hex); JSON to POST, 202 to notifications, 405 + `Allow: POST` to GET and DELETE, `Connection: close` on every reply; `initialize` by the T10 rule (echo `2025-06-18`, `2025-03-26` or `2024-11-05`, else the first); `server/discover` and every other unknown method `-32601`. No `Mcp-Session-Id` was issued, except in the two variant runs.

Recordings: `fixtures/protocol/team-mcp-claude.http.txt` and `team-mcp-codex.http.txt`. Run 1 of each is the clean exchange to replay; runs 2-4 are the 55 s call, a timeout and the session-id variant (the layout is in each file's header). Token -> `<token>`, port -> `<port>`; no user path appeared in any body. Cost: 7 Claude runs USD 0.044 (`total_cost_usd` of the result frames); 9 Codex model turns about 0.78 M tokens, 0.54 M of them cached input because the developer's other MCP tools are in the prompt (Codex reports no cost).

```
claude -p --input-format stream-json --output-format stream-json --verbose --permission-mode default
       --allow-dangerously-skip-permissions --permission-prompt-tool stdio --include-partial-messages --model haiku
       --mcp-config <mcp.json> --allowedTools mcp__ac_team__team_wait --no-session-persistence
codex app-server -c mcp_servers.ac_team.url="http://127.0.0.1:<port>/mcp"
                 -c mcp_servers.ac_team.bearer_token_env_var="AC_TEAM_TOKEN"
                 -c mcp_servers.ac_team.default_tools_approval_mode="approve"        (env AC_TEAM_TOKEN=<token>)
   then initialize, initialized, thread/start {cwd, approvalPolicy:"untrusted", sandbox:"read-only", model:"gpt-6-luna", ephemeral:true}, turn/start
```

`mcp.json` = `{"mcpServers":{"ac_team":{"type":"http","url":"http://127.0.0.1:<port>/mcp","headers":{"Authorization":"Bearer <token>"}}}}`. Claude took it as written and listed `ac_team` as `connected` next to the developer's other MCP servers (no `--strict-mcp-config`).

### 1. Requests

All HTTP/1.1; every request came on a new TCP connection, as our `Connection: close` replies force (Claude asks for keep-alive anyway), and neither client complained or retried; never more than 2 were open at once (Codex's two parallel `resources/*` requests) and nothing else is sent during a long call; bodies only with `Content-Length` (never chunked, no `Expect`); header blocks under 400 bytes; `Host: 127.0.0.1:<port>`; no `Origin`, no cookies. Header names are case-insensitive and mixed.

| | Claude Code 2.1.328 | Codex 0.166.0 |
|---|---|---|
| `User-Agent` | `claude-code/2.1.328 (sdk-cli)` | `codex-mcp-client/0.166.0` |
| `Accept` on POST | `application/json, text/event-stream` | `text/event-stream, application/json` (the other order) |
| other headers | `Accept-Encoding: identity`, `Connection: keep-alive` | none |
| `MCP-Protocol-Version` | on every request after `initialize`: `2025-06-18`; the first probe has `2026-07-28` | on every request after `initialize`: `2025-06-18` |
| `Mcp-Session-Id` | none unless the server issued one, then echoed on every later request | same |
| order | `POST server/discover` (id `"server-discover-probe-1"`, header `mcp-method: server/discover`), `POST initialize` (id 0), `POST notifications/initialized`, `GET /mcp`, `POST tools/list` (id 1), later `POST tools/call` (id 2) | `POST initialize` (id 0), `POST notifications/initialized`, `POST tools/list` (id 1; `params._meta.progressToken`), later `POST tools/call` (id 2) |
| `tools/call` `params._meta` | `{"claudecode/toolUseId":"toolu_…","progressToken":2}` | `{"callId","x-codex-turn-metadata":{…},"threadId","sessionId","windowId","itemId","progressToken"}` (body about 860 bytes) |

`notifications/initialized` has no `params`. Claude connects when the process starts, before the first user line (first request about 1-2 s after spawn); Codex connects at `thread/start` (`mcpServer/startupStatus/updated` `ac_team` `starting`, then `ready`), so the listener and the token must exist before either. Codex's `mcpServerStatus/list` (not used by the app) also sends `resources/list` and `resources/templates/list`; the `-32601` answers were tolerated (`toolsError: null`).

### 2. GET (SSE) and DELETE

- **Claude:** one `GET /mcp` (`Accept: text/event-stream`) right after `notifications/initialized`, with or without a session id. The 405 ends it: no second GET in 75 s, and `tools/list` and `tools/call` worked after it in all 7 runs. DELETE: never, even when a session id was issued.
- **Codex:** with no session id, neither GET nor DELETE. With a session id: one GET after `tools/list` and one DELETE (`Accept: */*`) at teardown; both got 405, were ignored, the app-server exited 0 and the tool had been listed.
- So answering every non-POST on `/mcp` with 405 + `Allow: POST` is harmless, and neither client needs SSE.

### 3. protocolVersion

Claude's `initialize` asks `2025-11-25` (its `server/discover` probe says `2026-07-28`). The server answered `2025-06-18` (T10's rule: not in the list, so the first) and Claude carried on with `MCP-Protocol-Version: 2025-06-18`: the downgrade is accepted. Codex asks `2025-06-18`, which is echoed.

### 4. Codex `-c` position

Works after `app-server` (the order of `spawn_with_args`), before it, and in both places at once. Evidence: `mcpServerStatus/list {"serverName":"ac_team"}` returned `tools: ["team_wait"]` and `authStatus: "bearerToken"` in all three and the server saw `initialize` + `tools/list`; with no `-c` it returned `data: []`. The embedded double quotes survive the npm shim `codex.cmd`: a Rust `std::process::Command` (rustc 1.96.1, `CREATE_NO_WINDOW`) with the four values listed the tool; unquoted values work too (the help says a value that is not valid TOML is taken as a literal string). `thread/start` also has a `config` map, not tried.

### 5. Codex tool timeout

With no `tool_timeout_sec` a 55 s call **completes** (`durationMs` 55008), and so do 70 s (70022) and 130 s (130007): 0.166.0 does not enforce the 60 s of Codex's own docs, and its real default was not found below 130 s. `-c mcp_servers.ac_team.tool_timeout_sec=120` (an integer) is accepted and a 70 s call completes (70013). The key is honoured: `=5` with a 12 s call gives `mcpToolCall` `status:"failed"` after 5.009 s, `error.message` = ``tool call error: tool call failed for `ac_team/team_wait`\n\nCaused by:\n    timed out awaiting tools/call after 5s``; the client closes the connection and POSTs `notifications/cancelled` `{"requestId":2,"reason":"MCP response future dropped"}` on a new one; the model is told the error text.

### 6. Claude tool timeout

**60 s by default.** A 55 s call completes (the tool result came 55.56 s after the `tool_use`). A 75 s call is abandoned after 59.997 s: the client closes the connection, the model gets a `tool_result` with `is_error: true` and the text `The operation timed out.`, and no `notifications/cancelled` is sent. `MCP_TOOL_TIMEOUT=<milliseconds>` in the environment of the claude process lifts it: `300000` with a 75 s call completes (75.46 s). Environment only; no settings file was read or edited.

### 7. Tool names

- **Claude:** `mcp__ac_team__team_wait` in `system/init` `tools`, in `tool_use.name` and in `ToolSearch` (`select:mcp__ac_team__team_wait`); `system/init` `mcp_servers` has `{"name":"ac_team","status":"connected","source":"dynamic"}`. With many MCP tools Claude defers them: in 5 of 7 runs the model first called `ToolSearch`, then the tool (one extra model step, no HTTP traffic).
- Without an allow rule (`default` mode, `--permission-prompt-tool stdio`) every call arrives as a `can_use_tool` control request: `tool_name: "mcp__ac_team__team_wait"`, `mcp_server: "ac_team"`, `display_name`, `input`, `tool_use_id`, `server_policy_ask_only`, `permission_suggestions: [{"type":"addRules","rules":[{"toolName":"mcp__ac_team__team_wait"}],"behavior":"allow","destination":"localSettings"}]`. `--allowedTools mcp__ac_team` (a server-level rule) lets the calls through with no request (shown with the one tool of the scratch server).
- **Codex:** the host sees two fields, not a joined name: `item.type: "mcpToolCall"`, `server: "ac_team"`, `tool: "team_wait"`, `arguments`, `status` (`inProgress`, then `completed` or `failed`), `result {content:[{type:"text",text}],structuredContent:null}`, `error {message}`, `durationMs`. The function name the model sees cannot be read from the protocol: asked directly, the model answered `NOT LISTED` (it probably finds MCP tools on demand), yet it called the tool in every turn whose prompt named the server and the tool. With `default_tools_approval_mode="approve"`, `approvalPolicy: "untrusted"` and `sandbox: "read-only"` no approval or elicitation request reached the host in any turn.

### Settings for T10, T11, T13

- **T10 (`team::mcp`).**
  - Claude's first request is `server/discover` with a string id: answer HTTP 200 with `-32601` (shown: Claude then sends `initialize`); echo the id as received.
  - Keep the `initialize` rule (shown with Claude's `2025-11-25`).
  - Accept unknown fields (the `_meta` above differs per client). `notifications/*`, including Codex's `notifications/cancelled`, return `None` (202). `resources/*` answered `-32601` is tolerated.
  - Keep `timeout_s` at most 50: Claude abandons a call at 60 s (item 6).
  - Both clients passed `result.content[0].text` to the model unchanged.
- **T11 (`team::http`).**
  - Read `Content-Length` bodies only; match headers case-insensitively; keep `127.0.0.1` in the URLs (that is the `Host` both send) and refuse `Origin` (neither sends it).
  - Do not validate `MCP-Protocol-Version` (the probe says `2026-07-28`). No `Mcp-Session-Id`, no SSE: non-POST on `/mcp` is 405 + `Allow: POST` as planned. One request per connection with `Connection: close` works with both.
  - A client may close the connection while the handler still waits (Claude at 60 s, Codex at `tool_timeout_sec`); writing the late reply must fail quietly. Codex then POSTs `notifications/cancelled` on a new connection, Claude sends nothing, so the wait must end at its own `timeout_s`.
- **T13 (`team::launch`).**
  - `claude_lead_args`: `--mcp-config <mcp.json>` connects. **Add `--allowedTools mcp__ac_team`**; without it every team call is a PermissionCard on top of the spawn confirmation. `auth.txt` is read by neither client (Claude takes `headers` from `mcp.json`, Codex the env var).
  - Do not set `MCP_TOOL_TIMEOUT`: it also applies to the developer's other MCP servers in that process (believed, not measured).
  - `codex_lead_args`: the three keys are enough for a 55 s call. `tool_timeout_sec=120` is accepted and honoured, so keep it as a pin against the 60 s of the docs and later versions. Position after `app-server` is fine. `codex_lead_env` is `AC_TEAM_TOKEN` only.
  - The lead's instructions should name the tools (`mcp__ac_team__team_*` for Claude; the tool and server names for Codex): the model may need a search step first.

Not measured here: a wrong or revoked token (the design spike, prototype-workers-NOTES §5 #3, saw 401 and `failed` for both), an HTTP 4xx answer to the `server/discover` probe, the Terminal (ConPTY) form of Claude, Codex's default timeout beyond 130 s, more than one tool on the server.

## Terminal team (spike S2, M10-T21, 2026-11-19)

Measured with `claude 2.1.328` (the `SessionStart` payload names the model `claude-haiku-5-5`) and `codex-cli 0.166.0`, each in a real ConPTY on Windows 11, with the developer's normal login and config (decision D5: no temp `CLAUDE_CONFIG_DIR` or `CODEX_HOME`), an explicit `--permission-mode manual` for Claude and an explicit `-a`/`-s` for Codex. The working folder was a scratch git repo, `C:\work`. Each answer starts with its status: PROVED, NOT PROVED (measured, and the plan's wording does not hold) or not tested.

Fixtures. Neither holds an auth header, a credential, an e-mail address or a machine name (grep-checked; the word `token` appears only in the `<subagent_tokens>` count of payload 20). The home folder is written `C:\Users\demo`, the demo name `scripts/portability.test.mjs` allows; session, prompt, tool and agent ids are kept.

- `fixtures/protocol/claude-hooks.jsonl`: the 23 hook payloads of one clean session, one JSON object per line, in arrival order; "payload N" below is line N. The session wrote a file (asked), called the MCP tool `mcp__ac_team__team_ping` of an HTTP server `ac_team` (asked), started an `Explore` sub-agent in the background and ended on the idle notification. Every event T22 maps is there: `SessionStart` (1), `UserPromptSubmit` (2, 20), `PreToolUse` (3, 7, 9, 12, 16), `PermissionRequest` (4, 10), `Notification` (5 `permission_prompt`, 23 `idle_prompt`), `PostToolUse` (6, 8, 11, 14, 17), `SubagentStart` (13), `SubagentStop` (18, 19, 22), `Stop` (15, 21). The sub-agent's own tools carry `agent_id` and `agent_type` (16, 17).
- `fixtures/protocol/codex-osc7501.bin`: 878 bytes, the escape sequences of a Codex start-up, one turn that asked for a permission, and the exit; the only screen text is one coloured word. 8 `OSC 7501` strings, each ended by ST (`ESC \`): `state=working:app=codex`, `state=idle:app=codex`, `working`, `state=blocked:app=codex:kind=permission`, `working`, `done`, `idle`, then a bare `state=clear` at exit. 9 window titles (`OSC 0`, each ended by BEL): a braille spinner glyph leads the title while Codex works, `[ ! ] Action Required | <thread title> | <folder>` while it is blocked, and the plain `<thread title> | <folder>` at the end.

1. **PROVED, with a correction.** Claude runs hook commands under Git Bash (`BASH_VERSION` 5.3.9). There the plan's `"%SystemRoot%\System32\curl.exe"` is not expanded and the request never reaches the server; `C:\Windows\System32\curl.exe` quoted with backslashes, and `C:/Windows/System32/curl.exe` with forward slashes, both deliver, and `-H @<auth file>` is honoured. The stdout reply decides `PermissionRequest`: allow ran the tool, deny did not, an empty body left the terminal's own dialog, and so did a hook that timed out. Item 1 holds with the corrected path, so no fallback is written. Consequence: T22 writes an expanded absolute path (list below).
2. **PROVED.** `--mcp-config` with an HTTP server works in the TUI: `server/discover`, `initialize`, `tools/list` and `tools/call` were all authorised, and the result is in `PostToolUse.tool_response` (payload 11). The MCP call raised its own `PermissionRequest` (payload 10, with `mcp_server` and an `addRules` suggestion). Consequence: a terminal lead keeps `--allowedTools mcp__ac_team`, or each team call opens a dialog in the user's terminal (the rule was measured in chat form, "Team MCP over HTTP" item 7; it is the same flag).
3. **PROVED.** `manual` is a listed `--permission-mode` choice of 2.1.328 and the TUI shows `manual mode on`. Hooks report `permission_mode: "default"` (the only value in the fixture), and the `bypassPermissions` of the developer's own config was not applied (the Write asked, payloads 3 and 4). Only `manual` was run in the TUI; `acceptEdits` and `plan` are the same flag as in chat form (§1 Spawn) and were not re-run. Consequence: T24 passes `--permission-mode manual` to a Claude worker for Ask; T22 cannot read the app's mode from `permission_mode`.
4. **Not tested** (D5: it needs a temp config, and a temp config has no login). Unknown: whether trusting a parent folder exempts a child worktree, and whether `SessionStart` waits for the trust dialog. Consequence: the 8 s trust timer of T24 stays as planned.
5. **NOT PROVED as written.** Claude: `ESC[200~ task ESC[201~ \r` in one write right after `SessionStart` submitted the task on the first try in 1 of 5 starts; the paste, then `\r` as a separate write 300 ms or more later, submitted it in 5 of 5. Codex: the same finding, and the first `OSC 7501;state=idle` is not a ready signal (no per-run counts are recorded for Codex). Consequence: T24 writes the paste and the `\r` separately, 300 ms or more apart, and needs a Codex ready rule that this spike did not find.
6. **PROVED.** Codex appends the JSON as the last argument of the `notify` command, so with `--data-binary` last the server receives it as the POST body. It ran twice for one task: once for the task's turn and once for Codex's own title thread. The JSON's field names were not recorded. Consequence: T25 must tell the two POSTs apart.
7. **PROVED.** While a held `PermissionRequest` hook waits, the user can still answer in the terminal. Yes: the hook process keeps running (until Claude exits or the hook times out) and `PostToolUse` arrives. Esc or No: Claude kills the hook process. Consequence: T23's end-of-wait rule fits Yes and misses Esc/No (list below).
8. **PROVED, idle only.** Idle `claude` about 0.31 GB working set (0.56 GB private); idle `codex` 0.24 GB (0.18 GB private); whole process trees 0.5 to 1.1 GB with this machine's own MCP servers. Eight idle workers are then about 4 to 9 GB (8 x the tree range: arithmetic, not a measurement), and a working agent holds more. Consequence: keep 1.5 GB free RAM (`min_free_ram_mb`) and 8 workers (`max_workers_global`) as the T04/T12 defaults. The free-RAM floor, not the count, protects a small machine, and both are settings.

### Consequences for T22-T25

The plan text of these tasks is not edited here; where it differs from a finding, this list wins.

- **T22, hook command** (`write_settings`, test `curl_path_is_absolute_system32`). T21 item 1 (`<SystemRoot>\System32\curl.exe`) and ARCHITECTURE §12.4 (`%SystemRoot%\System32\curl.exe`) name a form that Git Bash does not expand. `write_settings` takes `curl: &Path`: resolve SystemRoot in Rust and write the expanded path as `C:/Windows/System32/curl.exe`, or quoted with backslashes; never `%...%`, never unquoted backslashes (bash drops them; a bash rule, not run here). Give the `-H @<auth file>` path the same treatment. The test should also assert that the command holds no `%`.
- **T22, `map_hook`** (from the fixture). `PermissionRequest` has no `tool_use_id`, so `request_id` is the app's own. Only `idle_prompt` means WaitingInput; `permission_prompt` (payload 5) must not. `UserPromptSubmit` also carries a synthetic `<task-notification>` prompt when a background sub-agent ends (payload 20): no `UserMessage` row for it. `SubagentStop` also fires for agents that never had a `SubagentStart` and have `agent_type: ""` (payloads 18 and 22): `TaskFinished` only for an id seen at start. `Stop` can arrive while a background sub-agent still runs (payload 15: `background_tasks` is not empty, and a later notification prompt continues the work), so WaitingInput from it can be early. `permission_mode` says `default` for `manual`.
- **T23.** The end-of-wait rule (`PostToolUse`, `Stop` or 600 s) fits Yes in the terminal. Esc/No kills the hook and the tool never runs, so no `PostToolUse` follows and the app's pending permission, with its card, would stay until the next `Stop` or 600 s: also end the wait when the client disconnects (the hook process is gone). This record has the effect of the allow and deny replies, not their bytes: pin T23's bodies in the tests, and T27 item 3 re-checks them live.
- **T24, task delivery** ("Task delivery" bullet, ARCHITECTURE §12.4, test `task_is_pasted_not_passed_as_argument`). One write of paste plus `\r` is the plan's wording and submitted 1 of 5 times. Write the paste, then `\r` in a second write 300 ms or more later (5 of 5), and have the test pin the two writes and the gap.
- **T24, Codex ready** (the same bullet and §12.4 name the first `OSC 7501;state=idle`). It is not a ready signal. No proven rule exists yet: T24 must choose one and test it; this is open.
- **T24, Claude arguments.** A worker gets `--permission-mode manual` for Ask, always explicit and never bypass. The lead row of the plan table lists `--settings` and `--mcp-config` only: keep `--allowedTools mcp__ac_team` (`claude_lead_args`), or every team call opens a dialog in the user's terminal (payload 10).
- **T25, `parse_osc7501`.** The doc comment shows bare `state=working`, `state=done`, `state=idle`; real payloads are `state=<name>:app=codex`, `blocked` adds `:kind=permission`, and the exit sends a bare `state=clear`. Read the part before the first `:`, keep `kind`, and return `None` for `clear` and anything unknown. `7501;` strings end with ST (`ESC \`) while the titles around them end with BEL: end a payload at either, with reads cut anywhere (the tracker already treats both as OSC terminators for bells).
- **T25, `/notify`.** Two POSTs arrive per task (item 6). Take `last-assistant-message` only from the task's turn, not from the title thread. How to tell them apart is open (no real payload was kept): T27 item 4 is the first live check, and until then `notify_sets_last_message` can only use a hand-written payload.

Not measured here: the trust dialog and whether `SessionStart` waits for it (4); a Codex ready rule (5); the notify JSON's field names and the way to tell the title thread's POST apart (6); the bytes of the allow and deny replies, only their effect (1); `acceptEdits` and `plan` in the TUI (3); a wrong or missing bearer token on `/hook` and `/notify`; the memory of a working, not idle, agent (8).
