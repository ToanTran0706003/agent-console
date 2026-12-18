# Lộ trình triển khai — Agent Console v1

Lập ngày 16/11/2026 từ bản mẫu mới nhất (`docs/design/mockup.html`), bảng đối chiếu app tham chiếu (`docs/design/REFERENCE_PARITY.md`) và kết quả kiểm kê (`docs/product/AUDIT.md`).

- Đặc tả: `docs/product/SPEC.md` (mã yêu cầu `S-…`).
- Kiến trúc và tên/kiểu/IPC bắt buộc: `docs/architecture/ARCHITECTURE.md`.
- Giao thức Claude/Codex đo thật: `docs/architecture/PROTOCOLS.md`.

**Cách dùng với Codex:** mỗi lần giao 1 task, ví dụ *"Làm task M2-T05 theo docs/plans/M2-worktrees-sessions.md, tuân thủ AGENTS.md"*. Codex sẽ:
- viết test đỏ, code cho xanh, chạy `npm run check`;
- đánh dấu ✔ ở cả plan và file này;
- commit 1 lần trên nhánh `m2/t05-…`.

Anh review rồi merge vào `main`.

Ký hiệu cột "Song song": các milestone có cùng chữ cái làm song song được, trên các nhánh khác nhau, sau khi milestone phụ thuộc đã xong.

Chữ D: M11 song song với M10, chỉ ở các task đánh dấu ∥M10 trong plan (không chung file).

Chữ E: M12 song song với M11, chỉ ở các task đánh dấu ∥M11 trong plan (không chung file, không chờ task M11 nào).

Chữ F: M13 song song với M12, chỉ ở các task đánh dấu ∥M12 trong plan (không chung file, không chờ task M12 nào đang mở).

Chữ G: M14 song song với M13, chỉ ở các task đánh dấu ∥M13 trong plan (không chung file, không chờ task M13 nào đang mở).

Chữ H: M15 song song với M13 và M14, chỉ ở các task đánh dấu ∥M13/M14 trong plan (không chung file, không chờ task M13/M14 nào đang mở).

Chữ I: M17 và M18 song song với nhau và với M13–M16, chỉ ở các task đánh dấu ∥ trong plan (không chung file dùng chung: `main.rs`, `ui/src/ipc/*`, `model.rs`, bindings, `App.tsx`; không chờ task đang mở của milestone khác). Task đụng file của M16 (ô soạn tin, transcript, thẻ phiên, mã lỗi) gộp sau task M16 tương ứng.
Chữ K: M19 làm ngay sau M13 (người dùng duyệt 25/11/2026: ưu tiên app desktop), trước M14; không song song với milestone khác.

M21 (Chống đơ) làm ngay sau khi bỏ M15 (26/11/2026); trong M21, lane R (Rust) và lane U (giao diện) chạy song song. M20 chạy hai lane để phát hành sớm (người dùng chốt 27/11/2026): lane B (Codex M20B) bắt đầu ngay khi M20-T00 merge, trong lúc M21 còn chạy, với phần nền T01 → T01b → T02 → T03 rồi Cài đặt, máy, Cơ sở dữ liệu; lane U của M21 thành lane A sau M21-T08b. Khi một task M21 và một task M20 sửa chung tệp, task M21 đi trước. M21-T10b chạy khi lane R xong, lúc không có task M20 nào đang mở. Sau M21 và M20 là M22 **Phát hành bản đầu** (người dùng chốt 27/11/2026, plan [M22-first-release.md](M22-first-release.md)): tên Termplex (đổi trong M20, mã định danh com.agentconsole.app giữ nguyên), bộ cài chưa ký số (không mua gì), GitHub Release trong repo riêng tư hiện tại. Rồi M23 **Terminal cho developer** (người dùng duyệt 27/11/2026, chưa lập plan): copy từ vim/tmux trên máy xa về clipboard Windows (OSC 52); danh sách phiên tmux có sẵn của từng máy, bấm là vào, kèm lệnh chạy khi mở; nhảy giữa các lệnh đã chạy, copy output của một lệnh, đánh dấu lệnh lỗi (OSC 133); gõ cùng lúc vào nhiều terminal. M24 **Chống đơ đợt 2** (người dùng chốt 01/12/2026) chạy song song với M20 và phải xong trước M22: nó mở lại 5 ngân sách tốc độ mà M21-T10b chưa đạt (plan [M24-no-freeze-2.md](M24-no-freeze-2.md)).

Chữ J: M16 song song với M13 và M14, chỉ ở các task đánh dấu ∥M13/M14 trong plan (không chung file, không chờ task M13/M14 nào đang mở). M16 là ưu tiên cao nhất (người dùng duyệt 23/11/2026).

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
| M10 | Nhóm agent: sub-agent sống, kiểu cuộc họp, hàng "Cần bạn", worker qua MCP loopback, dạng Terminal | M9 | – | [M10-agent-team.md](M10-agent-team.md) |
| M11 | Máy ảo & tài nguyên: đo CPU/RAM/đĩa/mạng máy này, host, từng phiên; thông tin VM; phiên Terminal trên WSL/SSH/Docker, tmux, port, VS Code Remote | M10 (T05, T23); phần đo (T01–T04, T06) song song M10; phần máy từ xa sau M10 | D | [M11-vm-resources.md](M11-vm-resources.md) |
| M12 | Phòng họp AI: Claude và Codex phân tích một vấn đề như hai bên ngang hàng, chỉ đọc; vòng 1 mù, phản biện, chen lời @Claude/@Codex, biên bản do một bên viết, xuất Markdown, chuyển cho nhóm agent | M10 (đã xong); song song M11 ở các task ∥M11 | E | [M12-ai-meeting.md](M12-ai-meeting.md) |
| M13 | Máy Ubuntu: khôi phục & an toàn: mã boot, sổ phiên đã mất + khôi phục đúng hội thoại, khôi phục cả nhóm agent, sức khoẻ Ubuntu, khởi động lại máy SSH an toàn (chờ lượt agent xong), watchdog theo host và theo phiên, giới hạn chỉ cảnh báo, tinh chỉnh terminal tmux, tự nối lại SSH, trợ giúp khoá SSH | M11 (T06, T09, T15–T19, T22; khôi phục nhóm trên máy từ xa chờ M11-T23); song song M12 ở các task ∥M12 | F | [M13-ubuntu-hosts.md](M13-ubuntu-hosts.md) |
| M14 | Vận hành máy Ubuntu: chuẩn bị máy một lần bấm, quản lý distro WSL (khởi động/dừng/xuất/nhập/nhân bản), sao lưu công việc trước thao tác rủi ro, gợi ý máy và giữ worker theo tải, tự nhận dev server, dọn đĩa có xác nhận | M13 (T13, T14, T16, T22), M11 (T04, T05, T16, T18, T19); worker trên máy từ xa chờ M11-T23; song song M13 ở các task ∥M13 | G | [M14-ubuntu-ops.md](M14-ubuntu-ops.md) |
| M15 | **Đã bỏ 26/11/2026 (người dùng).** Chuyển agent trong phiên: một phiên Chat đổi Claude ↔ Codex (hoặc đổi tài khoản khi hết hạn mức) mà vẫn là cùng phiên, phiếu bàn giao do app lập (không tốn token, sửa được trước khi gửi, gửi tối đa một lần), map chế độ quyền, nhận biết hết hạn mức và gợi ý theo thứ tự (tài khoản khác → model khác → agent khác → chờ), cảnh báo 90 %, chờ rồi gửi tiếp lúc có lại hạn mức, đề nghị chuyển về | M4, M5, M7 (đã xong); song song M13/M14 ở các task ∥M13/M14 | H | [M15-agent-switch.md](M15-agent-switch.md) |
| M16 | Ổn định & hiệu năng: hỏi trước khi thoát lúc agent đang chạy, sửa file của Claude hiện ở Thay đổi/sổ ticket, báo lượt bị ngắt sau khi app tắt, dòng transcript lạ không chặn mở phiên, giữ bản nháp, đếm token Claude đủ phần cache + ngân sách theo nhóm, bổ sung lệnh nguy hiểm, mã lỗi dịch được, test không rò thư mục tạm, lỗi khởi động không sập cả app; transcript theo trang, thanh bên/Ctrl K/terminal nhẹ hơn, sổ ticket rẻ hơn, trưởng nhóm chờ theo sự kiện | M4–M10 (đã xong); song song M13/M14 ở các task ∥M13/M14 | J | [M16-stability-performance.md](M16-stability-performance.md) |
| M17 | Cơ sở dữ liệu đợt 1: giữ tab/SQL/kết quả khi đổi màn và khi mở lại (không lưu dữ liệu dòng hay mật khẩu), EXPLAIN đúng (thời gian riêng, ước tính/thực tế, buffers), Xuất CSV/JSON/Markdown, nhãn môi trường prod/staging/dev + gõ tên CSDL trước khi ghi vào prod (kiểm ở core), kiểm tra quyền khi Lưu, danh sách kết nối có trạng thái, nhân bản, đọc cấu trúc 1 lần cho gợi ý + tìm cây, cây ảo hoá + tab xem trước/ghim + menu chuột phải, sao chép vùng chọn 5 dạng + tìm trong kết quả + lọc nhanh theo cột, nhờ agent giải thích/sửa/viết SQL (không tự gửi, không tự chạy) | §17 (DB-R1, R2, U1, U2 đã xong) | I | [M17-db-batch1.md](M17-db-batch1.md) |
| M19 | Desktop vững & ảnh trong chat (học từ t3code và app tham chiếu, duyệt 25/11/2026): sao lưu file DB trước migration, cam kết không telemetry có test chặn mạng, mọi tiến trình con ẩn cửa sổ (kể cả đường kill) + cấm symlink/junction, dung lượng DB + nút dọn trong Cài đặt; ảnh thu nhỏ trong ô soạn tin và trong chat, ảnh agent đọc hiện dưới dòng công cụ, trình xem ảnh (phóng to, ←/→, sao chép, mở bằng app, hiện trong Explorer), chỉ ảnh trên máy, không tải ảnh từ mạng | M13 | K | [M19-desktop-hardening.md](M19-desktop-hardening.md) |
| M18 | Trải nghiệm làm việc: tin nhắn đầu tiên khi tạo phiên (gửi tối đa một lần), các bước khi tạo, clone có tiến độ + Huỷ, ↑ lịch sử tin, lệnh / của app cho Codex, ngăn terminal trong phiên chat, thông báo Windows gọn (mỗi phiên 1 toast, nháy taskbar, âm thanh, giờ yên lặng), Ctrl K tìm mờ + lệnh cho phiên đang mở, gợi ý phím theo phím đang gán, thanh trạng thái bấm được + chi phí hôm nay, trưởng nhóm thấy nhánh/commit + `team_diff` + nút gộp, gửi cho worker Terminal, Bảng nhóm, Xem tất cả thay đổi + nhận xét dòng + stage từng đoạn, Ctrl F trong transcript, cài đặt có dấu đã đổi + tìm song ngữ, thẻ phiên có hoạt động cuối | M10, M7, M6 (đã xong); M16 ở các file chung | I | [M18-work-ux.md](M18-work-ux.md) |
| M21 | **Chống đơ** (người dùng yêu cầu 26/11/2026): không phiên chat hay terminal nào đơ sau nhiều giờ dùng mà không báo và không có lối ra, và không chậm đi so với trước. Sự kiện tới cửa sổ có nhịp, gộp, tự đồng bộ lại khi lỡ; input công cụ lớn chỉ gửi phần đầu + Hiện đầy đủ; phím terminal không chờ DB hay pipe, output tự nối lại, kiểm soát luồng, cuộn tối đa 100 000 dòng; Dừng trả lời trong 1 s, buộc dừng sau 10 s, Khởi động lại agent, báo agent im lặng 5 phút, biết agent thoát trong 3 s; tin gửi hiện ngay, Gửi lại không bao giờ gửi trùng; Thu gọn DB từng bước, xoá phiên dài theo lô; hạn chờ + Thử lại; markdown theo khối khi stream; nháp lưu sau 0,5 s; lỗi giao diện cô lập từng phần, Tải lại cửa sổ giữ phiên, hỏi khi cửa sổ treo 30 s; phím thường và Ctrl+B trong terminal luôn vào terminal, shell và tmux của bạn chạy được trong terminal từ xa; đo trước/sau, không số nào chậm hơn main | M16, M19 (đã xong) | – | [M21-freeze-resilience.md](M21-freeze-resilience.md) |
| M20 | Giao diện mới & chỉn chu toàn app (nhận diện B "Terminal" duyệt 26/11/2026): màu theo vai trò, ký hiệu trạng thái theo hình, chữ mono cho dữ liệu, dấu "›", dòng máy · thư mục · nhánh dưới mỗi phiên, thanh trạng thái kiểu tmux, 6 điểm bố cục B5, Cài đặt 5 nhóm, bảng thuật ngữ + khoảng 150 chuỗi, màn Cơ sở dữ liệu, chủ đề sáng; tên hiển thị Termplex (người dùng chốt 27/11/2026) | M21 ở các tệp chung (task M21 đi trước) | với M21; trong M20 hai lane (xem plan) | [M20-new-look.md](M20-new-look.md) |
| M24 | **Chống đơ đợt 2** (người dùng yêu cầu 01/12/2026: app cạnh tranh đơ quá nhiều, Termplex phải tối ưu để thắng): mở lại 5 ngân sách tốc độ S-RS-11 mà M21-T10b chưa đạt (phím trong ô soạn tin dưới 16 ms, khung hình giữa ≤ 17 ms, chữ của agent p95 ≤ 50 ms, `settings_get` và `sessions_list` p95 ≤ 100 ms) trong soak "đơ" 60 phút; đo lại trên máy mới cùng bộ đo cũ, lấy hồ sơ CPU của cửa sổ, sửa từng bước có test đỏ trước và một lần đo sau, không số nào xấu đi; không thêm tính năng | M21 (đã đóng), M20-T12 (đã merge) | với M20, việc nặng chỉ chạy khi cổng gộp rảnh | [M24-no-freeze-2.md](M24-no-freeze-2.md) |
| M22 | Phát hành bản đầu Termplex 0.3.0: số phiên bản, bộ cài NSIS chưa ký số, kiểm bản build trên dữ liệu riêng, phiên Terminal trên WSL, SSH và Docker ghi là thử nghiệm, kiểm trên máy thật chuyển sang 0.3.1 (người dùng chốt 08/12/2026, thay cho lệnh tạm dừng 06/12/2026), bạn thử bộ cài thật, GitHub Release (nháp trước, bạn duyệt rồi mới công bố) | M21, M20, M24 (đã đóng); T03, T04, T05 sau M30, M31 và M32 (người dùng chốt 09/12/2026) | – | [M22-first-release.md](M22-first-release.md) |
| M25 | **Lịch sử phiên** (CEO duyệt 02/12/2026 theo hướng người dùng 01/12: "làm như app tham chiếu, bằng Rust, nhanh hơn"): xem mọi hội thoại Claude Code và Codex đã lưu trên máy, kể cả hội thoại mở ngoài Termplex (tìm, sắp xếp, nhóm, xem lời nhắn đầu), và Tiếp tục một hội thoại thành phiên Termplex bình thường đúng thư mục và tài khoản của nó; chỉ đọc tệp của CLI, không bao giờ mở tệp đăng nhập; chỉ mục SQLite đọc phần mới, quét nền ưu tiên thấp | M24 (giữ ưu tiên), thời điểm phát hành do người dùng chốt | – | [M25-session-history.md](M25-session-history.md) |
| M26 | **Lệnh chạy nền trong chat** (người dùng chốt 03/12/2026: làm đầu tiên sau 0.3.0): lệnh shell agent chạy nền hiện thành thẻ "đang chạy" phía trên ô soạn tin, nút "N lệnh nền", Dừng từng lệnh | M22 | – | [M26-background-commands.md](M26-background-commands.md) |
| M28 | **Giao diện ngang app tham chiếu, đợt 1** (người dùng 08/12/2026: "về giao diện, đang làm rất tệ"): thẻ Xem song song cao bằng nhau, menu và hộp thoại có viền, độ sâu và chuyển động, chat gọn (dòng công cụ mảnh, gói lượt đã xong), nút worker thay dải thẻ nhóm, menu model thật (phiên bản, mức suy luận, Fast, Ultracode), tab theo không gian worktree (có file và diff) | M22 | – | [M28-ui-parity.md](M28-ui-parity.md) |
| M27 | **Worktree là một không gian, như app tham chiếu** (người dùng chốt 08/12/2026): nhiều agent và terminal là các tab của một worktree; nút "+" mở menu tab mới (tìm trong không gian đang mở, Terminal mới, Claude và Codex chạy ngay trong worktree đó, không tạo nhánh mới); tab terminal (Ctrl+T, "Terminal N", còn sau khi mở lại app); bấm thẻ ở thanh bên mở đúng tab dùng lần cuối. Sau 0.3.0: thư mục chính của repo thành một không gian, chọn shell (PowerShell, Command Prompt, Git Bash, WSL), thanh bên mỗi worktree một thẻ có dòng agent (chờ duyệt bản mẫu), worktree tìm thấy | M28 | – | [M27-worktree-workspace.md](M27-worktree-workspace.md) |
| M29 | **Giao diện ngang app tham chiếu, đợt 2** (người dùng 08/12/2026: "về giao diện, đang làm rất tệ"): lỗi trong chat trông như lỗi, toast nằm trên thanh trạng thái, Cài đặt một lối ra, tin nhắn có sao chép và giờ, màn hình chính hiện phiên cần bạn, ô soạn tin bình tĩnh (Dừng, chế độ có tên), khối mã và trang diff gọn, thao tác cả nhóm ở Thay đổi, tìm và menu chuột phải trong terminal, thẻ Xem song song, một ô chọn chung thay danh sách của Windows, thanh bên và thanh tiêu đề, mức xám và các thành phần nhỏ, tô màu mã; CEO duyệt 08/12/2026, người dùng trả lời các câu hỏi cùng tối; phát hành sau 0.3.0 (chỉ gộp vào main sau khi ghi lại commit gắn thẻ 0.3.0) | M28, bản 0.3.0; thanh bên (T15) sau M27-T13…T17 | – | [M29-ui-parity-wave2.md](M29-ui-parity-wave2.md) |
| M30 | **Tài khoản như app tham chiếu** (người dùng chốt 09/12/2026: chưa phát hành 0.3.0 khi tài khoản chưa được chứng minh): không bao giờ đăng xuất hay làm hỏng một đăng nhập có sẵn (chỉ đăng nhập trong thư mục do Termplex tạo, đăng nhập lại qua thư mục tạm); lịch sử dùng chung cho mọi tài khoản (junction vào `~/.claude` và `~/.codex`); một lựa chọn tài khoản cho mọi tiến trình, kể cả `claude`/`codex` gõ trong tab terminal; đổi tài khoản vẫn giữ hội thoại (tiếp tục bằng `--resume`, hỏi Giữ nguyên / Khởi động lại cho terminal Claude, chip cho terminal Codex); chặn chạy nhầm tài khoản; ma trận CLI giả trong CI và một lần chạy thật trên thư mục dùng một lần | M27-T01 (tab terminal, đã gộp); chặn bản 0.3.0 | – | [M30-accounts.md](M30-accounts.md) |
| M31 | **Chặn phát hành: chat, trạng thái và terminal** (người dùng chốt 09/12/2026: chưa phát hành 0.3.0 khi các chức năng chính chưa được chứng minh): số liệu hạn mức Claude đọc đúng các khung CLI gửi; hết hạn mức thì chat ghi rõ cùng giờ có lại, phiên giữ hạn mức, thông báo ghi "Đã hết hạn mức" thay cho "Đã xong lượt"; hàng đợi tạm dừng và nói lý do sau khi hết hạn mức, lượt gặp lỗi hay bấm Dừng (nút Gửi tiếp); lỗi kèm các dòng stderr cuối của agent; cuộc trò chuyện đã lưu bị mất thì nói rõ và cho Bắt đầu cuộc trò chuyện mới; phiên Terminal Claude làm tiếp cuộc trò chuyện ở mọi đường khởi động lại; có thông báo khi cửa sổ ở phía sau, thu nhỏ hay ẩn vào khay; test agent giả và test thật chứng minh chat nhớ cuộc trò chuyện sau khi khởi động lại ứng dụng; thoát bình thường không đánh dấu phiên Terminal là lỗi; xem phiên Terminal không tự khởi chạy agent; đóng tab của agent đang chạy thì hỏi; yêu cầu cho phép khi phiên đang chờ hay đang khởi chạy thành Cần cho phép; panic để lại dấu vết | M30-T04a (T02b, T04), M30-T05a (T03a), M30-T04c (T09); chặn bản 0.3.0 | T05, T11, T12 chạy song song với các task khác | [M31-release-blockers.md](M31-release-blockers.md) |
| M32 | **An toàn worktree trước 0.3.0** (CEO chốt 09/12/2026 sau đợt kiểm tra backend: ba cách làm mất việc phải sửa trước khi phát hành): nhánh chỉ có trên remote (`origin/x`) thành nhánh cục bộ `x` theo dõi nó, không bao giờ là HEAD tách rời, và xoá không bỏ mất commit không thuộc nhánh nào; Bỏ thay đổi chỉ bỏ phần chưa stage (khôi phục từ index), không xoá tệp đang nằm trong index, phần bị bỏ vào Thùng rác; xoá phiên liệt kê tệp chỉ có trong worktree (`.env` đã sửa, tệp dữ liệu cục bộ…) và chỉ xoá khi bạn đánh dấu "Xoá luôn các tệp này"; worktree hỏng (repo bị chuyển hoặc đổi tên) vẫn xoá được phiên và giữ thư mục; lỗi xoá worktree còn thay đổi chưa commit nêu tên tệp | Không; chặn bản 0.3.0 | Song song với M30 (không sửa cùng hàm); M32-T02 song song với mọi task | [M32-worktree-safety.md](M32-worktree-safety.md) |
| M33 | **Giữ lại công việc khi thao tác thất bại**. Giữ bản nháp và tệp đính kèm, báo rõ khi chưa biết tin đã gửi hay chưa, tránh dừng nhầm phiên, xoá nhầm dữ liệu hoặc mất thay đổi khi commit. | Làm trước các việc còn mở | Tuần tự T01 → T17 | [M33-work-loss.md](M33-work-loss.md) |
| P1 | [x] P1 Priority: accounts and SSH sessions | Internal verification | T01 then T02 | [P1-priority.md](P1-priority.md) |

