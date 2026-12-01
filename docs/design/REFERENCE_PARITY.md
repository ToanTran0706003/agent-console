# Đối chiếu từng chức năng: bản mẫu Agent Console ↔ app tham chiếu

> Quy ước: `Ref` thay cho tên của app tham chiếu trong nhãn giao diện của nó; phần còn lại gọi là "app tham chiếu".

Đo ngày 16/11/2026.
- **App tham chiếu:** đọc từ chính bản cài trên máy (phần giao diện đã giải nén, chỉ đọc). Chi tiết ở `reference-ui-spec.md` (hộp thoại tạo, thanh bên, menu) và `reference-ui-spec-2.md` (chat, terminal, Source Control, bảng phải, Ctrl K, thanh trạng thái, cài đặt).
- **Bản mẫu:** kiểm kê từng nút ở `mockup-inventory.md`: khoảng 250 nút, trong đó khoảng 116 là nút giả (không có xử lý, hoặc giá trị không được đọc).

Ký hiệu:
- ✅ **Giống**
- 🟡 **Gần giống**: có cùng chức năng, khác chi tiết
- 🔵 **Khác có chủ đích**: anh đã yêu cầu, hoặc là điểm riêng của sản phẩm
- ❌ **Thiếu**: app tham chiếu có, bản mẫu không có
- ⚪ **Giả**: có nút nhưng bấm không làm gì
- 🐞 **Lỗi**

---

## 1. Khung cửa sổ, thanh tiêu đề, phím tắt toàn cục

| Chức năng | App tham chiếu | Bản mẫu | Kết luận |
|---|---|---|---|
| Ô tìm kiếm / **Ctrl K** | Bảng "Jump to…": tìm chat, terminal, workspace, task, cài đặt, thao tác. Các nhóm kết quả: Recent Chats & Terminals, Open Tabs, Workspaces, Projects, Tasks, Actions & Settings. Gõ tên mới thì có dòng *Create worktree "{name}"*. Footer: ↑↓ Move, Enter Open, Esc Close | Ô tìm có giao diện, nhưng không bấm được và Ctrl K không gắn | ⚪ Giả |
| Ctrl P (tìm file) | "Go to file…" | Không có | ❌ |
| Ctrl N (tạo worktree) | Có, cả Ctrl Shift N | Có | ✅. 🐞 Vẫn mở khi đang có hộp thoại khác |
| Ctrl B (ẩn/hiện thanh bên) | Ẩn hẳn thanh bên | Nút "Thu gọn" thành dải biểu tượng, không có phím | 🟡 |
| Ctrl Shift ↑/↓ (worktree trước/sau), Alt 1–9, Ctrl T, Ctrl W | Có | Không có | ❌ |
| Đổi ngôn ngữ | Trong Cài đặt › Appearance: 11 ngôn ngữ, **không có tiếng Việt** | Nút VI \| EN trên thanh tiêu đề | 🔵 (anh yêu cầu) |
| Giao diện sáng/tối | Cài đặt: System (mặc định) / Light / Dark | Nút trên thanh tiêu đề và trong Cài đặt | 🟡. 🐞 "Theo hệ thống" luôn ra Sáng |
| Thanh trạng thái (24 px, đáy cửa sổ) | Bên trái: chip mức dùng theo nhà cung cấp (Claude/Codex: % đã dùng, bấm mở bảng Usage). Bên phải: giữ máy thức, Resource Manager (CPU/RAM/phiên/ổ đĩa), Ports, Remote Hosts. Chuột phải để ẩn/hiện từng mục | Không có | ❌ |
| Nút thu nhỏ / phóng to / đóng | Của hệ điều hành | Vẽ hình, không có xử lý | ⚪. Bản desktop sẽ dùng nút thật |
| Thông báo hệ thống | "Agent task complete", "Agent needs input" (bật), không báo khi đang xem đúng worktree đó | Chỉ có một toast mẫu lúc mở app | ❌ |

## 2. Thanh bên trái

