# Khoảng trống chức năng: Agent Console so với Claude và Codex

Đo ngày 17/11/2026 trên nhánh `m1/core` (`5865c03`), `claude 2.1.326`, `codex-cli 0.166.0`, Windows 11.
Chỉ nghiên cứu, không sửa code. Các dòng "Có / Một nửa / Không" về app lấy từ code và `docs/` của repo (SPEC, PROTOCOLS, PROGRESS, `ui/src/features/*`, `crates/ac-core/src/agents/*`). Mọi dòng về Claude/Codex có nguồn ở cột cuối.

## 0. Cách kiểm chứng (để chạy lại được)

| Việc | Lệnh / nguồn |
|---|---|
| Cờ của Claude | `claude --help` |
| Cờ của Codex | `codex --help`, `codex app-server --help` |
| Toàn bộ giao thức Codex app-server (bản ổn định) | `codex app-server generate-ts --out <dir>` (97 file) |
| Giao thức Codex gồm phần thử nghiệm | `codex app-server generate-ts --experimental --out <dir>` (103 file; thêm `collaborationMode/list`, `thread/queue/*`, `thread/settings/update`, `thread/backgroundTerminals/*`, `memory/*`, `project/*`...) |
| Yêu cầu điều khiển (control request) của Claude chạy được trong đúng chế độ app dùng | Script thăm dò một lần: spawn `claude -p --input-format stream-json --output-format stream-json --verbose --permission-mode manual --permission-prompt-tool stdio --safe-mode`, gửi `control_request`, đọc `control_response`. Không gửi tin nhắn người dùng. Kết quả ở mục 2.1 |
| Tài liệu Claude | https://code.claude.com/docs/llms.txt (mục lục) và các trang dẫn ở từng dòng |
| Tài liệu Codex | https://learn.chatgpt.com/llms.txt (developers.openai.com chuyển hướng 308 sang đây) |

Ghi chú trung thực: lượt thăm dò có một yêu cầu `side_question` nhận trả lời `success` kèm một sự kiện `rate_limit_event`, nên có thể đã gọi model một lần với chuỗi ngắn. Ngoài ra không gọi model.

### 0.1 Hiện trạng app (để đối chiếu)

Có: tạo worktree + phiên Claude/Codex (chat hoặc terminal), Sleep/Wake (`--resume`), hàng đợi / steer / dừng, thẻ xin quyền (Allow/Deny + lý do + đếm ngược), menu `/` cho Claude (từ `initialize.commands`), tab Thay đổi (stage/unstage/discard/diff/commit), Xem song song, chip mức dùng (rate limit) trên thanh trạng thái, nhiều tài khoản, thông báo Windows, giữ máy thức, sổ ticket, Ctrl K, đính kèm file/ảnh qua hộp thoại và kéo thả.

Không (đã `grep` trên `ui/src` và `crates/ac-core/src`): chọn model/effort, chọn chế độ quyền trong phiên (cờ khởi động cố định `--permission-mode manual` cho Claude; `approvalPolicy:"untrusted"` + `sandbox:"workspace-write"` cho Codex), đồng hồ context / token / chi phí trong UI, `@` file, dán ảnh (không có `onPaste`), xử lý `AskUserQuestion` / duyệt kế hoạch, rewind / fork, hiển thị hook / MCP / subagent / task nền, `turn/plan/updated`, review mode, `collaborationMode`.

## 1. Tóm tắt: 10 chức năng thiếu đáng làm nhất

Xếp theo giá trị với một lập trình viên một mình chạy nhiều agent cùng lúc.

1. **Chọn model + effort theo phiên** (Claude `set_model` / `apply_flag_settings`; Codex `turn/start.model`/`effort`). Hiện không đổi được; tốn quota khi model đắt chạy việc nhỏ.
2. **Chọn chế độ quyền theo phiên** (Claude `set_permission_mode`: default/acceptEdits/plan/auto; Codex `approvalPolicy` + `sandboxPolicy` + `approvalsReviewer`). Giảm số lần bấm Allow khi chạy nhiều phiên.
3. **Hỏi/đáp của agent**: `AskUserQuestion`, duyệt kế hoạch, Codex `item/tool/requestUserInput`, `mcpServer/elicitation/request`. Hiện chỉ có Allow/Deny; agent có thể kẹt. Đây là chỗ thiếu có nguy cơ treo phiên, nên làm sớm.
4. **"Luôn cho phép" có nhớ** (Claude `permission_suggestions` rồi `updatedPermissions`; Codex `availableDecisions`). Cả hai giao thức đã gửi sẵn gợi ý, app chỉ cần hiện nút.
5. **Đồng hồ context + token + chi phí mỗi phiên** (Claude `get_context_usage`; Codex `thread/tokenUsage/updated.modelContextWindow`). Dữ liệu đã về app nhưng chưa hiện.
6. **`@` file + dán ảnh** vào ô soạn (Codex input item `mention` / `fuzzyFileSearch`; Claude `@đường-dẫn` trong text).
7. **Rewind file theo lượt + fork phiên** (Claude `rewind_files`, `--fork-session`; Codex `thread/fork`, `thread/revert`).
8. **Review mode + bình luận trên dòng diff gửi lại cho agent** (Codex `review/start`; Claude `/code-review` cục bộ).
9. **Task nền và subagent hiện được** (Claude `system/task_*`, `stop_task`, `background_tasks`; Codex item `collabAgentToolCall`, `thread/backgroundTerminals/*`).
10. **Bảng MCP / skills / plugin của phiên và `/` cho Codex** (Claude `mcp_status`, `mcp_toggle`, `mcp_reconnect`, `reload_skills`; Codex `mcpServerStatus/list`, `skills/list` + input item `skill`, `thread/compact/start`).

