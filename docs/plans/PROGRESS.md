# Tiến độ triển khai

Cập nhật 17/11/2026. Trạng thái: **62/62 task của M0–M9 đã xong**, nằm trên `main` và đã push.

## Kiểm chứng cuối (CEO chạy lại trên `main`)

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
- **Chưa có React error boundary:** một lỗi ném ra trong render làm trắng cả cửa sổ. SPEC không yêu cầu; nên thêm.
- **S-SH-3 (nhớ cửa sổ):** 5/5 lần khôi phục đúng; 2 lần trước đó mở ở trạng thái phóng to, không tái hiện được.
- Bấm vào toast để mở phiên: chỉ có unit test (Windows không trao focus cho cửa sổ khi thử).

## Sau M9 (18/11/2026, đã merge vào `main` 9902344)

- `feat/orca-create`: trùng tên nhánh thì chọn Nhánh mới / Nhánh có sẵn (S-CW-10); bỏ thanh tab, "Thay đổi" và "Tệp" vào bảng Chi tiết (S-DT-2..8); tin nhắn đầu đặt tên phiên, không đổi tên nhánh (S-CW-9).
- `feat/accounts`: màn chào lần đầu, trạng thái đăng nhập, đăng nhập trong terminal riêng, đổi tài khoản theo phiên / mặc định (S-AC-*, S-OB-*). Codex review chéo: 4 lỗi đã sửa (xoá thư mục an toàn, dừng agent trước khi gỡ tài khoản, đổi tài khoản nguyên tử, chip đi qua hộp thoại).
- `feat/agent-controls`: agent hỏi lại (S-CH-11), chế độ quyền gồm bypass (S-PM-1..3), model + effort (S-MD-*), "Luôn cho phép" (S-PM-4), đồng hồ context/token/chi phí (S-CX-*).
- `npm run check` trên main: exit 0, UI 885 test, Rust 517. Test live: Claude pass; Codex pass 4/7 lần, 3 lần fail do sandbox Windows của Codex CLI (`orchestrator_helper_exit_nonzero` khi chạy lệnh), không phải lỗi app.
- Chưa kiểm bằng CLI thật: đổi model/effort qua UI giữa phiên, "Nén ngay", "Luôn cho phép" của Codex.

## Ghi chú vận hành

- Các `> DEVIATION` / `> NOTE` dưới từng task trong `docs/plans/M*.md` là nguồn sự thật về chỗ code khác plan.
- Test live: `AC_LIVE=1 cargo test -p ac-core --all-features -- --ignored live_` (tốn token thật).
- Hồ sơ CEO: `~/.claude/dossiers/agent-console/2026-11-16-implement/` (`status.md`, `briefs/`, `work/`).