| Chức năng | App tham chiếu | Bản mẫu | Kết luận |
|---|---|---|---|
| Khối điều hướng trên cùng | Search · Tasks · Artifacts · Skills · Automations · Ref Mobile | Chỉ có **Xem song song** | 🔵 Xem song song là của riêng mình. ❌ Thiếu Tasks (ticket GitHub/Linear/Jira) |
| Dòng tiêu đề "Workspaces" | Chữ "Workspaces" + nút ⋯ (Group by: None/Status/PR/Project · Sort by: Name/Agent Activity/Recent/Manual · Card layout · Show properties · Hosts) + Add project + **New workspace (+)** + Filter | Chỉ có nhãn "Dự án" | ❌ |
| Bộ lọc | Lọc theo dự án và máy chủ; ẩn workspace đang ngủ, nhánh mặc định, tạo từ CLI… | Bấm vào máy chủ để lọc | 🟡 |
| Phần **Máy chủ** | Chỉ hiện khi có máy từ xa (SSH/Remote Server). Tiêu đề máy chủ dính trên cùng khi cuộn, có ⋯: Re-pair, Rename, Disconnect, Check connection, Manage host, Remove host | Danh sách máy (Windows, WSL…), số phiên, chấm trạng thái, bấm để lọc, nút "Thêm máy chủ" | 🔵 Anh yêu cầu (để dùng máy ảo). ❌ Thiếu menu ⋯ của máy chủ |
| Dòng dự án | Ô biểu tượng 16 px, tên 13 px đậm. Rê chuột hiện: thu gọn · ⋯ · + | Ô chữ cái 28 px, có số "cần bạn". + luôn hiện, ⋯ hiện khi rê chuột | 🟡 Khác kích thước, + luôn hiện, có thêm số đếm |
| Menu ⋯ của dự án | Project Settings · Change Project Icon · — · New group / Move to group / Remove from group · — · Hide non-reference / Show hidden worktrees · — · **Hide from Sidebar** · **Remove Project** | Cài đặt dự án · Màu biểu tượng · Hiện phiên đã xong · Ẩn khỏi thanh bên · Gỡ dự án (bấm 2 lần) | 🟡 ❌ Thiếu nhóm dự án. "Hiện phiên đã xong" khác nghĩa với "Show hidden worktrees". 🐞 Dự án đã gỡ vẫn còn trong Cài đặt › Dự án |
| **Dòng phiên / workspace** | Thẻ 2 dòng: (1) biểu tượng trạng thái + tên 13 px, **đậm khi chưa đọc**, huy hiệu "primary"; (2) tên nhánh 11 px + chip ticket / PR (Open/Draft/Merged) / ghi chú / cổng. Có dòng agent con bên trong và nút "{n} children". Bấm đúp vào tên để đổi tên | 1 dòng: chấm màu + tên | ❌ Thiếu nhiều |
| **Chuột phải vào phiên** | Sleep · Mark Read/Unread · Delete (đỏ, có phím tắt) · — · Edit Details… · Pin · Move to Status ▸ · — · Open in ▸ · Copy ▸ (Path, Name) · Parent & Children ▸ · Project Group ▸ | Không có | ❌ |
| Chọn nhiều (Ctrl/Shift + bấm), kéo để sắp xếp, ghim | Có | Không có | ❌ |
| Trạng thái công việc | Todo · In progress · In review · Done (có nhóm theo trạng thái, bảng kanban) | Chỉ có trạng thái của agent (Đang chạy / Cần bạn / Tạm dừng…) | ❌ |
| Thêm dự án | Browse folder · Clone from URL · Create new project, có bước "Group these repositories?" | Giống | ✅ (thiếu "Other ways to add" cho máy từ xa) |
| Cài đặt, Thu gọn ở đáy | Menu Settings/Help/Feedback ở đáy | Cài đặt + Thu gọn | 🟡 |

## 3. Hộp thoại Tạo worktree

| Chức năng | App tham chiếu | Bản mẫu | Kết luận |
|---|---|---|---|
| Bố cục, nhãn, [Optional], phím tắt, tên sinh vật biển, đổi tên theo tin nhắn đầu | Xem `reference-ui-spec.md` §1 | Làm theo | ✅ |
| "Từ nhánh" (Branch from) | Quyết định nhánh gốc của worktree | Chỉ hiện trong dòng "Đang tạo worktree … từ X" | ⚪ Một nửa |
| Chọn Agent | Mỗi agent khởi chạy khác nhau, có chọn model | Chỉ "Terminal trống" tạo ra khác biệt; Nhóm agent / Claude / Codex cho ra cùng một phiên | ⚪ Một nửa |
| Worktree cha | Lồng phiên dưới phiên cha trên thanh bên | Không được đọc | ⚪ |
| Ghi chú | Hiện trên thẻ workspace và trong "Edit Details" | Có lưu nhưng không hiện ở đâu | ⚪ |
| Chạy trên (Run on) | Danh sách máy + "Add host" + "Set project location" | Danh sách máy | 🟡 |
| Tab GitHub / Linear / GitLab, ô gợi ý "Use … as workspace name", setup script, sparse checkout, "Create more" | Có | Không có | ❌ (cần kết nối thật) |
| Dạng phiên Tin nhắn \| Terminal | Đặt trong Cài đặt › Agents, "Open agents as" | Công tắc ngay trong hộp thoại | 🔵 |
| Nhánh đã có: radio **"Branch for this worktree"** | Khi nhánh sắp dùng đã tồn tại: "New branch" (ô "New branch name", gợi ý "Automatic name") hoặc "Existing branch" ("New commits go on this branch.") | ✅ Có từ 17/11/2026 (S-CW-10): lõi trả `session_branch_plan`, hộp thoại hỏi khi gõ. Nhánh đang được worktree khác checkout: báo lý do, nút Tạo tắt khi chọn "Nhánh có sẵn" | ✅ |