## Thứ tự hiện tại (09/12/2026)

Thứ tự này thắng quy tắc "milestone thấp nhất còn mở" của AGENTS.md (người dùng chốt: phát hành trước).

- **Làm M33 trước** (chủ dự án chốt 15/12/2026). Chỉ tạo bản dựng nội bộ. Mỗi task một PR, viết và chạy test để thấy lỗi trước khi sửa.

0. **M28 đợt 1 trước bản 0.3.0** (người dùng chốt 08/12/2026: chờ đợt 1 rồi mới phát hành). Bản 0.3.0 cũng chờ M27-T01…T06c và M27-T08b: tab terminal (cả trong worktree WSL, người dùng chốt 09/12/2026), menu "+" (cả phần chọn agent, người dùng chốt 09/12/2026), nhiều phiên chung một worktree (người dùng chốt 08/12/2026 tối: "chờ tab mới rồi mới phát hành"). M22-T03 chạy lại trên bản build cuối sau M28, M27-T01…T06, M30 và M31.
   - **M30 Tài khoản như app tham chiếu chặn bản 0.3.0** (người dùng chốt 09/12/2026: chưa phát hành 0.3.0 khi tài khoản chưa được chứng minh). Làm theo thứ tự M30-T01a → T07b, mỗi task một PR; an toàn đăng nhập (T01a, T01b) làm trước hết. M22-T03, T04 và T05 chạy sau M30. M30-T07b (chạy thật với CLI thật) chờ bạn có tài khoản Claude và Codex thử riêng; tài khoản chính của bạn chỉ được hỏi trạng thái.
   - **M31 Chặn phát hành: chat, trạng thái và terminal chặn bản 0.3.0** (người dùng chốt 09/12/2026: chưa phát hành 0.3.0 khi các chức năng chính chưa được chứng minh). Làm các lỗi chặn trước (T01 → T06), rồi các lỗi lớn (T07 → T12), mỗi task một PR. T02b và T04 chờ M30-T04a, T03a chờ M30-T05a, T09 chờ M30-T04c; T05, T11 và T12 không chung hàm với task nào nên chạy song song được. Test thật (T03b, T06) chỉ chạy với `AC_LIVE=1`, dùng đăng nhập sẵn có của máy ở chế độ chỉ đọc, không bao giờ đăng xuất. M22-T03, T04 và T05 chạy sau M30 và M31.
   - **M32 An toàn worktree chặn bản 0.3.0** (CEO chốt 09/12/2026 sau đợt kiểm tra backend). Làm theo thứ tự M32-T01 → T05, mỗi task một PR; T02 không chung tệp mã với task nào nên chạy song song được. M32 chạy song song với M30: không task nào sửa cùng hàm với task M30, chỉ chung vài tệp (thêm dòng), nên gộp `main` vào trước khi review. M22-T03 chạy trên bản build có M32.
1. **Bản 0.3.0 — phiên Terminal trên máy từ xa ở mức thử nghiệm** (người dùng chốt 08/12/2026; thay cho lệnh tạm dừng từ 06/12/2026 chờ phiên Terminal chạy được trên máy ảo): nội dung phát hành ghi phiên Terminal trên WSL, SSH và Docker là **thử nghiệm**, đã qua test tự động nhưng chưa chạy trên máy thật (M22-T01w). Bản 0.3.0 vẫn chờ M28 đợt 1 (đã xong), M27-T01…T06 (mô hình tab mới), M30 (tài khoản), M31 (chặn phát hành: chat, trạng thái, terminal) và M32 (an toàn worktree), rồi M22-T03 chạy trên bản build cuối, rồi T04 (người dùng tự thử bộ cài thật) → T05 (Release nháp). Nội dung phát hành ghi phiên trên máy từ xa dùng đăng nhập Claude và Codex của chính máy đó (M30-T06).
   - **Sau 0.3.0, bản 0.3.1:** M22-T03b (phiên Terminal Claude, Codex, Blank trên WSL, SSH và Docker thật, trong distro thử riêng của nhóm, chạy trên máy Windows thứ hai có WSL) chuyển sang 0.3.1 (người dùng chốt 08/12/2026); các bản sửa mà T03b tìm ra vào 0.3.1. Tài khoản trong WSL (tab WSL và phiên trong distro theo lựa chọn tài khoản) cũng vào 0.3.1 (người dùng chốt 09/12/2026, phần "Later" của M30).
2. **Ngay sau 0.3.0 (0.4.0):** M26 (việc đầu tiên, người dùng chốt 03/12/2026) → phần còn lại của M27 (từ M27-T07; các thẻ thanh bên chờ người dùng duyệt bản mẫu ở M27-T09) → M25. M23 (gồm M20-T24) chạy khi người dùng cho phép WSL. M24-T10 và T11 để đợt chống đơ sau (người dùng chốt 02/12/2026).
   - **M29** (giao diện đợt 2, CEO duyệt 08/12/2026): sau M28 và M27; phát hành sau 0.3.0 (người dùng chốt 08/12/2026): chỉ gộp vào main sau khi ghi lại commit gắn thẻ 0.3.0. Các task không chung tệp với M27 chạy song song với phần còn lại của M27; M29-T15 (thanh bên) chờ các task thẻ thanh bên M27-T13…T17.
3. **Về sau:** M18, M12. Phần chạy thật của M11-T24 làm trong M22-T03b; M11-T23, M13-T01, M13-T26, M14-T01, M14-T09 và M14-T19 vẫn chờ (máy dùng một lần, nhóm agent trên máy từ xa).
4. **M15 đã bỏ (26/11/2026):** các ô còn lại của M15 không làm.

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
- [x] M2-T05 Lệnh IPC phiên + FakeApi + store `useSessions` nối sự kiện
- [x] M2-T06 UI hộp thoại Tạo worktree (1:1 app tham chiếu, mọi trường có tác dụng)
- [x] M2-T07 UI thẻ phiên 2 dòng + tiêu đề Workspaces + menu tuỳ chọn (nhóm, sắp xếp, kiểu thẻ, hiện đã xong)
- [x] M2-T08 UI menu chuột phải: đọc/chưa đọc, sửa chi tiết, ghim, chuyển trạng thái, sao chép, worktree con, xoá 2 bước
- [x] M2-T09 UI khung màn chat: đầu phiên (tên, trạng thái, nhánh, tab), mở phiên

### M3 — Terminal
- [x] M3-T01 `PtyManager` (mở, ghi, đổi cỡ, kill, đọc luồng)
- [x] M3-T02 `TerminalRuntime`: chạy claude/codex/shell, suy trạng thái theo hoạt động, BEL → chưa đọc, thoát → Exited
- [x] M3-T03 Lệnh `pty_open` (Channel), `pty_write`, `pty_resize` + FakeApi
- [x] M3-T04 UI TerminalView (xterm, fit, dán, thoát → Khởi động lại)

