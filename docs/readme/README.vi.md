<h1 align="center">
  <img src="../assets/readme/icon.png" alt="" width="64" valign="middle" /> Termplex
</h1>

<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-2bb5e0?style=flat-square" alt="Windows 10 và 11" />
  <img src="https://img.shields.io/badge/agents-Claude%20Code%20%C2%B7%20Codex-555?style=flat-square" alt="Agent: Claude Code và Codex" />
  <img src="https://img.shields.io/badge/built%20with-Tauri%202%20%C2%B7%20Rust%20%C2%B7%20React-555?style=flat-square" alt="Viết bằng Tauri 2, Rust và React" />
  <img src="https://img.shields.io/badge/status-pre--release-555?style=flat-square" alt="Trạng thái: chưa phát hành" />
  <a href="https://github.com/ToanTran0706003/agent-console/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/ToanTran0706003/agent-console/ci.yml?branch=main&style=flat-square&label=CI" alt="Trạng thái CI" /></a>
</p>

<p align="center">
  <sub><a href="../../README.md">English</a> · Tiếng Việt</sub>
</p>

<h2 align="center">Nhiều agent lập trình. Một cửa sổ. Mỗi phiên một worktree riêng.</h2>

<p align="center">
  Termplex chạy Claude Code và Codex song song trên Windows. Mỗi phiên làm việc trong một git worktree riêng, nên các
  agent không giẫm chân nhau. Nhìn một lần là biết phiên nào đang chạy, phiên nào đã xong, phiên nào cần bạn. Bạn trả lời
  ngay chỗ agent hỏi, rồi xem lại thay đổi trước khi chúng vào nhánh của bạn.
</p>

<h3 align="center"><a href="#cài-đặt"><ins>Cài đặt</ins></a> &nbsp;·&nbsp; <a href="#dựng-từ-mã-nguồn"><ins>Dựng từ mã nguồn</ins></a></h3>

## Tính năng

### Chat hoặc terminal

Chạy phiên dạng chat: câu trả lời hiện dần, mỗi lần agent gọi công cụ là một dòng mảnh bấm vào để xem, lượt đã xong gói
lại sau một dòng, diff từng file, dán ảnh, và tin nhắn tự xếp hàng khi agent đang làm. Hoặc chạy chính CLI trong
terminal. Bạn chọn cho từng phiên.

### Trả lời ngay chỗ agent hỏi

Phiên cần bạn có dấu ◆ ở thanh bên, thanh tiêu đề và thanh trạng thái. Yêu cầu của nó nằm ngay trên ô trả lời, kèm
đúng câu lệnh. Bấm A để cho phép, D để từ chối, ngay tại đó.

### Xem lại mọi thay đổi

Việc của mỗi phiên nằm trên nhánh riêng của nó. Tab Thay đổi liệt kê mọi file agent đã sửa, kèm diff. Commit và đồng bộ
khi bạn thấy ổn.

### Xem song song

Xem song song đặt mọi phiên chưa xong vào một lưới thẻ cao bằng nhau. Lọc ra những phiên cần bạn và làm bằng bàn phím:
A cho phép, D từ chối, R trả lời, O mở phiên.

### Nhóm agent

Một phiên chat chính có thể mở các phiên worker, mỗi phiên một worktree riêng, sau khi bạn đồng ý. Một nút ở cuối
cuộc trò chuyện liệt kê các worker và việc chúng cần bạn, và dừng cả nhóm khi bấm hai lần.

### PostgreSQL có sẵn

Duyệt schema và bảng, chạy truy vấn (chỉ đọc cho tới khi bạn cho phép ghi với một kết nối), xem kế hoạch truy vấn và xuất
kết quả. Cho agent đọc cơ sở dữ liệu thì chưa có.

**Và thêm:**

- Phiên terminal trên WSL, máy SSH và Docker, giữ sống trong tmux; phiên trên WSL và SSH tự nối lại khi rớt mạng.
  **Thử nghiệm trong 0.3.0:** các phiên này đã qua test tự động nhưng chưa được chạy trên máy thật. Gặp lỗi, hãy báo
  trong mục Issues của repo.