## 2. Claude (Claude Desktop tab Code + Claude Code CLI/IDE)

Độ khó: **S** = chủ yếu UI, giao thức đã có; **M** = thêm yêu cầu/parse mới, vài ngày; **L** = thiết kế riêng hoặc giao thức không đủ.

### 2.1 Bằng chứng thăm dò (Claude 2.1.326, 17/11/2026)

Gửi trong đúng chế độ app dùng, không có tin nhắn người dùng. Kết quả `control_response`:

| Yêu cầu (`request.subtype`) | Kết quả |
|---|---|
| `initialize` | success. Khoá: `commands, agents, output_style, available_output_styles, models, account, pid, claude_code_version, current_permission_mode, fast_mode_state, session_state, capabilities, remote_control_available...`. Mỗi model có `value, resolvedModel, displayName, description, supportsEffort, supportedEffortLevels, supportsAdaptiveThinking, supportsFastMode, supportsAutoMode, supportsThinkingOff` (14 model trên máy này; effort: low/medium/high/xhigh/max) |
| `mcp_status` | success, khoá `mcpServers` |
| `get_context_usage` | success, khoá `categories, totalTokens, maxTokens, rawMaxTokens, percentage, model, memoryFiles, mcpTools, agents, slashCommands, skills, autoCompactThreshold, isAutoCompactEnabled, messageBreakdown, apiUsage` |
| `set_permission_mode` `plan`, `acceptEdits` | success, kèm `system/status` |
| `set_permission_mode` `bypassPermissions` | lỗi: phiên không được khởi động với `--dangerously-skip-permissions` (cần `--allow-dangerously-skip-permissions` lúc spawn) |
| `set_model` | success |
| `apply_flag_settings {effortLevel:"high"}` | success |
| `get_settings` | success, khoá `effective, sources, applied...` |
| `rewind_files` (dry run, uuid giả) | success, khoá `canRewind, error` |
| `stop_task`, `background_tasks`, `reload_skills`, `reload_plugins`, `set_max_thinking_tokens` | success |
| `mcp_toggle`, `mcp_reconnect` (tên server giả) | lỗi "Server not found" (tức yêu cầu có tồn tại) |
| `side_question` | success, khoá `response, synthetic` (tương ứng `/btw`) |
| `account_info` | lỗi "Unsupported control request subtype" (không dùng) |

Tên subtype trên là tên **thực nghiệm** (CLI chấp nhận). Tài liệu chỉ nêu phương thức SDK tương ứng: `setModel`, `setPermissionMode`, `rewindFiles`, `mcpServerStatus`, `getContextUsage`, `stopTask`, `backgroundTasks`, `reloadSkills`, `reloadPlugins`, `toggleMcpServer`, `reconnectMcpServer`, `applyFlagSettings`. Nguồn: https://code.claude.com/docs/en/agent-sdk/typescript (mục Query object).

### 2.2 Bảng chức năng Claude