### M4 — Chat với Claude
- [x] M4-T01 Spike: script ghi lại giao thức (`tools/record-fixture.mjs`), ghi thêm mẫu interrupt / steer / deny / ảnh
- [x] M4-T02 Tài khoản (Claude/Codex + thư mục cấu hình → biến môi trường)
- [x] M4-T03 `claude.rs`: phân tích/mã hoá thuần, test phát lại fixture
- [x] M4-T04 Tiến trình Claude: `AgentHandle` (spawn, đọc/ghi, kill cây tiến trình)
- [x] M4-T05 `ChatRuntime`: ghi transcript, máy trạng thái, sự kiện, resume, ngủ/đánh thức
- [x] M4-T06 Gửi / xếp hàng / chen lượt / dừng + đổi tên theo tin nhắn đầu
- [x] M4-T07 Xin quyền: chuyển tiếp, hạn chót, tự từ chối, lệnh `session_permission`
- [x] M4-T08 UI transcript (bong bóng, gom lệnh, suy nghĩ, file đổi, markdown, stream, "Tới mới nhất")
- [x] M4-T09 UI ô soạn tin (đính kèm, Gửi↔Dừng, Enter/Ctrl Enter, thẻ tin chờ, dòng gợi ý, Esc)
- [x] M4-T10 UI thẻ xin quyền (lý do, đếm ngược, A/D, trạng thái đã trả lời)

### M5 — Chat với Codex
- [x] M5-T01 `codex.rs`: phân tích/mã hoá JSON-RPC thuần, test phát lại fixture
- [x] M5-T02 Tiến trình Codex: client JSON-RPC, yêu cầu duyệt, đọc hạn mức lúc khởi động
- [x] M5-T03 Test chạy thật (AC_LIVE=1) cho cả hai adapter + cập nhật PROTOCOLS.md

### M6 — Thay đổi
- [x] M6-T01 Phân tích `git status --porcelain=v2` + lệnh `git_status`
- [x] M6-T02 Diff, stage, unstage, discard, commit
- [x] M6-T03 UI tab Thay đổi (nhóm file, thao tác, xem diff, ô commit, sao chép lệnh, tự làm mới)

### M7 — Giám sát
- [x] M7-T01 UI Xem song song + phím
- [x] M7-T02 Bảng lệnh Ctrl K
- [x] M7-T03 Theo dõi mức dùng + thanh trạng thái (chip, popover, đếm phiên)
- [x] M7-T04 Giữ máy thức (Windows API) + cài đặt
- [x] M7-T05 Thông báo Windows
- [x] M7-T06 Bảng Chi tiết + Mở trong VS Code / mở thư mục

### M8 — Sổ ticket tự động
- [x] M8-T01 Cấu hình sổ theo dự án + nhận diện ticket + chip
- [x] M8-T02 Đọc/ghi file sổ (mục `## <ticket>`, danh sách "đã thử, không dùng")
- [x] M8-T03 Soạn bản ghi bằng agent một lần (+ khuôn rỗng khi không có agent)
- [x] M8-T04 UI duyệt bản ghi + ghi vào sổ + chip "đã ghi" / "chưa ghi sổ"
- [x] M8-T05 Nhắc lại hướng đã thử khi mở phiên mới + chip "đã thử N"

### M9 — Cài đặt & phát hành
- [x] M9-T01 Trang Cài đặt: khung, ô tìm, Chung / Agents / Thông báo / Git / Phím tắt / Giới thiệu
- [x] M9-T02 Cài đặt: Tài khoản / Dự án / Máy chủ
- [x] M9-T03 Nhớ kích thước cửa sổ, log ra file, kiểm tra sức khoẻ (git/claude/codex)
- [x] M9-T04 Dọn tiến trình khi thoát + khôi phục trạng thái khi mở lại
- [x] M9-T05 Đóng gói bộ cài NSIS + biểu tượng + quy trình build
- [x] M9-T06 Rà soát truy cập (a11y), hoàn thiện, đối chiếu toàn bộ SPEC

### M10 — Nhóm agent
- [x] M10-T00 Docs: SPEC §18 S-TEAM, ARCHITECTURE §12, plan, accepted gaps
- [x] M10-T01 `AgentEvent::TaskStep`: giữ từng bước của sub-agent (Claude Chat)
- [x] M10-T02 Migration 0017 `team_role`/`team_lead_id`, cờ nhóm khi tạo, chặn bypass cho worker, khôi phục không tự chạy lại worker
- [x] M10-T03 UI hàng "Cần bạn" chung trên thanh tiêu đề (A/D/N)
- [x] M10-T04 Cài đặt nhóm, "hỏi trước khi tạo worker" theo dự án, `PendingPermission.risky`
- [x] M10-T05 UI bước sống trong thẻ sub-agent
- [x] M10-T06 UI ô "Nhóm agent" trong hộp thoại tạo phiên
- [x] M10-T07 UI kiểu cuộc họp (phiên chính + sub-agent), dải chip khi màn hình thấp
- [x] M10-T08 UI lệnh rủi ro không duyệt nhanh được
- [x] M10-T09 Spike S1: ghi lại MCP HTTP của Claude/Codex
- [x] M10-T10 `team::mcp` JSON-RPC thuần + 5 công cụ
- [x] M10-T11 `team::http` cổng loopback + token (review bảo mật)
- [x] M10-T12 Hàng chờ/giới hạn + đo RAM, ổ đĩa
- [x] M10-T13 `team::launch` quyền worker, tên nhánh, file cấu hình
- [x] M10-T14 `TeamService`: phiên chính Chat, xin phép tạo worker, hàng chờ, tạo, dừng
- [x] M10-T15 send/wait/status/stop, ngân sách token, worker xong thì tắt process
- [x] M10-T16 Lệnh IPC nhóm + sự kiện `team-changed` + FakeApi
- [x] M10-T17 UI worker trong kiểu cuộc họp, Dừng cả nhóm, thẻ lỗi/hết hạn mức
- [x] M10-T18 UI xin tạo worker trong hàng "Cần bạn", hỏi dừng worker khi dừng phiên chính
- [x] M10-T19 UI thanh bên, Xem song song, cảnh báo nhóm thứ hai
- [x] M10-T20 Test chạy thật nhóm dạng Chat (AC_LIVE)
- [x] M10-T21 Spike S2: hooks qua curl.exe, trust thư mục, dán task, OSC 7501, notify
- [x] M10-T22 `team::hooks`: file --settings của Claude + sự kiện hook
- [x] M10-T23 Duyệt quyền Claude Terminal từ app
- [x] M10-T24 Khởi động dạng Terminal cho phiên chính/worker, dán task, phát hiện hộp thoại trust
- [x] M10-T25 Codex OSC 7501 + notify
- [x] M10-T26 UI kiểu cuộc họp dạng Terminal
- [x] M10-T27 Test chạy thật nhóm dạng Terminal (AC_LIVE)
- [x] M10-T28 Đóng milestone

### M11 — Máy ảo & tài nguyên

Song song với M10 (∥M10, không chung file và không chờ task M10 nào): T01–T04, T06, T12. T01 sửa một dòng `lib.rs`, gộp sau M10-T14. Cột "∥M10" đầy đủ nằm trong plan.

- [x] M11-T00 Docs: SPEC §19 S-VM, ARCHITECTURE §13, plan, accepted gaps
- [x] M11-T01 Đo máy này: CPU, RAM, đĩa, thời gian chạy (`monitor::local`)
- [x] M11-T02 Thông tin máy: HĐH, ảo hoá, phiên bản WSL, `.wslconfig`, Docker
- [x] M11-T03 PDH: CPU từng lõi, tốc độ mạng (feature `Win32_System_Performance`)
- [x] M11-T04 `MonitorService`: luồng 5 s, vòng 720 điểm, cảnh báo thuần
- [x] M11-T05 CPU/RAM theo cả cây tiến trình của phiên (job object)
- [x] M11-T06 `monitor::remote`: bộ phân tích `/proc`/`df`/`ss`/docker, script dò, `wsl -l -v` (review bảo mật)
- [x] M11-T07 Lệnh IPC giám sát + `Core.monitor` + cài đặt `show_monitor`
- [x] M11-T08 UI chip tài nguyên trên thanh trạng thái + popover sparkline
- [x] M11-T09 UI hàng Máy chủ có số liệu + bảng máy chủ (HostPanel)
- [x] M11-T10 UI mức dùng của phiên trong Chi tiết
- [x] M11-T11 UI cảnh báo tài nguyên thấp trong hộp thoại tạo, bấm hai lần
- [x] M11-T12 Spike S3: WSL/SSH/Docker trong ConPTY, tmux, kiểm tra đăng nhập, URI VS Code, chuyển cổng
- M11-T13 (chỗ trống, giữ số, không có việc)
- [x] M11-T14 Migration (số kế tiếp, không phải 0018): loại máy chủ ssh/docker, thư mục làm việc, bí danh ssh (review bảo mật)
- [x] M11-T15 `hosts::exec`: `host_argv`, `sh_quote` (review bảo mật)
- [x] M11-T16 Preflight theo máy chủ
- [x] M11-T17 Git + worktree trên máy chủ (`git::Runner`)
- [x] M11-T18 Backend Terminal từ xa trong tmux riêng từng UUID + IPC Kết nối lại + Terminal nhanh tạm thời (review bảo mật); UI đã kiểm chứng giả lập ở T22, kiểm chứng host thật ở T24
- [x] M11-T19 Cổng đang nghe + chuyển cổng (chỉ 127.0.0.1) (review bảo mật)
- [x] M11-T20 Mở trong VS Code Remote (review bảo mật); Terminal nhanh thuộc T18
- [x] M11-T21 UI Cài đặt › Máy chủ: thêm / bật / thư mục làm việc / preflight
- [x] M11-T22 Chọn máy và repo khi tạo worktree, hiện máy trên từng phiên, kết nối lại, mở cổng, VS Code và Terminal nhanh
- [ ] M11-T23 Worker chạy trên máy chủ của phiên chính theo tải máy. BLOCKED: cần mở rộng cơ chế khởi chạy và kết nối Team từ xa có xác thực.
- [ ] M11-T24 Chạy thử trên máy thật và đo CPU nhàn rỗi 10 phút: phần phiên Terminal trên WSL, SSH, Docker và số đo CPU làm trong M22-T03b; còn lại test live_remote.rs (AC_LIVE) và phần nhóm agent (chờ T23).

### M12 — Phòng họp AI

Song song với M11 (∥M11, không chung file và không chờ task M11 nào đang mở): T01a, T01b, T02–T13. T02 và T09 thêm vài dòng vào `lib.rs`; T01a và T01b mỗi task thêm một phần riêng vào `PROTOCOLS.md`. Từ T14 trở đi dùng chung `main.rs`, `ui/src/ipc/*` hoặc `CreateWorktreeDialog.tsx` với M11-T16, T19, T22: gộp sau các task đó. Cột "∥M11" đầy đủ nằm trong plan. Nếu T01a hoặc T01b kết thúc bằng `> BLOCKED:` thì T03 và mọi task sau dừng, chờ CEO quyết.

- [x] M12-T00 Docs: SPEC §20 S-MEET, ARCHITECTURE §14, plan, accepted gaps
- [x] M12-T01a Cổng chạy thật: Claude chỉ đọc (không cờ bypass, không công cụ ghi, mọi câu hỏi bị từ chối, giữ nguyên khi resume) (review bảo mật)
- [ ] M12-T01b Cổng chạy thật: Codex chỉ đọc (thread, resume, từng lượt) + helper chạy thật dùng chung (review bảo mật)
- [x] M12-T02 Kiểu dữ liệu, migration (số kế tiếp), lưu trữ, khung module `meeting/`
- [ ] M12-T03 `spawn_read_only` cho cả hai adapter: tự từ chối mọi câu hỏi, ghi công cụ bị chặn (review bảo mật)
- [x] M12-T04 Thư mục bằng chứng, bản sao, giới hạn, tên an toàn, chỉ ổ đĩa cục bộ, đọc trích dẫn (review bảo mật)
- [x] M12-T05 Người điều phối và prompt (hàm thuần): vòng 1 mù, ảnh chụp chung, rào chắn, vòng thêm
- [x] M12-T06 Tin nhắn của người dùng: kiểm tra, xếp hàng, giao ở ranh giới vòng
- [x] M12-T07 Giới hạn token: mức, mức dùng, cảnh báo 80% một lần
- [ ] M12-T08 Runtime: mỗi lượt một tiến trình CLI, preflight, tài khoản/proxy/đường dẫn CLI, hết giờ, dừng cây tiến trình (review bảo mật)
- [ ] M12-T09 `MeetingService`: tạo, bắt đầu, hai bên chạy song song, Dừng ngay, sự kiện, `Core::meeting()`
- [ ] M12-T10 Lỗi, khởi động lại, chạy tiếp, thử lại, giới hạn chặn mọi lần chạy (review bảo mật)
- [ ] M12-T11 Biên bản: chọn người viết, prompt, bốn mục, thử lại
- [ ] M12-T12 Xuất Markdown
- [ ] M12-T13 Liên kết chuyển giao với nhóm agent (một câu UPDATE, idempotent)
- [ ] M12-T14 Lệnh IPC vòng đời + sự kiện `meeting-changed` / `meeting-delta` + bridge + FakeApi
- [ ] M12-T15 Lệnh IPC tin nhắn, giới hạn, kết thúc, xuất, nguồn, chuyển giao + FakeApi
- [ ] M12-T16 UI khung: view, thanh bên, Ctrl K, store, danh sách lịch sử
- [ ] M12-T17 UI hộp thoại tạo phòng họp
- [ ] M12-T18 UI phòng họp: tiêu đề, hai luồng trả lời, thẻ từng lượt
- [ ] M12-T19 UI ô soạn tin (Tất cả / @Claude / @Codex) và nút vòng
- [ ] M12-T20 UI mức dùng token, giới hạn, lỗi, Chạy tiếp
- [ ] M12-T21 UI biên bản, chọn người viết, xuất Markdown
- [ ] M12-T22 UI chuyển giao qua hộp thoại tạo phiên sẵn có
- [ ] M12-T23 UI tài liệu đính kèm, trích dẫn `file:dòng`, xem nguồn, tải câu trả lời cũ
- [ ] M12-T24 Cổng kiểm thử đối kháng, không dùng CLI thật (review bảo mật)
- [ ] M12-T25 Test chạy thật (AC_LIVE) với cả hai CLI (review bảo mật)
- [ ] M12-T26 Đóng milestone

### M13 — Máy Ubuntu: khôi phục & an toàn

Song song với M12 (∥M12, không chung file và không chờ task M12 nào đang mở): T01, T02, T03, T05, T07, T09, T14. Các task còn lại dùng chung `src-tauri/src/main.rs`, `ui/src/ipc/*` hoặc bindings với M12-T14/T15: gộp sau các task đó. Migration của T02 lấy số trống kế tiếp lúc gộp. Test chạy thật chỉ trên máy dùng một lần ghi trong `AC_LIVE_UB_HOST` (alias SSH hoặc distro `ac-test-*`), không bao giờ trên WSL Ubuntu của người dùng; test khởi động lại cần thêm `AC_LIVE_UB_REBOOT`. Ngoài phạm vi: thả file vào terminal từ xa, sao lưu chat mã hoá, vòng đời VM, tự cài bản cập nhật; đề xuất M14 "Vận hành máy Ubuntu" nằm cuối plan.