- CPU, RAM và ổ đĩa của từng máy, cùng hạn mức Claude và Codex của bạn, ngay trên thanh trạng thái.
- Bảng lệnh (Ctrl K) để tìm tab đang mở, phiên, dự án và cài đặt.
- Tiếng Việt và tiếng Anh, giao diện tối và sáng, dùng được mọi phông đã cài. Phông đủ dấu tiếng Việt được xếp lên đầu.

## Agent hỗ trợ

| Agent | Chat | Terminal |
|---|:---:|:---:|
| [Claude Code](https://docs.anthropic.com/en/docs/claude-code) | ✓ | ✓ |
| [Codex CLI](https://github.com/openai/codex) | ✓ | ✓ |
| Shell thường (PowerShell, Git Bash, WSL) | | ✓ |

Termplex chạy các CLI bạn đã có, đăng nhập bằng tài khoản của chính bạn. Termplex không kèm và không trung chuyển mô
hình nào.

## Có gì mới trong 0.3.0

- Giao diện kiểu Mac sáng và tối. Mỗi worktree là một không gian làm việc có dải tab riêng trên thanh tiêu đề: phiên của
  nó, cùng các tệp và diff bạn mở từ phiên đó. Chuyển không gian không cho phiên nào ngủ.
- Chat gọn hơn: mỗi lần gọi công cụ là một dòng mảnh, lượt đã xong gói lại sau một dòng.
- Menu model có danh sách model thật của agent, chỉ các mức suy luận model đó hỗ trợ, cùng công tắc Nhanh và Ultracode
  khi model có.
- Tab terminal trong mọi không gian làm việc (Ctrl+T), cả trong worktree WSL (Ubuntu), có hỏi trước khi dừng lệnh đang
  chạy.
- Menu tab mới ở nút +: chạy Claude hoặc Codex ngay trong worktree đang mở, dạng chat hay terminal, và chọn trước model
  cùng mức suy luận nếu muốn.
- Nhiều agent trong một worktree là một thẻ ở thanh bên, có dòng gọn cho trạng thái của từng agent.
- Nhẹ hơn khi nhiều agent chạy cùng lúc: năm thay đổi giảm việc cửa sổ phải làm khi nhiều agent chạy cùng lúc.
- Phiên mới trên máy này mà không lưu được thì không để lại worktree hay nhánh nào.
- Cài đặt chia năm nhóm; thay đổi tự lưu.

Danh sách đầy đủ nằm trong [CHANGELOG](../../CHANGELOG.md) (tiếng Việt) và [docs/RELEASE.md](../RELEASE.md#release-scope) (tiếng Anh).

## Cài đặt

Tải `Termplex_0.3.0_x64-setup.exe` và `SHA256SUMS.txt` từ
[trang GitHub Releases công khai của Termplex](https://github.com/ToanTran0706003/agent-console/releases); mở mục 0.3.0.
Không cần đăng nhập GitHub. Bộ cài Windows (x64) cài cho người dùng hiện tại, không cần quyền quản trị.

Trước khi mở bộ cài, kiểm tra SHA-256 bằng PowerShell, trong thư mục vừa tải về:

```powershell
Get-FileHash -Algorithm SHA256 .\Termplex_0.3.0_x64-setup.exe
Get-Content .\SHA256SUMS.txt
```

Giá trị `Hash` phải khớp với dòng của `Termplex_0.3.0_x64-setup.exe` trong `SHA256SUMS.txt` (không phân biệt chữ hoa,
chữ thường). Nếu khác, đừng chạy tệp đó; hãy tải lại từ trang Releases.

Bộ cài chưa ký số. Nếu Windows SmartScreen cảnh báo khi bạn mở nó:

- **Tiếng Việt:** chọn **Thông tin bổ sung** → **Vẫn chạy**.
- **English:** choose **More info** → **Run anyway**.

Nếu bạn đang dùng bản beta Agent Console, làm theo
[Before installing over the beta](../RELEASE.md#before-installing-over-the-beta) (tiếng Anh) trước: đóng mọi cửa sổ
ứng dụng và bản dev, gỡ bản beta, và không chọn **Delete the application data** khi gỡ. Rồi chạy bộ cài Termplex.

**Cần có:** Windows 10 hoặc 11 (x64), Git for Windows, và CLI `claude` hoặc `codex` đã đăng nhập. Phiên trên máy khác
cần thêm WSL hoặc một máy SSH có tmux.

## Dựng từ mã nguồn

Mã nguồn không gắn với máy nào: không có đường dẫn hay tên người dùng cố định, test chạy trong thư mục tạm với agent
giả. `scripts/portability.test.mjs` (nằm trong `npm run check`) báo đỏ nếu một file chứa đường dẫn home hoặc email git
của máy đang chạy.

**Cấu hình tối thiểu:** 4 vCPU, 8 GB RAM (16 GB cho thoải mái), 30 GB đĩa trống. Thư mục `target/` của Rust lên tới
khoảng 18 GB.

| Cài một lần | Ghi chú |
|---|---|
| Windows 10/11 x64 | Windows Server/LTSC: cài thêm WebView2 Evergreen Runtime (Windows 11 có sẵn) |
| Visual Studio Build Tools 2022 | Workload "Desktop development with C++" (MSVC và Windows SDK) |
| Rust qua `rustup` | `rust-toolchain.toml` ghim 1.96; rustup tự tải đúng bản ở lần build đầu |
| Node 22+ và npm | |
| Git for Windows 2.40+ | Có kèm Git Bash (dùng khi chọn shell Git Bash) |
| CLI `claude` / `codex` | Chỉ cần để chạy phiên thật. Test không cần CLI, không cần đăng nhập |

```bash
npm ci                    # Tauri CLI
npm --prefix ui ci        # thư viện giao diện
npm run check             # format + clippy + test Rust + typecheck + test UI (lần đầu cần mạng để tải crate)
npm run tauri dev         # chạy app desktop
npm --prefix ui run dev   # chỉ giao diện, trong trình duyệt, dữ liệu giả
```

- **Máy nhỏ** dễ hết RAM khi build Rust song song. Đặt `CARGO_BUILD_JOBS=2` và `VITEST_MAX_WORKERS=2` trước
  `npm run check`.
- **Dữ liệu app** nằm ở `%APPDATA%\com.agentconsole.app`. Bản dev và bản cài dùng chung định danh này, nên mở lần thứ
  hai chỉ đưa cửa sổ đang chạy lên trước.
- **PostgreSQL 14+** (chỉ phần binary) dùng cho test của tính năng Cơ sở dữ liệu. Test tự dựng một cluster tạm trong
  thư mục tạm và không chạm server nào có sẵn. Thứ tự dò: `AC_PG_BIN`, rồi `PATH`, rồi
  `%ProgramFiles%\PostgreSQL\<bản mới nhất>\bin`. Không có thì các test đó bỏ qua và ghi rõ lý do.
- **`AC_LIVE=1`** chạy thêm `crates/ac-core/tests/live_agents.rs` với CLI thật. Cần đăng nhập và tốn hạn mức, nên mặc
  định tắt.
- **`tools/e2e-*.mjs`** lái app thật qua Edge/WebView2 bằng `playwright-core` (không phải dependency của dự án). Cách
  dùng ghi ở đầu mỗi file.

## Tài liệu

| Tài liệu | Nội dung |
|---|---|
| [docs/product/SPEC.md](../product/SPEC.md) | Đặc tả sản phẩm |
| [docs/architecture/ARCHITECTURE.md](../architecture/ARCHITECTURE.md) | Kiến trúc, mô hình dữ liệu, hợp đồng IPC |
| [docs/architecture/PROTOCOLS.md](../architecture/PROTOCOLS.md) | Giao thức Claude Code và Codex, đo thật |
| [docs/design/](../design/) | Hệ thống thiết kế, nhận diện, các bản audit giao diện |
| [docs/plans/ROADMAP.md](../plans/ROADMAP.md) | Lộ trình và danh sách task |
| [docs/reviews/](../reviews/) | Review Rust, E2E, hiệu năng, dependency |
| [AGENTS.md](../../AGENTS.md) | Luật cho agent lập trình (Codex, Claude) làm trên repo này |
| [CONTRIBUTING.md](../../CONTRIBUTING.md) | Cách build, chạy test và gửi thay đổi (tiếng Anh) |
| [SECURITY.md](../../SECURITY.md) | Cách báo lỗi bảo mật một cách riêng tư (tiếng Anh) |

## Giấy phép

Termplex phát hành theo [giấy phép MIT](../../LICENSE).