| Chức năng | Làm gì | App | Độ khó + giao thức | Nguồn |
|---|---|---|---|---|
| Chọn model theo phiên | Đổi model giữa chừng (alias `opus/sonnet/haiku/fable` hoặc tên đầy đủ) | Không (`SpawnOptions.model` có sẵn nhưng không có UI; `/model` qua menu `/` chỉ đổi "phiên này" theo PROTOCOLS) | **S**. `initialize.models[]` đã có danh sách; đổi bằng `set_model` (đã thử) | https://code.claude.com/docs/en/agent-sdk/configuration#change-configuration-mid-session |
| Effort / mức suy nghĩ | low..max; thinking adaptive/enabled/disabled | Không | **S-M**. `apply_flag_settings {effortLevel}` (đã thử); `supportedEffortLevels` theo từng model | https://code.claude.com/docs/en/agent-sdk/configuration ; `claude --help` (`--effort`) |
| Chế độ plan | Chỉ đọc, đề xuất kế hoạch, duyệt rồi mới sửa | Không | **M**. `set_permission_mode plan` (đã thử). Duyệt kế hoạch tới như `can_use_tool` (`ExitPlanMode`): chưa kiểm chứng định dạng `input`, cần ghi fixture. `AskUserQuestion` đã thấy tới như `can_use_tool` (PROTOCOLS, `/doctor`) | https://code.claude.com/docs/en/permission-modes#plan-mode-approval |
| Chế độ quyền | default(manual) / acceptEdits / plan / auto / dontAsk / bypassPermissions | Không đổi được (cố định `manual`) | **S**. `set_permission_mode` (đã thử). `bypass` chỉ khi spawn có `--allow-dangerously-skip-permissions`; `auto` cần model `supportsAutoMode` | https://code.claude.com/docs/en/permission-modes |
| "Luôn cho phép" | Nhớ quy tắc cho lần sau | Không (SPEC chỉ Allow/Deny) | **S**. `can_use_tool` mang `permission_suggestions` (thấy trong `fixtures/protocol/claude-deny.jsonl`); trả lại trong `updatedPermissions` | https://code.claude.com/docs/en/agent-sdk/user-input#respond-to-tool-requests |
| `AskUserQuestion` | Agent hỏi trắc nghiệm 1-4 câu, 2-4 lựa chọn | Không (hiện như thẻ xin quyền thô) | **M**. `can_use_tool` với `tool_name:"AskUserQuestion"`; trả `updatedInput {questions, answers}` | https://code.claude.com/docs/en/agent-sdk/user-input#handle-clarifying-questions |
| `@` nhắc file | Gõ `@tên` để đính file | Không | **S-M**. Gửi `@đường-dẫn` trong text (PROTOCOLS: chưa có fixture); danh sách gợi ý tự làm (`git ls-files`) | https://code.claude.com/docs/en/desktop (Prompting and context) |
| Dán ảnh | Dán/kéo ảnh vào ô soạn | Một nửa (kéo thả + hộp thoại có; dán thì không) | **S**. Khối `image` base64 đã có fixture `claude-image.jsonl` | https://code.claude.com/docs/en/agent-sdk/streaming-vs-single-mode |
| Đồng hồ context | % cửa sổ ngữ cảnh, bảng theo mục (`/context`) | Một nửa (gõ `/context` ra bảng Markdown; không có đồng hồ) | **S**. `get_context_usage` (đã thử) | https://code.claude.com/docs/en/desktop ; https://code.claude.com/docs/en/agent-sdk/typescript |
| Tự nén (auto-compact) | Tự tóm tắt khi gần đầy; cờ `--autocompact auto\|100k-1M` | Một nửa (hiện Notice khi có `compact_boundary`; không chỉnh ngưỡng) | **S**. Cờ spawn; `get_context_usage.isAutoCompactEnabled`. `trigger:"auto"` chưa thấy trên thực tế (PROTOCOLS) | `claude --help` (`--autocompact`) |
| Resume | Tiếp tục theo session id | Có (Sleep/Wake dùng `--resume`) | Đã xong | PROTOCOLS.md |
| Fork phiên | Rẽ hội thoại sang session mới | Không | **M**. `--resume <id> --fork-session` khi spawn; app đã có "New child worktree" để gắn | `claude --help` (`--fork-session`) |
| Rewind / checkpoint | Khôi phục file về trạng thái một lượt | Không (có discard thủ công ở tab Thay đổi) | **M**. Spawn với `--replay-user-messages` + env `CLAUDE_CODE_ENABLE_SDK_FILE_CHECKPOINTING=true`; lấy `uuid` tin người dùng làm điểm; gọi `rewind_files`. Giới hạn: không hoàn tác thay đổi do Bash/`sed`, không theo dõi subagent, chỉ file không rewind hội thoại | https://code.claude.com/docs/en/agent-sdk/file-checkpointing |
| Hooks | Chạy lệnh ở sự kiện vòng đời (PreToolUse, Stop...) | Một nửa (chạy ngầm từ cài đặt người dùng vì app không dùng `--safe-mode`; không hiện, không quản lý) | **S** để hiện (`--include-hook-events`, `system/hook_*`; app đang bỏ qua). Quản lý/sửa = **L** (file settings người dùng) | `claude --help` ; https://code.claude.com/docs/en/hooks |
| Quản lý MCP | Danh sách server, bật/tắt, kết nối lại | Không | **M**. `mcp_status`, `mcp_toggle`, `mcp_reconnect` (đã thử), `--mcp-config`. Thêm server mới = `claude mcp add` | https://code.claude.com/docs/en/mcp ; `claude --help` |
| Subagent | Giao việc cho agent con (Explore, Plan, general-purpose, tuỳ biến `--agents`) | Một nửa (hiện như lần chạy công cụ; SPEC nói rõ) | **S** để hiện: `--forward-subagent-text` (gán `parent_tool_use_id`), `system/task_*`. `initialize.agents` có 4 mặc định | https://code.claude.com/docs/en/sub-agents ; `claude --help` |
| Task nền | Lệnh/agent chạy nền, dừng được | Không | **M**. `system/task_started\|task_progress\|task_notification\|background_tasks_changed` (app bỏ qua), `stop_task`, `background_tasks` (đã thử) | https://code.claude.com/docs/en/agent-sdk/typescript (SDKMessage) |
| Skills / plugin | Kỹ năng và plugin | Một nửa (skill chạy qua menu `/`; không có trang quản lý) | **S** liệt kê: `reload_skills` trả `skills`, `reload_plugins` trả `plugins`; cài/gỡ = lệnh `claude plugin` | https://code.claude.com/docs/en/skills ; https://code.claude.com/docs/en/plugins/overview |
| Slash tuỳ biến | Lệnh của dự án/người dùng | Có (S-CH-10) | Đã xong | PROTOCOLS.md |
| Bộ nhớ (CLAUDE.md, auto memory) | Chỉ dẫn bền vững; AGENTS.md cũng đọc được | Một nửa (agent tự đọc; không có chỗ xem/sửa; `get_context_usage.memoryFiles` liệt kê file đã nạp) | **S** (mở file bằng "Open in VS Code" có sẵn) | https://code.claude.com/docs/en/memory |
| Web search / fetch | Công cụ `WebSearch`, `WebFetch` | Có (hiện như lần chạy công cụ, qua thẻ quyền) | Đã xong | https://code.claude.com/docs/en/tools-reference |
| Chi phí / usage | `total_cost_usd`, `modelUsage`, `usage` mỗi lượt | Một nửa (chip rate limit có; chi phí và token vào `TurnCompleted` nhưng không thấy hiển thị trong `ui/src`) | **S**. Tài liệu: `total_cost_usd` là ước tính phía client, không phải hoá đơn; `usage` không tính subagent | https://code.claude.com/docs/en/agent-sdk/cost-tracking |
| Giới hạn chi | `--max-budget-usd` | Không | **S** (cờ spawn); kết quả `error_max_budget_usd` | https://code.claude.com/docs/en/agent-sdk/configuration#limit-turns-and-spend |
| Model dự phòng | `--fallback-model a,b` | Không | **S** (cờ spawn) | `claude --help` |
| Comment dòng diff | Bình luận dòng diff rồi gửi hàng loạt cho agent | Một nửa (xem diff có; không comment) | **M** (UI + soạn tin nhắn từ comment; không cần giao thức mới) | https://code.claude.com/docs/en/desktop (Review and code quality) |
| Duyệt từng hunk | Chấp nhận/loại từng khối | Không (stage cả file) | **M** (`git apply --cached` từng hunk). Chưa kiểm chứng là Claude Desktop có | không thấy trong phần trang desktop đã đọc |
| `/code-review` cục bộ | Tìm lỗi trong diff, thẻ kết quả, "Apply fixes" | Một nửa (gõ được qua menu `/` nếu có trong `commands`; không có thẻ kết quả) | **M** | https://code.claude.com/docs/en/code-review-local |
| `/goal` | Tự chạy tiếp các lượt đến khi điều kiện đạt | Một nửa (gõ qua menu `/`; tài liệu nói chạy được ở `claude -p`; không có chỉ báo) | **S** hiển thị trạng thái | https://code.claude.com/docs/en/goal |
| Gợi ý prompt kế tiếp | Chữ xám, Tab nhận | Không | **S**. Cờ `--prompt-suggestions`, thông điệp `prompt_suggestion` sau mỗi lượt | `claude --help` ; https://code.claude.com/docs/en/agent-sdk/typescript |
| Side chat `/btw` | Hỏi nhanh không vào luồng chính | Không | **S-M**. `side_question` đã thấy tồn tại | https://code.claude.com/docs/en/desktop |
| Thông báo | Báo khi xong lượt | Có (S-NT-1) | Đã xong | https://code.claude.com/docs/en/desktop |
| Nhiều tài khoản | `CLAUDE_CONFIG_DIR` riêng | Có | Đã xong | PROTOCOLS.md |
| Worktree song song | Mỗi phiên một worktree | Có (điểm mạnh của app) | Đã xong | https://code.claude.com/docs/en/worktrees |
| Agent view / phiên nền | `claude agents`, `--bg`, `attach`, `logs` | Một nửa (Xem song song làm việc tương tự) | **L**, trùng chức năng | https://code.claude.com/docs/en/agent-view |
| Remote Control | Điều khiển phiên từ điện thoại/trình duyệt | Không | **L**. Ngoài phạm vi v1 (mobile) | https://code.claude.com/docs/en/remote-control |
| Cloud / web | Phiên trên hạ tầng Anthropic (`--cloud`, `--teleport`) | Không | **L**. Ngoài phạm vi v1 (SPEC) | https://code.claude.com/docs/en/claude-code-on-the-web ; `claude --help` |
| Tích hợp IDE | VS Code, JetBrains; cờ `--ide` | Không (Open in VS Code chỉ mở thư mục) | **L**, và không cần vì app thay vai IDE. Chi tiết chưa kiểm chứng (chỉ đọc mục lục) | https://code.claude.com/docs/en/vs-code ; https://code.claude.com/docs/en/jetbrains |
| Preview / browser pane / iOS Simulator / computer use | Xem dev server, điều khiển máy | Không | **L**. Ngoài phạm vi | https://code.claude.com/docs/en/desktop |
| Lịch chạy (routines) | Việc lặp theo lịch | Không | **L**. Ngoài phạm vi v1 | https://code.claude.com/docs/en/routines |
| Chia sẻ / xuất phiên | Artifacts | Không | **M-L**, giá trị thấp; chưa kiểm chứng cơ chế qua stream-json | https://code.claude.com/docs/en/artifacts |