- [x] M13-T00 Docs: SPEC §21 S-UB, ARCHITECTURE §15, plan (CEO rulings 21/11/2026, Q1–Q5), roadmap, accepted gaps
- [ ] M13-T01 Spike S4 trên máy dùng một lần: mã boot, file sức khoẻ, sudo, chỗ lưu hội thoại, tuỳ chọn tmux, ps, tín hiệu, ssh-keygen, ssh mật khẩu trong ConPTY
- [x] M13-T02 Migration (số trống kế tiếp): mã boot, cờ phiên đã mất, giới hạn, `team_pending`
- [x] M13-T03 Cổng theo máy: tối đa 4 lệnh, ưu tiên thao tác người dùng, bỏ đọc nền đã cũ; `ops_log` (review bảo mật)
- [x] M13-T04 Sức khoẻ Ubuntu: script nhiều đoạn, bộ phân tích, nhịp 60 s, `HostSnapshot.health` + FakeApi
- [x] M13-T05 Mã boot ghép Windows/WSL, phán định Same/Changed/Unknown, ghi theo máy và phiên
- [x] M13-T06 Sổ phiên đã mất: luật, dò lúc mở app, `lost_list`, `lost_dismiss` + FakeApi
- [x] M13-T07 Tìm đúng hội thoại Claude/Codex của worktree, argv resume trong tmux (review bảo mật)
- [x] M13-T08 Khôi phục: `lost_restore`, 2 phiên/máy, kết quả từng phiên, một lần mỗi boot (review bảo mật)
- [x] M13-T09 Lưu hàng chờ worker và tin nhắn chưa giao của nhóm (`team_pending`) (mất dữ liệu)
- [x] M13-T10 Khôi phục cả nhóm: `team_restore`, báo cáo từng thành viên (review bảo mật, mất dữ liệu)
- [x] M13-T11 tmux: window-size latest, tắt dòng trạng thái, lịch sử 50 000; `session_scroll`, `session_clear_history` (review bảo mật)
- [x] M13-T12 Tự nối lại 5/15/30/60 s, thẻ "đã kết nối nhưng không có dữ liệu", `monitor_reopen`, khối cài đặt `hosts_ops`
- [x] M13-T13 Kiểm tra trước khi khởi động lại: phiên, tmux, git chưa commit/push, `sudo -n -l reboot` (review bảo mật)
- [x] M13-T14 Bảo trì biết agent: máy trạng thái thuần, chặn tạo/gõ/khôi phục/worker, dừng hàng chờ nhóm (review bảo mật, mất dữ liệu)
- [x] M13-T15 Khởi động lại và theo dõi đến khi mã boot đổi: `reboot_start`, `reboot_cancel`, `reboot_status` (review bảo mật, mất dữ liệu)
- [x] M13-T16 Watchdog: quét process, luật, process thuộc phiên nào, `watchdog_report` (review bảo mật)
- [x] M13-T17 Giới hạn theo phiên và theo nhóm, chỉ cảnh báo (review bảo mật, mất dữ liệu)
- [x] M13-T18 Hành động watchdog: đóng băng / chạy tiếp / dừng / buộc dừng, khớp pid + giờ chạy + dòng lệnh (review bảo mật, mất dữ liệu)
- [x] M13-T19 Trợ giúp khoá SSH: tạo ed25519, lệnh cài, khối config, terminal cài bằng mật khẩu một lần (review bảo mật)
- [x] M13-T20 UI bảng máy chủ: sức khoẻ, huy hiệu, thẻ không có dữ liệu
- [x] M13-T21 UI phiên đã mất, khôi phục, báo cáo khôi phục nhóm
- [x] M13-T22 UI hộp thoại khởi động lại, băng chờ, theo dõi
- [x] M13-T23 UI watchdog, xác nhận hai lần, luật, giới hạn trong Chi tiết và ô phiên chính
- [x] M13-T24 UI terminal: lọc báo cáo chuột, cuộn tmux, xoá lịch sử cuộn, thẻ tự nối lại
- [x] M13-T25 UI Cài đặt › Máy chủ › Khoá SSH
- [ ] M13-T26 Test chạy thật (AC_LIVE) trên máy dùng một lần; khởi động lại cần opt-in riêng
- [x] M13-T27 Đóng milestone (T01, T26 còn mở: cần máy dùng một lần)

### M14 — Vận hành máy Ubuntu

Song song với M13 (∥M13, không chung file và không chờ task M13 nào đang mở): T01, T02, T09, T11. T03 chờ M13-T14 (cơ chế giữ máy khi bảo trì); T11 chờ M13-T16; bước sao lưu trong hộp thoại khởi động lại chờ M13-T22. Migration của T02 lấy số trống kế tiếp lúc gộp. Mọi lệnh đi qua runner tiêm vào, test không bao giờ chạm distro WSL hay `~/.ssh` của người dùng; test chạy thật chỉ trên máy dùng một lần ghi trong `AC_LIVE_OPS_HOST` (alias SSH hoặc distro `ac-test-*`), phần phá huỷ cần thêm `AC_LIVE_OPS_DESTRUCTIVE`. Câu hỏi Q1–Q11 chờ CEO, plan viết theo mặc định đề xuất.

- [x] M14-T00 Docs: SPEC §22 S-OPS, ARCHITECTURE §16, plan (Q1–Q11 chờ CEO), roadmap, accepted gaps
- [ ] M14-T01 Spike S5 trên máy dùng một lần: `wsl --export/--import/--terminate`, `ss -ltnp`, `du`, git bundle ra stdout, sudo trong PTY. BLOCKED: chưa có máy dùng một lần
- [x] M14-T02 Migration (số trống kế tiếp): bảng `backups`
- [x] M14-T03 `OpsService`, runner tiêm vào, chặn khi agent đang chạy, giữ máy, job, `ops_jobs`, `ops_job_cancel` (review bảo mật)
- [x] M14-T04 Sao lưu công việc (patch, file chưa theo dõi, bundle), luật sao lưu trước thao tác rủi ro, danh sách, xoá, dọn bản dở (mất dữ liệu)
- [x] M14-T05 Distro WSL: danh sách, khởi động, dừng có xác nhận số phiên (review bảo mật, mất dữ liệu)
- [x] M14-T06 Xuất, nhập, nhân bản distro: không ghi đè, không thay thế, huỷ không để lại gì (review bảo mật, mất dữ liệu)
- [x] M14-T07 Chuẩn bị máy: script kiểm tra chỉ đọc, terminal cài tmux/git/thư mục làm việc, sudo do người dùng gõ (review bảo mật)
- [x] M14-T08 Gợi ý máy khi tạo worktree; worker chờ khi máy của phiên chính bận CPU (máy này)
- [ ] M14-T09 Worker chờ khi máy từ xa của phiên chính bận CPU. BLOCKED: chờ M11-T23
- [x] M14-T10 Dev server: đọc `netstat`/`ss -ltnp`, gắn cổng với phiên trên máy này, `dev_servers` (review bảo mật)
- [x] M14-T11 Dev server trên máy từ xa: gắn cổng với phiên qua cây tiến trình của watchdog (review bảo mật)
- [x] M14-T12 Quét đĩa: script chỉ đọc, 50 thư mục lớn nhất, mục dọn được (review bảo mật)
- [x] M14-T13 Dọn đĩa: chỉ mục trong danh sách cho phép, kiểm tra lại trên máy, xác nhận tổng dung lượng (review bảo mật, mất dữ liệu)
- [x] M14-T14 UI Chuẩn bị máy trong bảng máy chủ
- [x] M14-T15 UI Cài đặt › Máy chủ › WSL: danh sách, dừng, xuất, nhập, nhân bản, tiến độ job
- [x] M14-T16 UI Sao lưu và bước sao lưu trong hộp thoại dừng, dọn đĩa, khởi động lại (đã làm: Sao lưu + bước sao lưu khi Dừng WSL; khởi động lại chờ M13-T22, dọn đĩa đi cùng M14-T13)
- [x] M14-T17 UI gợi ý máy khi tạo worktree, chip dev server trên thẻ phiên, Chi tiết, bảng máy chủ
- [x] M14-T18 UI tab Đĩa: quét, mục lớn, hộp thoại dọn, báo cáo
- [ ] M14-T19 Test chạy thật (AC_LIVE) trên máy dùng một lần; phần phá huỷ cần opt-in riêng. BLOCKED: chưa có máy dùng một lần
- [x] M14-T20 Đóng milestone (T01, T19 còn mở: cần máy dùng một lần; T09 chờ M11-T23)

### M15 — Chuyển agent trong phiên — Đã bỏ 26/11/2026 (người dùng)

**Đã bỏ 26/11/2026 (người dùng):** bỏ cả chuyển agent lẫn phần hạn mức (thông báo hết hạn mức, cảnh báo 90 %, chờ rồi gửi tiếp). T00–T06 đã gộp, giữ nguyên trong code, không dùng tới, không revert; giao diện không có chỗ nào gọi tới. T07 làm xong nhưng không gộp, lưu trên nhánh `m15/t07-delivery` (4844226b); T11 dở, lưu trên nhánh `m15/t11-agent-menu`. Không làm tiếp task nào dưới đây.

Song song với M13 và M14 (∥M13/M14, không chung file và không chờ task M13/M14 nào đang mở): T01, T03, T04, T17. T03 sửa `agents/claude.rs` và `agents/codex.rs`, nên gộp sau M12-T03 (`spawn_read_only`) hoặc rebase lên nó. Các task còn lại dùng chung `model.rs`, `src-tauri/src/main.rs`, `ui/src/ipc/*` hoặc bindings: gộp sau các task IPC đang mở của M13/M14. Migration của T02 lấy số trống kế tiếp lúc gộp. Không test nào chạy CLI thật; test chạy thật (T17) chỉ dùng model rẻ và không bao giờ cố tình làm hết hạn mức. Q1–Q8 đã được người dùng duyệt theo mặc định đề xuất (23/11/2026). Mỗi task UI phải so với Claude desktop, Cursor, Conductor, Codex app, qua review tiếng Việt và review UX ngoài code review; không ship nút chết hay trạng thái làm dở.

- [x] M15-T00 Docs: SPEC §23 S-SW, ARCHITECTURE §17, plan (Q1–Q8 đã duyệt 23/11/2026), roadmap, accepted gaps
- [x] M15-T01 Fixture hết hạn mức (tổng hợp từ kiểu dữ liệu của chính CLI, không gọi model) + PROTOCOLS "Usage limits"
- [x] M15-T02 Migration 0026 (số trống kế tiếp): `session_conversations`, `handoffs`, `scheduled_sends`; kiểu dữ liệu, `Session.switch`, `AgentEvent` mới (DB)
- [x] M15-T03 Adapter báo `LimitReached` từ trường có cấu trúc; lượt hết hạn mức không phải Error
- [x] M15-T04 Bộ lập phiếu bàn giao (hàm thuần, bảng test) + map chế độ quyền
- [x] M15-T05 Dữ kiện git + `handoff_preview` + FakeApi
- [x] M15-T06 Chuyển agent: cất hội thoại cũ, resume hoặc mở mới, `session_switch_agent` + FakeApi (mất dữ liệu)
- [ ] ~~M15-T07 Gửi phiếu tối đa một lần, `handoff_get`, `handoff_send` + FakeApi (mất dữ liệu)~~ Đã bỏ 26/11/2026 (người dùng)
- [ ] ~~M15-T08 Trạng thái hết hạn mức, cảnh báo 90 %, `limit_actions` + FakeApi~~ Đã bỏ 26/11/2026 (người dùng)
- [ ] ~~M15-T09 Chờ rồi gửi tiếp: hẹn gửi, bộ hẹn giờ, giữ qua khởi động lại, `scheduled_send_create`, `scheduled_send_cancel` + FakeApi (mất dữ liệu, tốn tiền)~~ Đã bỏ 26/11/2026 (người dùng)
- [ ] ~~M15-T10 Đề nghị chuyển về khi có lại hạn mức, `switch_back_dismiss` + FakeApi~~ Đã bỏ 26/11/2026 (người dùng)
- [ ] ~~M15-T11 UI menu pill agent, dấu agent trên thẻ, menu chuột phải, Ctrl K, ô soạn tin~~ Đã bỏ 26/11/2026 (người dùng)
- [ ] ~~M15-T12 UI hộp thoại xác nhận chuyển (phiếu sửa được, chế độ quyền, nhắc chuyển về)~~ Đã bỏ 26/11/2026 (người dùng)
- [ ] ~~M15-T13 UI dòng phân cách trong transcript + xem phiếu bàn giao~~ Đã bỏ 26/11/2026 (người dùng)
- [ ] ~~M15-T14 UI thông báo hết hạn mức (thứ tự hành động) + cảnh báo gần hết~~ Đã bỏ 26/11/2026 (người dùng)
- [ ] ~~M15-T15 UI thanh hẹn gửi + thông báo chuyển về~~ Đã bỏ 26/11/2026 (người dùng)
- [ ] ~~M15-T16 UI rà i18n vi/en~~ Đã bỏ 26/11/2026 (người dùng)
- [ ] ~~M15-T17 Test chạy thật (AC_LIVE): Claude → Codex → Claude~~ Đã bỏ 26/11/2026 (người dùng)
- [ ] ~~M15-T18 Đóng milestone~~ Đã bỏ 26/11/2026 (người dùng)
- [ ] ~~M15 (đề xuất 25/11, lập task khi tới M15) "Chạy tiếp khi hết giới hạn" + trạng thái hết hạn mức, làm trước phần bàn giao — nguồn: báo cáo t3code~~ Đã bỏ 26/11/2026 (người dùng)
- [ ] ~~M15 (đề xuất 25/11) Test AC_LIVE so token/quota giữa app và CLI gốc, đo các đường `--resume` (đánh thức phiên ngủ, khôi phục, đổi agent); chênh quá ngưỡng là chặn phát hành~~ Đã bỏ 26/11/2026 (người dùng); phần đo `--resume` khi đánh thức/khôi phục phiên có thể lập lại ở milestone khác

### M16 — Ổn định & hiệu năng

Ưu tiên cao nhất (người dùng duyệt 23/11/2026). Song song với M13 và M14 (∥M13/M14): T02, T06a, T07, T09, T11b, T12a, T13, T16a. T02 và T06a sửa `agents/claude.rs`, T03 và T04 sửa `agents/event.rs`: cùng file với M15-T02/T03, task nào gộp sau thì rebase. Các task còn lại dùng chung IPC, bindings hoặc file của task M13/M14 đang mở: gộp sau các task đó. Không có migration. Mỗi task UI phải so với Claude desktop, Cursor, Conductor, VS Code, Linear, qua review tiếng Việt và review UX ngoài code review; không lỗi thô, đủ trạng thái rỗng/đang tải/lỗi, dùng được bằng bàn phím.

