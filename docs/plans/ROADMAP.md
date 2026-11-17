# Lộ trình triển khai — Agent Console v1

Lập ngày 16/11/2026 từ bản mẫu mới nhất (`docs/design/mockup.html`), bảng đối chiếu Orca (`docs/design/ORCA_PARITY.md`) và kết quả kiểm kê (`docs/product/AUDIT.md`).

- Đặc tả: `docs/product/SPEC.md` (mã yêu cầu `S-…`).
- Kiến trúc và tên/kiểu/IPC bắt buộc: `docs/architecture/ARCHITECTURE.md`.
- Giao thức Claude/Codex đo thật: `docs/architecture/PROTOCOLS.md`.

**Cách dùng với Codex:** mỗi lần giao 1 task, ví dụ *"Làm task M2-T05 theo docs/plans/M2-worktrees-sessions.md, tuân thủ AGENTS.md"*. Codex sẽ:
- viết test đỏ, code cho xanh, chạy `npm run check`;
- đánh dấu ✔ ở cả plan và file này;
- commit 1 lần trên nhánh `m2/t05-…`.

Anh review rồi merge vào `main`.

Ký hiệu cột "Song song": các milestone có cùng chữ cái làm song song được, trên các nhánh khác nhau, sau khi milestone phụ thuộc đã xong.

| Milestone | Nội dung | Phụ thuộc | Song song | Plan |
|---|---|---|---|---|
| M0 | Nền móng: workspace, Tauri + React, DB, IPC giả, i18n, theme, khung cửa sổ, menu/modal/phím tắt | – | – | [M0-foundation.md](M0-foundation.md) |
| M1 | Dự án & máy chủ | M0 | – | [M1-projects-hosts.md](M1-projects-hosts.md) |
| M2 | Worktree & phiên: hộp thoại tạo, thẻ phiên, menu chuột phải | M1 | – | [M2-worktrees-sessions.md](M2-worktrees-sessions.md) |
| M3 | Terminal (PTY) | M2 | A | [M3-terminal.md](M3-terminal.md) |
| M4 | Chat với Claude: gửi, xếp hàng, chen lượt, dừng, xin quyền | M2, M3 | – | [M4-chat-claude.md](M4-chat-claude.md) |
| M5 | Chat với Codex | M4 | B | [M5-chat-codex.md](M5-chat-codex.md) |
| M6 | Thay đổi (git status / diff / stage / commit) | M2 | A | [M6-changes.md](M6-changes.md) |
| M7 | Giám sát: Xem song song, Ctrl K, thanh trạng thái, thông báo, giữ máy thức, Chi tiết | M4 | B | [M7-supervision.md](M7-supervision.md) |
| M8 | Sổ ticket tự động (chức năng riêng) | M4, M6, M7 | – | [M8-ticket-ledger.md](M8-ticket-ledger.md) |
| M9 | Cài đặt, đóng gói, hoàn thiện | M7, M8 | – | [M9-settings-release.md](M9-settings-release.md) |

## TODO theo task

### M0 — Nền móng
- [x] M0-T01 Workspace Cargo + crate `ac-core` (error, ids) + script gốc `npm run check`
- [x] M0-T02 App Tauri 2 + UI React/Vite, cửa sổ không viền, chạy được `npm run tauri dev`
- [x] M0-T03 Xuất kiểu Rust sang TS bằng ts-rs (`AppInfo`, `Settings`, `SettingsPatch`)
- [x] M0-T04 SQLite + migration 0001 + settings get/set + lệnh `app_info`, `settings_get`, `settings_set`
- [x] M0-T05 Lớp IPC phía UI: `Api`, `TauriApi`, `FakeApi`, chọn tự động
- [x] M0-T06 i18n VI/EN (kiểm trùng khoá) + token màu + theme Sáng/Tối/Theo hệ thống
- [x] M0-T07 Khung app: thanh tiêu đề (kéo, nút cửa sổ, VI/EN, theme, ô Ctrl K), thanh bên thu gọn (Ctrl B), vùng chính, thanh trạng thái
- [x] M0-T08 Hạ tầng tương tác: phím tắt có chặn khi mở hộp thoại, Menu, Modal, Flash

