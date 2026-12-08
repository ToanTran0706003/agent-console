# Glossary: one word per concept

Every Vietnamese string in the app uses these words (SPEC S-VI-8). `ui/src/i18n/i18n.test.ts` fails on a banned form, an
old-style tone mark, «» quotes or a key combo not written `Ctrl+K` (M20-T01). The English strings read as natural
English, not as a translation. Rule of thumb, also at the top of `ui/src/i18n/vi.ts`: address the user as "bạn"; keep
agent, commit, push, merge, worktree, repo, model, token, test, build in English; translate branch → nhánh,
file → tệp, app → ứng dụng, install → cài.

Approved with identity B on 26/11/2026 (review C1); extended 27/11/2026 (the name Termplex, Khởi động lại, Thu gọn).

## Words

| Concept | Use | Do not use |
|---|---|---|
| session | phiên | worktree (only for the Git folder), phiên agent |
| state: working | Đang chạy | Đang làm |
| state: needs you (umbrella: queue, counts) | Cần bạn | đang chờ bạn |
| state labels | Đang khởi chạy, Đang chạy, Cần cho phép, Chờ bạn, Lỗi, Xong, Đang ngủ, Đã thoát, Mất kết nối | Đang khởi động (for a session), Cần quyền |
| permission mode | Chế độ quyền | Quyền thực thi, Chế độ khởi động, chế độ khởi chạy, bắt đầu ở chế độ |
| repository | repo | kho mã, kho Git |
| host | máy; SSH: máy chủ SSH | máy chủ (alone), máy chủ cục bộ |
| database server (Database feature) | máy chủ | máy |
| app, file | ứng dụng, tệp | app, file |
| merge, push, commit | merge, push, commit | gộp, đẩy |
| model | model | mô hình |
| session kind | Chat, Terminal | Tin nhắn, Trò chuyện (as a kind) |
| install | cài | cài đặt (reserved for Settings) |
| launch (a program) | khởi chạy | khởi động (reserved for machines) |
| conversation | cuộc trò chuyện | – |
| theme | chủ đề | – |
| font | phông chữ; short form: phông | font |
| first prompt | tin nhắn đầu tiên | – |
| the app's own data | dữ liệu của ứng dụng | cơ sở dữ liệu (reserved for the Database feature) |
| branch | nhánh | branch |
| ticket, quy tắc | unchanged | – |
| the app's name | Termplex (from `APP_NAME`, T01b) | Agent Console |
| restart (a machine, WSL, the app, an agent) | Khởi động lại | Chạy lại |
| collapse a long block | Thu gọn (its pair: Hiện đầy đủ) | Ẩn bớt |
| compact the app's data (Settings › Nâng cao) | Thu gọn dữ liệu, as Access's “Thu gọn và Sửa chữa” | Thu gọn cơ sở dữ liệu |
| the palette button in the title bar (M20-T27) | Lệnh (English: Command); the palette itself keeps its name | Tìm kiếm, Bảng lệnh (as the button's name) |
| a session opened in the title bar (M20-T27) | tab (Đóng tab; Chuyển tab) | thẻ |
| pin a tab | ghim (Ghim tab; Bỏ ghim tab) | |

## Format rules
- Use new-style tone marks: huỷ, xoá, tuỳ, khoẻ, thuỷ, khoá.
- Use “ ” quotes.
- Write key combos as `Ctrl+K` and `Ctrl+Shift+G`.
- Use 4.000 and 0,09 through the formatters.
- Use "Đặt lại" for reset; never "Khôi phục".
