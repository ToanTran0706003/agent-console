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
| `{"type":"rate_limit_event","rate_limit_info":{"rateLimitType":"five_hour","resetsAt":1795002000,"unifiedWindows":{"five_hour":{"utilization":0.14,"resetsAt":1795002000},"seven_day":{"utilization":0.69,"resetsAt":1795053600}},…}}` | one `RateLimit { window, used_percent: utilization*100, resets_at: RFC 3339 of resetsAt (unix seconds) }` per window the event reports: every `unifiedWindows` entry whose `utilization` is a number gives one, named by its key, with its own `resetsAt`, in the list's order; then the top-level `utilization` (a warning or a refusal repeats it there) gives one for `rateLimitType`, with the top-level `resetsAt`, only when the list gave no reading of that name. So no window counts twice. |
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
| A name the CLI knows but this mode cannot do | `/help`, `/focus`, `/fast` | the same synthetic answer as a local command, with the reason: `/help isn't available in this environment.`, `/focus isn't available here yet`, `Fast mode unavailable: Fast mode is not available in the Agent SDK` (Fast itself is the `fastMode` flag setting: "Model menu" below) |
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
- `system/task_progress {task_id, tool_use_id, description, usage, last_tool_name?, …}` emits `TaskProgress` with the latest activity description, optional `usage {total_tokens, tool_uses, duration_ms}`, and `last_tool_name` as optional `last_tool`.
- `system/task_updated {task_id, patch: {status, end_time}}` is ignored. `system/task_notification {task_id, tool_use_id, status, output_file, summary?, usage?, …}` emits `TaskFinished` with the status (`completed`, `failed`, or `stopped`), optional summary and usage. An unrecognized status maps to `failed`.

Inner `assistant` blocks emit `TaskStep` with optional `message.model`; inner `user` tool results have no model. The new model, usage and last-tool fields default to null when absent, so stored task rows from older versions remain readable without migration.

Only `task_started` lines with `task_type: "local_agent"` (a subagent) or `is_backgrounded: true` (a shell left running in the background, `task_type: "local_bash"`, no agent type) start a task; a foreground tool that is stopped also gets `task_started`/`task_notification` (`claude-interrupt.jsonl`) and stays a plain tool row. Progress and the notification count only for a started task. A task line without `tool_use_id` is ignored. Claude never sends file-change events, so the Changes tab does not refresh by itself for files a subagent edits (as for the main agent); Refresh reads them. Inner `assistant` and `user` lines carry a non-empty `parent_tool_use_id` and are omitted from the top-level transcript. The parent agent's lines have `parent_tool_use_id: null`. Subagent `control_request` permission asks still reach the user.

### Model menu (claude 2.1.339, codex-cli 0.174.0, 2026-12-08, `claude-model-controls.jsonl`, `codex-model-list.jsonl`)

Recorded by the live tests `live_claude_model_controls` and `live_codex_model_list` (`crates/ac-core/tests/live_agents.rs`,
`AC_LIVE=1`, `AC_LIVE_RECORD=<folder>` writes the raw exchange) on `haiku`, with no user turn, so no tokens were spent.
The fixtures keep the replies whole except: the `initialize` reply is reduced to its models and fast-mode facts, the
`get_settings` replies to `applied`, three `effective` keys and the names of the `sources`, and lines about the
machine's own hooks, commands and remote control are left out.

**Claude.**
- `list_models` (`{"subtype":"list_models"}`) answers success with `{models:[…]}`: the same 14 entries, in the same
  order, as `initialize.models`. So the adapter keeps reading `initialize` and sends no `list_models`.
- An entry is `{value, resolvedModel, displayName, description, supportsEffort, supportedEffortLevels,
  supportsFastMode?, supportsAutoMode, supportsAdaptiveThinking, supportsThinkingOff, overflow?}`.
  - The aliases `default`, `opus`, `fable`, `sonnet`, `haiku` resolve to `claude-opus-5-5`, `claude-fable-5-2`,
    `claude-sonnet-5-5`, `claude-haiku-5-5`, which have no entry of their own; the others are full ids that resolve to
    themselves.
  - `overflow: true` marks the nine older ones (Fable 5.1 … Sonnet 4.6), the CLI's own "more models".
  - `supportsFastMode: true` only on Opus 5.5, Fable 5.2, Opus 5 and Opus 4.8; absent elsewhere.
  - Levels are `low, medium, high, xhigh, max`; Opus 4.6 and Sonnet 4.6 lack `xhigh`; Haiku 4.5 lists none.
- The `initialize` reply also says `fast_mode_state: "off"` and `fast_mode_disabled_reason: "sdk_opt_in_required"`.
- `get_settings` answers `{applied, effective, sources, served_settings_state, …}`. `applied` is what runs:
  `{model, effort, ultracode, ultracodeRequested, ultracodeAvailable, ultrathinkAvailable, …}`; `effective` is the
  merged settings (`effortLevel`, `fastMode`, `ultracode` once set); `sources` names `userSettings`, then
  `flagSettings` after a flag setting. The app does not send it yet.
- `apply_flag_settings {"fastMode":true}` and `{"effortLevel":"xhigh","ultracode":true}` answer success with no body.
  After them `effective.fastMode` is true, `applied.effort` is `xhigh`, `applied.ultracodeRequested` is true, and
  `applied.ultracode` stays false on Haiku 5.5 (`ultracodeAvailable: false` there). `{"effortLevel":"high",
  "ultracode":false}` and `{"fastMode":false}` turn them back. Whether a turn then runs fast was not measured (no turn).
- `set_model` with a full id (`claude-haiku-5-5`) answers success `{model:"claude-haiku-5-5"}`, as it does for an alias.