- [x] M16-T00 Docs: SPEC (S-GL-13, 14, S-CH-13..17, S-TM-5, S-TEAM-15, 16 + sửa đổi có ghi M16), ARCHITECTURE §20, plan, roadmap, accepted gaps
- [x] M16-T01a Cổng thoát app: đếm việc đang chạy, đóng cửa sổ / Alt+F4 / Quit ở khay đều hỏi, `app_quit*` + FakeApi (mất dữ liệu)
- [x] M16-T01b UI hộp thoại "Thoát Agent Console?" (mất dữ liệu)
- [x] M16-T02 Claude Edit/Write/MultiEdit/NotebookEdit phát FileChanged; Thay đổi làm mới khi hết lượt
- [x] M16-T03 Mở lại sau khi app tắt: ghi "Lượt bị ngắt vì app đã đóng", đóng thẻ xin quyền/câu hỏi đã chết (mất dữ liệu)
- [x] M16-T04 `AgentEvent::Unknown`: một dòng không đọc được không chặn mở phiên (mất dữ liệu)
- [x] M16-T05 Giữ bản nháp ô chat qua khởi động lại; ghi chú Chi tiết lưu khi ngừng gõ (mất dữ liệu)
- [x] M16-T06a Đếm token Claude gồm cache (tốn tiền)
- [x] M16-T06b Ngân sách token theo từng nhóm, `team_budget_set` + FakeApi (tốn tiền)
- [x] M16-T06c UI sửa ngân sách trên đầu nhóm
- [x] M16-T07 Danh sách lệnh nguy hiểm: git reset --hard, git clean -f…, git branch -D, git checkout -- ., git restore, iex, -EncodedCommand (review bảo mật)
- [x] M16-T08a Mã lỗi ổn định từ core (`ErrorCode`, `ipc_error`) (review bảo mật)
- [x] M16-T08b UI tiêu đề lỗi dịch được + chi tiết gốc + Sao chép chi tiết
- [x] M16-T09 Test không rò thư mục tạm: `TestDir`, script kiểm tra trong `npm run check`
- [x] M16-T10 Lỗi lúc khởi động chỉ báo ở phần bị lỗi, có Thử lại; lỗi mở dữ liệu có Khởi động lại app + Sao chép chi tiết
- [x] M16-T11a Mở phiên chỉ đọc trang mới nhất (+ yêu cầu đang chờ), `sessionTranscriptPage`
- [x] M16-T11b UI transcript theo trang, giải phóng phiên ẩn, gom chữ stream theo khung hình, nhóm lại chỉ lượt cuối
- [x] M16-T12a Core chỉ báo `session-changed` khi trường hiển thị đổi
- [x] M16-T12b UI thẻ phiên ghi nhớ, đếm phiên con một lần, kiểm tra phiên bản chỉ khi đổi đường dẫn CLI
- [x] M16-T13 Chỉ mục tìm kiếm Ctrl K / Cài đặt dựng một lần mỗi ngôn ngữ
- [x] M16-T14a Nháp sổ ticket: tắt công cụ, 1 lượt, model rẻ cài được, dùng lại bản nháp, đọc dòng hữu ích của cả transcript (tốn tiền)
- [x] M16-T14b UI cài đặt model soạn sổ, hộp thoại ghi rõ file và "chưa commit", Soạn lại
- [x] M16-T15 `team_wait` theo sự kiện, chờ lâu hơn, báo cáo có cấu trúc (tốn tiền)
- [x] M16-T16a Gom output PTY (~16 ms, gửi ngay chữ đầu sau lúc yên)
- [x] M16-T16b UI giữ 3 terminal gần nhất khi chuyển phiên
- [x] M16-T17 Sự kiện `lost-changed`; danh sách phiên mất chỉ nghe sự kiện này
- [x] M16-T18 Đóng milestone

### M17 — Cơ sở dữ liệu đợt 1

Song song (∥) với milestone khác: T02, T07–T10 (chỉ file trong `ui/src/features/db/` và `ui/src/state/dbWorkspace.ts`). T03, T04, T06 thêm IPC: gộp lần lượt. Test Rust chỉ dùng cụm PostgreSQL tạm (`AC_PG_BIN`), không bao giờ kết nối tới máy chủ của người dùng hay đọc mật khẩu đã lưu. Mỗi task UI so với DataGrip, TablePlus, DBeaver, pgAdmin, Beekeeper, qua review tiếng Việt và review UX ngoài code review. Sau đợt 1 (cần duyệt riêng): lưu câu hay dùng, định dạng SQL (cần thư viện `sql-formatter`), agent tự truy vấn chỉ đọc (DB-R3), sơ đồ ER, SSH tunnel, sửa dữ liệu trong lưới.

- [x] M17-T00 Docs: SPEC §17 S-DB-10..17, ARCHITECTURE §18, plan, roadmap, accepted gaps
- [x] M17-T01 Màn DB luôn giữ (không huỷ khi đổi màn); lưu và khôi phục tab, SQL, thông tin lần chạy (không lưu dữ liệu dòng, mật khẩu) (mất dữ liệu)
- [x] M17-T02 EXPLAIN đúng: BUFFERS khi ANALYZE, thời gian riêng × loops, ước tính/thực tế, điều kiện, nút tốn nhất theo thời gian riêng
- [x] M17-T03 Xuất CSV/JSON/Markdown từ kết quả, ghi rõ chạy lại chỉ đọc không giới hạn dòng, Huỷ xoá file dở + FakeApi
- [x] M17-T04 Migration môi trường; gõ tên CSDL khi ghi vào prod (kiểm ở core); kiểm tra quyền khi Lưu; nhân bản; trạng thái kết nối + FakeApi (review bảo mật)
- [x] M17-T05 UI danh sách kết nối có trạng thái, nhãn môi trường khắp nơi, hộp thoại ghi vào prod, nhân bản, công tắc agent "Sắp có"
- [x] M17-T06 Đọc cấu trúc một lần mỗi CSDL: `db_catalog` + FakeApi
- [x] M17-T07 Dùng cấu trúc cho gợi ý mọi tab, tìm trên cây cả schema chưa mở, tóm tắt schema cho agent
- [x] M17-T08 Cây ảo hoá, tab xem trước / ghim, menu chuột phải (SELECT 100, sao chép tên, truy vấn mới, làm mới), bảng gần đây
- [x] M17-T09 Lưới: tải thêm không chép lại (hết O(n²)), sao chép vùng chọn kèm tiêu đề 5 dạng, Ctrl A, kéo chọn
- [x] M17-T10 Lưới: tìm trong kết quả, ô giá trị có Sao chép + cây JSON, lọc nhanh theo cột (review bảo mật)
- [x] M17-T11 Hỏi agent: giải thích, sửa lỗi, viết SQL từ mô tả; chọn phiên; mở SQL từ câu trả lời (không tự gửi, không tự chạy)
- [x] M17-T12 Đóng milestone (đo lại ngân sách hiệu năng, ảnh chụp)

### M18 — Trải nghiệm làm việc

Task xếp theo giá trị ÷ công sức. Song song (∥) với milestone khác: T03, T05, T06, T08, T13, T16, T19, T22. Task đụng `Composer.tsx`, `Transcript.tsx`, `SessionCard.tsx` hoặc `App.tsx` gộp sau task M16 tương ứng. Không test nào chạy CLI thật, clone qua mạng hay hiện toast thật. Bấm toast mở đúng phiên từ Action Center cần duyệt thư viện `tauri-plugin-deep-link` (chưa làm). Quay về một lượt (rewind) để sau: PROTOCOLS chưa ghi cơ chế nào. Mỗi task UI so với Conductor, Cursor, Claude desktop, Codex app, Warp, VS Code, Linear, qua review tiếng Việt và review UX ngoài code review.

- [x] M18-T00 Docs: SPEC §24 S-UX + các dòng sửa, ARCHITECTURE §19, plan, roadmap, accepted gaps
- [ ] M18-T01 Gợi ý phím tắt luôn theo phím đang gán (test cấm chữ phím viết cứng)
- [ ] M18-T02 ↑ / ↓ lịch sử tin trong ô soạn
- [ ] M18-T03 Toast: mỗi phiên một toast (thay toast cũ), ghi dự án + việc cần duyệt, nháy taskbar + số trên biểu tượng, âm thanh, giờ yên lặng (review bảo mật)
- [ ] M18-T04 UI cài đặt thông báo; nút "Mở phiên" thay cho tự nhảy phiên khi focus
- [ ] M18-T05 Ctrl K tìm mờ có điểm + tô ký tự khớp
- [ ] ~~M18-T06 Thanh trạng thái: số đếm bấm được, đếm lỗi riêng~~ Chuyển vào M20-T05 (26/11/2026)
- [ ] M18-T07 Tạo phiên: hiện từng bước worktree → setup → agent
- [ ] M18-T08 Ngăn terminal trong phiên chat
- [ ] M18-T09 Tin nhắn đầu tiên: lưu cùng phiên, gửi một lần khi agent sẵn sàng (mất dữ liệu)
- [ ] M18-T10 UI ô "Tin nhắn đầu tiên" + thẻ chờ gửi
- [ ] M18-T11 Thẻ phiên: hoạt động cuối + tin nhắn cuối (migration)
- [ ] M18-T12 Nhóm: nhánh/worktree/commit của thành viên trong `team_status` và trên ô; đổi tên "Bảng nhóm"
- [ ] M18-T13 Tìm cài đặt song ngữ
- [ ] M18-T14 Cài đặt: dấu "đã đổi" + Về mặc định từng dòng, `settings_defaults`
- [ ] M18-T15 Transcript: Ctrl F, sao chép tin, sửa và gửi lại
- [ ] M18-T16 Ctrl K: lệnh cho phiên đang mở, hành động gần đây, Theme "Theo hệ thống", nhảy tới dự án
- [ ] M18-T17 Lệnh / của app cho Codex
- [ ] M18-T18 Clone có tiến độ + Huỷ (xoá thư mục dở) (mất dữ liệu)
- [ ] M18-T19 `team_send` tới worker Terminal bằng dán (review bảo mật)
- [ ] M18-T20 Công cụ `team_diff` + nút gộp trên ô thành viên (mất dữ liệu, review bảo mật)
- [ ] M18-T21 Chip chi phí hôm nay (migration)
- [ ] M18-T22 Thay đổi: "Xem tất cả" + nhận xét dòng gửi agent
- [ ] M18-T23 Stage từng đoạn (hunk) (mất dữ liệu)
- [ ] M18-T24 Đóng milestone
- [ ] M18 (đề xuất 25/11, lập task khi tới M18) Gác lại / Hoãn phiên (settle/snooze), tự gác sau 7 ngày, Hoàn tác 5 giây, móc vào dọn worktree
- [ ] M18 (đề xuất 25/11) Checkpoint mỗi lượt bằng git ref ẩn: diff theo lượt + khôi phục file (cần sửa quyết định "rewind ngoài phạm vi" trong SPEC trước)
- [ ] M18 (đề xuất 25/11) Lần mở đầu: nhập dự án/hội thoại Claude/Codex có sẵn (chỉ đọc trên máy, người dùng tích chọn, không gửi đi)

### M19 — Desktop vững & ảnh trong chat
Nguồn: `Desktop/agent-console-research/reports/Học hỏi từ t3code.md` (bảng ưu tiên mục 1–3, 10) và ghi chú nghiên cứu về ảnh trong chat của app tham chiếu (lưu ngoài repo). Đặc tả SPEC §25 (S-HD-1..5, S-IMG-1..4), kiến trúc ARCHITECTURE §21.
- [x] M19-T00 Đặc tả, kiến trúc, truy vết
- [x] M19-T01 Sao lưu file DB trước khi nâng cấp schema (migration, mất dữ liệu)
- [x] M19-T02 Cam kết không telemetry: test chặn API mạng ở Rust và UI + dòng Quyền riêng tư trong Giới thiệu
- [x] M19-T03 Mọi tiến trình con ẩn cửa sổ, không symlink (test quét mã) + bước cài trên tài khoản Windows sạch
- [x] M19-T04 Giới hạn dung lượng lưu của input công cụ (64 KiB/giá trị) và diff (512 KiB)
- [x] M19-T05 Dữ liệu ứng dụng trong Cài đặt › Nâng cao: dung lượng + Thu gọn + Mở thư mục (DB)
- [x] M19-T06 Đọc ảnh chat an toàn (danh sách cho phép, kiểm nội dung) + phân loại đính kèm theo nội dung (review bảo mật)
- [x] M19-T07 Ảnh thu nhỏ trong ô soạn tin
- [x] M19-T08 Ảnh trong transcript: ảnh đính kèm, ảnh agent đọc, ảnh markdown trên máy
- [x] M19-T09 Trình xem ảnh: phóng to, ←/→, Sao chép ảnh, Mở bằng app mặc định, Hiện trong thư mục
- [x] M19-T10 Đóng milestone

### M21 — Chống đơ
Nguồn: yêu cầu của người dùng 26/11/2026 (chat và terminal đơ sau một lúc dùng; "phải nhanh, không chậm rì") và audit code cùng ngày. Đặc tả SPEC §27 (S-RS-1..24). Lane R (Rust) và lane U (giao diện) chạy song song, mỗi lane làm tuần tự theo plan.
- [x] M21-T00 Đặc tả §27, ngân sách tốc độ, truy vết, plan
- [x] M21-T10a Harness soak "đơ" + đo số nền trên main 3 lần (U)
- [x] M21-T01a Sự kiện tới cửa sổ có nhịp, gộp, tự đồng bộ lại khi lỡ; input công cụ lớn chỉ gửi phần đầu (R, bảo mật)
- [x] M21-T01b Cửa sổ đọc lại sau khi đồng bộ; Hiện đầy đủ cho dòng công cụ bị cắt (R)
- [x] M21-T02a Output terminal và IPC không chờ phiên khác khởi động, lệnh kill hay DB (R)
- [x] M21-T02b Thu gọn DB từng bước, xoá phiên dài theo lô (R, DB)
- [x] M21-T03 Phím terminal: một luồng ghi mỗi PTY, không đọc DB, không chặn khi pipe đầy (R, bảo mật)
- [x] M21-T04a Output terminal tự nối lại; báo tại chỗ khi không mở được, có Thử lại (R)
- [x] M21-T04b Kiểm soát luồng PTY ↔ xterm; cuộn tối đa 100 000 dòng (R)
- [x] M21-T05a Dừng trả lời ngay, buộc dừng sau 10 s, Khởi động lại agent; một tin chỉ tới agent một lần (R, tiền)
- [x] M21-T05b Biết agent thoát trong 3 s; đánh dấu agent im lặng (R)
- [x] M21-T05c Thông báo "Agent chưa phản hồi từ HH:mm" và băng "đóng băng" trong chat (R)
- [x] M21-T06a Hạn chờ cho các lệnh chặn bước kế tiếp, lỗi kèm Thử lại (U)
- [x] M21-T09 Phím thường gõ trong terminal luôn vào terminal; thẻ chỉ lấy con trỏ khi ô soạn rảnh (U)
- [x] M21-T09b tmux của bạn chạy trong terminal từ xa như khi đăng nhập thường: Ctrl+B tới được, tmux của app không giữ phím prefix và không để lại biến `TMUX` (U) (kiểm tay của người dùng còn chờ, cùng T09c)
- [x] M21-T09c Terminal từ xa mở shell đăng nhập của bạn (bash, zsh…) thay cho `/bin/sh`: lịch sử, Tab, alias, PATH (U) (kiểm tay của người dùng còn chờ, cùng T09b)
- [x] M21-T06b Tin gửi hiện ngay, "Đang gửi…" sau 300 ms, trạng thái chưa rõ + Gửi lại không trùng (U, tiền)
- [x] M21-T07a Markdown theo khối khi stream; thẻ xin quyền nhẹ; giới hạn dòng của phiên đang mở (U)
- [x] M21-T07b Việc nền: nháp lưu sau 0,5 s, độ rộng thanh bên lưu khi thả, màu terminal chỉ đổi khi cần, sổ ticket, phòng họp (U)
- [x] M21-T08a Lỗi giao diện cô lập từng phần; Tải lại cửa sổ giữ phiên; bắt lỗi toàn cục (U)
- [x] M21-T08b Cửa sổ treo 30 s thì hỏi Tải lại cửa sổ / Chờ thêm (U)
- [x] M21-T10b Soak đóng milestone: trước/sau trong PERF (U) — tải nặng còn 5 ngân sách tốc độ chưa đạt, bạn chấp nhận 30/11 ("ok"); bản phát hành đo lại khi tải nhẹ (M22-T03)
- [x] M21-T11 Đóng milestone

