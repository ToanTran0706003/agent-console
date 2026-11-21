# Nhật ký thay đổi

## 0.2.0 — Beta

- **M0–M5:** Quản lý dự án Git, tạo worktree riêng cho từng phiên, dùng Claude Code hoặc Codex qua chat và terminal.
- **M6–M9:** Xem thay đổi và tệp, bố trí nhiều phiên, tìm nhanh bằng Ctrl K, sổ ticket, cài đặt ứng dụng và tài khoản agent.
- **M10:** Nhóm agent dạng Chat và Terminal, giao việc cho worker, theo dõi kết quả, duyệt thao tác và giới hạn tài nguyên.
- **M11 trên máy này:** Xem CPU, RAM, đĩa và tài nguyên theo phiên. Hộp thoại tạo worktree cảnh báo khi thiếu tài nguyên.

### Thử nghiệm

- Máy từ xa WSL, SSH và Docker có trong Cài đặt › Máy chủ. Có worktree từ xa, Terminal qua tmux, kết nối lại, chuyển tiếp cổng và mở VS Code Remote. Việc kiểm thử trên máy từ xa thật và chạy nhóm agent từ xa còn mở.
- Phòng họp AI (M12) chưa mở trong giao diện của bản beta.

### Giới hạn đã biết

- Bộ cài chưa ký số. Windows SmartScreen có thể hiện cảnh báo.
- Worker dạng Terminal chưa hỗ trợ gửi lại tin nhắn hoặc thử lại công việc. Với Codex Terminal, kết quả có thể đến muộn hoặc bị bỏ nếu chỉ là JSON chứa một khóa `title`. Trạng thái OSC, phím Enter khi dán task dài, nhận diện cấu hình `ac_team` và sandbox Windows còn các giới hạn đã ghi trong [PROGRESS](docs/plans/PROGRESS.md).
- Mức độ kiểm chứng bằng CLI thật của đổi model hoặc effort giữa phiên, Nén ngay và Luôn cho phép trên Codex còn giới hạn. Khôi phục trạng thái cửa sổ từng chập chờn. Thao tác mở phiên từ thông báo Windows mới có test tự động.
- PROGRESS ghi thêm các sai khác về thuật ngữ tiếng Việt và những chỗ tên sản phẩm nằm ngoài hằng giao diện.