## 4. Khu vực chính: một phiên

| Chức năng | App tham chiếu | Bản mẫu | Kết luận |
|---|---|---|---|
| Cấu trúc | Mỗi workspace có **nhiều tab** (terminal, chat, trình duyệt, markdown), chia khung được. Nút "+" mở: New Terminal (PowerShell/CMD/Git Bash/WSL) · New Browser Tab · New Markdown · Launch agent | Mỗi phiên cố định 3 tab: Chat / Terminal / Thay đổi | 🔵/❌ Bản mẫu đơn giản hơn. Thiếu tab trình duyệt, nhiều terminal, chia khung |
| Chuyển Chat ↔ Terminal | Chuột phải tab: "Continue in Chat UI / with Terminal Agent", phím Ctrl Shift J. **Mặc định là Terminal** | Hai tab luôn có; dạng phiên chọn lúc tạo, mặc định Tin nhắn | 🟡 / 🔵 |
| Ô soạn tin | "Ask anything, @ to mention files, / for commands". Có đính kèm (kéo thả, dán), các nút chọn **Model · Effort · Fast · Plan · Permissions**, chip nhánh, đồng hồ context ("Context X of Y tokens") | Ô nhập + đính kèm (giả) + gửi | ❌ Thiếu Model/Effort/Permissions, @ file, / lệnh. ⚪ Đính kèm giả. 🐞 Tab không tới được nút Gửi/Đính kèm |
| Gửi / Dừng | **Một nút tròn**: khi agent đang chạy thì thành "Stop the agent" | Nút Gửi; Dừng / Ngắt / Tạm dừng nằm trên đầu khung chat | 🟡. 🐞 Nút ghi "Ngắt (Esc)" nhưng phím Esc không ngắt |
| Tin nhắn chờ khi agent đang chạy | **Queue** (Enter) và **Steer** (Ctrl Enter, chen vào lượt đang chạy). Thẻ tin nhắn chờ có Send / Steer / Edit / Delete / kéo sắp xếp / Clear all | Tin nhắn hiện "đang chờ" rồi tự gửi | 🟡 Thiếu Steer và quản lý hàng chờ |
| **Thẻ xin quyền** | "Needs access to …" · Allow / Deny + lý do. Claude tự từ chối sau 2 phút (có đếm ngược). Sau khi trả lời: "Allowed by you" | Cho phép một lần (A) · Luôn cho phép trong phiên · Từ chối (D), kèm nhãn mức rủi ro | 🟡 ⚪ "Luôn cho phép" không nhớ gì. ❌ Thiếu lý do, đếm ngược. 🔵 Nhãn rủi ro là của riêng mình |
| Chế độ quyền | Ask for approval · Accept edits · Approve for me · Full access (mặc định **Full access**) | Theo chính sách dự án, không chọn được trong phiên | ❌ |
| Bản ghi hội thoại | Gom các lần chạy công cụ ("Ran 3 commands, Edited 2 files"), "Thought for …", thẻ diff cuối lượt, PR đã mở, kết quả CI. **Rewind to here**, Fork, Jump to latest, mốc "New" | Bong bóng tin nhắn, thẻ có thể mở, thẻ kế hoạch, nút trả lời nhanh, tài liệu xem được | 🟡 ❌ Thiếu Rewind/Fork/gom công cụ |
| Màu trạng thái | Đang làm: **spinner vàng** · Cần quyền: **cam** · Lỗi: **đỏ** · Xong: **xanh ngọc** · Bị ngắt: xám | Đang chạy: **xanh lá** · Cần bạn: đỏ · Tạm dừng: vàng | 🟡 **Ngược nghĩa**: xanh lá của mình là "đang chạy", của app tham chiếu là "xong" |
| Tab chưa đọc | Biểu tượng vàng "Unread agent completion" | Không có | ❌ |
| Tạm dừng / Tiếp tục | Không có. Thay vào đó là **Sleep** cả workspace ("Sleeping — click to resume") | Tạm dừng, Tiếp tục, Chạy ngay, Đổi tài khoản, Bỏ khỏi hàng đợi, Mở lại | 🔵 Hàng đợi và tài khoản là của riêng mình |
| Tab Terminal | Terminal thật (xterm) | Chữ mẫu; phiên dạng Terminal gõ được | 🟡 (bản mẫu) |
| Tab Thay đổi ↔ **Source Control** | Bảng bên phải (Ctrl Shift G): nhóm file Unresolved / Changes / Staged / Committed; Stage, Unstage, Discard; ô commit có **AI viết commit message**; nút chính tự đổi theo trạng thái git: Stage All → Commit → Publish → Push/Sync → **Create PR**; diff Inline / Side by side; **ghi chú lên dòng diff rồi gửi cho agent** | Lệnh commit soạn sẵn (nút Copy giả), danh sách file + diff mở/đóng, "Mở trong VS Code" (giả) | ❌ Thiếu nhiều. ⚪ Copy, VS Code giả. 🔵 Mặc định "anh tự commit" theo luật dự án |
| **App thật (17/11/2026): Thay đổi nằm trong bảng bên phải** | Source Control là một tab của bảng bên phải (Ctrl Shift G). Bấm file mở diff thành một **tab trình soạn thảo** ở khu vực chính | Bảng Chi tiết có tab **Chi tiết \| Thay đổi** (huy hiệu số file đã đổi, tính cả khi đang ở tab Chi tiết). **Ctrl Shift G** mở bảng ở tab Thay đổi. Bấm file mở diff ở khu vực chính thay cho chat/terminal, có "← Quay lại chat/terminal". Diff đi theo file khi stage, tự đóng khi file hết thay đổi | ✅ theo app tham chiếu (anh quyết 17/11/2026). Chưa có: nhóm "Committed on Branch", xem dạng cây, Side by side, mở nhiều diff cùng lúc |
| **App thật (17/11/2026): bỏ dải tab Chat \| Terminal \| Thay đổi** | Mỗi workspace có nhiều tab; một chat là một tab, một terminal là một tab khác | Mỗi phiên chỉ hiện đúng dạng lúc tạo: chat ra chat, terminal ra terminal. Chat không còn tab Terminal (shell phụ): core vẫn hỗ trợ, giao diện không gọi | 🔵 Đơn giản hơn app tham chiếu có chủ đích (anh quyết 17/11/2026) |
| **App thật (17/11/2026): tab Tệp (Explorer)** | Explorer (Ctrl Shift E): cây thư mục của workspace, bấm mở file thành tab, chuột phải có Copy path / Open in Terminal; có lọc theo tên, Refresh, Collapse All, Show Dotfiles / Show Git Ignored Files, tìm trong nội dung | Tab **Tệp** trong bảng Chi tiết: cây thư mục của phiên (worktree, hoặc thư mục dự án), mở thư mục mới đọc, bỏ `.git` và file git bỏ qua, file đã đổi có chữ cái + màu như tab Thay đổi, ô lọc theo tên trên cả thư mục, bàn phím theo kiểu ARIA tree. Bấm file mở trình xem chỉ-đọc ở khu vực chính (số dòng, Markdown render; file nhị phân hoặc trên 1 MB chỉ báo lý do). Chuột phải: Sao chép đường dẫn, Mở trong VS Code | ✅ phần cốt lõi (anh yêu cầu 17/11/2026). Chưa có: Ctrl Shift E, Collapse All, tìm trong nội dung, bật/tắt file bị git bỏ qua và dotfile, tạo/xóa/đổi tên file, mở nhiều file cùng lúc |
| Bảng bên phải | Explorer · Agents (lịch sử phiên) · Source Control · Checks (Fix With AI) · Ports | Chi tiết: Việc · Môi trường · Bảo vệ · Đội | 🔵 Hoàn toàn khác. ⚪ Nút Terminal/Snapshot/Reset và "Đóng phiên" giả |
| Dải cảnh báo xung đột | Không có dạng dải | Hiện 2 lần (dải vàng + dòng đỏ trong chat) | 🟡 Trùng lặp |