### M1 — Dự án & máy chủ
- [x] M1-T01 Module git: `run_git`, phiên bản git, nhận repo, nhánh mặc định, user.name
- [x] M1-T02 Quét thư mục: Repo / Nhiều repo / Không có Git
- [x] M1-T03 Thêm dự án (repo / nhóm / riêng lẻ / thư mục), trùng tên báo lỗi, bảng màu
- [x] M1-T04 Clone từ URL, tạo dự án mới (`git init -b main`)
- [x] M1-T05 Sửa / ẩn / gỡ dự án + sự kiện `projects-changed`
- [x] M1-T06 Máy chủ: máy này + dò WSL (`wsl.exe -l -q`, UTF-16LE)
- [x] M1-T07 UI thanh bên: dòng dự án, menu ⋯, link "Hiện N dự án đã ẩn", phần Máy chủ có lọc
- [x] M1-T08 UI hộp thoại Thêm dự án (duyệt thư mục, hỏi gộp nhóm, clone, tạo mới, lỗi)

### M2 — Worktree & phiên
- [x] M2-T01 Tên sinh vật biển, slug (bỏ dấu tiếng Việt), tên nhánh, đường dẫn worktree không trùng
- [x] M2-T02 Worktree: tạo (nhánh mới / nhánh có sẵn), xoá, đổi tên nhánh, liệt kê nhánh
- [x] M2-T03 Máy trạng thái phiên (hàm thuần + bảng test)
- [x] M2-T04 `SessionService` + `SessionRuntime`/`NoopRuntime`: tạo, liệt kê, sửa, xoá, mở (đánh dấu đã đọc), đánh dấu chưa đọc
- [ ] M2-T05 Lệnh IPC phiên + FakeApi + store `useSessions` nối sự kiện
- [ ] M2-T06 UI hộp thoại Tạo worktree (1:1 Orca, mọi trường có tác dụng)
- [ ] M2-T07 UI thẻ phiên 2 dòng + tiêu đề Workspaces + menu tuỳ chọn (nhóm, sắp xếp, kiểu thẻ, hiện đã xong)
- [ ] M2-T08 UI menu chuột phải: đọc/chưa đọc, sửa chi tiết, ghim, chuyển trạng thái, sao chép, worktree con, xoá 2 bước
- [ ] M2-T09 UI khung màn chat: đầu phiên (tên, trạng thái, nhánh, tab), mở phiên

### M3 — Terminal
- [x] M3-T01 `PtyManager` (mở, ghi, đổi cỡ, kill, đọc luồng)
- [x] M3-T02 `TerminalRuntime`: chạy claude/codex/shell, suy trạng thái theo hoạt động, BEL → chưa đọc, thoát → Exited
- [ ] M3-T03 Lệnh `pty_open` (Channel), `pty_write`, `pty_resize` + FakeApi
- [ ] M3-T04 UI TerminalView (xterm, fit, dán, thoát → Khởi động lại)