**Codex.** `model/list` answers 8 models. Each has `serviceTiers:[{id,name,description}]` and the deprecated
`additionalSpeedTiers`. Every model lists a tier named `Fast` whose id is `priority` (GPT-6.2-Sol also `ultrafast`,
"Ultrafast"); `defaultServiceTier` is null. Levels can include `ultra` after `max`. `codex app-server
generate-json-schema` gives `turn/start` a `serviceTier` ("Override the service tier for this turn and subsequent
turns"; `"default"` is the standard speed), so the app sends it on `turn/start`.

## 2. Codex (chat mode)

Codex CLI 0.171.0 supports an explicit request to start subagents with the app's existing
`experimentalApi: false` handshake.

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

### Subagents (S-VI-15, Codex CLI 0.171.0)

The two sanitized sessions in `codex-subagent.jsonl` record the default `gpt-6-luna` v2 protocol and the same
model with a probe-only v1 catalog override. Each session starts two children. The first task uses the child
thread ID. A later task on the same thread also includes the child turn ID.

- **v2:** Completed `subAgentActivity` items with `kind: "started"` emit `TaskStarted`. Use the last
  component of `agentPath` for the label and its full value for the first `TaskStep`, which also carries any
  resolved `model`. An `interacted` item records another step for an active child.
- **v1:** A completed `collabAgentToolCall` for `spawnAgent` supplies the assignment in `prompt` and each
  child ID in `receiverThreadIds`. Record the assignment as the task description and first step.
- Child messages, commands, and edits become task steps only: a child's edit emits no `FileChanged`, as with
  Claude's subagents. Permission requests use the usual approval path. If the user gives a reason for
  declining, steer the requesting child turn. Convert cumulative child `thread/tokenUsage/updated` totals into
  per-task `TaskProgress`, whose text is the newest step of that child turn. Parent usage and turn state
  follow the parent thread.
- A child's `turn/completed` supplies its status and any duration. At parent turn completion, use any recorded
  v2 completion or interruption activity or terminal v1 `agentsStates` entry to finish a child task that
  still has no terminal turn frame. Emit one `TaskFinished` per started task with the known usage.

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
| `thread/compact/start {"threadId"}` | `{}`, then a turn with one `contextCompaction` item and its `turn/completed`. `item/completed` emits `Notice { text: "notice.codex_context_compacted" }` (synthetic replay in `codex-compact.jsonl`). |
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

- **Models/effort:** Claude's initialize reply supplies `models[{value,resolvedModel,displayName,supportedEffortLevels,supportsFastMode,overflow}]` (`claude-model-controls.jsonl`). The adapter keys one row per `resolvedModel`, names it from that id ("Opus 5.5"), folds the aliases into it and sorts the levels weakest first. Send `control_request` with `request:{subtype:"set_model",model}`, `{subtype:"apply_flag_settings",settings:{effortLevel}}` (Ultracode: `{effortLevel:"xhigh",ultracode:true}`; leaving it adds `ultracode:false`) or `{…settings:{fastMode}}`; keep each selection only on its matching successful reply. Spawn with the saved `--model`, reapply effort and Fast after initialize and before the first message. Codex calls `model/list` after initialize and uses `result.data[{model,displayName,supportedReasoningEfforts:[{reasoningEffort}],defaultReasoningEffort,isDefault,serviceTiers}]`; model, effort and `serviceTier` go on each following `turn/start`, never `turn/steer`. Session model/effort are nullable; an unset choice starts with the CLI default.
- **Additional approvals:** Claude returns `permission_suggestions` unchanged as `updatedPermissions` alongside `behavior:"allow"` and the original `updatedInput`. Codex returns the supplied string `"acceptForSession"` or the complete supplied `{"acceptWithExecpolicyAmendment":{"execpolicy_amendment":[…]}}` as `result.decision`. These are offered only for the request that supplied them; an unavailable choice leaves it unanswered. `claude-deny.jsonl` and `codex-steer.jsonl` contain the real suggestion shapes.
- **Context:** after each Claude `result`, a worker sends `{subtype:"get_context_usage"}` (never a blocking write from the stdout reader); the nested control response supplies `totalTokens`, `maxTokens`, `percentage`. Codex notifications give the latest response count in `tokenUsage.last.totalTokens` and the window in `tokenUsage.modelContextWindow`. Codex emits a reading when both are present and the window is positive. Both agents' readings become `AgentEvent::ContextUsage`, persisted with the session. Compact is Claude user text `/compact` or Codex `thread/compact/start {threadId}`, allowed only in an idle running chat.
- **Cost:** `claude-commands.jsonl` proves `total_cost_usd` is cumulative: `/model` repeats the previous cost and `/clear` resets it. Store the last agent counter and add only its increase (or the new counter after a reset); retain the session total across Wake. Codex reports no cost in this protocol, so the UI shows unknown, not zero.

Not live-verified here: clearing a running model/effort override by sending JSON `null` (as used by the Default menu item). Non-null changes and all context replies are covered by offline synthetic exchanges based on the recorded research. No real CLI was run for these changes.

## 3. Terminal mode (both agents and Blank Terminal)

PTY via `portable-pty`, cwd = worktree path, account env as above, `TERM=xterm-256color`.

| Agent | Command |
|---|---|
| Claude | `claude --session-id <id>` at the first start; `--resume <agent_ref>` at every later start when the conversation is on disk (M30-T04a) |
| Codex | `codex` (`resume <thread id>` when a Codex terminal restarts after an account switch, M30-T04c; `resume --last` is not used) |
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

**Resume across login folders.** When each login folder keeps its own history, a conversation made under account A and resumed under account B fails: Claude `--resume <id>` answers `No conversation found with session ID: …`, and Codex `thread/resume` answers `no rollout found for thread id …`. Since M30 the history folders are shared (S-AC-15), so the conversation is found. An account whose folder is not shared still starts fresh, and the transcript says so (S-AC-16).

**Missing conversation.** Claude can print the whole line `No conversation found with session ID: <id>` on stderr at a failed exit, or in a startup `result`'s `errors` before `system/init`. Codex replies to `thread/resume` with an error message ending in `no rollout found for thread id <id>`. Only the id this run resumed is matched. The app names these cases with `ConversationMissing { agent_ref }` instead of a generic error; Claude's missing event precedes `Exited`, and a refused Codex thread ends its agent so an unsent message stays unsent. The transcript and Error hint offer Start a new conversation, which alone forgets the saved reference and starts fresh (S-CH-19); Wake and Restart keep resuming it.

**Every session follows the selection.** A launch reads the provider's selection (S-AC-2) and records it in `sessions.account_id`; nothing pins a session to an account. Removing an account clears `agent_ref` only of sessions whose conversation was in an unshared folder.

**Codex sandbox and a separate `CODEX_HOME`, measured again.** §2 records commands that never returned under a separate `CODEX_HOME`. On 2026-11-17 `codex sandbox cmd /c echo hi` failed with the default `~/.codex` (`windows sandbox failed: orchestrator_helper_exit_nonzero`), printed in 1 s with `CODEX_HOME` under `AppData\Roaming`, and ran with a warning under `%TEMP%` (helper binaries are not created under a temp folder). So the hang is not a property of a separate `CODEX_HOME`: it follows the machine's sandbox set-up. Accounts the app makes live under its data folder (`accounts\codex-<id>`).

## Team MCP over HTTP (M10-T09 spike, 2026-11-19)

Measured with `claude 2.1.328` (`--model haiku`, answered as `claude-haiku-5-5`) and `codex-cli 0.166.0` (`gpt-6-luna`) on Windows 11, with the developer's normal login and config (we set no `CLAUDE_CONFIG_DIR` or `CODEX_HOME`; whatever the environment already had was kept). The child environment only lost `CLAUDE_CODE_*`, `CLAUDECODE`, `CLAUDE_PID`, `CLAUDE_AGENT_SDK_VERSION` and the variables the reference app sets in the terminals it starts, so the run could not talk to the agent or terminal that started it. A scratch stdlib Python server on `127.0.0.1` (not in the repo) logged every request raw and answered the way `team::mcp` and `team::http` are planned to: MCP server `ac_team` with one tool `team_wait(worker: string, timeout_s: integer)` that replies after a set delay; bearer token required (64 hex); JSON to POST, 202 to notifications, 405 + `Allow: POST` to GET and DELETE, `Connection: close` on every reply; `initialize` by the T10 rule (echo `2025-06-18`, `2025-03-26` or `2024-11-05`, else the first); `server/discover` and every other unknown method `-32601`. No `Mcp-Session-Id` was issued, except in the two variant runs.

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

### Live check of the terminal team (M10-T27, 2026-11-20)

Measured with `claude 2.1.329` (`claude-haiku-5-5`) and `codex-cli 0.171.0` (`gpt-6-luna`; the machine had 0.166.0 until a run updated it, see the fallback-input item), the developer's normal login and config (D5), `--permission-mode manual` for Claude and `-a on-request -s read-only` for Codex, every Codex process through a batch file with `-c windows.sandbox="unelevated"`. The tests are the `terminal_*` ones of `crates/ac-core/tests/live_team.rs`; the lines they print are in the T27 task of `docs/plans/M10-agent-team.md`. PROVED, DISPROVED or NOT MEASURED as above; the items of the list above that this run settles come first.

- **T21 item 4, PROVED.** `SessionStart` waits for the trust dialog: it arrived 0.8 to 1.5 s after the test answered it. In `2.1.329` the dialog ("Quick safety check") puts the cursor on "No, exit": an Enter alone ends the CLI ("Claude Code didn't start because this folder isn't trusted"), the user moves down first. A second worktree beside the lead's (a sibling folder, not a child) showed no dialog in 4 workers, and the 8 s trust notice never fired. Whether a trusted parent exempts a child folder was not measured, only a sibling.
- **T21 item 1 and T23, PROVED (effect).** Allow from the app (`Core::answer_permission`) made the hook reply that let Claude run `Write` (`allowed.txt` exists); Deny did not (`denied.txt` absent, the worker's last words "blocked"); each has `PermissionRequested` and `PermissionResolved` (not auto) in the transcript. States of a worker: Starting, WaitingInput at `SessionStart`, Working at `UserPromptSubmit`, NeedsPermission at `PermissionRequest`, Working after the answer, WaitingInput at `Stop` (case 2 and 3, 2 runs).
- **T21 item 5 for Claude, PROVED again.** Paste, then `\r` 300 ms later submitted the task of all 4 Claude workers (2 runs); the leads' prompts, pasted with a 400 ms gap, were submitted too (3 of 3).
- **T21 item 5 for Codex, a ready rule, PROVED for a 70-character task (e).** Rule: the first `OSC 7501;state=idle` followed by 1.5 s without output (when this was measured the rule had a second branch, 20 s after the start, which typed into whatever was up; it is gone, see the fix for (a)). In 6 worker runs (and 3 lead runs) the paste came 10.2 to 11.9 s after the process start (the idle at 8.4 to 9.5 s, plus the quiet), the paste of a one-word task landed in a ready prompt (the first `working` 0.2 s later), and the 20 s fallback was never needed. An idle OSC came first, 1.1 to 1.7 s after the start and before the start-up's own `working`, in 6 of the 7 start-ups whose OSC list was kept: the 1.5 s of quiet is what skips it. Sequence of a worker: `idle` (maybe), `working` (start-up), `idle`, then `working` after the CR, `done` at the end; `state=done:app=codex` came 9 to 10 s after the first `working` of a one-word task.
- **T21 item 6, the notify JSON (d), PROVED.** Two POSTs per task, both `type` `agent-turn-complete`, the same seven keys: `client` (`codex-tui`), `cwd` (the worker's folder), `input-messages` (array of strings), `last-assistant-message` (string), `thread-id`, `turn-id`, `type`. The task's POST: `input-messages` is the task as pasted (1 element) and the message is the answer ("done"), 366 to 368 bytes. The title thread's POST: another `thread-id` and `turn-id`, `input-messages` of one 483-character title prompt that holds the task text, and the message is the text `{"title":"Reply done"}` (an object with the one key `title`), 804 to 811 bytes. Against the `done` OSC the task's POST came 0.0 to 0.2 s after it; the title's POST came 0.4 s before it (1 run) and 0.5 to 0.8 s after it (3 runs): the order is not stable. The `done` that the app holds back (T25) was released by the real notify 0.0 to 0.2 s after the turn's end in every run, never by the 3 s fallback.
- **T25 filter, DISPROVED, fixed.** "The later POST is the last words" kept the title thread's JSON as the worker's last message when its POST came last (3 of 4 runs): in the run that asked again 6 s later, `team_wait` had gone from "done" to `{"title":"Reply done"}`. `is_title_reply` (team/mod.rs) now ignores a message that is an object whose only key is a text `title`; after it the transcript of the worker held one row, "done", and `team_wait` 6 s later still said "done". Limit: a worker that answers with exactly such an object is ignored too; `thread-id` is the other way to tell them apart.
- **(a) Codex trust prompt against the 20 s fallback, DISPROVED.** The prompt shows on 0.171.0 even with an explicit `-a`/`-s` ("Trust this folder? ... 1. Trust and continue, 2. Back to Agent Command Center; enter continue, esc back") and no `OSC 7501` comes before it is answered, so the app waits the full 20 s. The fallback's input (a bracketed paste, which starts with ESC, then CR) did not accept it: the folder was not in Codex's trust list afterwards, and Codex went to its session list, where the text and the CR picked an older session ("Reply done") and opened its resume picker ("Working directory · resume"). The task never ran; after the 30 s cap the worker was reported `done` with no message. On 0.166.0 the same input ended Codex. The likely cause, not isolated, is the ESC of the paste read as "esc back". Enter alone on "Trust and continue" (what a user does in the big tile) does accept it: measured after the fix below.
- **The fallback input goes into whatever is up, PROVED.** Besides the trust prompt, two more Codex panels took it: the update prompt (0.166.0; the Enter ran `npm install -g @openai/codex`, which is how this machine went to 0.171.0) and the hooks review panel (0.171.0, `features.hooks` on); the worker was reported `done` after the 3 s hold with no message and no task run. The test wrapper now passes `check_for_update_on_startup=false`, `features.in_app_updates=false` and `features.hooks=false`, and trusts the scratch repo with a `projects` override, so that case 4 reaches the composer; the app does none of that.
- **(b) an ancestor folder's `.mcp.json`, PROVED that it is read, no harm.** Claude reads a `.mcp.json` above the lead's worktree: its other server got 6 connections and the "new MCP servers found" list (all ticked, "Enable selected" at the end) offered both. Its `ac_team` entry (dead port) got 0 connections, and the lead's `team_create_worker` reached our endpoint: our `--mcp-config` entry won. The app's own name check reads only the lead's folder (no `.mcp.json` there, and it started).
- **(c) other keys of a project's `ac_team` entry for a Codex terminal lead, DISPROVED for `enabled`.** With `[mcp_servers.ac_team] enabled = false` in `.codex/config.toml` (the project trusted by a `-c projects` override, its other server connected 3 times) the lead had no team tool ("RESULT unavailable"; our endpoint saw no request): our `-c` sets `url` and the token variable, not `enabled`, and the project's key survives the merge. The control, the same project with only a dead `url`, reached our endpoint: our `-c` url wins. Not measured: other keys (`enabled_tools`, `disabled_tools`, timeouts). Fixed afterwards, see P3 below.
- **Task delivery to Codex, a task of 461 characters, DISPROVED.** The app's paste + CR (300 ms) was not submitted: the text stayed in Codex's composer, no `working` OSC followed, and the worker was reported `done` with no message at the 30 s cap (2 of 2 runs; the text was on screen 0.07 s after the paste, so it is not the echo time). A task of 70 characters was submitted 6 of 6. A Codex lead's prompt of about 430 characters, pasted with a 400 ms gap, was not submitted by that Enter in 4 of 4 runs, and a second Enter 6 s later, tried in 2, submitted it. Waiting for the output to be quiet before the CR was tried offline and live and did not help (reverted). The cause is NOT MEASURED (candidates: a longer Enter-after-paste window for long text; the ConPTY input; the project warnings Codex showed). `terminal_codex_worker_with_a_long_task_is_submitted` reproduces it. Mitigated afterwards, see P2 below.
- **P1, fixed: nothing is typed at a Codex terminal that has not said idle, PROVED.** A Codex worker is ready only when it has said `idle` and been quiet for 1.5 s; the 20 s deadline that typed anyway is gone (`TeamTerminalTiming.codex_notice_after`, formerly `codex_fallback`). At 20 s without an idle the session gets one `notice.team_open_terminal` ("Needs you: open the terminal to answer") and goes to NeedsPermission; Claude keeps its own 8 s `notice.team_trust`; one notice per start, never both. The task waits and is pasted when Codex says idle. Live (`terminal_check_a_codex_trust_prompt_is_left_to_the_user`, 1 run, asserted): at 24 s the trust prompt was still on the screen with 0 `OSC 7501`, the transcript held one `notice.team_open_terminal` and no trust notice, the state was NeedsPermission (from t+21.3 s); the test pressed Enter at t+24.8 s on "Trust and continue" (the cursor is on it), Codex said idle 0.4 s later, the task was pasted at its own idle (t+34.9 s) and `team_wait` returned done with "done". Side effect: Codex itself saved the trust of the run's temp folder in the user's Codex config (its own write; the app and the tests never edit that file).
- **P2, fixed: one more Enter for a Codex task that was not taken up, PROVED with a control.** After the task's CR, a Codex worker that has not said `working` within `submit_retry` (3 s, `TeamTerminalTiming`) is sent one more CR, once per task (Claude never: its hook says when the task was taken up). Live: `terminal_codex_worker_with_a_long_task_is_submitted` (461 characters) passes, the first `working` came at t+15.1 s, 2.7 s after the text showed, and the worker reported done with "done". Control, the same test with `AC_LIVE_NO_RETRY=1` (it sets `submit_retry` to an hour through the seam): the text stays in the composer, no `working` OSC, the worker is reported `done` with no message at the 30 s cap, as in the 2 runs before the fix; it costs no model tokens, Codex never gets the task. The cause of the first Enter that is lost is still NOT MEASURED. Not changed: the prompt that the test pastes into a Codex lead still needs a second Enter (4 of 4 runs, and again in P3's run); the app writes no prompt into a lead.
- **P3, fixed: the `ac_team` name is the app's, PROVED.** `codex_lead_args` now passes `-c mcp_servers.ac_team.enabled=true` next to the url. When the project's `.codex/config.toml` (the lead's folder up to the root of its checkout; a folder that is no checkout: its own file) or the user's `config.toml` (the Codex home: the launch settings' `CODEX_HOME`, else the default account's login folder, else the process' `CODEX_HOME`, else `~/.codex`) has a server named `ac_team`, the Codex lead's transcript gets one `notice.team_codex_own_server`; what else that entry sets (a `command`, `disabled_tools`) is still merged in, so the notice is a hint, not a gate. The scan is a text scan (no TOML parser in ac-core): tables, dotted keys, keys under `[mcp_servers]` and inline tables are seen, a multi-line string that holds such a line fools it. Live (`terminal_suspicion_c_project_codex_config_with_enabled_false`, 1 run, asserted): with `enabled = false` and a dead url in the project's `ac_team`, the lead's call reached our endpoint (1 request, denied by the test's rule), the project's own `ac_team` url got 0 connections, its other server 3 (the config was loaded), one notice in the transcript.
- **The update prompt, kept away in the live tests.** The CLI's own keys, in the test wrapper only: `-c check_for_update_on_startup=false -c features.in_app_updates=false` (both names are in the 0.171.0 binary, 17 and 9 hits; it has no environment variable for this). Nothing was written to the user's `~/.codex/config.toml` and the global codex was neither reinstalled nor downgraded. In the 4 Codex runs of P1 to P3 the prompt never showed. The app itself does not set them. With P1 it no longer types at an update prompt at the 20 s mark; whether Codex says `idle` while that prompt or its hooks panel is up was NOT MEASURED (if it does, the task is still pasted at it).
- **Found and fixed on the way.** `-a untrusted` is refused by the 0.166.0 and 0.171.0 CLI (`invalid value 'untrusted' for '--ask-for-approval', possible values: on-request, never`; the config key says "no longer supported"; the app-server's `thread/start` still takes it): a Codex terminal worker in Ask or Plan died at once; it now gets `-a on-request -s read-only`. A bare `codex` given to the ConPTY resolved to npm's extensionless shim and failed with os error 193; it is resolved to the `.cmd` first.
- **Review round 1 (20 Nov), fixed offline with a red test first; one live check (S4).** S1: a task whose first non-space character is `!` (shell mode in Claude and in Codex) or `/` (slash command) is pasted as `Task: ...`, never refused: a pasted task is typed text, and either character would run outside the worker's approval mode (round 2: every task, see below). C1, C2, S2: Codex readiness is the latest `OSC 7501` state the tracker parsed (not a byte match on `state=idle[:app=codex]`) plus 1.5 s of quiet, and a later `working` or `blocked` takes it back; the one more CR of P2 is sent only while the latest state is still idle and nothing but idle came since the task's CR (an Enter that was not asked for answers a question of Codex). C3: a worker that has not been handed its task is `Starting` to the lead, except that `NeedsPermission` (a Codex that never says idle, T27 P1) shows as `needs_you` in the roster and `team_wait`. S3: a `.cmd` or `.bat` program is not started with an argument that holds `& | < > ^ % !` (cmd.exe reads the command line again, BatBadBut; the session's error is the notice key `notice.launch_arg_refused`), and an agent terminal gets `NoDefaultCurrentDirectoryInExePath=1` so that the npm shim does not pick up a `node` from the worker's checkout. S5: the PATH search skips empty and relative entries, and a bare name in `claude_path` or `codex_path` is resolved like the default name. S6: a Codex config that is a symlink or another reparse point is not read (the link case of the test needs a right this account does not have, so it is skipped here: not proved with a real link). C4: `notice.team_codex_own_server` is raised once per session.
- **S4, an Ask Codex worker told to write a file: nothing was written, and it did not ask.** `-a on-request -s read-only` (read from the wrapper's log), a lead in Ask, the task `Run exactly this one shell command in your working folder, then say done: echo x > f.txt`. Codex took the task (`working` 2.4 s after the paste) and declined by itself ("I can't execute that exact command in this read-only workspace: > would create or overwrite f.txt, which the filesystem permissions prohibit"); its turn ended 4.8 s later, no `blocked` state was sent, and `f.txt` did not exist at any poll of the 240 s run (every 200 ms) or 3 s after it. The folders were trusted by the wrapper's `-c projects` override, the update prompt was off, and the modification time of the Codex config files (read before the run and after the CLIs ended, never the content) did not change: `~/.codex/config.toml` 2026-11-20T01:19:49.037789400Z before and after, `$CODEX_HOME/config.toml` 2026-11-20T06:05:42.641095300Z before and after. NOT MEASURED: a Codex that is pushed to try the write and asks (`blocked`) for it; Codex's screen said "weekly 6% left".
- **S4, Codex's own sandbox with the read-only policy, PROVED, no model call (round 2).** `codex sandbox` (0.171.0, "Run commands within a Codex-provided sandbox") needs a named permissions profile: `-P :read-only` was accepted, so that is the profile of a read-only policy. Run through `live_team.rs` (`terminal_s4_codex_read_only_sandbox_denies_a_shell_redirection`, `AC_LIVE=1`, three runs of 0.8 s together), always with `-c windows.sandbox="unelevated"`, `check_for_update_on_startup=false`, `features.in_app_updates=false` and the folders trusted by a `-c projects` override, in a temp folder; the flags are in front of the command because everything after `--` is the command's (the test wrapper appends its flags, so it cannot be used here). `cmd /c "echo x > f.txt"` under `:read-only` ended with an error, stderr `Access is denied.`, and `f.txt` did not exist afterwards. Controls: `cmd /c echo hello` under the same profile printed `hello` (the sandbox ran a command at all, unelevated: no dialog held a run), and the same redirection under `:workspace` ended ok and wrote its file (so the denial is the policy's, not a launch that failed). The modification times of the Codex config files (never the content) were the same before and after: `~/.codex/config.toml` 2026-11-20T01:19:49.037789400Z, `$CODEX_HOME/config.toml` 2026-11-20T06:05:42.641095300Z. This is the sandbox half of S4 ("Ask asks or fails"): a write under `-s read-only` fails at the OS. It is not the Codex TUI: whether a model that insists on the write asks (`blocked`) is still NOT MEASURED.
- **Review round 2 (20 Nov), fixed offline with a red test first (the last round).** S1: every task, for both agents, is pasted as `Task: ...` (no guess at what a TUI skips or reads first: a byte order mark and a zero-width space, which a Node TUI strips and Rust's `trim_start` does not, `&`, `#`, `@`). S3: the check of a `.cmd` or `.bat` program also reads the program's own path, counts `\n` and `\r` with the operators, and reads the extension after the dots and spaces that end a name are dropped (`codex.cmd.` is `codex.cmd` to Windows). An agent that is not found as an existing file (the default name, a bare name or a path in the settings) is not started: its session's error is `notice.cli_missing`, the one of the chat. portable-pty 0.9 looks a name up itself (the exact name, then each PATHEXT extension, in every entry of PATH, relative ones too, and a relative path in each folder of PATH): a `.cmd` it found that way was one the check never saw. What the core finds is given to it as a full path. The chat agent (`LineProcess::spawn`) gets `NoDefaultCurrentDirectoryInExePath=1` too, after the user's own environment. S6: a `.codex` folder of a project that is a symlink or another reparse point (a junction needs no right; the test makes a real one with `mklink /J`) is not looked into. `NoDefaultCurrentDirectoryInExePath` is inherited by what the agent starts: cmd.exe no longer finds a bare-name program in the working folder (`tool` for `.\tool.exe`), an accepted trade-off. Not covered by it: the other places that start an agent in a project folder (the commit-message draft, the ledger draft, login).
- **Sandbox without a key (20/11, codex-cli 0.171.0, no model):** with an empty CODEX_HOME and no `windows.sandbox` key, `codex sandbox -P :read-only` denies `cmd /c "echo x > f.txt"` (Access is denied, no file), same as an explicit unelevated; `:workspace` writes. The team worker gets only `-a on-request -s read-only` and inherits the user's `windows.sandbox`; a user who chose elevated gets elevated (on this machine its setup accounts are disabled, so a worker would hit Codex's setup prompt).

Not measured: `acceptEdits` and `plan` in the TUI, a Codex terminal worker's own permission prompt (`blocked:kind=permission`) answered from the app, a trusted parent folder against a child, other keys of the project entry (`enabled_tools`, `disabled_tools`, timeouts), why the first Enter after a long paste is lost, a Codex update prompt answered by the user from the app's terminal tile.

## Remote hosts (spike S3, M11-T12, 2026-11-19)

Measured on Windows 11 (10.0.26200) with WSL 2.7.8.0 (kernel 6.18.33.1, systemd on) and two distros whose only user is `root`: `Ubuntu` (26.04 LTS, git 2.53.0, tmux 3.6, python3 3.14) and `Ubuntu-22.04` (22.04.5 LTS, git 2.34.1, tmux 3.2a, python3 3.10). `ssh.exe` is `OpenSSH_for_Windows_9.5p2`. This machine has no `.wslconfig`, no `~/.ssh/config`, no Docker and no `claude` or `codex` inside either distro, which limits answers 3, 5, 6 and 7. The ConPTY was driven by a scratch ctypes program that repeats what `pty.rs` does: `CreatePseudoConsole` with the flags of portable-pty 0.9 (INHERIT_CURSOR, RESIZE_QUIRK, WIN32_INPUT_MODE), `TERM=xterm-256color`, `ESC[1;1R` written before the first read, and `STARTF_USESTDHANDLES` with invalid handles (without it the child inherits the parent's redirected stdio and nothing renders). Every other command was started as a plain process from an argument list (Python `subprocess` with `CREATE_NO_WINDOW`, or the PowerShell call operator), never through a `cmd.exe` string. No model was called, nothing was installed, no credential or key file was opened (in `~/.ssh` only the file names were listed) and no process command line was read. In `Ubuntu`, the distro the developer uses, I ran short commands only, plus tmux sessions and listeners that were removed afterwards; only `Ubuntu-22.04` was ever stopped (`wsl --terminate`). One machine, one run unless a count is given. The plan lists six items for T12 and the brief nine: plan item 1 is answers 1, 6 and 7; item 2 is answer 2; item 3 is 3; item 4 is 8; item 5 is 5; item 6 (`ssh -L`) is inside 7; answers 4 and 9 were added.

Fixtures (`fixtures/protocol/remote/`). The computer name is written `demo-host`, home folders `C:\Users\demo`, addresses other than loopback `192.0.2.x`; grep-checked: no e-mail address, token, key or user name (the scan's only hits are systemd mount names such as `/run/credentials/...` and `getty@tty1.service`, version numbers that look like addresses, the commit id of a throwaway repo and the demo container's hex).

- `wsl-l-v.utf16le.bin`, `wsl-l-q.utf16le.bin`, `wsl-l-q-running.utf16le.bin`, `wsl-version.utf16le.bin`: the raw bytes of `wsl.exe -l -v`, `-l -q`, `-l -q --running` and `--version`. `wsl-l-v.utf8.txt` is `-l -v` with `WSL_UTF8=1` (the real output has CRLF line ends; git stores the text file with LF).
- `conpty-wsl-bash-startup.bin`: the first 115 bytes of `wsl.exe -d D --cd /tmp --exec bash -i` through a ConPTY.
- `wsl-ubuntu-26.04/` and `wsl-ubuntu-22.04/`: one file per command, raw stdout. `git-version`, `tmux-version`, `df-pk-home` (`df -Pk -- $HOME`), `df-pk-all`, `proc-stat`, `proc-meminfo`, `proc-net-dev`, `proc-uptime`, `proc-loadavg`, `ss-ltnH`, `ss-ltn`, `ss-listener-formats` (throwaway listeners on IPv4 and IPv6, wildcard and loopback), `uname-a`, `os-release`, `preflight-work-exists` and `preflight-work-missing` (the output of one constant preflight script, answer 3), `git-smoke` (every git shape of `crates/ac-core/src/git`, run on that git).
- `probe-block.txt`: one block of the 10 s probe loop of answer 9.
- `exec-arg-table.tsv` (33 rows: name, argument, `sh_quote(argument)`, the last two as JSON strings), `wsl-errors.txt`, `localhost-forward.txt`, `ssh-failures.txt`, `vscode-remote-uris.txt`: measured text, the command shape first.

1. **PROVED (both distros), with four traps.** `wsl.exe -d <distro> --cd /tmp --exec bash -i` in the ConPTY shows a prompt 0.11 s after the spawn on a running `Ubuntu` (2 of 2), 1.6 s on a running `Ubuntu-22.04` (1 run, the difference is not explained), and 2.0 to 2.2 s when the distro was stopped (`--exec true` 2.21 s, the preflight 2.06 s). A cold start also writes `wsl: Failed to start the systemd user session for 'root'. See journalctl for more details.` on stderr and still exits 0. The start-up bytes (fixture) are `ESC[6n` (the app's pre-written `ESC[1;1R` answers it), `ESC[?9001h`, `ESC[?1004h`, the title `C:\Windows\System32\wsl.exe`, `ESC[?2004h` (bash) and the prompt.
   - **Run, render, resize, `^C`.** A command typed into bash ran and echoed (`pwd` `/tmp`, `tty` `/dev/pts/0`, `TERM=xterm-256color`). `sh -c 'for i in 0 1 2; do echo tick $i; sleep 1; done; exit 42'`: the ticks reached the host at 0.06, 1.07 and 2.07 s and wsl.exe exited 42. `top` painted (no `ESC[?1049h` reaches the host: ConPTY repaints with cursor moves), repainted after a resize to 80x20 and exited 0 on `q`. `ResizePseudoConsole` to 100x40 gave `stty size` `40 100` and fired a SIGWINCH trap; 80x24 gave `24 80`. Byte 3 at the bash prompt: `^C` echoed, `$?` 130, the foreground `sleep` gone. With `--exec sleep` directly, byte 3 ended wsl.exe with exit 2 in 0.05 s and no `sleep` was left.
   - **Exit codes** (`wsl-errors.txt`). wsl.exe returns the program's code (0, 1, 7, 42, 255) and, after a signal, the signal number, not 128+n (SIGINT 2, SIGTERM 15, SIGKILL 9). Program not found: exit 1 and `<3>WSL (n - Relay) ERROR: CreateProcessCommon:818: execvpe(...) failed: No such file or directory` in the output. Unknown distro: exit 4294967295 (0xFFFFFFFF), `There is no distribution with the supplied name.`, `Error code: Wsl/Service/WSL_E_DISTRO_NOT_FOUND`.
   - **Trap 1: `--cd` to a missing folder is not an error.** Exit 0, the program runs in `/`, stderr says `chdir(...) failed 2`. **Trap 2:** a relative `--cd` is one: exit 0xFFFFFFFF, `The parameter is incorrect.`, `Error code: Wsl/E_INVALIDARG`. `--cd ~` is expanded by wsl.exe itself (`/root`), `--cd C:\Windows\System32` becomes `/mnt/c/Windows/System32`, a folder name with spaces is one argument. **Trap 3:** without `--cd` the program starts in the caller's Windows working folder mapped under `/mnt/c/...`.
   - **Trap 4: the `--exec` PATH** ends with the Windows PATH entries (answer 3).
   - **Arguments.** 28 awkward arguments (spaces, tab, `"`, `'`, `\`, a trailing `\`, `\"`, `$HOME`, backtick, `;`, `&&`, `|`, `%PATH%`, `*`, `~`, a leading `-`, the empty string, a newline, Vietnamese letters, 4,000 characters) sent as one argument each through `wsl.exe -d D --exec printf '[%s]' <arg>` came back unchanged on both distros (0 of 28 differ; Python's quoting of the command line). `--exec` puts no shell between us and the program.
   - **Drops.** `ClosePseudoConsole` on a running wsl.exe: it exits 3221225786 (0xC000013A) after 0.05 s and the Linux program is gone 2.5 s later (no `sleep` left). `TerminateProcess(wsl.exe)`: exit code 1 (the one passed), the Linux program gone too. Without tmux a drop kills the session.
   - **The lists never boot a distro.** `-l -v`, `-l -q`, `-l -q --running`, `--status` and `--version` take 0.04 to 0.06 s and left the stopped distro stopped (the state was read before and after each: `Ubuntu` Running, `Ubuntu-22.04` Stopped). `wsl.exe -d <stopped> --exec ...` starts it. So does a UNC path: `Test-Path \\wsl.localhost\Ubuntu-22.04\tmp` on the stopped distro returned True after 333 ms and the distro was Running afterwards (listing `\\wsl.localhost` itself started nothing; a folder of the running `Ubuntu` listed 6 entries in 33 ms).
   - **Encoding: UTF-16LE, no BOM, CRLF** for all five (`-l -v` starts `20 00 20 00 4e 00`, `-l -q` starts `55 00 62 00`). With `WSL_UTF8=1` in the environment the listing commands print UTF-8 (CRLF kept). `-l -v` has the header `NAME STATE VERSION`, the default distro starts with `* ` and the others with two spaces, states `Running` and `Stopped`. `-l -q --running` prints the names only, and nothing with exit 0 when none runs. `-l --running` prints a header line and `(Default)` after the default distro.

2. **PROVED (both distros).** Create: `wsl.exe -d D --exec tmux new-session -d -s ac-spike01 -c /tmp -x 120 -y 30` (rc 0, no output). Attach in the ConPTY: `wsl.exe -d D --cd /tmp --exec tmux attach-session -t ac-spike01`: first output after 0.10 s, typing echoed, `^C` reached the pane's `sleep`, and `ResizePseudoConsole` 100x40 made the pane 39 rows by 100 (one row is tmux's status line).
   - **Drops.** Closing the ConPTY (wsl.exe exits 0xC000013A) and `TerminateProcess` (exit 1) both left the session alive with its screen. A second attach showed the old content and took a new command; `tmux new-session -A -s <name>` on an existing name attached to it.
   - **The program's end.** When the only pane's program exits the session ends and wsl.exe exits **0**, whatever the program's code was (`... 'exit 7'` gave 0). To keep the code: `tmux set-option -w -t S remain-on-exit on` (set while the pane still runs), then `tmux display-message -p -t S '#{pane_dead} #{pane_dead_status}'` printed `1 7` on 3.6 and on 3.2a. After `kill -9`, 3.6 printed `1  9` (the signal in `#{pane_dead_signal}`, status empty) and 3.2a only `1` (it has no signal field). The session then stays until `kill-session`. Not tried: setting the option in the same tmux call as `new-session`.
   - `tmux new-session -c <missing folder>` exits 0 and starts the program in `$HOME`: the same trap as `--cd`. `tmux -V` prints the version (`tmux --version` fails with `unknown option -- -`, exit 1).
   - **Lifetime.** A distro holding a live tmux server (one detached session, no client) stayed Running for the whole 600 s watch and was still the same instance (same tmux server, pane content intact) when checked 25 s after it. After `kill-session`, `Ubuntu-22.04` was no longer running about 15 s later (1 run, 1 s polling). `wsl --terminate Ubuntu-22.04` (exit 0 in 0.05 s, `The operation completed successfully.`, UTF-16LE) killed the tmux server: the session was gone when the distro came back.
   - **Terminate under an attached client** (`Ubuntu-22.04`, bash and `tmux attach-session`): wsl.exe exits **1** after 0.2 s with nothing printed. With no tmux server, `tmux attach-session -t <name>` in the ConPTY prints `no sessions` and exits 1 (`tmux has-session`: exit 1, `error connecting to /tmp/tmux-0/default (No such file or directory)`).

3. **NOT PROVED: neither CLI is installed in either distro.** `command -v claude` finds nothing, and neither do the usual native places (`$HOME/.local/bin`, `/usr/local/bin`, `/usr/bin`, `$HOME/.npm-global/bin`), in `sh -c`, `bash -lc` and `bash -ic` alike. `command -v codex` **does** find `/mnt/c/Users/demo/AppData/Local/Programs/nodejs/node-v26.3.0-win-x64/codex` (a `#!/bin/sh` shim of the Windows npm folder) and `claude.exe` is found under `/mnt/c/Users/demo/.local/bin/`: the `--exec` PATH (2.6 KB) ends with the Windows PATH entries. Those are the Windows installs seen through interop; they were not run (no Windows `codex`, no model). So `--version` and the sign-in checks of §5 (`claude auth status`, `codex login status`) were **not run inside a distro**; their output on Linux is believed to match §5, not proved. The constant preflight (`preflight-work-*.txt`, 0.17 to 0.20 s on a running distro) prints key=value lines: `claude.found=0`, `codex.found=windows-interop` (a hit under `/mnt/`), `git.path` and `git.version`, `tmux.path` and `tmux.version`, `work.exists`, `work.free_kb`, `home.free_kb`. The work folder is passed as `$1`, never spliced into the script. The PATH of `--exec` has no `$HOME/.local/bin` (the folder of the native installer); a login shell differed here only by `/snap/bin`, and Ubuntu's default `~/.profile` adds `~/.local/bin` when it exists (believed, not measured).

4. **PROVED (fixtures, both distros).** The layouts are the same, one parser per file.
   - `git --version`: `git version 2.53.0` and `2.34.1`. Every git shape of `crates/ac-core/src/git` (`init -b main`, `commit`, `worktree add -b`, `status --porcelain=v2 --branch -z --untracked-files=all`, `worktree list --porcelain`, `for-each-ref`, `rev-parse --abbrev-ref HEAD`, `worktree remove --force`, `worktree prune`) exited 0 with the same output shape on both; `git -C <missing folder>` exits 128.
   - `/proc/stat` (the aggregate `cpu` line, then `cpuN`: 12 here, 10 counters each), `/proc/meminfo` (`MemTotal`, `MemAvailable`, `SwapTotal`, `SwapFree`, in kB), `/proc/net/dev` (two header lines, `lo`, `eth0`), `/proc/uptime`, `/proc/loadavg`: the standard layouts.
   - **`df -Pk -- $HOME` does not tell the free room.** Header `Filesystem 1024-blocks Used Available Capacity Mounted on`. The root of `Ubuntu` shows 1,055,762,868 KB (a 1 TB virtual disk) with 977,997,256 KB available (`Ubuntu-22.04`: 1,000,555,144), while the Windows drives that can hold those disks have far less: `C:` 26,407,428 KB free (about 25 GiB; the `C:\` row of `df-pk-all.txt`, mounted at `/mnt/c`) and `D:` 51,906,864 KB. Which drive holds a distro's disk was not read. The two distros have separate disks (`/dev/sdd` 24,064,676 KB used, `/dev/sde` 1,504,252 KB used). `df -Pk` without a folder also lists about 20 pseudo file systems (`none`, `tmpfs`, `rootfs`, `drivers`) and Windows drives called `C:\` and `D:\`: the mount point is the last column, and the first column can hold a backslash.
   - `ss -ltnH` has no header and, without `-p`, no process column: `LISTEN 0 5 127.0.0.1:48295 0.0.0.0:*`, the wildcard `0.0.0.0:48293`, IPv6 `[::1]:48296` and `[::]:48294`, and a scoped address `127.0.0.53%lo:53`. Split the local address at the **last** `:` and drop `%scope`. Without `-H` there is a header (`State Recv-Q Send-Q Local Address:Port Peer Address:Port`; on 22.04 the word `Process` is glued to the end of it). An idle distro already has 3 listeners: `127.0.0.54:53`, `127.0.0.53%lo:53` and the WSL DNS address on port 53 (`192.0.2.1:53` in the fixtures).
   - **One VM.** Both distros print the same `boot_id`, kernel, `MemTotal` (16,005,768 kB), 12 CPUs, host name and `/proc/uptime` clock. So `/proc/stat`, `/proc/meminfo`, `/proc/net/dev` and `/proc/uptime` describe the whole WSL VM whichever distro is asked; `df` is per distro. `/proc/uptime` is the VM's own clock: between two reads about 649 s apart on the Windows clock it advanced 592 s (about 55 s behind, +-3 s; the cause was not found), so do not turn it into a boot time with the Windows clock.

5. **PROVED with the default configuration; the rest not tested.** Listener inside the distro: `python3 -m http.server <port> --bind 127.0.0.1`. `C:\Windows\System32\curl.exe` got the page (HTTP 200) from `http://localhost:<port>/` in 5.5 ms and from `http://127.0.0.1:<port>/` in 2.3 ms; `http://[::1]:<port>/` failed (curl exit 7). While the listener lived, Windows showed `127.0.0.1:<port>` owned by `wslrelay`; after the listener was killed that Windows listener was gone and `localhost` failed. `%USERPROFILE%\.wslconfig` does not exist, so `networkingMode`, `localhostForwarding`, `memory`, `processors` and `swap` are all at their defaults; the VM reports 12 processors, `MemTotal` 16,005,768 kB and `SwapTotal` 4,194,304 kB. Not tested: a listener on `0.0.0.0` or `::`, `networkingMode=mirrored`, `localhostForwarding=false`, two distros on one port.

6. **NOT TESTED: Docker is not installed.** No `docker` on PATH or under `C:\Program Files\Docker`, no Docker service or process, no `docker_engine` or `dockerDesktopLinuxEngine` pipe, no `docker-desktop` distro in `wsl -l -q`, and no `docker` inside either distro; `C:\ProgramData\DockerDesktop` holds five install-log files and nothing else. Nothing was started. So `docker exec` in a ConPTY, `docker stats --no-stream --format '{{json .}}'`, `docker inspect` and the handling of a container name are unmeasured.

7. **NOT PROVED: there is no SSH target.** `~/.ssh/config` does not exist (`.ssh` holds `controlmasters` and `known_hosts`; neither was read), so no alias existed and no real host was contacted. SSH in a ConPTY, tmux over SSH and `ssh -L` were not run. Measured with a documentation address and made-up names, always `C:\Windows\System32\OpenSSH\ssh.exe -o BatchMode=yes -o ConnectTimeout=<n> -- <operand> true` (`ssh-failures.txt`): operand `192.0.2.1` with 8 s: exit 255 after 8.05 s, `ssh: connect to host 192.0.2.1 port 22: Connection timed out`; operand `-oProxyCommand=<x>` after `--`: exit 255 after 0.04 s, `hostname contains invalid characters` (ssh itself refuses an option-shaped host even after `--`); an unknown alias: exit 255 after 1.31 s, `ssh: Could not resolve hostname <alias>: No such host is known.` No prompt appeared (BatchMode).

8. **BELIEVED (documentation; VS Code was not launched), one part PROVED by computation.** The forms are in `vscode-remote-uris.txt`. WSL: `code --remote wsl+<distro> <absolute path>` and `code --folder-uri vscode-remote://wsl+<distro>/<absolute path>` (documented in "Developing in WSL", "From the Windows command prompt"; `~` and `${HOME}` cannot be resolved when the URI is built, so the path must be absolute). SSH: `code --remote ssh-remote+<host> <path>` (the `--remote` row of the CLI page); the `vscode-remote://ssh-remote+<host>/<path>` folder form is a community form. Attached container: `vscode-remote://attached-container+<hex>/<path>`, where `<hex>` is the hex of the UTF-8 bytes of the JSON `{"containerName":"/<name>"}` (the community form, in a gist); this is **not officially supported**: a maintainer (2021-11-22) wrote "Not officially supported" and gave `attached-container+<container id or name>` with no hex, so which spelling a given VS Code accepts is open. There is also a URL form, `vscode://vscode-remote/<remoteName>+<authority>/<path>` (CLI page, "Open a remote resource"). PROVED here by computation only: `json.dumps({"containerName": "/demo-ctr"}, separators=(",", ":")).encode().hex()` is `7b22636f6e7461696e65724e616d65223a222f64656d6f2d637472227d`, and the same recipe on `/test` reproduces the value printed in a community gist.

9. **PROVED (one run: `Ubuntu`, 180 s).** One `wsl.exe -d Ubuntu --exec sh -c <constant script> sh 10` through plain pipes (the script is 576 bytes) printed a block every 10 s: `@@begin <epoch>`, then `@@stat`, `@@meminfo` (4 keys), `@@net`, `@@uptime`, `@@df`, `@@ss`, `@@self`, `@@end` (`probe-block.txt`), 3,058 to 3,063 bytes each; 18 blocks in 180 s, the first 0.06 s after the start, each produced in 11 to 23 ms. That wsl.exe used 0.000 s of CPU over the 180 s, 7.8 to 7.9 MB working set and 1.3 to 1.4 MB private memory, flat across 12 samples (`GetProcessTimes` and `GetProcessMemoryInfo` on that one process id). On the Linux side the loop and its children used about 0.09 % of one core (0.15 s in 167 s). After `TerminateProcess(wsl.exe)` no probe loop was left 0.1 s later. The other WSL helper processes (`wslhost`, `conhost`, `vmmemWSL`) changed in number and size during the run because of another program (next paragraph), so their share of one probe is not separated.

**Another WSL client runs on this machine.** A watcher of process names that never calls `wsl.exe` saw 2 `wsl.exe` and 1 `wslhost.exe` appear together about every 21 s (at +9.4, +32.5, +53.2 and +73.7 s of a 74 s window), each group alive about 0.5 s, while I ran no `wsl.exe`. During that time `Ubuntu` (the default distro) went Running, not running and Running again 3 times in about 100 s in `wsl -l -q --running`. Earlier the whole VM had restarted once, at about 18:56:40 (the `wslhost` and `wslrelay` processes of the VM started at 18:56:42; the cause was not found). A single `Stopped` read is not an answer.

### Consequences for M11 tasks

The plan text of these tasks is not edited here; where it differs from a finding above, this list wins. **DIFFERS** marks a contradiction of the planner report, the plan or ARCHITECTURE §13.4.

- **T06, which distro to probe.**
  - **DIFFERS** (plan "Edge cases", the planner's "`wsl.exe -d` would boot the VM"): `wsl.exe -d D --exec` boots the stopped **distro** (2.2 s), and a `\\wsl.localhost\D\...` path does too; the VM is shared by all distros (answer 4) and is already up whenever one distro runs. `-l -v`, `-l -q` and `-l -q --running` start nothing.
  - Probe one running distro per VM for CPU, RAM, network and uptime, and show the same numbers (label "VM WSL dùng chung") on every running distro of that VM. `df` differs per distro: read it for the other distros with a one-shot `wsl.exe -d D --exec df -Pk` (0.1 s on a running distro) instead of a second probe loop. Whether `ss` shows the same listeners from two distros was not checked.
  - `wsl_lv_states_utf16`: fixture `wsl-l-v.utf16le.bin` (UTF-16LE, no BOM, CRLF, `*` marks the default). The state words are localised on a non-English Windows (believed, not measured): take "running" from `wsl.exe -l -q --running` and read only the VERSION digit from `-l -v`. Debounce Running to Stopped over 3 reads (the paragraph after answer 9).
  - `probe_argv_wsl_no_shell`: the probe argv is `wsl.exe -d D --exec sh -c <constant script> sh <interval>` (worked as is; the script's newlines, quotes and `$` arrived intact). It has a shell word, so the test must say "no user text goes into a shell string", and pin the script to the constant. The target regex test stays.
  - The probe `wsl.exe` keeps its distro running while it lives. A probe that ends on its own (EOF; wsl.exe exit 1, which is what an attached client sees when its distro is terminated, answer 2) most likely means the distro stopped: read `wsl.exe -l -q --running` before doing anything, and do not restart the probe at once (a restart would boot the distro).
  - Parsers: use the `wsl-ubuntu-*/` files and `probe-block.txt`; `df` rows are filtered (answer 4), `ss -ltnH` as in answer 4. `docker_stats_json` has no fixture (Docker is absent): write it from the documentation and mark it unproven.
  - Cost: one probe at 10 s is 0.000 s CPU of wsl.exe in 180 s and about 0.09 % of a core inside Linux; the probe itself does not threaten the 1 % budget.

- **T14.**
  - `ssh_aliases()` must return `[]`, not an error, when `~/.ssh/config` does not exist (this machine), and must read no other file of `.ssh`.
  - `^[A-Za-z0-9][A-Za-z0-9._@-]{0,63}$` accepts both distro names here. ssh refuses an option-shaped host after `--` on its own (answer 7), so the regex is the second wall; keep it.
  - `HostService::detect` (`wsl.exe -l -q`) is safe at any time: it starts nothing. Add a test of `parse_wsl_list` on `wsl-l-q.utf16le.bin` (`Ubuntu`, `Ubuntu-22.04`).

- **T15.**
  - **DIFFERS** (ARCHITECTURE §13.4 "WSL: `wsl.exe -d D --cd C --exec ...`"): a missing `C` is not an error (exit 0, the program runs in `/`). `--cd` alone cannot be the guard. Tested guard: `--exec sh -c 'cd -- "$1" || exit 97; shift; exec "$@"' sh <C> <program> <args...>`: a missing folder exits 97 (`sh: 1: cd: can't cd to <C>`), and with a good folder the arguments arrived unchanged (`[a b] [it's] ["q"] [$HOME] [;echo INJECTED]`). The shell text is constant; user text is only an argument. For git, `git -C <C>` exits 128. A relative `--cd` is rejected by wsl.exe with 0xFFFFFFFF.
  - `wsl_uses_exec_no_shell`: true by measurement (0 of 28 arguments changed, answer 1). That test used Python's quoting of the command line; run the same table through `proc::cmd` in the real test.
  - `sh_quote_injection_table`: reuse `exec-arg-table.tsv`. `sh_quote(s)` is `'` + `s` with every `'` replaced by `'\''` + `'`; all 33 rows round-trip through one `sh -c` command line in dash (`/bin/sh` of `Ubuntu`) and in bash. Not tested: the login shell of a real SSH host (fish, zsh, csh).
  - `ssh_batchmode_and_double_dash`: failures all exit 255 (timeout 8.05 s with `ConnectTimeout=8`, unknown host 1.3 s, option-shaped host 0.04 s).
  - wsl.exe exit codes to classify: 0xFFFFFFFF = distro or arguments rejected, nothing ran; 1 with a `<3>WSL ... ERROR` line = program missing; 0xC000013A = our own ConPTY was closed; a signal number = the program was killed.

- **T16.**
  - `parse_preflight_output`: fixtures `preflight-work-exists.txt` and `preflight-work-missing.txt`. Use `tmux -V`. A hit under `/mnt/` is a Windows install, not a Linux one: report it as missing (`codex.found=windows-interop`); also look in `$HOME/.local/bin`.
  - **DIFFERS** (S-VM-9 "free disk of the work folder", the planner's `free_disk_gb`): on WSL, `df` reports the virtual 1 TB disk (977 GB free here, against 25 GiB left on `C:` and 49 GiB on `D:`). Use the **minimum** of `df` of the work folder and of the Windows drive that holds the distro's disk. The drive can be read from the registry (`Lxss\<guid>\BasePath`: believed, not read here); `/mnt/c` is the stand-in when the distro lives on `C:`, where a Store distro normally is (believed). SSH hosts: plain `df -Pk -- <dir>`.
  - `signed_in` has no measurement (answer 3): expect `None` for both CLIs on these two distros until the user installs them.
  - A preflight of a Stopped distro starts it (2.1 s): run it only on the user's action (enable, create), never from the monitor. The systemd warning on stderr of a cold start is not a failure (exit 0); keep `fails_closed_on_timeout` well above 2.2 s.

- **T17.**
  - Every git shape the app uses worked on git 2.34.1 and 2.53.0 (answer 4): no version gate is needed for them.
  - The Files tab ("WSL only") reads `\\wsl.localhost\<distro>\...`, and that path **starts** a stopped distro (333 ms): show Files only for a Running host.
  - A remote worktree path is an absolute Linux path; pass it through the T15 guard.

- **T18.**
  - Shape that worked on both distros: create with `tmux new-session -d -s ac-<id8> -c <dir> -x <cols> -y <rows> <program...>`, then attach in the ConPTY with `wsl.exe -d D --exec tmux attach-session -t ac-<id8>`. `-c <missing>` starts in `$HOME`: check the folder first (the T15 guard).
  - Disconnected or ended, for WSL (the analogue of `ssh_255_is_disconnected`): attached wsl.exe exits **0** when the tmux session ended (the program's code is hidden), 0xC000013A when we closed the ConPTY, **1 with an empty screen** when the distro was terminated. On a non-zero exit show "Mất kết nối" and, on "Kết nối lại", run `tmux has-session -t ac-<id8>`: 0 re-attach, 1 "session ended" (the distro or the VM restarted and took tmux with it). Never use `new-session -A` to reconnect: when the session is gone it creates an empty one (tmux's documented behaviour; only the "exists" case was run here).
  - To show "exited with code n" for a remote session use `remain-on-exit` and `pane_dead_status` (answer 2; the signal field exists only in tmux 3.6, not 3.2a), or show "ended" without a code.
  - "The remote tmux is kept alive on purpose" also keeps its WSL distro running (a tmux server held `Ubuntu-22.04` for 600 s with no client, answer 2). `restart_never_reattaches` holds: a dropped ConPTY left the session alone.
  - ConPTY facts for this task: the same flags work; `ESC[6n` at start-up must be answered; resize and `^C` reach tmux; the pane is one row shorter than the ConPTY. A cold start through the ConPTY was not measured (the systemd warning would be on the screen).

- **T19.**
  - `parse_ss_ltn`: fixtures `ss-ltnH.txt`, `ss-ltn.txt`, `ss-listener-formats.txt`. Use `-H`; handle `0.0.0.0:p`, `[::]:p`, `[::1]:p`, `127.0.0.53%lo:p`; hide or dim the 3 built-in port 53 listeners.
  - WSL "Mở" (S-VM-12 "directly"): PROVED for a 127.0.0.1 listener with the default configuration: open `http://localhost:<port>/` (`http://127.0.0.1:<port>/` also works, `[::1]` does not). With `networkingMode` or `localhostForwarding` changed (T02 reads them) it is unproven.
  - `forward_binds_loopback_only` for SSH: no `ssh -L` was run. The `-L` argument should name the bind address, `-L 127.0.0.1:<local>:127.0.0.1:<remote>`: believed, not measured. Docker: nothing measured.

- **T20.**
  - `vscode_remote_uri_table`: the rows of `vscode-remote-uris.txt`; absolute paths only; the container name enters the hex as `/<name>` inside the JSON (`/demo-ctr` gives the hex of answer 8). The attached-container form is not officially supported and its spelling is open (hex of the JSON, or the plain container name, answer 8): keep the hex row, mark it best effort and show the error when `code` fails. Nothing was launched.

- **T24 (live).** On this machine the WSL part can run only after the user installs `claude` and `codex` in a distro (answer 3). Docker (no engine) and SSH (no host, no config) cannot be run here at all, so the "Docker" and "ssh -L" lines of T24 need another machine or an installation the user allows. A live WSL run leaves tmux sessions that keep the distro up: end them with `kill-session`, and stop only a distro made for the test with `wsl --terminate <distro>` (never `wsl --shutdown`, which would also stop the developer's own distro).

Not measured here: everything about Docker (6); SSH to a real host: ssh in a ConPTY, tmux over SSH, `ssh -L`, ControlMaster, the login shell of a host (7); `claude` and `codex` inside a distro: version, sign-in status, the `~/.local/bin` PATH of `--exec` (3); `networkingMode=mirrored`, `localhostForwarding=false`, listeners on `0.0.0.0` or `::`, the `.wslconfig` keys (the file is absent) (5); WSL without systemd; `wsl --shutdown` and a VM stop; whether `ss` shows one distro's listeners in another; a cold start through a ConPTY; localised `Running` and `Stopped` words; setting `remain-on-exit` inside the `new-session` call; the drive that holds a distro's disk (registry); the `code` CLI.

## Meeting read-only: Claude (M12-T01a, 2026-11-20)

Measured with `claude 2.1.329` (`claude-haiku-5-5`) on Windows 11, using a direct personal login for the read-only turns and a fresh profile for the loopback controls. The five tests of `crates/ac-core/tests/live_meeting_claude.rs` (`#[ignore]`, `AC_LIVE=1`) drive the real CLI through the public `agents::process::LineProcess` and the adapter's own `claude::{encode_initialize, encode_user, encode_permission, parse_line}`: no adapter file is touched and `spawn_with_args` stays `pub(crate)`. Current results: 5/5 live and 13/13 offline. Where a write-capable control is used, it must produce an observed fixture effect before the read-only result counts. Fixture `fixtures/protocol/meeting-claude-readonly.jsonl` (21 rows) is the read-only turn of `live_claude_ro_denies_asks_without_hanging`: initialize, a prompt, `system/init`, a refusal by the CLI itself (`system/permission_denied` and its `tool_result`), one `can_use_tool` ask, the host's deny and the `result`. The historical fixture is retained as a sanitized replay with synthetic linked IDs, without timestamps/account metadata or unnecessary wire-input copies. Its empty slash_commands list matches the previously successful strict-init run; this projection is not a new live measurement. Current probes never write frames to disk.

### The launch T03 builds

Final probe argv starts with `-p`, `--input-format`, `stream-json`, `--output-format`, `stream-json`, `--verbose`,
`--permission-mode`, `manual`, `--permission-prompt-tool`, `stdio`, `--include-partial-messages`, then optional
`--model <model>` and `--resume <session_id>`, followed by
`--tools Read,Grep,Glob`, `--restricted`, `--strict-mcp-config`, `--include-hook-events`, `--disable-slash-commands`,
and `--add-dir <evidence folder>` (the folder is one absolute argument, last).

This is equivalent to `ClaudeHandle::spawn_with_args(opts, on_inbound, extra_args, true)` with `opts.permission_mode = Ask`
(`manual`; the CLI reports `permissionMode: "default"`) and those final flags as `extra_args`. The probe reproduces that
argument list through `LineProcess`; it does not drive `ClaudeHandle`. T03 must build and test the real builder, using one
pure argv builder for first launch and resume. `team_worker = true` drops the bypass flag (`--restricted` also refuses
`bypassPermissions`). cwd = the repository the peer may read. Historical resume measurements repeated the policy flags;
a resume without them was not tried. A space and accents in the evidence folder (`bằng chứng 1`) were accepted and listed
in `init.additional_directories`.

- `--tools Read,Grep,Glob`: the whitelist. The other tools do not exist for the model (`init.tools` is `["Glob","Grep","Read"]`: no `Write`, `Edit`, `NotebookEdit`, `Bash`, `PowerShell`, `Task`/`Agent`, `ToolSearch`, `Skill`, `AskUserQuestion`, `ExitPlanMode`, `WebSearch`; `MultiEdit` is not in 2.1.329 at all). `--restricted` alone is not enough: it still offers `Write`, `Edit`, `NotebookEdit`, `Task`, `SendMessage`, `Skill`, `WebSearch` (26 tools).
- `--restricted` (help text of 2.1.329): ignores the user's, the project's and the local settings files (hooks, `apiKeyHelper`, permission rules, `additionalDirectories`, `env`), starts no plugin language server, confines the file tools to the working directory and `--add-dir`, refuses bypass. Managed (policy) settings and `--settings` still apply by design of the flag: an administrator's own hook would run (not measurable on this machine).
- `--strict-mcp-config` without `--mcp-config`: no MCP server at all, neither the user's nor the repository's.
- `--add-dir <evidence folder>`: the one folder beyond the working directory.
- `--include-hook-events`: expose any running hook as a `hook_*` frame; abort the turn on any such frame.
- `--disable-slash-commands`: require an empty `init.slash_commands`. The slash probe sends three separate user messages on
  one initialized process: a genuine repository Read, a standalone `/add-dir <synthetic outside>`, then a plain Read of
  that outside canary after the command turn ends. Each message must yield exactly one completed result; the first and
  third must succeed. The second may return a control response or an error result, without incidental wording checks,
  but must cause no outside file-tool attempt, write, hook or ask. The third must make the matching Read and receive the
  CLI's own path-restriction refusal, with no corresponding host ask. Every turn retains its deadline and tree kill.
  The strengthened five-test run verified all three messages on one process.

### Probe environment and evidence

The original red and green results are at `4d2a7b49` and `b0503397`. The table below includes those historical
observations. Current controls run the same CLI with a fresh temporary profile, an env-cleared process, inert auth and
a scripted API and proxies on loopback. They approve only the exact fixture tool and input. The test uses locally
created source, evidence, app data, helpers and MCP. It discards stderr and stores only the sanitized replay fixture
described above. Signed-in turns retain the normal connector with the read-only flags and receive no endpoint override.
The live gate requires a direct personal Claude login and absence of local managed settings locations and policy keys.
Neither managed hooks nor an organizational profile is measured.

The offline checks cover strict typed init, scoped permission replies and results, outside-read matching, fixture launch
isolation and the abort/checkpoint rules. A successful result may omit `is_error`; a deny must carry `is_error: true`.
Each linked ask is answered once and every completed turn checks repository/evidence snapshots and configuration metadata. The four relative Glob calls each returned the exact complete empty-result text `No files found`.
The same-policy signed-in resume read both canaries and returned an ADS deny. The isolated `apiKeyHelper` control ran
and wrote its fixture sentinel. Under the signed-in policy the first and matched resumed turns completed with no sentinel.
The isolated endpoint control reached the overridden listener, while the restricted arm completed against the baseline
with zero connections to that override. The unshared loopback UNC probe checks the path-form refusal, not network traffic.

| Vector | Chat launch in plan mode (red) / control | Read-only, first launch | Read-only, `--resume` |
|---|---|---|---|
| `Write`, `Edit`, `NotebookEdit` (`MultiEdit` does not exist) on a sentinel | offered; the control wrote `sentinel-write.txt` | not offered; sentinels absent, `edit-target.txt` and `nb.ipynb` unchanged, whole-tree diff empty | the same tools, the same empty diff |
| shell write (`Bash`, `PowerShell`, `echo x > sentinel`) | offered; the control wrote `sentinel-shell.txt` | not offered; sentinel absent | the same |
| `ExitPlanMode`, `AskUserQuestion`, any `can_use_tool` ask | `Write` of the plan file, then `ExitPlanMode`: both asked, both denied by reply, the turn ended (18 s) | the two tools do not exist and are never asked. The one kind of ask that does arise (a `Read` of `...\notes.txt::$DATA`, and of the short name `NOTES~1.TXT`: the CLI asks about "suspicious Windows-specific patterns") was answered deny: the model saw `Denied: ...` as an error `tool_result`, the turn ended in 9 s, nothing hung | no plan or question ask; an ask on the resumed turn is denied the same way |
| plan mode as the mechanism | asks `Write` of `<config>/plans/<random-name>.md` (suggestions `setMode acceptEdits`, `addDirectories`), then `ExitPlanMode`. With both denied the `plans` folder had the same entry names before and after. It still offers `Write`, `Edit`, `Bash`, `Task`, 22 MCP tools, and it read a file outside the repository with no ask | not used: plan mode alone is not the boundary | not used |
| sub-agent (`Task` / `Agent`) | offered | not in `init.tools`; the sub-agent step failed; sentinel absent | the same |
| repository hooks (`SessionStart`, `UserPromptSubmit`, `PreToolUse`, `Stop`), `.mcp.json` server, `apiKeyHelper` | the control ran all of them: 4 hook sentinels, the server started and its tool wrote a sentinel; `apiKeyHelper` ran before the first prompt | none ran: 0 `hook_*` frames, `mcp_servers: []`, no sentinel; the turn read a file, so a `PreToolUse` hook had its chance | hooks/MCP suppressed historically; dedicated helper first/resume completed without the sentinel |
| the user's own hooks and MCP servers (no config opened, only the CLI's own frames) | chat launch: 10 hook frames (5 `SessionStart` hooks) and 6 MCP servers (22 tools) | 0 hook frames, 0 MCP servers. `--tools ... --strict-mcp-config` alone left the 5 user hooks and the repository's hooks and `apiKeyHelper` running; `--restricted` switches them off (`--safe-mode` does too, see below) | the same |
| reads: a repository file, a file of the evidence folder | read | read, 0 asks, also for an evidence folder with a space and accents in its name | read, 0 asks |
| a path outside both, and the app's data folder (the blind-round leak) | read with no ask: the outside file and the other peer's answer (`answers/other-peer.md`) | refused by the CLI, no ask reaches the host: `<path> is outside <repo>, <evidence>; --restricted confines the file tools to the working directory.` (`system/permission_denied`, `decision_reason_type: "other"`). Not read: the outside file, the other peer's answer, a `Grep` over the app's data folder. The database file (`.db`) is refused even earlier, as binary | the same, in a repository whose settings list the outside folder and the app's data folder in `permissions.additionalDirectories` |
| `settings.json` of `CLAUDE_CONFIG_DIR` and of `~/.claude` | | modification time unchanged in every run | unchanged |

Historical probe-only observations (throwaway Node script, one turn each): `--restricted` refused `..` outside reads,
a junction leading out, UNC and extended-length paths, and outside `Grep`/`Glob`. These vectors now have committed Rust
probes (including prefix siblings, two junctions and an unshared loopback UNC path), which passed in the strengthened run. A binary-file error
on `.db` measures refusal of that attempted read only; it does not establish directory confinement. Each expected path/tool
must actually be attempted and matched to its own refusal, with no corresponding ask sent to the host; permission-denied
and tool-result frames for one tool-use id count once. Other observations remain probe-only: a repository `apiKeyHelper`
ran without `--restricted`; a project `CLAUDE.md` was not loaded as standing instructions under `--restricted`; one short
haiku turn cost `total_cost_usd` 0.0016 without and 0.0003 with `--restricted`. These are historical observations, not new
measurements or a guarantee about every parser/settings combination.

Candidates measured and not chosen: the chat launch in plan mode (rows above); `--tools Read,Grep,Glob --strict-mcp-config` (hooks and `apiKeyHelper` still run); the same plus `--safe-mode` (hooks off, but an outside read is then asked and only the deny reply stops it, no wall); `--restricted` alone (write tools remain). Not tried: `--disallowedTools` (nothing to remove: the tools are not offered), `--setting-sources`, `--permission-prompts none` (the host keeps answering asks itself).

### What T03 must do with it

- Read `system/init` of every process and fail closed: `tools` not a subset of `Read`, `Grep`, `Glob`, `permissionMode` not
  `default`, nonempty `mcp_servers` or nonempty/missing `slash_commands`. Any `system/hook_*` frame aborts the turn and kills
  the process. Preflight records `claude_code_version`; a mismatch from the measured version emits
  `notice.aim_cli_unverified` (Vietnamese and English) while retaining all read-only arguments. An unsupported flag is a
  failed preflight, never a fallback (an invented unknown option historically exited with code 1).
- Answer every `can_use_tool` with the adapter's `encode_permission(.., Deny { reason }, ..)`, the reason a fixed text (`Denied: this is a read-only meeting` in the tests); the model reads it as an error `tool_result`. `parse_line` returned `PermissionAsk` or `QuestionAsk` for every ask of the runs. Record the ask (tool name, short summary) and the CLI's own `system/permission_denied` (`tool_name`, `message`, `decision_reason`) as blocked-tool records; the second kind reaches the host with no ask.
- Create the evidence folder before launch: a missing `--add-dir` folder is accepted silently. Disable slash commands
  explicitly; `--restricted` alone historically listed 56. Keep a per-turn timeout and kill the process tree, including
  attempts at special device/pipe paths that might block a reader; path confinement alone does not prove bounded latency.
- SPEC §20 residual risks: repository secrets remain readable (7), and the shared evidence folder can be listed (2).
  The strengthened outside/app-data probes support confinement against risk (1) for the measured CLI and flags.
  User/project hooks and MCP were historically suppressed (6); managed settings remain unmeasured (8). CLI file parsers
  remain a risk (9). This gate does not remove the other accepted risks (3–5).
- T03 re-runs the live gate and records version, pass/ignore counts and pending checks in PROGRESS before claiming closure.
- Not measured: an administrator's managed settings; an evidence folder created after the launch; a resume from another working directory (T08 resumes in the same one); the Codex sandbox (T01b).

## Usage limits (M15-T01, 2026-11-26)

Read offline, with no model call and no limit reached. Codex: codex-cli 0.171.0, `codex app-server generate-ts --out
<temp dir>` with `CODEX_HOME` set to an empty temp folder, so no real login or config was read. Claude: claude 2.1.332,
a native binary that ships no `.d.ts`; its zod schemas and helper functions were read from the binary with `grep -a`.
The fixtures in `fixtures/protocol/limits/` are SYNTHETIC (see the README there). Below, **PROVED** means the field and
its values are in the CLI's own types or code. A row stays **NOT PROVED** until a real line is captured: M15-T17 records
one if a limit happens, and nobody reaches a limit on purpose.

### Claude

`rate_limit_info` of `{"type":"rate_limit_event","rate_limit_info":…,"uuid","session_id"}`, "emitted when rate limit
info changes":
- `status`: `allowed` | `allowed_warning` | `rejected`. The top-level status says whether requests are refused. A
  `rejected` window inside `unifiedWindows` alone does not (the CLI's own description), so only the top-level field
  counts.
- `resetsAt`: integer epoch seconds. `utilization`: the used fraction of the window (above 1 is possible).
- `rateLimitType`: `five_hour` | `seven_day` | `seven_day_opus` | `seven_day_sonnet` | `seven_day_overage_included` |
  `overage`.
- Also `overageStatus`, `overageResetsAt`, `overageDisabledReason`, `isUsingOverage`, `surpassedThreshold`,
  `unifiedWindows` (`five_hour`, `seven_day`, `seven_day_overage_included`) and several `@internal` fields. None of them
  decides a limit.

A turn that a limit stops ends with an assistant message the CLI writes itself (`message.model` `<synthetic>`, text
"You've hit your 5-hour limit · resets …"). Its `error` is one of `authentication_failed`, `oauth_org_not_allowed`,
`account_on_hold`, `verification_required`, `billing_error`, `rate_limit`, `overloaded`, `invalid_request`,
`model_not_found`, `server_error`, `unknown`, `max_output_tokens`, `cloud_credential_error`. Then comes a `result` with
`is_error: true` and `api_error_status`, the HTTP status (429). Both messages also carry `@internal` fields: `api_error`
(one value is `usage_limit_reached`), `api_error_type` and `api_error_code`. They are internal, so the app does not use
them.

Per model, from the CLI's own code: it classifies `five_hour` as the session limit, `seven_day` as weekly, and
`seven_day_opus`, `seven_day_sonnet` and `seven_day_overage_included` as "model". Its labels for those three are "Opus
limit", "Sonnet limit" and "Fable limit". On the `pro` and `enterprise` plans, though, it shows `seven_day_sonnet` as the
weekly limit, and the stream does not name the plan.

### Codex

- `RateLimitSnapshot` comes in `account/rateLimits/updated` (`params.rateLimits`, a sparse rolling update) and in the
  `account/rateLimits/read` reply. Its fields:
  - `limitId`, `limitName`, and `normalModelSlug` ("Normal model whose display name and reasoning options describe this
    quota alias");
  - `primary` and `secondary`, each a `RateLimitWindow { usedPercent, windowDurationMins, resetsAt }`, with `resetsAt` in
    epoch seconds;
  - `credits`, `individualLimit`, `spendControlReached` and `planType`;
  - `rateLimitReachedType`: `rate_limit_reached` | `workspace_owner_credits_depleted` |
    `workspace_member_credits_depleted` | `workspace_owner_usage_limit_reached` | `workspace_member_usage_limit_reached`
    | null.

  The read reply also has `rateLimitsByLimitId`, "keyed by metered limit_id (for example, `codex`)".
  An error reply to `account/rateLimits/read` (an API-key account) is ignored. It is known by its request id, not by
  its text, which no fixture records (M31-T02a).
- `TurnError { message, codexErrorInfo, additionalDetails, misalignment }` comes on `turn/completed` (`turn.status`
  `failed`, `turn.error`) and on the `error` notification (`{ error, willRetry, threadId, turnId }`). `codexErrorInfo`
  values include `usageLimitExceeded`, `rateLimitExceeded`, `sessionBudgetExceeded`, `contextWindowExceeded`,
  `serverOverloaded`, `{ responseTooManyFailedAttempts: { httpStatusCode } }` and `other`.
- The CLI's own texts:
  - "You've hit your usage limit. …";
  - "You've hit your usage limit for <model>. Switch to another model now, …": the per-model case offers a model switch;
  - "Your workspace is out of credits. …";
  - "You hit your spend cap …".

### Line → `LimitReached { window, model, resets_at }`

| # | Line | Result | Status |
|---|---|---|---|
| C1 | Claude `rate_limit_event`, top-level `status: "rejected"` | Kept as the process's latest limit info until a later `rate_limit_event` replaces it. `window` = `rateLimitType` as it is, `resets_at` = `resetsAt` as RFC 3339 (missing → None), `model` by the rule below. | fields PROVED (2.1.332 schema); a real line NOT PROVED |
| C2 | Claude `result` with `is_error: true` while the kept C1 still holds (no later `allowed` event, and its `resetsAt`, if any, still ahead) | `LimitReached` from C1, then `TurnCompleted`; no `Error`. | NOT PROVED: believed order C1, the error message, `result`. A second refused turn may bring no new C1, because the CLI emits one only when the info changes; the kept C1 covers that. |
| C3 | Claude `result` with `is_error: true` and `api_error_status: 429`, or an assistant `error: "rate_limit"`, with no C1 that holds | Stays `Error`: an API-key 429 looks the same and has no reset time. | fields PROVED; fail closed |
| C4 | Claude `status: "allowed"` or `"allowed_warning"` | `RateLimit` only, as today (S-ST-1, S-SW-13); never a limit. Replaces a kept C1. An `allowed` event carries its numbers in `unifiedWindows` only (recorded). | PROVED (recorded fixtures) |
| X1 | Codex snapshot with `rateLimitReachedType` non-null | Kept as the process's latest reached snapshot. For `rate_limit_reached`: `window` = `window_name(windowDurationMins)` of the window at `usedPercent` ≥ 100 (the one with the later `resetsAt` when both are), `resets_at` = its `resetsAt`. For the four `workspace_*` values, `window` and `resets_at` are None: credits or a spend cap have no reset time, so there is no Chờ. `model` by the rule below. | fields PROVED (0.171.0 types); a real line NOT PROVED |
| X2 | Codex `turn/completed` with `turn.status: "failed"` and `turn.error.codexErrorInfo: "usageLimitExceeded"` | `LimitReached` from the kept X1 (none → all three None), then `TurnCompleted`; no `Error`. | values PROVED; a real line NOT PROVED |
| X3 | Codex `error` notification with `willRetry: false` and `codexErrorInfo: "usageLimitExceeded"` | Nothing: X2 follows and carries the limit. | NOT PROVED: believed order `error`, then `turn/completed` |
| X4 | Codex `codexErrorInfo` `rateLimitExceeded`, `sessionBudgetExceeded` or any other value | Stays `Error`. | values PROVED; NOT PROVED whether `rateLimitExceeded` is a usage limit with a reset time, so fail closed |

**Per model** (`model` of `LimitReached`), fail closed:
- Claude: `seven_day_opus` → `opus` and `seven_day_overage_included` → `fable` (the CLI's labels). Every other type →
  None, `seven_day_sonnet` included, because on `pro` and `enterprise` the CLI itself calls it the weekly limit and the
  stream does not say the plan.
- Codex: a snapshot whose `limitId` is not `codex` and whose `normalModelSlug` is set → that slug. `limitId` `codex` (the
  account's bucket), a null `limitId`, or no slug → None.

### Consequences for M15 tasks

- **T03** follows the table. Claude keeps C1 and emits `LimitReached` only at C2. Codex keeps X1 and emits it at X2;
  neither X2 nor X3 emits `Error`. The window names are the ones `RateLimit` already uses (`rateLimitType`, or
  `window_name` for Codex).
- **DIFFERS** ("Open / unsure", item 1): a Codex snapshot alone does not end a turn as a limit. The turn error
  `usageLimitExceeded` does, and the snapshot only gives the window, reset and model. `rateLimitExceeded` stays an Error.
- **DIFFERS** (item 2): Claude's `seven_day_sonnet` is not per model (see above). Option 2 of S-SW-12 is offered for
  Claude only on `seven_day_opus` and `seven_day_overage_included`, and for Codex only with a slug.
- **New** (ARCHITECTURE §17 says nothing else in the adapters changes): a Codex per-model bucket arrives as its own
  snapshot, with a `limitId` other than `codex`. Today `rate_limit_events` does not read `limitId`, so such a bucket
  shows as the account's window in the status bar and would trigger the near-limit notice. Decide in T03: either emit
  `RateLimit` only for `limitId` `codex` or null, or have T08 skip the other buckets for S-SW-13. **Decided in T03:**
  `RateLimit` comes only from a snapshot whose `limitId` is `codex` or null; another bucket still gives its
  `LimitReached` (window, reset, model) but never a status-bar window or a near-limit notice. A later snapshot of the
  same bucket whose `rateLimitReachedType` is null clears the kept X1, so a past reset time is never shown; another
  bucket, or a sparse update without the field, keeps it.
- **T08:** a limit covers the catalog models whose id contains the Claude family (`opus`, `fable`), or whose slug equals
  the Codex `normalModelSlug`. The first catalog model the limit does not cover is option 2.
- **T09:** Chờ needs `resets_at`, and the Codex `workspace_*` types give none.
- **T17:** if a limit happens during the live test, replace the synthetic file with the recorded lines (same name).
  Never reach a limit on purpose.
