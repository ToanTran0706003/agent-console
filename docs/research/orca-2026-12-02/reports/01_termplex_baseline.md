# 01 — Baseline Termplex (Phase 0, CP1)

- **TERMPLEX_SHA** `6343fa613ba896f1443e2416b857a119e5cc92f1`
- **ORCA_SHA** `5c723d9c7a6fa450a5903b1e208f5f2cf89199fe`
- Các tham chiếu file:dòng trong báo cáo này đều thuộc TERMPLEX_SHA trên. `STATIC` là đọc source/config, chưa chạy app. Dữ liệu git và môi trường là output trực tiếp.
- **VERIFIED** Host Windows NT `10.0.26200.0`, PowerShell, UTC+07. `[System.Environment]::OSVersion.VersionString` trả về bản OS. `git --version` → `2.54.0.windows.1`; `gh --version` → `2.94.0`; `node --version` → `v26.3.0`; `npm --version` → `11.16.0`; `cargo --version` → `1.96.1`. Điều tra Windows runtime sẽ tách khỏi các kết luận suy ra từ mã.

## Git và phạm vi

| Mục | Kết quả VERIFIED | Lệnh |
|---|---|---|
| Remote | `https://github.com/ToanTran0706003/agent-console.git` | `git remote -v` |
| Branch mặc định đã ghi nhận / đang làm việc | `origin/main` / `main`, SHA bằng nhau ở remote-tracking ref cục bộ | `git symbolic-ref --short refs/remotes/origin/HEAD`; `git branch --show-current`; `git branch -avv` |
| HEAD và ngày | SHA trên, authored và committed `2026-12-02T17:18:08+07:00`. Merge chỉnh dải tab M20-T30 | `git show -s --format='%H%n%aI%n%cI%n%s' HEAD` |
| Status ban đầu | Rỗng, chụp vào `data/termplex_inventory_git_status_start.txt` | `$env:GIT_OPTIONAL_LOCKS='0'; git status --porcelain=v1` |
| Lịch sử | Không shallow. `2093` commit reachable từ HEAD. Root `db59e989736d4029c07429135111663b52dc6cd5`, `2026-11-16T21:47:29+07:00` | `git rev-parse --is-shallow-repository`; `git rev-list --count HEAD`; `git rev-list --max-parents=0 HEAD` rồi `git show -s --format='%H %aI %s' <root>` |
| Branch điều tra | `main` là phạm vi kết luận. Các nhánh phát hành `m22/t01-release-docs`, ổn định M24 và lịch sử M25 có ref riêng, không dùng để gán tính năng đã phát hành. Bảng ref: `data/termplex_inventory_git_branches.txt` | `git branch -avv` |
| Tag và release | Tag cục bộ `v0.2.0`, “Agent Console 0.2.0 beta”. GitHub API sau CP1 trả danh sách rỗng ở quyền hiện tại | `git tag -n --list`; tài liệu build beta: `docs/RELEASE.md:1-16` |

## Inventory cấu trúc, build và tài liệu

