# Tiến độ triển khai

Cập nhật 21/11/2026 cho 0.2.0 beta. **M0–M9: 62/62 task đã xong; M10 đã hoàn tất đến T28.** Phạm vi M11/M12 ghi bên dưới. Các số kiểm chứng cũ được giữ làm lịch sử, không phải kết quả kiểm chứng bản 0.2.0.

## Kiểm chứng lịch sử (CEO chạy lại trên `main`, 17/11/2026)

- `npm run check`: exit 0. Gồm version check, 11 test script, `traceability --check` (68/68 mục SPEC có test hoặc được chấp nhận), fmt, clippy `-D warnings`, Rust 377 pass (2 test live bỏ qua nếu không có `AC_LIVE=1`), UI 68 file / 619 test.
- Test live (M5-T03, 17/11): Claude 2.1.326 với haiku pass; Codex 0.166.0 với gpt-6-luna pass.
- Bộ cài NSIS (`npm run tauri build`): ~4,2 MB, cài per-user. Smoke test theo `docs/RELEASE.md` trên bản đã cài: 8/8 bước pass.

## Ai làm gì

- Lõi Rust (M1–M9 core), Ctrl K, Sổ ticket (M8), Cài đặt (M9-T01/T02), log/health/thoát (M9-T03/T04), cấu hình đóng gói: Codex gpt-6.1-sol (high/medium).
- UI chat (M4), terminal (M3), tab Thay đổi (M6), giám sát (M7), Xem song song, test live, a11y + đối chiếu SPEC (M9-T06), smoke test bộ cài: Sonnet 5.5 (max).
- CEO (Opus): chia việc, review, sửa test sai, merge, chạy lại toàn bộ kiểm tra.

## Còn mở (quyết định của user, không phải lỗi)

- **S-GL-1:** 17 chuỗi tiếng Việt dùng "nhánh" (giống mockup), trong khi SPEC nói giữ thuật ngữ dev bằng tiếng Anh.
- **S-GL-3:** tên sản phẩm còn hard-code ở 5 chỗ ngoài hằng UI (`tauri.conf.json` ×2, `index.html`, `notify.rs`, `main.rs`).
- **S-SH-3 (nhớ cửa sổ):** 5/5 lần khôi phục đúng; 2 lần trước đó mở ở trạng thái phóng to, không tái hiện được.
- Bấm vào toast để mở phiên: chỉ có unit test (Windows không trao focus cho cửa sổ khi thử).

## Sau M9 (18/11/2026, đã merge vào `main` 9902344)

- Nhánh hộp thoại Tạo worktree: trùng tên nhánh thì chọn Nhánh mới / Nhánh có sẵn (S-CW-10); bỏ thanh tab, "Thay đổi" và "Tệp" vào bảng Chi tiết (S-DT-2..8); tin nhắn đầu đặt tên phiên, không đổi tên nhánh (S-CW-9).
- `feat/accounts`: màn chào lần đầu, trạng thái đăng nhập, đăng nhập trong terminal riêng, đổi tài khoản theo phiên / mặc định (S-AC-*, S-OB-*). Codex review chéo: 4 lỗi đã sửa (xoá thư mục an toàn, dừng agent trước khi gỡ tài khoản, đổi tài khoản nguyên tử, chip đi qua hộp thoại).
- `feat/agent-controls`: agent hỏi lại (S-CH-11), chế độ quyền gồm bypass (S-PM-1..3), model + effort (S-MD-*), "Luôn cho phép" (S-PM-4), đồng hồ context/token/chi phí (S-CX-*).
- **Kiểm chứng lịch sử (18/11):** `npm run check` trên main: exit 0, UI 885 test, Rust 517. Test live: Claude pass; Codex pass 4/7 lần, 3 lần fail do sandbox Windows của Codex CLI (`orchestrator_helper_exit_nonzero` khi chạy lệnh), không phải lỗi app.
- Chưa kiểm bằng CLI thật: đổi model/effort qua UI giữa phiên, "Nén ngay", "Luôn cho phép" của Codex.

## M10 Nhóm agent (20/11/2026)

- **Hoàn tất T01–T28:** T28 đã hoàn tất phần kiểm chứng live cuối của S-TEAM-12.
- **Dạng Chat (T01–T20):** phiên chính tạo, nhắn, chờ và dừng worker qua cổng MCP loopback có token. Mỗi worker là một phiên có worktree và nhánh riêng do app đặt tên (migration 0017). Có hàng chờ, giới hạn RAM/ổ đĩa, ngân sách token, và bước sống của sub-agent (`AgentEvent::TaskStep`).
- **Dạng Terminal (T21–T27):** Claude qua hooks (`curl.exe` + file `--settings`) và duyệt quyền từ app; Codex qua OSC 7501 + notify. App dán task, nhận ra hộp thoại trust, tắt process khi worker xong.
- **UI (T03, T05–T08, T17–T19, T26):** hàng "Cần bạn" chung trên thanh tiêu đề, bước sống trong thẻ sub-agent, ô "Nhóm agent" khi tạo phiên, kiểu cuộc họp (cả dạng Terminal), lệnh rủi ro không duyệt nhanh, xin tạo worker, "Dừng cả nhóm", thanh bên và Xem song song.
- **Kiểm chứng lịch sử:** cổng của T27 trên `main` bdfc64d: 57 suite cargo ok, UI 197 file / 2587 test. `traceability --check`: 171 mục đều có test hoặc được chấp nhận; khoảng trống cuối của S-TEAM (S-TEAM-12, test live) đã gỡ ở T28.
- **Test live lịch sử:** T20 5/5 (Chat). T27 case 1–4 (Terminal): claude 2.1.329 với haiku, codex-cli 0.171.0 với gpt-6-luna.