## 5. Xem song song

| Chức năng | App tham chiếu | Bản mẫu | Kết luận |
|---|---|---|---|
| Thấy mọi phiên cùng lúc, trả lời tại chỗ | Không có màn tương đương. App tham chiếu dùng: sắp xếp "Agent Activity" (phiên cần chú ý lên đầu), nhóm "Recent Chats" trong Ctrl K, thông báo, và chia khung trong một workspace | Lưới mọi phiên, lọc, cho phép hàng loạt lệnh rủi ro thấp, phím A/D/1–9/R/O | 🔵 Điểm riêng của sản phẩm, giữ. 🐞 J/K chỉ nhận chữ thường |

## 6. Cài đặt

| Chức năng | App tham chiếu | Bản mẫu | Kết luận |
|---|---|---|---|
| Cấu trúc | Trang riêng có "Back to app", ô tìm (Ctrl F). Nhóm: AI Capabilities (Agents, AI Provider Accounts…) · Set Up (General, Workspace Cleanup, Integrations) · Workflows (Git & Source Control, Task Sources, Terminal…) · Interface (Appearance, Chat UI, Notifications, Shortcuts, Stats & Usage) · Remote Hosts (SSH) · Privacy · Advanced · Experimental · Projects | 12 mục: Giao diện & phím tắt, Thông báo, Tài khoản AI, Bí mật, Tích hợp, Dự án, Môi trường, Chính sách duyệt, Bảo vệ, Lưu trữ, Sức khoẻ hệ thống, Giới thiệu | 🟡 Khác tổ chức. ❌ Thiếu ô tìm |
| Nút có tác dụng thật | Tất cả | Chỉ **Theme, Ngôn ngữ, "Số phiên tối đa"**. Khoảng 100 nút còn lại giả | ⚪ |
| Agents | Danh sách agent đã cài (tự dò), Set as default, lệnh/đối số/môi trường, "Open agents as" Chat/Terminal, quyền mặc định | Không có trang Agents (bánh răng ở hộp thoại tạo mở trang Tài khoản AI) | ❌ |
| Git | Tiền tố nhánh (git-username/custom/none), tự đổi tên nhánh, base ref, AI viết commit | Nằm trong cấu hình dự án | ❌ |
| Thông báo | Task complete / Needs input / Terminal bell, âm thanh, "Send test notification" | 13 công tắc giả | ⚪ |
| Phím tắt | Danh sách tìm được, đổi phím được | Danh sách tĩnh 4 phím (2 phím không gắn) | ⚪ |
| Bí mật, Bảo vệ, Lưu trữ, Sức khoẻ hệ thống, Môi trường (máy ảo/sandbox) | Không có (app tham chiếu có Workspace Cleanup, Resource Manager, Experimental "Ephemeral VMs", "WSL hosts") | Có, hầu hết là nút giả | 🔵 Riêng, nhưng nhiều và đang giả |