## 3. Codex (Codex desktop + CLI + IDE)

Nguồn giao thức: bản TS sinh bằng `codex app-server generate-ts` (ổn định) và `--experimental` (thử nghiệm, cần `capabilities.experimentalApi: true` ở `initialize`; app hiện gửi `false`).

Chú ý: trang tài liệu app-server ghi `turn/start` nhận `collaborationMode`; **bản sinh ổn định 0.166.0 không có trường này**, chỉ bản `--experimental` có (`collaborationMode/list`, `TurnStartParams.collaborationMode`, `thread/settings/update`). Nên plan mode của Codex qua app-server là thử nghiệm.

| Chức năng | Làm gì | App | Độ khó + giao thức | Nguồn |
|---|---|---|---|---|
| Chọn model + effort | Danh sách model, mức suy nghĩ hỗ trợ | Không (adapter có `model` ở `thread/start`, không có UI; effort lấy từ `config.toml` người dùng) | **S**. `model/list` trả `supportedReasoningEfforts, defaultReasoningEffort, inputModalities, serviceTiers`; `turn/start` có `model`, `effort`, `serviceTier`, `summary` (áp cho lượt này và các lượt sau) | `generate-ts` (`v2/Model.ts`, `v2/TurnStartParams.ts`) ; https://learn.chatgpt.com/docs/app-server |
| Plan mode | Chế độ lập kế hoạch | Không | **M-L**. Ổn định chỉ có thông báo `turn/plan/updated`, `item/plan/delta`, item `plan`. Vào/ra plan mode cần `collaborationMode` (`ModeKind = "plan" \| "default"`), thử nghiệm. Tài liệu liệt kê `/plan` ở ô soạn app | `generate-ts --experimental` (`ModeKind.ts`, `CollaborationMode.ts`) ; https://learn.chatgpt.com/docs/developer-commands?surface=cli |
| Chế độ quyền / sandbox | Ask for approval, Approve for me, Full access, Custom | Không đổi được (cố định `untrusted` + `workspace-write`) | **S**. `turn/start` có `approvalPolicy` (`untrusted\|on-request\|never\|granular`), `sandboxPolicy` (`readOnly\|workspaceWrite\|dangerFullAccess\|externalSandbox`), `approvalsReviewer` (`user\|auto_review\|guardian_subagent`); `permissionProfile/list` | `generate-ts` (`v2/AskForApproval.ts`, `v2/SandboxPolicy.ts`, `v2/ApprovalsReviewer.ts`) ; https://learn.chatgpt.com/docs/permission-modes |
| "Luôn cho phép" | Chấp nhận kèm sửa quy tắc exec | Không | **S**. Yêu cầu duyệt lệnh mang `availableDecisions` gồm `accept` và `acceptWithExecpolicyAmendment {execpolicy_amendment}` (thấy trong `fixtures/protocol/codex-steer.jsonl`) | fixture ; `generate-ts` |
| Hỏi người dùng giữa lượt | Công cụ hỏi, form MCP | Không (app bỏ qua) | **M**. Server request `item/tool/requestUserInput`, `mcpServer/elicitation/request`. Nếu Codex gửi mà app không trả lời thì lượt có thể treo: chưa kiểm chứng (chưa gặp trong fixture) | `generate-ts` (`ServerRequest.ts`) |
| Auto-review ("Approve for me") | Subagent duyệt tự động | Không | **S**. `approvalsReviewer:"auto_review"`; thông báo `item/autoApprovalReview/*` | `generate-ts` ; https://learn.chatgpt.com/docs/sandboxing/auto-review |
| `@` file | Nhắc file | Không | **M**. Input item `{"type":"mention","name","path"}`; tìm file bằng `fuzzyFileSearch` | `generate-ts` (`v2/UserInput.ts`, `FuzzyFileSearchParams.ts`) |
| Dán ảnh | Ảnh vào ô soạn | Một nửa (kéo thả + hộp thoại có; `localImage` đã kiểm) | **S** | PROTOCOLS.md ; https://learn.chatgpt.com/docs/codex/cli |
| Đồng hồ context | Token đã dùng / cửa sổ | Một nửa (nhận `thread/tokenUsage/updated` để tính `TurnCompleted`; không hiện) | **S**. `ThreadTokenUsage {total, last, modelContextWindow}` | `generate-ts` (`v2/ThreadTokenUsage.ts`) |
| Nén context | Tóm tắt hội thoại | Không (gõ `/compact` chỉ là tin nhắn thường, đã đo) | **S**. `thread/compact/start {threadId}` (đã thử trong PROTOCOLS) | PROTOCOLS.md |
| Resume / fork / rewind | Tiếp tục, rẽ nhánh, cắt lịch sử | Có resume (`thread/resume`); Không fork/rewind | **M**. `thread/fork {threadId, lastTurnId}`; `thread/revert {threadId, beforeTurnId}` chỉ thay lịch sử hội thoại, **không** hoàn tác file (ghi trong chú thích kiểu); hoàn tác file dùng git ở tab Thay đổi | `generate-ts` (`v2/ThreadForkParams.ts`, `v2/ThreadRevertParams.ts`) |
| Review mode | Duyệt thay đổi chưa commit / nhánh gốc / commit / tuỳ chỉnh | Không | **M**. `review/start {threadId, target: uncommittedChanges\|baseBranch\|commit\|custom}`; item `enteredReviewMode`/`exitedReviewMode`; CLI `codex review`. Tài liệu: không sửa working tree | `generate-ts` (`v2/ReviewStartParams.ts`, `v2/ReviewTarget.ts`) ; https://learn.chatgpt.com/docs/codex/cli |
| Hooks | Hook vòng đời | Không (app bỏ qua `hook/*`) | **S** để hiện (`hook/started`, `hook/completed`, `hooks/list`) | `generate-ts` ; https://learn.chatgpt.com/docs/hooks |
| Quản lý MCP | Danh sách server, OAuth, nạp lại | Không | **M**. `mcpServerStatus/list`, `config/mcpServer/reload`, `mcpServer/oauth/login`, `mcpServer/tool/call`; CLI `codex mcp` | `generate-ts` ; https://learn.chatgpt.com/docs/extend/mcp |
| Subagent | Giao việc cho agent con | Không hiện | **S** để hiện: item `collabAgentToolCall`, `subAgentActivity` (chưa map) | `generate-ts` (`v2/ThreadItem.ts`) ; https://learn.chatgpt.com/docs/agent-configuration/subagents |
| Skills | Kỹ năng | Không hiện trong ô soạn (PROTOCOLS: "none is wired") | **M**. `skills/list {cwds}` (37 kỹ năng đã thấy), chạy bằng input item `{"type":"skill","name","path"}` (đã thử, trả "OK") | PROTOCOLS.md |
| Plugin | Cài/gỡ plugin | Không | **M-L**. `plugin/list`, `plugin/install`, `marketplace/add`; CLI `codex plugin` | `generate-ts` ; `codex --help` |
| Slash command | `/init /status /permissions /model /review /plan /goal /mcp /feedback` | Không (không có danh sách trong giao thức; tin nhắn `/...` chỉ là text, đã đo) | **M**. App phải tự ánh xạ `/tên` thành yêu cầu riêng (các dòng khác trong bảng); không có danh sách để lấy | PROTOCOLS.md ; https://learn.chatgpt.com/docs/developer-commands?surface=cli |
| `/goal` | Mục tiêu dài hạn có ngân sách | Không | **M**. `thread/goal/set\|get\|clear`, thông báo `thread/goal/updated` (`tokenBudget`, `tokensUsed`, `timeUsedSeconds`) | `generate-ts` (`v2/ThreadGoal.ts`) |
| Bộ nhớ (AGENTS.md, memories) | Chỉ dẫn dự án; bộ nhớ | Một nửa (agent tự đọc AGENTS.md) | **S** mở file; `thread/memoryMode/set`, `memory/status` là thử nghiệm | https://learn.chatgpt.com/docs/agent-configuration/agents-md ; https://learn.chatgpt.com/docs/customization/memories |
| Web search | Công cụ tìm web | Một nửa (item `webSearch` chưa map nên không hiện; CLI có `--search`) | **S** để hiện; khoá `config.toml` để bật chưa kiểm chứng | `generate-ts` (`ThreadItem.ts`) ; `codex --help` |
| Chi phí / usage | Hạn mức, dùng theo ngày | Một nửa (chip rate limit có; `account/usage/read` chưa dùng) | **S**. `account/usage/read` (`GetAccountTokenUsageResponse`: summary + bucket theo ngày) | `generate-ts` |
| Diff trực tiếp / đầu ra lệnh | Diff tổng hợp theo lượt, đầu ra lệnh streaming | Một nửa (nhận `fileChange` khi xong; bỏ qua `turn/diff/updated`, `item/commandExecution/outputDelta`) | **S-M** | `generate-ts` (`ServerNotification.ts`) |
| Terminal nền | Danh sách / dừng terminal nền | Không | **M**, thử nghiệm: `thread/backgroundTerminals/list\|terminate\|clean`. Lệnh shell của người dùng: `thread/shellCommand` (không sandbox) | `generate-ts --experimental` ; `generate-ts` |
| Hàng đợi phía server | Hàng đợi tin nhắn lưu theo thread | Không dùng (app có hàng đợi riêng; `codex queue` là lệnh CLI) | Không cần: trùng với hàng đợi của app. `thread/queue/*` là thử nghiệm | `generate-ts --experimental` ; `codex --help` |
| Cloud tasks | Việc chạy trên đám mây, áp diff về máy | Không | **L**, ngoài phạm vi. CLI `codex cloud`, `codex apply` | https://learn.chatgpt.com/docs/cloud ; `codex --help` |
| Worktree | `codex --worktree` | Có (app làm riêng, mạnh hơn) | Đã xong | `codex --help` |
| Điều khiển từ xa | `codex app-server --listen ws://...`, `codex --remote` | Không | **L**, ngoài phạm vi | https://learn.chatgpt.com/docs/app-server |
| IDE extension | Dùng trong VS Code | Không | **L**, không cần | https://learn.chatgpt.com/docs/codex/ide |
| Voice, ảnh sinh ra, sites, computer use, browser | Chức năng của app ChatGPT | Không | **L**, ngoài phạm vi. `thread/realtime/*` thử nghiệm | https://learn.chatgpt.com/docs/app |
| Lịch chạy (automations) | Việc lặp theo lịch | Không | **L**, ngoài phạm vi v1 | https://learn.chatgpt.com/docs/automations |
| Đa tài khoản | `CODEX_HOME` riêng | Có (lưu ý lỗi treo sandbox với `CODEX_HOME` riêng, PROTOCOLS) | Đã xong | PROTOCOLS.md |
| Thông báo | Báo xong / cần quyền | Có | Đã xong | SPEC S-NT-1 |

