# Nhật ký thay đổi

## 0.3.0 — Termplex

- **Tên và giao diện mới:** ứng dụng tên Termplex, giao diện kiểu Mac sáng và tối (phông Inter, thanh bên cao hết cửa sổ, tab dạng viên, tin của bạn thành bong bóng, khung soạn tin bo tròn, terminal theo chủ đề). Có ảnh nền vẫn đọc được chữ, cửa sổ nhỏ tới 960×600, Ctrl + lăn chuột để phóng to hoặc thu nhỏ, và chọn phông chữ giao diện (phông đủ dấu tiếng Việt lên đầu).
- **Thanh tiêu đề là dải tab phiên, thấp hơn (36 px).** Mỗi phiên đang mở có một tab. Đóng tab sẽ cho phiên đang chạy ngủ, sau khi xác nhận nếu được hỏi. Hai nút lùi và tiến nằm trước dải tab. Nút **Chi tiết** nằm cạnh các nút cửa sổ và dùng được khi đang xem một phiên chat hoặc terminal. Nút … ngay sau dấu + mở menu có các lệnh nhanh đã lưu phù hợp với phiên, mục **Thêm lệnh…** có biểu tượng dấu +, và các thao tác của phiên đang mở khi có: **Mở trong VS Code**, **Mở :5173** (ví dụ với cổng 5173) và **Cho ngủ**. Mục **Bảng lệnh** có phím tắt Ctrl+K. Biểu tượng ứng dụng, nút menu … và nút ẩn/hiện thanh bên nằm cùng nhau ở đầu thanh bên. Ctrl+B thu gọn hoặc mở rộng thanh bên. Khi thanh bên thu gọn, cả ba nằm ở đầu bên trái thanh tiêu đề.
- **Không còn hàng tên phiên dưới dải tab.** Chat hoặc terminal bắt đầu ngay dưới thanh tiêu đề. Chat bị lỗi có nút **Khởi động lại** ngay trong dòng báo lỗi. Khi terminal trên máy từ xa mất kết nối và chờ bạn thao tác, thẻ báo mất kết nối có nút **Kết nối lại**. Trong lúc tự kết nối lại, thẻ có nút **Thử ngay** và **Dừng tự nối**.
- **Cài đặt chia năm nhóm:** thay đổi tự lưu (ô chữ lưu khi bạn rời ô hoặc nhấn Enter), kể cả công thức Git; trang Thống kê dùng một mốc thời gian.
- **Màn Cơ sở dữ liệu có một cột bên:** nhãn môi trường là chữ, ô lọc nằm dưới tên kết nối, màn trống có nút cho bước tiếp theo.
- **Agent phụ của Claude gọn thành một nhóm** thay cho mỗi agent một thẻ lớn.
- **Khung soạn tin gọn hơn.** Ô nhập tin nằm trước, nút + để đính kèm, chế độ quyền chỉ còn một biểu tượng (mỗi chế độ một biểu tượng riêng, chế độ bỏ qua quyền vẫn phải xác nhận hai lần). Menu model có ô **Tìm model** bỏ qua dấu và một dòng **Mặc định** hiện tên model khi xác định được. Với model có mức suy luận, thanh trượt nằm ở cuối menu. Khi có số liệu về ngữ cảnh, vòng nhỏ cạnh model cho biết phần cửa sổ ngữ cảnh đã dùng. Rê chuột hoặc dùng Tab để đến vòng và xem số token đã dùng trên tổng, ví dụ 108,7k/400k. Nút Gửi và Dừng có dạng tròn. Máy, thư mục và nhánh nằm dưới khung. Khi khung soạn tin hẹp, các nút xuống dòng.
- **Sửa ba chỗ với máy từ xa (SSH, WSL):** Terminal nhanh trên máy từ xa mở shell đăng nhập của bạn trong tmux; bước kiểm tra máy đọc việc đăng nhập Claude và Codex và chỉ chặn phiên của agent chưa đăng nhập, không bao giờ chặn Terminal trống; dung lượng đĩa trống của WSL đo ở ổ đĩa chứa distro.
- **Phiên trên máy này không lưu được thì không để lại gì:** worktree và nhánh vừa tạo được xoá.
- **Cửa sổ ngừng phản hồi thì hỏi Tải lại cửa sổ,** các phiên vẫn chạy. Terminal tự nối lại, và chat có agent im lặng 5 phút sẽ báo.
- **Tải lại cửa sổ dựng lại cửa sổ:** khi trang bị kẹt trong JavaScript, nút này đóng cửa sổ cũ và mở cửa sổ mới ở đúng chỗ và cỡ cũ (kể cả khi đang phóng to), nên trang quay lại được; các phiên vẫn chạy.
- **Cài đặt › Máy có công tắc Tự kết nối lại** (mặc định bật). Tắt đi thì phiên Terminal trên SSH hoặc WSL bị rớt sẽ không tự nối lại mà chờ bạn bấm Kết nối lại.
- **Nhẹ hơn khi nhiều agent chạy cùng lúc:** năm thay đổi giảm việc cửa sổ phải làm khi nhiều agent chạy cùng lúc. Theo phép đo riêng với agent giả lập trên một máy, độ trễ p95 của chữ agent giảm từ khoảng 62 ms xuống khoảng 28 ms.
- **Bản beta có, bản này bỏ.** Bản này bỏ nút **Nén ngay** trong menu Ngữ cảnh và đồng hồ đếm thời gian chờ trên hàng tên phiên cũ. Trong chat Claude, bạn vẫn có thể gửi `/compact`. Codex tự nén khi gần chạm giới hạn.

### Giới hạn đã biết

- Bộ cài chưa ký số. Windows SmartScreen có thể cảnh báo trước lần chạy đầu.
- Termplex và bản dev (`npm run tauri dev`) dùng chung một thư mục dữ liệu và một cửa sổ: đóng bản này trước khi mở bản kia.
- Termplex cũ hơn dữ liệu sẽ không mở dữ liệu đó và để nguyên nó.
- Bản beta Agent Console vẫn nằm cạnh Termplex cho tới khi bạn gỡ nó; đừng chọn **Delete the application data** khi gỡ.
- Trên máy từ xa (SSH hoặc WSL), phiên không lưu được sẽ bị gỡ worktree nhưng có thể để lại nhánh mới trên máy đó, và lần tạo hỏng giữa chừng có thể để lại một thư mục worktree ở đó. Gỡ chúng bằng `git worktree remove` và `git branch -d` trên máy đó.
- Trên máy từ xa, tab Thay đổi chỉ để xem trạng thái và diff: stage, bỏ stage, huỷ thay đổi và commit từ đó bị từ chối. Termplex cũng không tự dọn worktree hoặc nhánh còn sót trên máy từ xa; hãy dọn bằng tay.
- Phiên Terminal trong Docker container không tự nối lại sau khi rớt kết nối; bạn bấm Kết nối lại.
- Phiên Chat khởi chạy Claude Code mà không qua bước hỏi tin cậy thư mục, nên cấu hình Claude Code, hook và MCP riêng của repo được dùng ngay khi phiên Chat bắt đầu. Chỉ mở repo bạn tin cậy. Công tắc **Tin cậy thư mục làm việc** chưa được áp dụng.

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