### M20 — Giao diện mới & chỉn chu toàn app
Nguồn: mẫu B3/B4 và góp ý bố cục B5, bản demo D1–D8, đánh giá C1; ảnh mẫu trong `docs/design/identity/`. Đặc tả SPEC §26 (S-VI-1..18), kiến trúc ARCHITECTURE §22, bảng thuật ngữ `docs/design/GLOSSARY.md`. Nền: T00 → T01 → T01b → T02 → T03; lane A: T04 → T05, T06, T07 → T09 → T10 → T22 → T11 → T12; lane B: T14 → T16, T23 → T19; lane C: T08 → T13 → T24; rồi T20, T21 (thứ tự 30/11/2026: bạn ưu tiên WSL).
- [x] M20-T00 Đặc tả §26, tài liệu thiết kế, bảng thuật ngữ, ảnh mẫu, truy vết
- [x] M20-T01 Một bảng thuật ngữ cho mọi chuỗi (test chặn từ sai, dấu kiểu cũ) + 6 khoá notice còn thiếu (test quét mã Rust; gồm 2 khoá M15 không còn dùng)
- [x] M20-T01b Tên Termplex ở cửa sổ, thanh tiêu đề, bộ cài, thông báo, Giới thiệu (giữ mã định danh, dữ liệu không đổi)
- [x] M20-T02 Token màu sáng/tối, phông mono, độ tương phản
- [x] M20-T03 Thành phần cơ bản: nút, nhãn, phím, tab, ô nhập, menu, hộp thoại, toast
- [x] M20-T04 Ký hiệu trạng thái theo hình (vòng quay, ◆, ✕, ✓, ○) ở mọi nơi (lane A)
- [x] M20-T05 Thanh tiêu đề, thanh trạng thái kiểu tmux (gồm M18-T06: số đếm bấm được), khung Chi tiết nổi khi vùng chính dưới 760px (lane A)
- [x] M20-T06 Sidebar: mỗi máy một dòng + thu gọn được, dấu "›" ở phiên đang chọn (lane A)
- [x] M20-T07 Transcript: khối lời nhắc "›", dòng công cụ ghi rõ lệnh, dòng tổng kết mỗi lượt, thẻ tệp (lane A)
- [x] M20-T08 Ô soạn tin (tối đa 128px, dòng máy · thư mục · nhánh) + thẻ xin quyền (lane A)
- [x] M20-T09 Thanh tiêu đề phiên (VS Code, link dev server) + khung Chi tiết mở tab Thay đổi (lane A)
- [x] M20-T10 Terminal: một thanh ở trên, dòng máy · thư mục · nhánh ở đáy; thông báo (mất kết nối, đã thoát…) nằm trong dòng đó; đang tự nối lại thì màu xám, không tính là cần bạn (lane A, trước T22; bạn duyệt bản nháp 2 ngày 30/11)
- [x] M20-T11 Link tệp:dòng trong terminal mở VS Code đúng dòng, cả phiên WSL/SSH qua VS Code Remote (lane A, review CEO)
- [x] M20-T12 Xem song song: ô kiểu tmux, chỉ ô đang chọn có khung trả lời, tự giảm số cột (lane A)
- [x] M20-T13 Hộp thoại Phiên mới (hiện nơi phiên sẽ chạy), Ctrl K, hướng dẫn đầu, hộp xác nhận (lane C)
- [x] M20-T22 Agent phụ gọn như app tham chiếu: một nhóm "Đã giao 4 agent phụ · 4 đang chạy · 31 giây · 237,7k token", mỗi agent phụ một dòng (model, công cụ đang dùng, token) (lane C theo lệnh CEO 01/12, sau T10; bạn yêu cầu 30/11; closure trước gate CEO, xem VERIFIED NOTE)
- [x] M20-T14 Cài đặt: 5 nhóm, chuyển các dòng nằm sai chỗ, đổi tên trang (lane B)
- [x] M20-T15 Cài đặt › Agent: mỗi CLI một thẻ (lane B)
- [x] M20-T16 Cài đặt › Phím tắt dạng bảng (lane B)
- [x] M20-T23 Chọn phông chữ từ các phông có trên máy, phông đủ dấu tiếng Việt lên đầu (nhóm "Thiếu dấu tiếng Việt" xếp sau); terminal chỉ hiện phông đơn cách trừ khi bật "Hiện mọi phông"; xem trước Ẫ ỗ ữ ặ, 0O 1lI; mặc định mới JetBrains Mono, hàng cao 20 px ở cỡ 13 (lane B, sau T15c; bạn yêu cầu 30/11)
- [x] M20-T25 Ô nhập và khung theo bản mẫu: khung bo 8 px, ô nhập lõm cao 32 px, một cột 270 px (lane B, sau T23; trước T17)
- [x] M20-T26 Zoom bằng Ctrl + lăn chuột (cùng nấc với Ctrl+= / Ctrl+-), có nhãn 'Tỉ lệ giao diện 110% · Đặt lại' (lane C, sau T22; review: CEO, 1 vòng sửa)
- [x] M20-T17 Công cụ quản lý máy (khoá SSH, WSL, sao lưu) chuyển ra khung Máy (lane B)
- [x] M20-T18a Ô chọn agent của công thức Git giữ lựa chọn cuối cùng khi đổi hai lần trong lúc đang lưu (theo T18, ghi chú N1; lane B; closure trước gate CEO, xem VERIFIED NOTE)
- [x] M20-T18 Sửa từng trang Cài đặt: Git tự lưu, công tắc Dọn dẹp, Thống kê một mốc thời gian, màu dự án, mẫu ticket, "Sao chép thông tin" (lane B; closure trước gate CEO, xem VERIFIED NOTE)
- [x] M20-T19 Màn Cơ sở dữ liệu: một cột bên, nhãn môi trường chỉ bằng chữ, ô lọc dưới tên kết nối, màn trống có nút (lane B, sau T05 và T09; closure trước gate CEO, xem VERIFIED NOTE)
- [x] M20-T29 Kiểu Mac, phần nền: màu, phông Inter, nút và ô nhập, luật mới trong SPEC (chạy song song với T28a)
- [x] M20-T30 Kiểu Mac, khung: thanh bên cao hết cửa sổ với logo ở đầu, tab dạng viên, thanh trạng thái, bảng lệnh, mục Cài đặt (sau T29 và T28a)
- [x] M20-T31 Kiểu Mac, chat: tin của bạn thành bong bóng bên phải, khung soạn tin mềm, dòng ngữ cảnh có biểu tượng (sau T29)
- [x] M20-T32 Kiểu Mac: terminal theo chủ đề sáng/tối, khung Chi tiết, xem song song, đường dẫn bằng phông giao diện (sau T29)
- [x] M20-T20 Chủ đề sáng, ảnh nền giữ độ tương phản, cửa sổ 960×600, theo kiểu Mac (CEO APPROVED R1 03/12; 341 tệp/4095 test, 396 ảnh đã xem)
- [x] M20-T27 Thanh tiêu đề thành dải tab phiên giống bản tham chiếu, giai đoạn 1: mỗi tab là một phiên đang mở (chấm trạng thái, biểu tượng agent, tiêu đề, ×), đóng tab = cho phiên ngủ, "+" và nút "Lệnh" (Ctrl+K), phải chỉ còn nút cửa sổ; tab và tab đang chọn được lõi Rust nhớ và mở lại; các giai đoạn sau (nhiều tab mỗi phiên, tab loại khác, chia ô, tiến trình nền giữ agent chạy) liệt kê trong kế hoạch (lane C, bạn yêu cầu 01/12 21:35 và sửa 21:50; sau T26, trước T19)
- [x] M20-T28a Thanh tiêu đề trước bản 0.3.0: menu ··· dùng chung danh sách hành động với bảng lệnh, ẩn/hiện thanh bên, lùi/tiến giữa các tab đã mở (hai dòng phím chưa gán), xoá phiên đang mở chọn tab bên cạnh; + vẫn mở Phiên mới; chỉ UI (CXB, sau T27; người dùng chốt 02/12)
- [x] M20-T33 Nút Chi tiết lên thanh tiêu đề, ngay bên trái các nút cửa sổ; header của chat bỏ nút Chi tiết (CEO APPROVED R1 03/12; 342 tệp/4099 test, 56 ảnh đã xem; sau T20)
- [x] M20-T21 Đóng milestone (ảnh so với mẫu, chấm lại điểm)

### M24 — Chống đơ đợt 2
Người dùng yêu cầu 01/12/2026: app cạnh tranh đơ quá nhiều, Termplex phải tối ưu để thắng. Mở lại 5 ngân sách tốc độ của S-RS-11 mà M21-T10b chưa đạt (bạn đã chấp nhận 30/11, nay rút lại). Làm song song với M20, xong trước M22. Plan: `docs/plans/M24-no-freeze-2.md`. Tên app cạnh tranh và số đo của nó không ghi vào repo.
- [x] M24-T00 Plan, ghi chú S-RS-11 trong SPEC, ROADMAP, dòng chấp nhận trong TRACEABILITY (L)
- [x] M24-T01 Bản phát hành của main trên máy này: sàn khi rảnh, một lần chạy nhẹ, 3 lần soak "đơ" 10 phút làm số nền, phân bố khoảng khung hình của từng lần (có lưỡng đỉnh không) (U)
- [x] M24-T02a Hồ sơ CPU của cửa sổ dưới tải "đơ": 10 chi phí lớn nhất của luồng giao diện, số tin và lệnh IPC mỗi giây, tin không đổi gì (U)
- [x] M24-T02b Phép đo riêng phần lõi (đọc cài đặt và danh sách phiên khi ghi dồn dập) và tách thời gian chờ của `settings_get`, `sessions_list` giữa máy chủ và cửa sổ (R)
- [ ] M24-T03…T09 Các bước sửa, thêm vào plan sau T02a và T02b và được CEO duyệt trước khi code; mỗi bước một chi phí, một test đỏ trước, một lần đo cùng giờ (U, R)
- [ ] M24-T10 Soak đóng: "đơ" 60 phút + soak 20 phút trên bản cuối, cả 5 ngân sách đạt (U)
- [ ] M24-T11 Đóng milestone: SPEC, TRACEABILITY, PERF, IDEAS, ghi chú của M22-T03 (L)