## 4. Đề xuất làm trước (5 việc)

### 4.1 Thanh điều khiển phiên: model, effort, chế độ quyền

Một dải nút nhỏ trên ô soạn (bản app tham chiếu có "Model, Effort, Permissions" ở đúng chỗ này, xem `docs/design/REFERENCE_PARITY.md` mục 4). Claude: lấy danh sách từ `initialize.models[]` (app đã nhận reply này, hiện chỉ dùng `commands`); đổi model bằng `control_request {subtype:"set_model", model}`; đổi effort bằng `{subtype:"apply_flag_settings", settings:{effortLevel}}`; đổi chế độ bằng `{subtype:"set_permission_mode", mode}`. Cả ba đã được CLI 2.1.326 chấp nhận khi thăm dò (mục 2.1). Chỉ liệt kê effort theo `supportedEffortLevels` của model, ẩn `auto` khi `supportsAutoMode=false`; muốn có `bypassPermissions` thì spawn thêm `--allow-dangerously-skip-permissions`, chỉ khi người dùng bật rõ trong Cài đặt. Codex: gọi `model/list` sau `initialize`; đưa `model`, `effort`, `approvalPolicy`, `sandboxPolicy` vào `turn/start` (áp cho lượt này và các lượt sau); "Approve for me" = `approvalsReviewer:"auto_review"`. Lưu lựa chọn trong bản ghi phiên để Sleep/Wake khôi phục (PROTOCOLS ghi `/model` chỉ áp "cho phiên này", chưa kiểm sau khi spawn lại). Độ khó **S-M**. Nguồn: https://code.claude.com/docs/en/agent-sdk/configuration#change-configuration-mid-session ; `generate-ts` (`v2/TurnStartParams.ts`, `v2/Model.ts`).

