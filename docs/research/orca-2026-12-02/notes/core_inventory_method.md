# Kiểm kê source và kiểm chứng dẫn nguồn Orca

- ORCA_SHA `5c723d9c7a6fa450a5903b1e208f5f2cf89199fe`
- TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1`
- VERIFIED/STATIC · Kiểm tra tĩnh trên Windows. Đọc file, không chạy Orca, không cài package và không chạy suite của Orca.

## Cách tái lập

Chạy script nghiên cứu bằng Python từ thư mục kết quả. Đối số nguồn là snapshot đã pin, đối số output là thư mục data của nghiên cứu.

```powershell
python data/orca_inventory_core_extract.py orca-source data
python data/orca_inventory_core_provider_config.py
python data/orca_inventory_core_validate.py
```

- VERIFIED/STATIC · Extractor đi qua 32.572 file có phần mở rộng TS, TSX, JS, MJS, CJS, Rust hoặc SQL dưới `.github`, `cloud`, `native`, `scripts`, `src`, `tests`. File nội dung package/manifests ngoài tập này được đọc theo mục kiến trúc. Thống kê thư mục cấp 1–2 bao gồm các thư mục còn lại ngoài tập loại trừ. Mobile, asset publish của docs/site, symlink, .git và node_modules được skip. File được nhận diện là test/fixture đi qua regex test riêng. [Extractor](../data/orca_inventory_core_extract.py) · [Phạm vi và số đếm](../data/orca_inventory_core_extraction_summary.json)
- VERIFIED/STATIC · Tổng 21.111 bản ghi ở 27 category raw. File theo category có SHA và danh sách `name/path/line`. Thống kê có tổng occurrences và distinct theo từng category. IPC/Electron event, preload, runtime RPC, CLI, settings, telemetry, SQL table, journal filename và test dùng biểu thức grep riêng. Code động, alias, object spread và plugin registration cần tracing tiếp. Capture có thể bao gồm các API lặp, template, comment, test group hoặc token chỉ dùng cho parser. Tổng occurrences là kích thước inventory. [Phạm vi và số đếm](../data/orca_inventory_core_extraction_summary.json)
- VERIFIED/STATIC · Bảng TUI bổ sung 44 definition cùng 175 cấu hình literal hoặc expression tại source line, ví dụ command detect/fallback, readiness, prompt injection, launcher shell flag, platform override và console paste encoding. Tham chiếu là config cấp entry, còn hiệu lực runtime phụ thuộc resolver và môi trường. Structured provider registration, adapter auth và model catalog có đường riêng trong report 04 S04/S14. [TUI config dữ liệu](../data/orca_inventory_core_provider_config.json) · [TUI field extractor](../EVIDENCE.md#local-archive) · [Kiến trúc Orca](../reports/04_orca_architecture.md)
- VERIFIED/STATIC · Validator kiểm định 421 pinned anchor trỏ vào 209 file, 118 dòng semantic candidate và 3 Mermaid block. Kiểm tra có file, range hợp lệ và cấu trúc candidate. JSON raw có thêm bước so tổng từng category và kiểm tra bounds trên cả 21.111 row. 44 TUI entries và 175 TUI properties được kiểm tra token tại dòng. Những kết quả này xác nhận khả năng mở bằng chứng. [Validator](../EVIDENCE.md#local-archive) · [Kết quả](../data/orca_inventory_core_validation.json)
- VERIFIED/STATIC · Semantic candidates gồm 118 mục có S-ID và source evidence cho lane C. Report 04 ghi trace, edge case, test source hoặc khoảng trống. Tập raw có mục chưa review ý nghĩa, thống kê này không tính phần trăm toàn bộ tính năng. [Semantic candidates](../data/orca_inventory_core_capabilities.json) · [Kiến trúc Orca](../reports/04_orca_architecture.md)

## Đối chiếu mẫu raw

VERIFIED/STATIC · 18/18 mẫu được chọn theo loại dữ liệu thấy đúng literal hoặc identifier tại source line. Mẫu này xác nhận quy tắc grep ở các bề mặt khác nhau. 9 category còn lại chỉ có kiểm tra tổng và vị trí cho toàn tập trong bước này. Sampling ý nghĩa tại từng S-ID nằm trong report kiến trúc và review xuyên báo cáo của dự án.

| Category | Literal / symbol | Source anchor |
|---|---|---|
| `electron_ipc` | `worktrees:create` | [`src/main/ipc/worktrees/create/register-worktree-create-handlers.ts:46`](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/main/ipc/worktrees/create/register-worktree-create-handlers.ts#L46) |
| `electron_preload` | `git:status` | [`src/preload/api/source-control/git-bridge.ts:43`](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/preload/api/source-control/git-bridge.ts#L43) |
| `electron_events` | `agentStatus:set` | [`src/main/startup/main-window/main-window-agent-status.ts:65`](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/main/startup/main-window/main-window-agent-status.ts#L65) |
| `runtime_rpc` | `agentSession.subscribe` | [`src/main/runtime/rpc/methods/structured-sessions/subscriptions/structured-agent-session-subscribe-method.ts:24`](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/main/runtime/rpc/methods/structured-sessions/subscriptions/structured-agent-session-subscribe-method.ts#L24) |
| `cli_commands` | `claude-teams` | [`src/cli/specs/core.ts:35`](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/cli/specs/core.ts#L35) |
| `cli_allowed_flags` | `--worktree` | [`src/cli/specs/agent-conversations.ts:9`](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/cli/specs/agent-conversations.ts#L9) |
| `tui_agent_definitions` | `codex` | [`src/shared/agent-launch/catalog/tui-agent-config.ts:64`](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/shared/agent-launch/catalog/tui-agent-config.ts#L64) |
| `agent_picker_ids` | `claude` | [`src/renderer/src/lib/agent-catalog/agent-catalog-entries-primary.ts:14`](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/lib/agent-catalog/agent-catalog-entries-primary.ts#L14) |
| `database_tables` | `profile_state_meta` | [`src/main/persistence/profile-state/database/profile-state-database-schema.ts:16`](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/main/persistence/profile-state/database/profile-state-database-schema.ts#L16) |
| `persisted_file_candidates` | `agent-session-journal.db` | [`src/main/native-chat/agent-session-journal/database/journal-host-database.ts:17`](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/main/native-chat/agent-session-journal/database/journal-host-database.ts#L17) |
| `settings_fields` | `terminalWindowsShell` | [`src/shared/settings/global-settings-types.ts:152`](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/shared/settings/global-settings-types.ts#L152) |
| `settings_defaults` | `terminalWindowsShell` | [`src/shared/settings/default-global-settings.ts:120`](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/shared/settings/default-global-settings.ts#L120) |
| `experimental_settings_fields` | `experimentalOrchestrationPanel` | [`src/shared/settings/default-experimental-settings.ts:17`](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/shared/settings/default-experimental-settings.ts#L17) |
| `environment_references` | `ORCA_USE_RUST_DAEMON` | [`src/main/daemon/launch/rust-daemon-launch.ts:60`](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/main/daemon/launch/rust-daemon-launch.ts#L60) |
| `telemetry_registry` | `agent_dashboard_active` | [`src/shared/telemetry/telemetry-event-registry.ts:147`](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/shared/telemetry/telemetry-event-registry.ts#L147) |
| `telemetry_capture` | `agent_hook_install_failed` | [`src/main/agent-hooks/installation/install-telemetry.ts:7`](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/main/agent-hooks/installation/install-telemetry.ts#L7) |
| `notification_or_event_types` | `notification` | [`src/main/notifications/notification-delivery-service.ts:155`](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/main/notifications/notification-delivery-service.ts#L155) |
| `rust_test_cases` | `persistent_stall_emits_stalled_then_triggers_restart` | [`native/orca-sidecar/src/canary.rs:490`](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/native/orca-sidecar/src/canary.rs#L490) |