| Thành phần | Ranh giới được xác minh STATIC |
|---|---|
| `crates/ac-core/` | Rust domain/services, Git/host/PTY/process/SQLite. Core khởi tạo và nối service tại `crates/ac-core/src/lib.rs:335-524` (`Core::open_inner`); workspace Cargo edition 2021, version 0.2.0, Rust 1.96 pin (`Cargo.toml:1-7`, `rust-toolchain.toml:1-2`). |
| `src-tauri/` | Desktop Tauri 2, nhận command, bridge event, single-instance / window state / tray / dialog native (`src-tauri/src/main.rs:24-100`, `src-tauri/Cargo.toml:7-27`). Windows NSIS current-user, sản phẩm Termplex / package `agent-console` / identifier `com.agentconsole.app` (`src-tauri/tauri.conf.json:2-10`, `src-tauri/tauri.conf.json:27-39`). |
| `ui/` | React DOM ^19.3.1, Zustand ^5.1.0, xterm ^6.0.0, CodeMirror 6, react-markdown ^10.1.0 / GFM ^4.0.1, TS ^5.9.3 / Vite ^8.3.8 / Vitest ^5.1.0, jsdom ^31.0.1, Testing Library React ^16.3.3. `ui/package.json:5-43`. `ui/src/main.tsx` dựng React, `ui/src/ipc/index.ts:7` chọn `Api`, `ui/src/ipc/tauri.ts` là client IPC. |
| Dependencies core | `rusqlite 0.41` bundled SQLite + `rusqlite_migration 2.7`, `tokio 1` async và `portable-pty 0.9`, `serde`/JSON 1 + `ts-rs 10` contract, `keyring 3` Windows native, `tokio-postgres 0.7` + TLS native, `windows-sys 0.61` Win32 job/process/file. Version constraint từ `crates/ac-core/Cargo.toml:14-39`, lockfiles được kiểm trong Phase 7. |
| `fixtures/`, `tools/`, `scripts/` | Dữ liệu giao thức, tự động hóa ghi fixture/E2E/soak, kiểm version/portability/traceability và bao test bằng temp dir. Command gate `npm run check` ở `package.json:5-10`; `.github/workflows/ci.yml:4-50` dùng `windows-latest`, Node 22, npm ci root/UI, Rust pin, kết hợp fmt/clippy/Rust/TS/Vitest. |
| Tài liệu tìm thấy | `README.md`, `CLAUDE.md`, `AGENTS.md`, `CONTRIBUTING.md`, `SECURITY.md`, `CHANGELOG.md`, `docs/RELEASE.md`, `docs/architecture/{ARCHITECTURE,PROTOCOLS}.md`, `docs/product/{SPEC,TRACEABILITY,AUDIT}.md`, `docs/plans/{ROADMAP,PROGRESS}.md`, milestone plans, design/identity, `docs/reviews/{PERF,RUST_REVIEW,E2E_SETTINGS,DEPS}.md`. Inventory đầy đủ `data/termplex_inventory_paths.txt` từ `git -c core.quotePath=false ls-tree -r --name-only HEAD`. |

**VERIFIED** Dấu hiệu trong văn bản theo số **dòng khớp** (kể cả doc, test, ví dụ, false positive), dùng `git grep -I -in -E "(^|[^a-zA-Z])(<pattern>)([^a-zA-Z]|$)" <SHA> -- '*.rs' '*.ts' '*.tsx' '*.md' '*.mjs' '*.yml' '*.toml' ':(exclude)docs/TRACEABILITY.md'`. Output theo từng file tại `data/termplex_inventory_markers.json`: TODO 28, FIXME 0, HACK 0, STUB 61, NOT IMPLEMENTED 13, DEPRECATED 1, EXPERIMENTAL 67. Probe gộp `feature.flag|\[features\]|VITE_|AC_LIVE|AC_[A-Z_]+` trả 1367 dòng, gồm nhiều biến runtime/test và văn bản ngoài feature flags. Không suy ra số feature còn dang dở từ các số trên.

## Sản phẩm ở SHA đã pin

**VERIFIED STATIC** Workflow có điểm vào thật: `CreateWorktreeDialog` (`ui/src/features/create/CreateWorktreeDialog.tsx:53`) đi qua `session_create` (`src-tauri/src/commands/sessions.rs:60`) tới `Core::create_session` (`crates/ac-core/src/lib.rs:327`) và `SessionService::create_inner` (`crates/ac-core/src/sessions/mod.rs:487`). Route `SessionRuntime` chọn chat/terminal (`crates/ac-core/src/sessions/router.rs:54-81`). `App` hiển thị shell nhiều phiên và chi tiết (`ui/src/app/App.tsx:177-221`). **INFERRED** Hai điểm vào create/runtime và định tuyến UI trên cho thấy người dùng mục tiêu là developer quản lý nhiều công việc coding agent từ desktop Windows; README mô tả cùng workflow (`README.md:17-51`). Windows-first còn thể hiện trong dependency Win32 và bản build NSIS. Phạm vi bản đầu **INFERRED** đang chuyển từ beta 0.2.0 sang release công khai: version nguồn 0.2.0 và tài liệu M22 chưa đóng (`src-tauri/tauri.conf.json:3-5`, `docs/plans/ROADMAP.md:499-505`); tình trạng artifact công khai **UNKNOWN**. Các trạng thái có UI hoặc source path tại đây chưa có kết quả chạy test.

