# Nhật ký thay đổi

## 0.3.0 — Termplex

- **Tên và giao diện mới:** ứng dụng tên Termplex, giao diện kiểu Mac sáng và tối (phông Inter, thanh bên cao hết cửa sổ, tab dạng viên, tin của bạn thành bong bóng, khung soạn tin bo tròn, terminal theo chủ đề). Có ảnh nền vẫn đọc được chữ, cửa sổ nhỏ tới 960×600, Ctrl + lăn chuột để phóng to hoặc thu nhỏ, và chọn phông chữ giao diện (phông đủ dấu tiếng Việt lên đầu).
- **Thanh tiêu đề là dải tab phiên, thấp hơn (36 px):** mỗi phiên đang mở là một tab, đóng tab thì phiên đi ngủ. Có nút lùi và tiến giữa các tab, và nút Chi tiết ngay cạnh các nút cửa sổ. Nút … sau nút + của dải tab mở các lệnh nhanh đã lưu, **+ Thêm lệnh…**, các thao tác của phiên đang mở (Mở trong VS Code, các cổng đang mở, Cho ngủ) và bảng lệnh (Ctrl+K). Nút ẩn hoặc hiện thanh bên và menu ứng dụng nằm cạnh biểu tượng ứng dụng ở đầu thanh bên; Ctrl+B ẩn hoặc hiện thanh bên, và khi thanh bên ẩn thì hai nút này hiện ở bên trái thanh tiêu đề.
- **Không còn hàng tên phiên dưới dải tab:** chat hoặc terminal bắt đầu ngay dưới tab. Chat bị lỗi có nút **Khởi động lại** ngay trong thông báo lỗi; terminal trên máy từ xa bị rớt kết nối có nút **Kết nối lại** trong thẻ báo mất kết nối.
- **Cài đặt chia năm nhóm:** thay đổi tự lưu (ô chữ lưu khi bạn rời ô hoặc nhấn Enter), kể cả công thức Git; trang Thống kê dùng một mốc thời gian.
- **Màn Cơ sở dữ liệu có một cột bên:** nhãn môi trường là chữ, ô lọc nằm dưới tên kết nối, màn trống có nút cho bước tiếp theo.
- **Agent phụ của Claude gọn thành một nhóm** thay cho mỗi agent một thẻ lớn.
- **Khung soạn tin gọn hơn:** ô nhập tin nằm trước, nút + để đính kèm, chế độ quyền chỉ còn một biểu tượng (mỗi chế độ một biểu tượng riêng; chế độ bỏ qua quyền vẫn phải xác nhận hai lần), một menu model thay cho hai nút (ô tìm model không cần gõ dấu, một dòng **Mặc định** ghi tên model nó dùng, và thanh trượt mức suy luận ở cuối menu), một vòng nhỏ cạnh model cho biết đã dùng bao nhiêu cửa sổ ngữ cảnh (rê chuột hoặc dùng bàn phím tới vòng để xem số token đã dùng trên tổng, ví dụ 108,7k/400k), nút Gửi và Dừng tròn, và máy, thư mục, nhánh nằm dưới khung. Cửa sổ hẹp thì các nút xuống dòng, không cuộn ngang.
- **Sửa ba chỗ với máy từ xa (SSH, WSL):** Terminal nhanh trên máy từ xa mở shell đăng nhập của bạn trong tmux; bước kiểm tra máy đọc việc đăng nhập Claude và Codex và chỉ chặn phiên của agent chưa đăng nhập, không bao giờ chặn Terminal trống; dung lượng đĩa trống của WSL đo ở ổ đĩa chứa distro.
- **Phiên trên máy này không lưu được thì không để lại gì:** worktree và nhánh vừa tạo được xoá.
- **Cửa sổ ngừng phản hồi thì hỏi Tải lại cửa sổ,** các phiên vẫn chạy. Terminal tự nối lại, và chat có agent im lặng 5 phút sẽ báo.
- **Tải lại cửa sổ dựng lại cửa sổ:** khi trang bị kẹt trong JavaScript, nút này đóng cửa sổ cũ và mở cửa sổ mới ở đúng chỗ và cỡ cũ (kể cả khi đang phóng to), nên trang quay lại được; các phiên vẫn chạy.
- **Cài đặt › Máy có công tắc Tự kết nối lại** (mặc định bật). Tắt đi thì phiên Terminal trên SSH hoặc WSL bị rớt sẽ không tự nối lại mà chờ bạn bấm Kết nối lại.
- **Nhẹ hơn khi nhiều agent chạy cùng lúc:** năm thay đổi giảm việc cửa sổ phải làm khi nhiều agent chạy cùng lúc. Theo phép đo riêng với agent giả lập trên một máy, độ trễ p95 của chữ agent giảm từ khoảng 62 ms xuống khoảng 28 ms.
- **Bản beta có, bản này bỏ:** nút **Nén ngay** trong menu Ngữ cảnh (trong chat Claude, gửi `/compact`; Codex tự nén khi gần chạm giới hạn) và đồng hồ đếm thời gian chờ từng nằm trên hàng tên phiên.

### Giới hạn đã biết

- Bộ cài chưa ký số. Windows SmartScreen có thể cảnh báo trước lần chạy đầu.
- Termplex và bản dev (`npm run tauri dev`) dùng chung một thư mục dữ liệu và một cửa sổ: đóng bản này trước khi mở bản kia.
- Termplex cũ hơn dữ liệu sẽ không mở dữ liệu đó và để nguyên nó.
- Bản beta Agent Console vẫn nằm cạnh Termplex cho tới khi bạn gỡ nó; đừng chọn **Delete the application data** khi gỡ.
- Trên máy từ xa (SSH hoặc WSL), phiên không lưu được sẽ bị gỡ worktree nhưng có thể để lại nhánh mới trên máy đó, và lần tạo hỏng giữa chừng có thể để lại một thư mục worktree ở đó. Gỡ chúng bằng `git worktree remove` và `git branch -d` trên máy đó.
- Trên máy từ xa, tab Thay đổi chỉ để xem trạng thái và diff: stage, bỏ stage, huỷ thay đổi và commit từ đó bị từ chối. Termplex cũng không tự dọn worktree hoặc nhánh còn sót trên máy từ xa; hãy dọn bằng tay.
- Phiên Terminal trong Docker container không tự nối lại sau khi rớt kết nối; bạn bấm Kết nối lại.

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