### 4.2 Hỏi/đáp của agent và "Luôn cho phép"

Bịt chỗ có thể treo phiên và giảm số lần bấm. (a) Claude: khi `can_use_tool` có `tool_name:"AskUserQuestion"`, vẽ thẻ trắc nghiệm từ `input.questions[]` (`question`, `header`, `options[{label,description}]`, `multiSelect`) và trả `behavior:"allow"` với `updatedInput:{questions, answers:{<câu hỏi>:<label>}}`, có ô "Khác" gõ tay. Duyệt kế hoạch (`ExitPlanMode`) làm tương tự sau khi ghi một fixture mới để biết `input` (chưa kiểm chứng). (b) "Luôn cho phép": `can_use_tool` đã mang `permission_suggestions` (trong `claude-deny.jsonl`: `{"type":"setMode","mode":"acceptEdits","destination":"session"}`); thêm nút trả lại bằng `updatedPermissions`. (c) Codex: xử lý server request `item/tool/requestUserInput` và `mcpServer/elicitation/request` (hiện bị bỏ qua); hiện nút "chấp nhận kèm quy tắc" khi `availableDecisions` có `acceptWithExecpolicyAmendment` (có trong `codex-steer.jsonl`). Theo kỷ luật dự án, ghi fixture trước khi viết code. Độ khó **M**. Nguồn: https://code.claude.com/docs/en/agent-sdk/user-input ; `generate-ts` (`ServerRequest.ts`).