### M22 — Phát hành bản đầu (Termplex 0.3.0)
Người dùng chốt 27/11/2026: tên Termplex, bộ cài chưa ký số, GitHub Release trong repo hiện tại. Bắt đầu khi M21, M20 và M24 đã đóng.
- [ ] M22-T01 Commit phát hành: số phiên bản 0.3.0, `docs/RELEASE.md` và phần Cài đặt trong README (SmartScreen, gỡ bản beta mà giữ dữ liệu) — đã chạy kiểm nhẹ; cổng FULL chờ CEO (sau M24-T04)
- [x] M22-T01c Bố cục khung soạn: ô nhập trước, quyền bằng biểu tượng, một menu model/suy luận, ngữ cảnh dưới khung, nút tròn, co hẹp không cuộn ngang (U)
- [x] M22-T01d Sửa máy từ xa: Terminal nhanh mở shell đăng nhập, kiểm tra đăng nhập CLI, đo đúng ổ đĩa WSL (R)
- [x] M22-T01e "Tải lại cửa sổ" cứu được trang bị kẹt trong JavaScript (AC8 của M22-T03 trượt: `window.reload()` là gọi native nhưng trang không commit được): dựng lại cửa sổ `main` (phương án b, đã thử trên bản smoke); T02 và T03 chạy lại sau khi xong
- [x] M22-T01f Công tắc Tự kết nối lại trong Cài đặt › Máy, giữ cấu hình giám sát khi lưu và báo lỗi khi lưu thất bại (U)
- [x] M22-T01h Tải lại cửa sổ, ba góc hẹp: thoát khi đang dựng lại cửa sổ vẫn thoát được, cửa sổ đang thu nhỏ quay lại trên màn hình, cờ đang dựng lại luôn được nhả kể cả khi luồng dựng bị panic (R)
- [x] M22-T01i Tải lại cửa sổ giữ nguyên cỡ cửa sổ: lưu cỡ trong (client) thay vì cỡ ngoài, nên cửa sổ thường không còn to thêm khoảng 15×8 px mỗi lần tải lại (R)
- [x] M22-T01j Menu model có ô tìm, một dòng mặc định và thanh trượt mức suy luận
- [x] M22-T01k Vòng ngữ cảnh cạnh model, mở xem số token đã dùng và giới hạn
- [x] M22-T01l Thu thanh tiêu đề xuống 36 px và dùng chung chiều cao cho bố cục
- [x] M22-T01m Đặt menu lệnh nhanh cạnh nút thêm tab, giữ Ctrl+K
- [x] M22-T01n Bỏ hàng tiêu đề phiên, chuyển thao tác vào menu và thông báo lỗi
- [x] M22-T01o Đặt biểu tượng ứng dụng, menu và nút ẩn/hiện thanh bên cạnh nhau
- [x] M22-T01p Nội dung phát hành cho sáu thay đổi sau buổi duyệt bản ứng viên 0.3.0: menu model có ô tìm và thanh trượt mức suy luận, vòng ngữ cảnh cạnh model, thanh tiêu đề thấp hơn với nút …, bỏ hàng tên phiên (Khởi động lại và Kết nối lại nằm ngay chỗ lỗi), nút ẩn/hiện thanh bên cạnh biểu tượng ứng dụng; một dòng về những gì bản beta mất (D)
- [x] M22-T01q Sửa năm lỗi của thanh tiêu đề và thanh bên được phát hiện khi rà soát trước phát hành (U)
- [x] M22-T01r Sửa tài liệu phát hành cho khớp với mã: nhánh được đổi tên sau tin nhắn đầu (khi bật Tự đổi tên nhánh), README không hứa công cụ cơ sở dữ liệu cho agent, danh sách plugin trong kiến trúc, ô đã làm của T01g và T01i, bỏ tên lane (D)
- [x] M22-T01s Ảnh trong chat không bao giờ đọc đường dẫn mạng (`\\máy\thư mục`), trừ khi nằm trong thư mục phiên cũng là đường dẫn mạng (WSL); gợi ý công tắc Tin cậy thư mục làm việc nói rõ công tắc chưa được áp dụng và phiên Chat nạp cấu hình, hook, MCP của thư mục mà không hỏi (U)
- [x] M22-T01t Đóng Core thì cơ sở dữ liệu đóng theo: Core chặn callback của agent và chờ (có giới hạn) các luồng phụ của chat (gửi hàng đợi, nhả handle, callback) xong việc trước khi buông runtime chat, nên thư mục dữ liệu của test không còn bị giữ — sửa lỗi CI chập chờn "temp folder still in use" (R)
- [x] M22-T01u Nội dung phát hành cho đợt giao diện M28: tab theo không gian worktree (tab tệp và diff, phím tắt tab, Ctrl+Shift+T), menu model thật (Nhanh, Ultracode), chat gọn (gói lượt đã xong), nút worker thay dải thẻ nhóm, menu và hộp thoại, thẻ Xem song song cao bằng nhau; giới hạn đã biết (Nhanh không giữ qua lần mở lại, danh sách tab vừa đóng chỉ trong một lần chạy) (D)
- [x] M22-T01v Công cụ đo bỏ qua bản sao đang đóng của bảng lệnh (e2e-soak, e2e-profile); nội dung phát hành ghi rằng mọi phím tắt tab đổi được trong Cài đặt › Phím tắt (T+D)
- [x] M22-T01w Nội dung phát hành ghi phiên Terminal trên WSL, SSH và Docker là thử nghiệm trong 0.3.0 (đã qua test tự động, chưa chạy trên máy thật); M22-T03b chuyển sang 0.3.1 (D)
- [x] M22-T01g Nội dung phát hành cho các thay đổi sau commit phát hành: khung soạn, sửa máy từ xa, tải lại cửa sổ dựng lại cửa sổ, công tắc tự kết nối lại; giới hạn đã biết (Changes chỉ đọc, không dọn máy từ xa, Docker không tự nối lại) (D)
- [ ] M22-T02 Build bộ cài từ commit phát hành, ghi tên, dung lượng, SHA-256, tên tệp exe
- [ ] M22-T03 Kiểm bản build trên dữ liệu riêng (E2E, soak 3 phút, ảnh) — chạy sau M30, M31 và M32 (người dùng chốt 09/12/2026)
- [ ] M22-T03b Kiểm phiên Terminal (Claude, Codex, Blank trong tmux) trên máy thật WSL, SSH và Docker: distro thử riêng ac-test-termplex trên máy Windows thứ hai có WSL, bạn đăng nhập Claude/Codex một lần trong đó, nhóm không mở tệp đăng nhập, gỡ sạch khi xong — chuyển sang 0.3.1 (người dùng chốt 08/12/2026)
- [ ] M22-T04 Bạn thử bộ cài thật theo danh sách trong `docs/RELEASE.md` — chạy sau M30, M31 và M32 (người dùng chốt 09/12/2026)
- [ ] M22-T05 GitHub Release: nháp, bạn duyệt, rồi công bố — chạy sau M30, M31 và M32 (người dùng chốt 09/12/2026)

### M23 — Ngay sau bản đầu
Bạn chốt 30/11/2026: làm ngay sau khi phát hành M22. Plan: `docs/plans/M23-after-first-release.md`.
- [x] M23-T00 Chỉnh theo đợt duyệt bản 0.3.0: báo lỗi đúng lúc khi thêm lệnh, giữ độ rộng thanh suy luận, đưa Nén ngữ cảnh vào menu thao tác, giữ tên phiên trên một dòng riêng và cập nhật tài liệu (phát hành trong 0.3.1)
- [x] M23-T01 Agent phụ của Codex hiện như Claude (nhóm và dòng của M20-T22)
- [ ] M23-T02 Phiên tmux của bạn mở trong Termplex: Ctrl K liệt kê, gắn vào mà không chiếm quyền, cửa sổ tmux thành tab, chữ của thanh tmux hiện màu xám ở dòng dưới (bạn duyệt bản nháp 2 ngày 30/11)
- [x] M23-T03 Chi tiết tab (từ M20-T28): ghim tab, kéo để đổi thứ tự, menu chuột phải, đóng nhiều tab với một câu hỏi, nút "+" thành ô tìm tab / phiên / tệp / agent; lõi Rust thêm cột pinned (sau bản 0.3.0, người dùng chốt 02/12)
- [ ] M20-T24 Trạng thái chính xác cho phiên Claude terminal trên WSL (và SSH, Docker): hook của Claude báo "đang làm / cần bạn / chờ", đồng hồ "đã chờ" chạy đúng lúc Claude bắt đầu chờ; chưa có tín hiệu thì ghi "đoán theo chữ terminal in ra"; kèm màu thật và ô nhập của agent ở hàng dưới cùng (lane C; bước 0 chạy trên WSL của bạn khi bạn đồng ý; review CEO) (chuyển từ M20 ngày 03/12/2026: làm ngay sau bản 0.3.0; plan vẫn ở `M20-new-look.md`)

### M25 — Lịch sử phiên
CEO duyệt 02/12/2026 (theo hướng người dùng 01/12/2026). Plan: `docs/plans/M25-session-history.md`. Tên app tham chiếu không ghi vào repo.
- [x] M25-T00 Plan, mục §28 S-HI-1…7 trong SPEC, ROADMAP, dòng chấp nhận trong TRACEABILITY (L)
- [ ] M25-T01 Thử thật: định dạng tệp phiên trên đĩa của hai CLI, fixture đã làm sạch, quy tắc tiếp tục (thư mục khác, `codex resume`) ghi vào PROTOCOLS (R)
- [ ] M25-T02 Chỉ mục: quét chỉ đọc, đọc phần mới theo offset, SQLite + FTS5, ưu tiên thấp, sự kiện tiến độ ≤ 4/giây (R)
- [ ] M25-T03 Lệnh, Api và FakeApi (R)
- [ ] M25-T04 Tiếp tục: đúng tài khoản, đúng thư mục, phiên trên thư mục có sẵn không bao giờ bị xoá (R)
- [ ] M25-T05 Bảng Lịch sử: danh sách ảo, tìm, phạm vi, sắp xếp, nhóm, chi tiết, các nút (U)
- [ ] M25-T06 Đo tốc độ và đóng milestone (R+U)

### M26 — Lệnh chạy nền trong chat
Duyệt 03/12/2026; bắt đầu sau bản 0.3.0. Plan: `docs/plans/M26-background-commands.md`.
- [ ] M26-T01 Ghi fixture lệnh nền thật, yêu cầu Dừng và hành vi khi rảnh; chỉ sau khi phát hành 0.3.0 (R)
- [ ] M26-T02 Lõi: Dừng từng lệnh, trang đầu chứa lệnh còn chạy, khôi phục đúng theo tiến trình agent (R)
- [ ] M26-T03 Giao diện: thẻ trên ô soạn, nút đếm, danh sách và Dừng, Api và FakeApi (U)
- [ ] M26-T04 Đóng milestone: SPEC, PROTOCOLS, ROADMAP, truy vết (L)

### M28 — Giao diện ngang app tham chiếu, đợt 1
Người dùng duyệt 08/12/2026. Plan: `docs/plans/M28-ui-parity.md`.
- [x] M28-T01 Thẻ Xem song song cao bằng nhau (U)
- [x] M28-T02 Menu, hộp thoại, popover, toast và tooltip có viền, độ sâu và chuyển động (U)
- [x] M28-T03 Chat gọn: dòng công cụ mảnh và gói lượt đã xong (U)
- [x] M28-T04 Nút worker thay dải thẻ nhóm (U)
- [x] M28-T05 Menu model: model thật, mức suy luận, Fast và Ultracode (R+U)
- [x] M28-T06 Không gian worktree và tab của nó trong core, migration 0029 (R)
- [x] M28-T07 Thanh tab hiện không gian đang mở (U)
- [x] M28-T08 File và diff mở thành tab của không gian (U)
- [x] M28-T09 Bảng lệnh, phím tắt và dáng thanh tab (U)
- [x] M28-T10 Dải tab dễ đọc hơn và phím tắt tab đổi được (R+U)
- [x] M28-T11 Thanh tab trông như app tham chiếu (U)

### M27 — Worktree là một không gian, như app tham chiếu
Viết lại 08/12/2026 theo quyết định của người dùng (thay plan thanh bên theo worktree duyệt 03/12/2026). Plan: `docs/plans/M27-worktree-workspace.md`. Bản 0.3.0 chờ T01–T06; phần còn lại làm sau 0.3.0. Chỉ các task thẻ thanh bên (T13–T17) chờ người dùng duyệt bản mẫu ở T09.
- [x] M27-T01 Tab terminal trong core: số nhỏ nhất còn trống, shell trong thư mục của phiên, migration 0030 (R)
- [x] M27-T01b Báo cho cửa sổ khi shell của tab terminal kết thúc (R)
- [x] M27-T02 Tab terminal trên thanh tab và vùng chính, Ctrl+T (U)
- [x] M27-T08b Tab terminal trong worktree WSL (Ubuntu), như app tham chiếu; làm trước M27-T03 (người dùng chốt 09/12/2026) (R+U)
- [x] M27-T03 Nút "+" mở menu tab mới như app tham chiếu (U)
- [x] M27-T04 Bấm thẻ ở thanh bên mở không gian ở tab dùng lần cuối, thẻ đếm số terminal (U)
- [x] M27-T05 Nhiều phiên dùng chung một worktree (R)
- [x] M27-T06a Claude và Codex chạy ngay trong worktree đang mở, từ menu "+" (U)
- [x] M27-T06c Menu "+" chọn agent như app tham chiếu: mỗi agent một dòng, thẻ cấu hình chọn model, mức suy nghĩ, chạy chat hay terminal (người dùng chốt 09/12/2026) (R+U)
- [x] M27-T06b Một thẻ cho mỗi worktree ở thanh bên, có nút gọn "N agent", như app tham chiếu (người dùng chốt 09/12/2026) (U)
- [ ] M27-T07 Thư mục chính của repo là một không gian, trong core (R)
- [ ] M27-T07b "Mở thư mục chính" trong menu dự án (U)
- [ ] M27-T08 Chọn shell cho terminal mới, thêm WSL (R+U)
- [ ] M27-T09 Bản mẫu và đặc tả thanh bên, chờ người dùng duyệt (L+U)
- [ ] M27-T10 Danh mục worktree, khóa đường dẫn dùng chung, bộ nhớ đệm và sự kiện (R)
- [ ] M27-T11 Hiện/ẩn, bỏ qua, khóa đường dẫn duy nhất và nhận worktree bên ngoài (R)
- [ ] M27-T12 Kho trạng thái cửa sổ và đồng hồ dùng chung (U)
- [ ] M27-T13 Hàm thuần nhóm agent theo worktree (U)
- [ ] M27-T14 Thẻ worktree, dòng agent và thẻ nhà (U)
- [ ] M27-T15 Dòng worktree tìm thấy đang ẩn, Hiện, Giữ ẩn và Bỏ qua (U)
- [ ] M27-T16 Menu, chọn nhiều dòng và bàn phím (U)
- [ ] M27-T17 Áp dụng vào thanh bên, cập nhật test và kiểm toàn bộ (U)
- [ ] M27-T18 Tùy chọn: nhảy tới worktree trong Ctrl K (U)

### M29 — Giao diện ngang app tham chiếu, đợt 2
CEO duyệt 08/12/2026; người dùng trả lời các câu hỏi cùng tối. Plan: `docs/plans/M29-ui-parity-wave2.md`. Phát hành sau 0.3.0: chỉ gộp vào main sau khi ghi lại commit gắn thẻ 0.3.0. T15 chờ các task thẻ thanh bên M27-T13…T17.
- [ ] M29-T01 Lỗi trong chat trông như lỗi: dòng lỗi có biểu tượng, chi tiết gập lại, thông báo trên ô soạn tin có tông (U)
- [ ] M29-T02 Toast nằm trên thanh trạng thái, có nút đóng, dừng giờ khi trỏ chuột; thanh trạng thái bỏ ô viền, có menu chuột phải (U)
- [ ] M29-T03 Cài đặt: một lối ra, hàng vừa nội dung, tiêu đề nhóm 15/21 (U)
- [ ] M29-T04 Tin nhắn: sao chép, giờ, lên đầu tin, gập lời nhắn dài (U)
- [ ] M29-T05 Màn hình chính hiện phiên cần bạn và phím tắt; màn chào lần đầu chỉn chu (U)
- [ ] M29-T06 Ô soạn tin: Dừng bình tĩnh, chế độ có tên, focus nhẹ, gợi ý @ và / (U)
- [ ] M29-T07 Khối mã và Markdown: nút sao chép, xuống dòng, tiêu đề có cấp (U)
- [ ] M29-T08 Trang diff: bỏ dòng git thô, tệp và đoạn trước/sau, Stage tại chỗ (U)
- [ ] M29-T09 Thay đổi: thao tác cả nhóm, gập nhóm, ô commit giãn ra (U)
- [ ] M29-T10 Terminal: thanh tìm đầy đủ, menu chuột phải, thẻ báo đã thoát (U)
- [ ] M29-T11 Xem song song: thời gian tương đối, viền cam khi cần bạn, chưa đọc in đậm (U)
- [ ] M29-T12 Hộp Phiên mới vừa cửa sổ và nói vì sao chưa tạo được (U)
- [ ] M29-T13 Một ô chọn chung thay danh sách của Windows: thành phần và hộp Phiên mới (U)
- [ ] M29-T14 Đọc chat dài: thanh cuộn, cuộn ở lề, nút xuống cuối gọn (U)
- [ ] M29-T15 Thanh bên: phiên ngủ mờ đi, đếm việc chờ, một hàng nút dưới đáy (U)
- [ ] M29-T16 Thanh tiêu đề là đầu trang; nút lùi/tiến lên đầu thanh bên (U)
- [ ] M29-T17 Tệp đổi trong chat: danh sách gập, diff có số dòng, sao chép (U)
- [ ] M29-T18 Agent con, suy nghĩ và mọi phần gập: gọn và mượt (U)
- [ ] M29-T19 Lượt đang chạy: đồng hồ, giới hạn, phím cho câu hỏi, tin nhóm mở được (U)
- [ ] M29-T20 Danh sách trong ô soạn tin: lệnh /, hàng chờ, tìm model (U)
- [ ] M29-T21 Hàng mức suy luận, chip model và vòng ngữ cảnh (U)
- [ ] M29-T22 Dán và thả tệp có phản hồi (U)
- [ ] M29-T23 Cài đặt dùng ô chọn chung (U)
- [ ] M29-T24 Cơ sở dữ liệu dùng ô chọn chung (U)
- [ ] M29-T25 Mức xám và độ tương phản chữ (U)
- [ ] M29-T26 Thành phần nhỏ: chữ nhãn 500, nút thanh công cụ, huy hiệu, phím, công tắc, thanh cuộn, thẻ, hàng menu (U)
- [ ] M29-T27 Một thanh trượt chung (U)
- [ ] M29-T28 Một mặt popover và một vòng quay chờ chung (U)
- [ ] M29-T29 Biểu tượng theo loại tệp và quy tắc cỡ biểu tượng (U)
- [ ] M29-T30 Hàng Ctrl K có tuổi và "đang mở"; phím Alt+←/→ (U)
- [ ] M29-T31 Xem tệp: tìm, xuống dòng, sao chép đường dẫn; menu cây tệp (U)
- [ ] M29-T32 Chip model đọc đúng điều CLI đang chạy (R+U)
- [ ] M29-T33 Hàng Thay đổi có số dòng +/− và menu (R+U)
- [ ] M29-T34 Xem song song: tin cuối của bạn, ô lọc, thứ tự đứng yên (R+U)
- [ ] M29-T35 Cài đặt nằm trong khung app (U)
- [ ] M29-T36 Thẻ yêu cầu nằm ở chỗ ô soạn tin (U)
- [ ] M29-T37 Liên kết trong chat và trong trình đọc Tệp mở trình duyệt (U)
- [ ] M29-T38 Cửa sổ nhỏ hơn, thanh bên mở tới 720 px (U)
- [ ] M29-T39 Tô màu mã: khối mã, diff và xem tệp (U)