### Còn mở (đã biết, chưa làm)

1. Gửi tin / thử lại cho worker dạng terminal chưa hỗ trợ ("terminal worker: not supported yet").
2. ~~Ba chỗ khởi chạy agent chưa đặt `NoDefaultCurrentDirectoryInExePath` (`commit_message.rs`, `ledger/draft.rs`, `login.rs`): cần vá trước khi phát hành cho người mở repo lạ (shim npm có thể chạy `node` nằm trong thư mục dự án).~~ Đã vá (rust/harden-exe-path): ba chỗ trên + probe auth/health, cmd.exe đường dẫn tuyệt đối, đường dẫn CLI tương đối bị từ chối.
3. Codex 0.171: Enter đầu sau khi dán task dài bị mất. App gửi thêm đúng một Enter khi trạng thái OSC cuối là idle. Nguyên nhân chưa rõ.
4. Chưa đo được Codex có báo idle khi đang hiện bảng cập nhật/hooks hay không.
5. notify của Codex đến sau mốc 3 s thì `team_wait any` không coi là tin mới. notify đến trước OSC done thì worker hiện "xong" sau 3 s.
6. Câu trả lời của worker đúng dạng `{"title": …}` bị coi là luồng đặt tiêu đề và bị bỏ.
7. Việc phát hiện server `ac_team` trong config Codex là quét chữ, không parse TOML.
8. Người dùng đặt `windows.sandbox = "elevated"` mà tài khoản sandbox của Codex bị tắt (như máy này): worker Codex gặp hộp thoại thiết lập của Codex.
9. Một chương trình chạy trong terminal Codex có thể in OSC 7501 giả. Ảnh hưởng chỉ ở worker đó và nhóm của nó (`team_wait` báo xong, tự ngủ sau 60 s).
10. **Đã xong:** hardening script setup/archive (`sessions/hooks/worktree.rs` `script_command`) đã đặt `NoDefaultCurrentDirectoryInExePath` trong commit `ab990396`.

## M11 Giám sát và máy chủ (21/11/2026)

- **Máy này, trong phạm vi beta:** Đo CPU, RAM, đĩa, mạng và mức dùng theo phiên. Thanh trạng thái và bảng Máy chủ hiển thị mẫu đo. Hộp thoại tạo worktree cảnh báo nếu thiếu tài nguyên.
- **Máy từ xa, thử nghiệm:** T01–T12 và T14–T22 đã merge. Có phát hiện WSL, cấu hình SSH/Docker, kiểm tra điều kiện chạy, ánh xạ repo, Terminal qua tmux, kết nối lại, chuyển tiếp cổng và VS Code Remote. T22 đã kiểm chứng UI giả lập; chạy thật trên máy từ xa chưa được kiểm chứng.
- **Đang chặn:** T23 cần cơ chế khởi chạy và kết nối Team từ xa có xác thực. T24 cần T23 và WSL kiểm thử riêng có hai CLI đã đăng nhập. Chúng nằm ngoài 0.2.0 beta.

## M12 Phòng họp AI (21/11/2026)

- T00, T01a, T02, T04–T07 đã merge. T01a đã kiểm chứng Claude chỉ đọc. Những phần còn lại đã merge thuộc tài liệu và lõi, gồm lưu trữ, bằng chứng, điều phối, giao tin theo vòng và ngân sách token.
- T01b bị gác vì sandbox Codex 0.171 hỏng trên máy này. Cần cài lại khi app Codex desktop đã tắt. T03 và các bước phụ thuộc runtime, gồm T25/T26, chờ T01b.
- 0.2.0 beta giữ phần lõi đã merge. Giao diện Nhóm agent của M10 vẫn có thể mở. Phòng họp AI của M12 chưa có route, nút, mục Ctrl K hoặc mục thanh bên.

## Ghi chú vận hành

- Các `> DEVIATION` / `> NOTE` dưới từng task trong `docs/plans/M*.md` là nguồn sự thật về chỗ code khác plan.
- Test live: `AC_LIVE=1 cargo test -p ac-core --all-features -- --ignored live_` (tốn token thật).
- Hồ sơ CEO: `~/.claude/dossiers/agent-console/2026-11-16-implement/` (`status.md`, `briefs/`, `work/`).