### M4 — Chat với Claude
- [x] M4-T01 Spike: script ghi lại giao thức (`tools/record-fixture.mjs`), ghi thêm mẫu interrupt / steer / deny / ảnh
- [ ] M4-T02 Tài khoản (Claude/Codex + thư mục cấu hình → biến môi trường)
- [x] M4-T03 `claude.rs`: phân tích/mã hoá thuần, test phát lại fixture
- [x] M4-T04 Tiến trình Claude: `AgentHandle` (spawn, đọc/ghi, kill cây tiến trình)
- [ ] M4-T05 `ChatRuntime`: ghi transcript, máy trạng thái, sự kiện, resume, ngủ/đánh thức
- [ ] M4-T06 Gửi / xếp hàng / chen lượt / dừng + đổi tên theo tin nhắn đầu
- [ ] M4-T07 Xin quyền: chuyển tiếp, hạn chót, tự từ chối, lệnh `session_permission`
- [ ] M4-T08 UI transcript (bong bóng, gom lệnh, suy nghĩ, file đổi, markdown, stream, "Tới mới nhất")
- [ ] M4-T09 UI ô soạn tin (đính kèm, Gửi↔Dừng, Enter/Ctrl Enter, thẻ tin chờ, dòng gợi ý, Esc)
- [ ] M4-T10 UI thẻ xin quyền (lý do, đếm ngược, A/D, trạng thái đã trả lời)

### M5 — Chat với Codex
- [x] M5-T01 `codex.rs`: phân tích/mã hoá JSON-RPC thuần, test phát lại fixture
- [ ] M5-T02 Tiến trình Codex: client JSON-RPC, yêu cầu duyệt, đọc hạn mức lúc khởi động
- [ ] M5-T03 Test chạy thật (AC_LIVE=1) cho cả hai adapter + cập nhật PROTOCOLS.md

### M6 — Thay đổi
- [ ] M6-T01 Phân tích `git status --porcelain=v2` + lệnh `git_status`
- [ ] M6-T02 Diff, stage, unstage, discard, commit
- [ ] M6-T03 UI tab Thay đổi (nhóm file, thao tác, xem diff, ô commit, sao chép lệnh, tự làm mới)

### M7 — Giám sát
- [ ] M7-T01 UI Xem song song + phím
- [ ] M7-T02 Bảng lệnh Ctrl K
- [ ] M7-T03 Theo dõi mức dùng + thanh trạng thái (chip, popover, đếm phiên)
- [ ] M7-T04 Giữ máy thức (Windows API) + cài đặt
- [ ] M7-T05 Thông báo Windows
- [ ] M7-T06 Bảng Chi tiết + Mở trong VS Code / mở thư mục

### M8 — Sổ ticket tự động
- [ ] M8-T01 Cấu hình sổ theo dự án + nhận diện ticket + chip
- [ ] M8-T02 Đọc/ghi file sổ (mục `## <ticket>`, danh sách "đã thử, không dùng")
- [ ] M8-T03 Soạn bản ghi bằng agent một lần (+ khuôn rỗng khi không có agent)
- [ ] M8-T04 UI duyệt bản ghi + ghi vào sổ + chip "đã ghi" / "chưa ghi sổ"
- [ ] M8-T05 Nhắc lại hướng đã thử khi mở phiên mới + chip "đã thử N"

### M9 — Cài đặt & phát hành
- [ ] M9-T01 Trang Cài đặt: khung, ô tìm, Chung / Agents / Thông báo / Git / Phím tắt / Giới thiệu
- [ ] M9-T02 Cài đặt: Tài khoản / Dự án / Máy chủ
- [ ] M9-T03 Nhớ kích thước cửa sổ, log ra file, kiểm tra sức khoẻ (git/claude/codex)
- [ ] M9-T04 Dọn tiến trình khi thoát + khôi phục trạng thái khi mở lại
- [ ] M9-T05 Đóng gói bộ cài NSIS + biểu tượng + quy trình build
- [ ] M9-T06 Rà soát truy cập (a11y), hoàn thiện, đối chiếu toàn bộ SPEC

## Sau v1 (chưa lập plan)

- Chạy phiên trên WSL / máy ảo / Docker / SSH (phần Máy chủ đã chừa sẵn).
- Push / tạo PR (`gh pr create`), AI viết commit message.
- Nhiều tab và chia khung trong một phiên, tab trình duyệt.
- Nhóm dự án, kéo thả sắp xếp, chọn nhiều phiên.
- Đặt tên sản phẩm, logo, giấy phép mã nguồn trước khi public.