### 4.3 Đồng hồ context + token + chi phí mỗi phiên

Chip nhỏ cạnh chip trạng thái, ví dụ "ctx 42%". Claude: gọi `control_request {subtype:"get_context_usage"}` sau mỗi `result` (đã thử, trả `percentage`, `totalTokens`, `maxTokens`, `autoCompactThreshold`, `isAutoCompactEnabled`, `categories`). Theo tài liệu SDK, tin assistant còn có trường `context_usage`, chưa kiểm chứng trong luồng thật. Chi phí: `total_cost_usd` đã nằm trong `TurnCompleted.cost_usd`; ghi chú "ước tính, không phải hoá đơn" theo tài liệu. Codex: `thread/tokenUsage/updated` có `total`, `last`, `modelContextWindow`; chia ra phần trăm. Nút "Nén ngay": Claude gửi `/compact` (đã chạy), Codex gọi `thread/compact/start`. Độ khó **S**, không cần giao thức mới; chủ yếu UI và lưu số cuối của từng phiên (dùng được cho Xem song song). Nguồn: https://code.claude.com/docs/en/agent-sdk/cost-tracking ; `generate-ts` (`v2/ThreadTokenUsage.ts`).

### 4.4 `@` file + dán ảnh trong ô soạn

Gõ `@` mở danh sách đường dẫn tương đối của worktree (nguồn: `git ls-files` + file mới chưa theo dõi, lọc không phân biệt dấu như Ctrl K). Chọn xong chèn chip. Gửi: Claude nhận `@đường-dẫn` trong text (PROTOCOLS: chưa có fixture, ghi một fixture trước); Codex nhận input item `{"type":"mention","name":"<tên>","path":"<đường dẫn tuyệt đối>"}` cạnh item `text` (kiểu có trong `v2/UserInput.ts`, chưa gửi thử). Dán ảnh: bắt sự kiện `paste` trên ô soạn, ghi PNG ra thư mục tạm, đẩy vào danh sách đính kèm sẵn có (đường gửi ảnh đã kiểm: Claude khối `image` base64 trong `claude-image.jsonl`, Codex `localImage`). Độ khó **S-M**. Nguồn: `generate-ts` (`v2/UserInput.ts`) ; PROTOCOLS.md.

