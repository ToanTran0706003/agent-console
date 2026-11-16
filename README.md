# Agent Console

Ứng dụng desktop Windows để chạy và giám sát nhiều phiên AI coding (Claude Code, Codex) cùng lúc. Mỗi phiên làm trong một git worktree riêng. Bạn thấy ngay phiên nào cần mình, trả lời ngay tại chỗ, và xem lại thay đổi của từng phiên.

> Trạng thái: **đang lập kế hoạch**. Chưa có code. Tên sản phẩm "Agent Console" là tạm.

| Tài liệu | Nội dung |
|---|---|
| [docs/plans/ROADMAP.md](docs/plans/ROADMAP.md) | Lộ trình và danh sách task (bắt đầu từ đây) |
| [docs/product/SPEC.md](docs/product/SPEC.md) | Đặc tả sản phẩm v1 |
| [docs/product/AUDIT.md](docs/product/AUDIT.md) | Kiểm kê bản mẫu: giữ, đổi, bỏ |
| [docs/architecture/ARCHITECTURE.md](docs/architecture/ARCHITECTURE.md) | Kiến trúc, mô hình dữ liệu, hợp đồng IPC |
| [docs/architecture/PROTOCOLS.md](docs/architecture/PROTOCOLS.md) | Giao thức Claude Code / Codex đo thật |
| [docs/design/](docs/design/) | Bản mẫu HTML, DESIGN.md, đối chiếu Orca |
| [AGENTS.md](AGENTS.md) | Luật cho agent lập trình (Codex, Claude) |

## Công nghệ

Tauri 2 · Rust (backend: git, worktree, PTY, tiến trình agent, SQLite) · React 19 + TypeScript + Vite (giao diện).

## Yêu cầu máy

- Windows 10/11 x64, WebView2
- Rust 1.96+ và Visual Studio Build Tools (MSVC)
- Node 22+ và npm
- git 2.40+
- `claude` và/hoặc `codex` CLI đã đăng nhập

## Lệnh

Có hiệu lực sau milestone M0.

```bash
npm --prefix ui ci        # cài thư viện giao diện
npm run tauri dev         # chạy app desktop
npm --prefix ui run dev   # chạy giao diện trong trình duyệt với dữ liệu giả
npm run check             # format + clippy + test Rust + typecheck + test UI
```