| S-ID | Hiện trạng | Bằng chứng tại TERMPLEX_SHA | Xác minh | Nhãn |
|---|---|---|---|---|
| S01 | React → Tauri → Core → DB/runtime; sự kiện domain có sink | `src-tauri/src/main.rs:74-100` setup/invoke_handler; `crates/ac-core/src/lib.rs:362` open_inner; `crates/ac-core/src/events.rs:12-132` CoreEvent/EventSink | STATIC | VERIFIED |
| S02 | Scan/add/clone/create/list/update repo; liên kết host có command | `src-tauri/src/commands/projects.rs:24-78` project_*; `crates/ac-core/src/projects.rs:178-194` ProjectsService; `src-tauri/src/commands/hosts.rs:49-59` host_repo_path/host_set_repo_path | STATIC | VERIFIED |
| S03 | Worktree logic riêng; service quản lifecycle và xóa nhánh tùy lựa chọn | `crates/ac-core/src/sessions/mod.rs:487` create_inner, `:1446` delete; `crates/ac-core/src/git/worktree.rs:293` remove_worktree | STATIC | VERIFIED |
| S04 | AgentKind và SessionMode khai báo tĩnh; Claude/Codex có adapter source | `crates/ac-core/src/model.rs:401-415` AgentKind/SessionMode; `crates/ac-core/src/agents/{claude,codex}.rs`; `src-tauri/src/commands/sessions.rs:13-34` session_models/agent_models/model settings | STATIC | VERIFIED |
| S05 | Router theo mode, chat restart và terminal remote restart | `crates/ac-core/src/sessions/router.rs:54` start; `crates/ac-core/src/sessions/runtime_chat/mod.rs:780` restart; `crates/ac-core/src/sessions/terminal.rs:2621` restart_remote | STATIC | VERIFIED |
| S06 | portable-pty, attach/detach/ack/write/resize; xterm phía UI | `crates/ac-core/src/pty.rs:605-701` PtyManager; `src-tauri/src/commands/pty.rs:56-149` pty_*; `ui/src/features/terminal/TerminalView.tsx:161` TerminalView | STATIC | VERIFIED |
| S07 | Chat, transcript pagination, send và queue, terminal mode riêng | `ui/src/features/chat/ChatView.tsx:32` ChatView; `src-tauri/src/commands/sessions.rs:87-123` session_open/transcript, `:204-264` session_send/queue; `ui/src/app/App.tsx:210-214` TerminalStackScope | STATIC | VERIFIED |
| S08 | Permission answer, user question và set permission mode có command thật | `src-tauri/src/commands/sessions.rs:272-325` session_permission/session_answer_question/session_set_permission_mode; `crates/ac-core/src/sessions/runtime_chat/asks.rs:23-53` answer_permission/answer_question | STATIC | VERIFIED |
| S09 | SQLite, transcript của phiên, phục hồi runtime và trạng thái tabs | `crates/ac-core/src/lib.rs:362-524` open_inner; `crates/ac-core/src/sessions/mod.rs:942` recover_after_restart, `:1623` open; `crates/ac-core/src/lib.rs:682-690` tabs_get/tabs_set | STATIC | VERIFIED |
| S10 | Status, stage, unstage, discard, commit và AI suggest | `src-tauri/src/commands/git.rs:13-99` git_* / commit_message_suggest | STATIC | VERIFIED |
| S11 | ChangesView gọi diff per-session; inline comment chưa có entry nhận diện được | `ui/src/features/changes/ChangesView.tsx:23` ChangesView; `src-tauri/src/commands/git.rs:24-41` git_diff; negative S11 trong data | STATIC | VERIFIED / INFERRED |
| S12 | Needs queue và rules quyết định gửi desktop notification | `ui/src/features/needs/NeedsQueue.tsx:29` NeedsQueue; `crates/ac-core/src/notify_rules.rs:183-196` test notify error/exit; `src-tauri/src/notify.rs:531` test focus/language | STATIC | VERIFIED |
| S13 | Team controller/MCP loopback, spawn approval, stop/retry | `crates/ac-core/src/team/http.rs:128-145` LoopbackServer; `crates/ac-core/src/team/mcp.rs:28` handle; `src-tauri/src/commands/team.rs:11-56` team_* | STATIC | VERIFIED |
| S14 | Account/auth, usage stats/limits; sẽ tách từng provider/runtime | `src-tauri/src/commands/auth.rs:73` auth_status; `src-tauri/src/commands/usage.rs:8-23` usage_*; `crates/ac-core/src/lib.rs:599` switch_session_account | STATIC | VERIFIED |
| S15 | App shell, tab persist, palette và terminal scope; layout sâu ở Phase 7 | `ui/src/app/App.tsx:177-221` App; `ui/src/features/palette/Palette.tsx:51` Palette; `crates/ac-core/src/lib.rs:682` tabs_get | STATIC | VERIFIED |
| S16 | Ticket ledger và đổi agent có service core | `src-tauri/src/commands/ledger.rs:8-47` ledger_*; `crates/ac-core/src/lib.rs:640` switch_agent | STATIC | VERIFIED |
| S17 | Bề mặt Tauri và team MCP; không thấy binary điều khiển desktop trong inventory CLI ban đầu | `src-tauri/src/main.rs:24-100` main; `crates/ac-core/Cargo.toml:7-12` fake-agent; negative S17 trong data | STATIC | VERIFIED / INFERRED |
| S18 | Host local/WSL/SSH/Docker và remote terminal; forwarding có IPC | `crates/ac-core/src/model.rs:258` HostKind; `src-tauri/src/commands/hosts.rs:13-102` hosts_*/port_forward; `crates/ac-core/src/sessions/terminal.rs:2621-2666` restart_remote/start_remote | STATIC | VERIFIED |
| S19 | Tauri security config, nguồn test guards, MCP loopback boundary | `src-tauri/tauri.conf.json:25` csp; `crates/ac-core/tests/source_guards.rs:31-52` shipped_lines; `crates/ac-core/src/team/http.rs:128` bind | STATIC | VERIFIED |
| S20 | Windows CI; integration Rust, fixtures, Vitest/FakeApi | `.github/workflows/ci.yml:17-50` check; `crates/ac-core/tests/core_open.rs`, `crates/ac-core/tests/terminal_runtime.rs`, `ui/src/app/App.test.tsx`; test chưa chạy tại CP1 | STATIC | VERIFIED |
| S21 | Phân trang transcript + PTY subscription; code, test ngân sách riêng | `src-tauri/src/commands/sessions.rs:97-113` session_transcript_page; `crates/ac-core/src/pty.rs:867-966` subscribe/detach; `crates/ac-core/tests/perf_budget.rs` | STATIC | VERIFIED |
| S22 | Windows NSIS per-user; update/signing runtime chưa có entry nhận diện được | `src-tauri/tauri.conf.json:27-39` bundle; `src-tauri/Cargo.toml:10-20` dependency; negative S22 trong data | STATIC | VERIFIED / INFERRED |
| S23 | Cài đặt keybindings/config, health, diagnostics IPC | `src-tauri/src/commands/app.rs:55-123` settings_get, health_check, export_diagnostics | STATIC | VERIFIED |
| S24 | AI team/meeting cung cấp công cụ nội bộ, bot scheduler/webhook không thấy trong truy vấn ban đầu | `crates/ac-core/src/team/mcp.rs:28` handle; `crates/ac-core/src/meeting/service.rs`; negative S24 trong data | STATIC | INFERRED |
| S25 | VS Code remote mở path qua IPC. Không thấy connector GitHub/Linear/Slack ở probe ban đầu | `src-tauri/src/commands/hosts.rs:111` host_open_vscode; negative S25 trong data | STATIC | VERIFIED / INFERRED |
| S26 | Có Tauri native plugins tích hợp sẵn; chưa thấy extension host user-installable | `src-tauri/src/main.rs:27-74` builder; negative S26 và UI ghi chú custom Git command trong data | STATIC | VERIFIED / INFERRED |
| S27 | Cây architecture/spec/design/roadmap/release và protocol fixtures; cần so claim với code | `README.md:124-138` Documentation; `docs/architecture/{ARCHITECTURE,PROTOCOLS}.md`; `data/termplex_inventory_paths.txt` | STATIC | VERIFIED |

## Phạm vi probe treo

Truy vấn âm tính bước đầu ghi ở `data/termplex_inventory_negative_baseline.json`; tra synonym trong source, tests, i18n, metadata và subject commit reachable từ SHA. Với các khu vực đã tìm thấy một phần, kiểm history diff và các ranh giới source cụ thể trong Phase 7 rồi mới kết luận khoảng trống. Phase 7 cũng chạy test tại bản checkout riêng trong sandbox nếu khả thi. Chưa dùng GitHub metadata để xác nhận tên mô tả hoặc tình trạng release của repo Termplex.


**VERIFIED / STATIC, nguồn API.** `gh release list --repo ToanTran0706003/agent-console --limit 20 --json tagName,name,isDraft,isPrerelease,publishedAt` exit 0 và trả `[]`, tức không có release nhìn thấy qua quyền hiện tại. Local tag `v0.2.0` vẫn là dữ liệu Git riêng.