### 4.5 Rewind file theo lượt + fork

Mỗi tin người dùng trong bản ghi có nút "Quay về đây". Claude: spawn thêm `--replay-user-messages` và env `CLAUDE_CODE_ENABLE_SDK_FILE_CHECKPOINTING=true`; lưu `uuid` của tin người dùng (không phải tin mang `tool_result`) làm điểm; khi bấm, trước hết gọi `rewind_files` với `dry_run:true` để hiện danh sách file sẽ đổi (`canRewind`), xác nhận hai bước (S-GL-5) rồi gọi thật. Phải ghi trên UI: không hoàn tác thay đổi do lệnh Bash, không theo dõi subagent, chỉ rewind file, không rewind hội thoại. Fork: `--resume <agent_ref> --fork-session` cho phiên mới, đặt làm worktree con sẵn có. Codex: `thread/fork {threadId, lastTurnId}` cho fork; `thread/revert {beforeTurnId}` chỉ cắt lịch sử hội thoại, không hoàn tác file, nên nhãn UI phải nói rõ. Độ khó **M**. Rủi ro: thăm dò mới chứng minh yêu cầu `rewind_files` tồn tại, chưa thử với checkpoint thật; cần ghi fixture trước. Nguồn: https://code.claude.com/docs/en/agent-sdk/file-checkpointing ; `generate-ts` (`v2/ThreadForkParams.ts`, `v2/ThreadRevertParams.ts`).

## 5. Không nên làm / ngoài phạm vi

| Chức năng | Lý do |
|---|---|
| Cloud tasks (Codex Cloud, `claude --cloud`, `--teleport`), Remote Control, mobile, Dispatch | SPEC mục 0 loại khỏi v1 (mobile, đồng bộ đám mây). Mỗi cái cần tài khoản, hạ tầng và mô hình bảo mật riêng. |
| Tạo PR, auto-merge, theo dõi CI | SPEC mục 0 "any automatic commit or push" và S-CG-3 "No push/PR in v1". Có thể xét lại sau v1. |
| Browser pane, iOS Simulator, computer use, voice, tạo ảnh, sites | Chức năng của Claude Desktop / ChatGPT, không giúp giám sát nhiều phiên; rủi ro an toàn cao (điều khiển máy). |
| Tích hợp IDE (extension VS Code/JetBrains, cờ `--ide`) | App thay vai giao diện; đã có "Open in VS Code" khi cần IDE. |
| Lịch chạy (Claude routines, Codex automations) | Không thuộc v1; cần dịch vụ chạy nền cả khi tắt app. |
| Nhóm agent / điều phối nhiều vai (`agent-teams`, workflows) | SPEC mục 0 loại "multi-role agent team orchestration". |
| `codex app-server --listen ws://`, `codex --remote` | Mở cổng mạng, thêm bề mặt tấn công; tài liệu ghi WebSocket là thử nghiệm. |
| Hàng đợi `thread/queue/*` của Codex (thử nghiệm) | Trùng hàng đợi / steer sẵn có (S-CH-6); hai hàng đợi sẽ lệch nhau. |
| Tự quản lý hook / plugin / marketplace (sửa settings người dùng) | Ghi vào cấu hình của người dùng rủi ro cao, lợi ích thấp; chỉ nên hiển thị (đọc), không sửa. |
| Chia sẻ / xuất phiên (artifacts) | Giá trị thấp khi dùng một mình; chưa kiểm chứng cơ chế qua stream-json. |
| `/fast`, `/focus`, `/help` của Claude | Đã đo: CLI trả "không khả dụng" ở chế độ này (PROTOCOLS). |
| Gắn nhãn `thread/revert` của Codex là "hoàn tác file" | Chú thích kiểu ghi rõ chỉ thay lịch sử hội thoại; nhãn sai sẽ làm người dùng tưởng file đã được khôi phục. |

## 6. Chưa kiểm chứng

- Định dạng `input` của yêu cầu `ExitPlanMode` trong luồng stream-json (chưa có fixture).
- Claude `@đường-dẫn` trong text: PROTOCOLS ghi "not covered by any fixture".
- Codex input item `mention`; và việc Codex có thực sự gửi `item/tool/requestUserInput` / `mcpServer/elicitation/request` trong cấu hình app dùng.
- `context_usage` trên tin assistant trong luồng thật (chỉ `get_context_usage` được thử).
- `rewind_files` với checkpoint thật (chỉ thấy yêu cầu tồn tại, dry run với uuid giả).
- Codex plan mode qua `collaborationMode` (chỉ có ở bản sinh `--experimental`, chưa gửi thử).
- Khoá `config.toml` bật web search của Codex qua app-server.
- Chi tiết tích hợp IDE của Claude và Codex (chỉ đọc mục lục).
- Duyệt từng hunk trong Claude Desktop: không thấy trong phần trang đã đọc.
- Trang https://code.claude.com/docs/en/desktop chỉ đọc 100000 / 228398 ký tự đầu.
- Tài liệu Codex đọc qua `learn.chatgpt.com` (developers.openai.com chuyển hướng 308 sang đó; tên miền do máy chủ trả về, chưa xác minh độc lập là của OpenAI).
- Các số "37 skills", "14 model" là số đo trên một máy, không phải hằng số.
