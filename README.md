# Agent Console

Ứng dụng desktop Windows để chạy và giám sát nhiều phiên AI coding (Claude Code, Codex) cùng lúc. Mỗi phiên làm trong một git worktree riêng. Bạn thấy ngay phiên nào cần mình, trả lời ngay tại chỗ, và xem lại thay đổi của từng phiên.

> Trạng thái: các milestone M0–M9 đã có code và test; Cài đặt đã đủ các nhóm. Tên sản phẩm "Agent Console" vẫn là tạm.

| Tài liệu | Nội dung |
|---|---|
| [docs/plans/ROADMAP.md](docs/plans/ROADMAP.md) | Lộ trình và danh sách task |
| [docs/product/SPEC.md](docs/product/SPEC.md) | Đặc tả sản phẩm |
| [docs/architecture/ARCHITECTURE.md](docs/architecture/ARCHITECTURE.md) | Kiến trúc, mô hình dữ liệu, hợp đồng IPC |
| [docs/architecture/PROTOCOLS.md](docs/architecture/PROTOCOLS.md) | Giao thức Claude Code / Codex đo thật |
| [docs/design/](docs/design/) | DESIGN_SYSTEM.md, các bản audit giao diện |
| [docs/reviews/](docs/reviews/) | Review Rust, E2E, hiệu năng (PERF.md), dependency |
| [AGENTS.md](AGENTS.md) | Luật cho agent lập trình (Codex, Claude) |

## Công nghệ

Tauri 2 · Rust (backend: git, worktree, PTY, tiến trình agent, SQLite) · React 19 + TypeScript + Vite (giao diện).

## Dựng trên máy mới (kể cả máy ảo)

Source không phụ thuộc máy nào: không có đường dẫn hay tên người dùng cố định, test chạy trong thư mục tạm với agent giả. `scripts/portability.test.mjs` (nằm trong `npm run check`) báo đỏ nếu một file trong repo chứa đường dẫn home hoặc email git của máy đang chạy.

**Cấu hình tối thiểu:** 4 vCPU, 8 GB RAM (16 GB cho thoải mái), 30 GB đĩa trống (thư mục `target/` của Rust lên tới khoảng 18 GB).

**Cài một lần:**

| Phần mềm | Ghi chú |
|---|---|
| Windows 10/11 x64 | Windows Server/LTSC: cài thêm WebView2 Evergreen Runtime (Windows 11 có sẵn) |
| Visual Studio Build Tools 2022 | Workload "Desktop development with C++" (MSVC + Windows SDK) |
| Rust qua `rustup` | `rust-toolchain.toml` ghim 1.96; rustup tự tải đúng bản ở lần build đầu |
| Node 22+ và npm | |
| Git for Windows 2.40+ | Có kèm Git Bash (dùng khi chọn shell Git Bash) |
| `claude` / `codex` CLI | Chỉ cần để chạy phiên thật. Test không cần CLI, không cần đăng nhập |

**Lệnh:**

```bash
npm ci                    # Tauri CLI
npm --prefix ui ci        # thư viện giao diện
npm run check             # format + clippy + test Rust + typecheck + test UI (lần đầu cần mạng để tải crate)
npm run tauri dev         # chạy app desktop
npm --prefix ui run dev   # chỉ giao diện, trong trình duyệt, dữ liệu giả
```

**Máy nhỏ (dễ hết RAM khi build Rust song song):** đặt `CARGO_BUILD_JOBS=2` và `VITEST_MAX_WORKERS=2` trước `npm run check`.

**Dữ liệu app:** `%APPDATA%\com.agentconsole.app`. Bản dev và bản cài dùng chung định danh này, nên mở lần thứ hai chỉ đưa cửa sổ đang chạy lên trước.

**Công cụ tuỳ chọn:**

- PostgreSQL 14+ (chỉ phần binary): cho test của tính năng Cơ sở dữ liệu. Test tự dựng một cluster tạm trong thư mục tạm và không chạm server nào có sẵn. Thứ tự dò: biến `AC_PG_BIN` → `PATH` → `%ProgramFiles%\PostgreSQL\<bản mới nhất>\bin`. Không có thì các test đó bỏ qua và ghi rõ lý do.
- `AC_LIVE=1`: chạy thêm `crates/ac-core/tests/live_agents.rs` với CLI thật. Cần đăng nhập và tốn hạn mức, nên mặc định tắt.
- `tools/e2e-*.mjs`: lái app thật qua Edge/WebView2 bằng `playwright-core` (không phải dependency của dự án). Cách dùng ở đầu mỗi file.