---

## Tổng hợp

- **Giống app tham chiếu:** hộp thoại Tạo worktree, luồng Thêm dự án, menu ⋯ của dự án (phần lớn).
- **Khác có chủ đích, đề xuất giữ:** Xem song song · tiếng Việt · phần Máy chủ · dạng Tin nhắn mặc định · nhãn rủi ro + cho phép hàng loạt · hàng đợi / tài khoản · "anh tự commit".
- **Lệch lớn nhất so với app tham chiếu:**
  - Ctrl K
  - Thẻ phiên 2 dòng, chuột phải, chưa đọc
  - Màu trạng thái ngược nghĩa
  - Ô soạn tin thiếu Model / Quyền / Dừng / Steer
  - Source Control
  - Thanh trạng thái (mức dùng)
  - Nhiều tab trong một phiên
- **Nút giả:** khoảng 116, chủ yếu trong Cài đặt.

## Đề xuất thứ tự sửa

1. **Lỗi nhỏ, sửa ngay:**
   - Esc chưa ngắt agent
   - "Theo hệ thống" luôn ra Sáng
   - J/K chỉ nhận chữ thường
   - A/D chạy cả khi đang ở trong hộp thoại
   - Ctrl N mở chồng lên hộp thoại khác
   - Dự án đã gỡ vẫn còn trong Cài đặt
   - Tab không tới được nút Gửi
   - "Từ nhánh" và lựa chọn Agent không có tác dụng
   - Worktree cha và Ghi chú không dùng tới
2. **Giống app tham chiếu, giá trị cao:**
   - Ctrl K "Jump to…"
   - Thẻ phiên 2 dòng (tên đậm khi chưa đọc, dòng nhánh + chip)
   - Menu chuột phải trên phiên
   - Màu trạng thái theo app tham chiếu
   - Nút Gửi biến thành Dừng
   - Queue / Steer
   - Thẻ xin quyền có lý do
3. **Lớn hơn:**
   - Source Control thay tab Thay đổi
   - Thanh trạng thái có chip mức dùng
   - Cài đặt theo nhóm của app tham chiếu: thêm trang Agents, bỏ hoặc gộp các mục giả
4. **Cân nhắc sau:** nhiều tab + chia khung trong một phiên, tab Tasks, nhóm dự án, Sleep.