### M30 — Tài khoản như app tham chiếu
Người dùng chốt 09/12/2026: chưa phát hành 0.3.0 khi tài khoản chưa được chứng minh. Plan: `docs/plans/M30-accounts.md`. Mọi task chặn bản 0.3.0; làm theo thứ tự, mỗi task một PR. M22-T03, T04 và T05 chạy sau M30. T07b chờ bạn có tài khoản thử riêng.
- [x] M30-T01a Chỉ đăng nhập trong thư mục do Termplex tạo: biến môi trường lúc chạy không đổi được thư mục đăng nhập, bỏ `login_open` và `account_add`, đóng hai lỗ của chốt chặn test (terminal và kiểm tra đăng nhập không lấy CLI thật từ PATH) (R+U)
- [x] M30-T01b "Đăng nhập lại" qua thư mục tạm: chỉ thay đăng nhập khi CLI báo đúng người đó; đăng nhập người khác bị từ chối và đăng nhập đang dùng giữ nguyên; tài khoản nhập từ app tham chiếu không bao giờ ghi vào thư mục của app kia (R+U)
- [x] M30-T02 Lịch sử dùng chung: thư mục lịch sử của mọi tài khoản là junction vào `~/.claude` và `~/.codex`, `history.jsonl` là hard link, tệp đăng nhập giữ riêng, gộp thư mục cũ không ghi đè, Gỡ tài khoản không bao giờ đi theo liên kết (R+U)
- [x] M30-T03a Một môi trường tài khoản cho mọi agent và trình trợ giúp (tiêu đề, lời nhắn đầu, commit message, sổ ticket); cài đặt khởi chạy không được chuyển tài khoản được quản lý; ma trận CLI giả (R)
- [x] M30-T03b Tab terminal, phiên Terminal trống và shell của phiên chat theo lựa chọn tài khoản: môi trường và trình bọc `claude`/`codex` cho PowerShell, cmd và Git Bash, đọc lại lựa chọn mỗi lần chạy (R)
- [x] M30-T03c Bỏ đổi tài khoản theo từng phiên (UI, IPC, core); `sessions.account_id` chỉ ghi tài khoản của lần chạy cuối, DB cũ vẫn mở được (R+U)
- [x] M30-T04a Đổi tài khoản giữ hội thoại: phiên rảnh tiếp tục bằng `--resume` trên tài khoản mới, transcript ghi "Đang dùng <tài khoản>"; chat đang giữa lượt làm xong lượt trên tài khoản cũ (R)
- [x] M30-T04b Terminal Claude đang chạy: hộp thoại "Đã chuyển sang <tài khoản>" với Giữ nguyên / Khởi động lại (tiếp tục hội thoại tại chỗ), cài đặt Hỏi / Khởi động lại / Giữ (mặc định Hỏi) (R+U)
- [x] M30-T04c Terminal Codex đang chạy giữ tài khoản cũ: chip, dòng trên thanh trạng thái, Khởi động lại tiếp tục đúng hội thoại Codex (R+U)
- [x] M30-T05a Chặn chạy nhầm tài khoản: kiểm tra đã đăng nhập trước mỗi lần chạy ("Đăng nhập lại tài khoản này"), không chọn được tài khoản đã đăng xuất, cảnh báo `ANTHROPIC_API_KEY` và gạt nó khỏi tài khoản được quản lý (R+U)
- [x] M30-T05b Hỗ trợ đăng nhập: liên kết đăng nhập Claude và ô dán mã, tài khoản Codex trùng email và workspace bị từ chối (R+U)
- [x] M30-T06 Nội dung phát hành: tài khoản, phiên trên máy từ xa dùng đăng nhập của chính máy đó (thử nghiệm), giới hạn đã biết, một bước kiểm tay (D)
- [ ] M30-T07a Ma trận CLI giả trong CI: mọi đường chạy × Mặc định của hệ thống / tài khoản A / tài khoản B, đổi tài khoản, tham số tiếp tục, trình bọc của tab; bẫy chứng minh test không ghi vào `~/.claude` và `~/.codex` (R)
- [ ] M30-T07b Chạy thật với CLI thật trên thư mục dùng một lần, khi bạn có tài khoản thử; đăng nhập chính của bạn chỉ được hỏi trạng thái, kích thước và giờ sửa của tệp được ghi lại trước và sau (L)

### M31 — Chặn phát hành: chat, trạng thái và terminal
Người dùng chốt 09/12/2026: chưa phát hành 0.3.0 khi các chức năng chính chưa được chứng minh. Plan: `docs/plans/M31-release-blockers.md`. Mọi task chặn bản 0.3.0; mỗi task một PR, các lỗi chặn (T01 → T06) làm trước. T02b và T04 chờ M30-T04a, T03a chờ M30-T05a, T09 chờ M30-T04c. M22-T03, T04 và T05 chạy sau M30 và M31.
- [x] M31-T01 Số liệu hạn mức Claude đọc mọi khung trong `unifiedWindows` (5 giờ, 7 ngày); số thấp mới thay số cao cũ (R)
- [x] M31-T02a Hết hạn mức được giữ trên phiên (`limit_json`) cùng lời của CLI; thông báo ghi "Đã hết hạn mức" thay cho "Đã xong lượt"; Codex dùng API key không còn báo lỗi mỗi lần khởi chạy (R)
- [x] M31-T02b Hàng đợi tạm dừng sau khi hết hạn mức hoặc lượt gặp lỗi và nói lý do, nút Gửi tiếp; dòng hết hạn mức trong chat với giờ có lại (R+U)
- [x] M31-T03a Lỗi kèm các dòng stderr cuối của agent (tối đa 8192 ký tự) (R+U)
- [ ] M31-T03b Cuộc trò chuyện đã lưu bị mất thì nói rõ, nút Bắt đầu cuộc trò chuyện mới; hai phép thử thật không tốn token (R+U)
- [x] M31-T04 Phiên Terminal Claude làm tiếp cuộc trò chuyện ở mọi đường: đánh thức, đóng rồi mở lại tab, Khởi động lại, sau khi khởi động lại ứng dụng (dựa trên M30-T04a) (R)
- [x] M31-T05 Cửa sổ ở phía sau, thu nhỏ hay ẩn vào khay thì lượt xong của phiên đang mở vẫn là chưa đọc và có thông báo (R)
- [ ] M31-T06 Chứng minh chat nhớ cuộc trò chuyện sau khi khởi động lại ứng dụng: test agent giả trong CI và test thật với Claude, Codex (`AC_LIVE=1`, đăng nhập sẵn có, chỉ đọc) (R + L)
- [x] M31-T07 Bấm Dừng thì hàng đợi tạm dừng, không gửi tin nhắn kế tiếp (R+U)
- [x] M31-T08 Thoát bình thường không đánh dấu phiên Terminal là lỗi: lần mở sau là Đã thoát, không có mã (R)
- [x] M31-T09 Xem phiên Terminal không tự khởi chạy agent: màn hình cuối giữ nguyên, dòng "Đang ngủ · Đánh thức" và "Đã thoát · Khởi động lại" (R+U)
- [x] M31-T10 Đóng tab của agent Claude hay Codex đang chạy trong phiên Terminal thì hỏi trước, kể cả khi agent đang chờ (U)
- [x] M31-T11 Yêu cầu cho phép hay câu hỏi đến khi phiên đang chờ hoặc đang khởi chạy thì phiên thành Cần cho phép (R)
- [x] M31-T12 Panic ghi lời, vị trí và backtrace vào `logs/panic.log`; lần mở sau báo lần trước không đóng bình thường (R+U)

### M32 — An toàn worktree trước 0.3.0
CEO chốt 09/12/2026 sau đợt kiểm tra backend: ba cách làm mất việc phải sửa trước khi phát hành, thêm hai lỗi rẻ cùng chỗ. Plan: `docs/plans/M32-worktree-safety.md`. Mọi task chặn bản 0.3.0; làm theo thứ tự, mỗi task một PR; T02 không chung tệp mã với task nào nên chạy song song được. Không task nào sửa cùng hàm với task M30.
- [x] M32-T01 Nhánh chỉ có trên remote (`origin/x`) thành nhánh cục bộ `x` theo dõi nó, không bao giờ là HEAD tách rời; thư mục mang tên nhánh cục bộ; xoá bị từ chối khi worktree có commit không thuộc nhánh nào; không báo "Giữ lại nhánh" cho nhánh không có ở máy (R+U)
- [x] M32-T02 Bỏ thay đổi khôi phục từ index, không từ HEAD: tệp đã stage rồi sửa (AM) và tệp stage một phần (MM) giữ bản đã stage, không xoá tệp nào đang nằm trong index, phần bị bỏ vào Thùng rác trước (R)
- [x] M32-T03 Hộp xoá phiên liệt kê tệp chỉ có trong worktree (Git bỏ qua, không phải thư mục build lại được, không phải bản sao y hệt thư mục chính; `.env` lên đầu), nút Xoá chờ bạn đánh dấu "Xoá luôn các tệp này"; core từ chối xoá khi chưa được xác nhận; dọn dẹp giữ quy tắc riêng (R+U)
- [x] M32-T04 Worktree hỏng (repo bị chuyển hoặc đổi tên, mục quản trị bị gỡ, mất tệp `.git`) vẫn xoá được phiên; thư mục được giữ nguyên trên đĩa và hộp xoá nói rõ điều đó (R+U)
- [x] M32-T05 Xoá worktree còn thay đổi chưa commit: hộp xoá và thông báo lỗi nêu tên tệp; chỉ liệt kê, không thêm nút bỏ hết hay xoá cưỡng bức (R+U)

### M33 — Giữ lại công việc khi thao tác thất bại
Plan: `docs/plans/M33-work-loss.md`.
- [x] M33-T01 Kiểm tra trước khi gửi văn bản tự động vào terminal của agent
- [x] M33-T02 Từ chối xoá trước khi dừng phiên và ghi nhật ký từng bước xoá
- [x] M33-T03 Ghi lại tin nhắn và câu trả lời trước khi gửi
- [x] M33-T04 Lưu bản nháp và danh sách tệp đính kèm trong SQLite
- [ ] M33-T05 Giữ terminal và tab khi không dừng được tiến trình
- [ ] M33-T06 Chỉ ghi nhận hoạt động của shell sau khi gửi dữ liệu thành công
- [ ] M33-T07 Phân biệt lỗi khởi chạy với lỗi ghi sổ sau khi đã khởi chạy
- [ ] M33-T08 Ẩn nút Thử lại khi worker Terminal không hỗ trợ
- [ ] M33-T09 Không ghi đè dữ liệu bằng giá trị mặc định khi đọc thất bại
- [ ] M33-T10 Giữ câu trả lời ở màn hình tổng quan khi chuyển trang hoặc gửi lỗi
- [ ] M33-T11 Nêu rõ những tin sẽ mất và hỏi trước khi xoá toàn bộ hàng đợi
- [x] M33-T12 Chặn xoá khi lưu trữ thất bại, chỉ cho bỏ qua lần lỗi đã xác nhận
- [x] M33-T13 Ghi nhận việc xoá chưa hoàn tất khi không dọn được tệp còn sót
- [ ] M33-T14 Báo khi commit khác nội dung đã xem và cho hoàn tác an toàn
- [x] M33-T15 Xem trước khi gỡ dự án và chỉ dừng phiên sau khi giao dịch thành công
- [x] M33-T16 Chỉ xoá nhánh khi đầu nhánh khớp bản xem trước và có bằng chứng đã gộp
- [ ] M33-T17 Khôi phục nguyên văn bản nháp SQL và báo lỗi lưu

- [x] [P1 Add an SSH machine by address](P1-ssh-add-host.md)

### M39 — Giao diện mới v2

Plan: `docs/plans/M39-look-v2.md`.

- [x] M39-T01 Token màu, phông chữ và kiểm tra độ tương phản
- [x] M39-T02 Khung: tab trong thanh tiêu đề, Workspace và Hoạt động ở nhóm trên, Cài đặt và Tài khoản ở nhóm dưới, đóng bảng phải dưới 1440 px
- [ ] M39-T03 Đầu thanh bên và thẻ workspace
- [ ] M39-T04 Dải tab
- [x] M39-T05 Khung chat và khung nhập
- [ ] M39-T06 Bảng phiên trên mọi máy

## Sau v1 (chưa lập plan)

- **Ưu tiên ngay sau M23** (bạn chốt 30/11/2026, bạn làm việc trên WSL): chạy phiên Chat trên WSL, rồi máy ảo / Docker / SSH (phần Máy chủ đã chừa sẵn); phiên Terminal trên WSL / SSH / Docker nằm trong M11.
- Push / tạo PR (`gh pr create`), AI viết commit message.
- Nhiều tab và chia khung trong một phiên, tab trình duyệt.
- Nhóm dự án, kéo thả sắp xếp, chọn nhiều phiên.
- Đặt tên sản phẩm, logo, giấy phép mã nguồn trước khi public.
