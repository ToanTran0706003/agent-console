# Nhật ký thay đổi

## 0.3.0 — Termplex

- **Tên và giao diện mới:** ứng dụng tên Termplex, giao diện kiểu Mac sáng và tối (phông Inter, thanh bên cao hết cửa sổ, tab dạng viên, tin của bạn thành bong bóng, khung soạn tin bo tròn, terminal theo chủ đề). Có ảnh nền vẫn đọc được chữ, cửa sổ nhỏ tới 960×600, Ctrl + lăn chuột để phóng to hoặc thu nhỏ, và chọn phông chữ giao diện (phông đủ dấu tiếng Việt lên đầu).
- **Thanh tiêu đề là dải tab của không gian làm việc, thấp hơn (36 px).** Mỗi worktree là một không gian làm việc có dải tab riêng: tab của phiên, cùng các tab tệp và diff bạn mở từ phiên đó (các phiên của một dự án thư mục trên cùng một máy dùng chung một không gian). Mở một phiên từ thanh bên, bảng lệnh hay Xem song song là mở không gian của nó. Chuyển không gian không cho phiên nào ngủ, và mỗi không gian nhớ tab bạn xem lần cuối. Khi khởi động, Termplex mở lại không gian đang mở lần trước mà không đánh thức phiên nào. Khi nâng cấp, các tab đang mở được chuyển vào không gian của chúng. Đóng tab phiên sẽ cho phiên đang chạy ngủ, sau khi xác nhận nếu được hỏi; đóng tab tệp hoặc diff chỉ đóng tab đó. Tab rộng theo tiêu đề; khi dải tab không đủ chỗ, hai đầu có nút cuộn. Hai nút lùi và tiến nằm trước dải tab. Nút **Chi tiết** nằm cạnh các nút cửa sổ và dùng được khi đang xem một phiên chat hoặc terminal. Nút … ngay sau dấu + mở menu có các lệnh nhanh đã lưu phù hợp với phiên, mục **Thêm lệnh…** có biểu tượng dấu +, và các thao tác của phiên đang mở khi có: **Mở trong VS Code**, **Mở :5173** (ví dụ với cổng 5173) và **Cho ngủ**. Mục **Bảng lệnh** có phím tắt Ctrl+K. Biểu tượng ứng dụng, nút menu … và nút ẩn/hiện thanh bên nằm cùng nhau ở đầu thanh bên. Ctrl+B thu gọn hoặc mở rộng thanh bên. Khi thanh bên thu gọn, cả ba nằm ở đầu bên trái thanh tiêu đề.
- **Tệp và diff mở thành tab.** Bấm một tệp trong tab **Thay đổi** hoặc **Tệp** của bảng Chi tiết sẽ mở diff hoặc tệp đó thành một tab của không gian và hiện ở vùng chính; bấm tab của phiên để về chat hoặc terminal. Tab vẫn còn khi bạn chuyển đi rồi quay lại, kể cả sau khi mở lại ứng dụng. Ngoài terminal, Ctrl+W đóng tab tệp hoặc diff đang xem.
- **Phím tắt và bảng lệnh cho tab.** Alt+1 đến Alt+9 chọn tab thứ n của không gian đang mở; Ctrl+1 đến Ctrl+9 mở không gian của phiên thứ n trên thanh bên, ở tab bạn xem lần cuối; Ctrl+Shift+] và Ctrl+Shift+[ sang tab sau hoặc tab trước. Ngoài terminal, giữ Ctrl và nhấn Tab để hiện danh sách tab theo lần dùng gần nhất, nhả Ctrl để mở tab đã chọn. Ctrl+Shift+T mở lại tab vừa đóng mà không đánh thức phiên nào. Bảng lệnh (Ctrl+K) có nhóm **Tab đang mở** gồm tab của mọi không gian. Mọi phím tắt của tab đều đổi được trong Cài đặt › Phím tắt.
- **Tab terminal trong không gian làm việc.** Ctrl+T (đổi được trong Cài đặt › Phím tắt) mở tab **Terminal n**: một shell trong thư mục của worktree đang mở, bàn phím vào thẳng đó. Ctrl+W (kể cả khi đang gõ trong terminal) hoặc nút × đóng tab và dừng shell. Nếu shell còn đang chạy lệnh, Termplex hỏi **Dừng lệnh đang chạy?**; chọn **Không hỏi lại** để tắt câu hỏi này (công tắc nằm ở Cài đặt › Chung). Ctrl+Shift+T mở lại tab terminal vừa đóng với một shell mới. Tab terminal còn đó sau khi mở lại ứng dụng, và shell chỉ chạy khi bạn mở tab. Thẻ phiên ở thanh bên ghi số tab terminal đang mở, ví dụ **· 2 terminal**.
- **Tab terminal trong worktree WSL (Ubuntu).** Phiên trên WSL cũng có tab terminal: shell đăng nhập của bạn trên distro, trong thư mục worktree ở đó. Chú thích của tab có tên máy, ví dụ **Terminal 1 · Ubuntu**. Termplex không tự bật distro đang tắt: tab báo distro đang tắt và có nút **Khởi động distro**. Phiên qua SSH hoặc trong container chưa có tab terminal.
- **Nút + mở menu tab mới.** Trên cùng là ô tìm tab đang mở, tệp và agent. Dưới đó là nút **Terminal mới** và **Mở tệp…**, một dòng cho mỗi agent đã cài (Claude, Codex), rồi **Worktree mới…** và **Cài đặt agent…**. Bấm dòng agent là chạy agent đó ngay trong worktree đang mở, thành một tab nữa, không tạo worktree hay nhánh mới. Agent mở dạng chat hay terminal theo cài đặt **Mở agent dưới dạng**. Mũi tên ở cuối dòng (hoặc phím →) mở thẻ **Cấu hình**: chọn model và mức suy luận, rồi bấm **Chạy chat** hoặc **Chạy terminal**. Trong thẻ, Enter chạy dạng mặc định, Ctrl+Enter chạy dạng còn lại. Lựa chọn trong thẻ được nhớ cho lần bấm sau, trong lúc Termplex còn chạy. Trên WSL, SSH hay container, agent chỉ chạy dạng terminal, và dòng agent ghi lý do.
- **Phiên Terminal dùng model và mức suy luận bạn chọn,** từ thẻ **Cấu hình** hoặc model mặc định trong Cài đặt, như phiên chat, kể cả trên máy từ xa.
- **Nhiều agent trong một worktree là một thẻ ở thanh bên.** Thẻ mang trạng thái chung của các agent (cần bạn trước, rồi lỗi, đang chạy, xong) và dưới nó là dòng gọn gom agent theo trạng thái. Bấm dòng đó để mở ra **N agent**, mỗi agent một dòng với trạng thái và thời gian. Bấm một agent để mở tab của nó; bấm thẻ để mở không gian ở tab bạn xem lần cuối.
- **Menu, hộp thoại, popover, thông báo và chú thích có viền và đổ bóng rõ hơn.** Menu, popover, hộp thoại và chú thích mở, đóng có chuyển động. Hộp thoại xác nhận gọn hơn. Dòng menu đang chọn được tô nền thay cho vòng viền.
- **Thẻ trong Xem song song cao bằng nhau,** nên các ô trả lời thẳng hàng trên cả lưới. Lệnh đang chờ cho phép hiện hết bề ngang thẻ, tối đa hai dòng.
- **Chat gọn hơn.** Mỗi lần agent gọi công cụ là một dòng mảnh không khung: biểu tượng, việc làm và đối tượng (ví dụ **Chạy npm test**), cùng thời gian khi xong. Bấm dòng đó để xem kết quả; lệnh lỗi tự mở ra. Lượt đã xong gói phần việc lại sau một dòng dưới tin của bạn, ví dụ **Đã làm 1 phút 3 giây ›**, kèm số liệu của lượt (lệnh, tệp, token, chi phí khi agent báo); câu trả lời vẫn hiện, bấm dòng đó để mở lại phần việc. Lượt đang chạy hiện từng bước, và lượt đang chờ bạn trả lời không bị gói. Đồng hồ của bước đang chạy đếm đúng, từ một giờ trở lên là giờ:phút:giây.
- **Nhóm agent: một nút worker thay cho dải thẻ dưới chat** (và phím 1–9 của dải). Cuối cuộc trò chuyện của nhóm có nút, ví dụ **2 worker · 1 cần bạn**. Rê chuột hoặc bấm vào để mở danh sách worker: mỗi worker một dòng với trạng thái, tiêu đề, dòng mới nhất và nút cho việc đang cần bạn. Bấm một dòng để mở worker đó; **Về phiên chính** hoặc Esc để quay lại. Cuối danh sách có ngân sách, giới hạn và **Dừng cả nhóm** (bấm hai lần). Trong chat của phiên chính, mỗi lệnh gửi cho nhóm là một dòng dễ đọc có nút **Mở**.
- **Không còn hàng tên phiên dưới dải tab.** Chat hoặc terminal bắt đầu ngay dưới thanh tiêu đề. Chat bị lỗi có nút **Khởi động lại** ngay trong dòng báo lỗi. Khi terminal trên máy từ xa mất kết nối và chờ bạn thao tác, thẻ báo mất kết nối có nút **Kết nối lại**. Trong lúc tự kết nối lại, thẻ có nút **Thử ngay** và **Dừng tự nối**.
- **Cài đặt chia năm nhóm:** thay đổi tự lưu (ô chữ lưu khi bạn rời ô hoặc nhấn Enter), kể cả công thức Git; trang Thống kê dùng một mốc thời gian.
- **Màn Cơ sở dữ liệu có một cột bên:** nhãn môi trường là chữ, ô lọc nằm dưới tên kết nối, màn trống có nút cho bước tiếp theo.
- **Agent phụ của Claude gọn thành một nhóm** thay cho mỗi agent một thẻ lớn.
- **Khung soạn tin gọn hơn.** Ô nhập tin nằm trước, nút + để đính kèm, chế độ quyền chỉ còn một biểu tượng (mỗi chế độ một biểu tượng riêng, chế độ bỏ qua quyền vẫn phải xác nhận hai lần). Menu model lấy danh sách model thật từ agent: mỗi model một dòng, gọi theo phiên bản (ví dụ Opus 5.5); model mặc định có nhãn **mặc định**, model cũ hơn nằm trong **Thêm model (N)**. Ô **Tìm model** bỏ qua dấu và tìm cả model cũ. Chọn xong, menu vẫn mở. Dưới danh sách là hàng mức suy luận, chỉ có các mức của model đó, rồi các công tắc: **Nhanh** khi model hỗ trợ (trả lời nhanh hơn, tốn hạn mức nhiều hơn; với Codex là gói tốc độ Fast của model), và **Ultracode** khi model Claude có mức Rất cao (tắt đi thì về lại mức đã chọn trước đó). Nút model cho biết cái đang chạy, ví dụ **Opus 5.5 · Cao · Nhanh**. Khi có số liệu về ngữ cảnh, vòng nhỏ cạnh model cho biết phần cửa sổ ngữ cảnh đã dùng. Rê chuột hoặc dùng Tab để đến vòng và xem số token đã dùng trên tổng, ví dụ 108,7k/400k. Nút Gửi và Dừng có dạng tròn. Máy, thư mục và nhánh nằm dưới khung. Khi khung soạn tin hẹp, các nút xuống dòng.
- **Sửa ba chỗ với máy từ xa (SSH, WSL):** Terminal nhanh trên máy từ xa mở shell đăng nhập của bạn trong tmux; bước kiểm tra máy đọc việc đăng nhập Claude và Codex và chỉ chặn phiên của agent chưa đăng nhập, không bao giờ chặn Terminal trống; dung lượng đĩa trống của WSL đo ở ổ đĩa chứa distro.
- **Phiên trên máy này không lưu được thì không để lại gì:** worktree và nhánh vừa tạo được xoá.
- **Cửa sổ ngừng phản hồi thì hỏi Tải lại cửa sổ,** các phiên vẫn chạy. Terminal tự nối lại, và chat có agent im lặng 5 phút sẽ báo.
- **Tải lại cửa sổ dựng lại cửa sổ:** khi trang bị kẹt trong JavaScript, nút này đóng cửa sổ cũ và mở cửa sổ mới ở đúng chỗ và cỡ cũ (kể cả khi đang phóng to), nên trang quay lại được; các phiên vẫn chạy.
- **Cài đặt › Máy có công tắc Tự kết nối lại** (mặc định bật). Tắt đi thì phiên Terminal trên SSH hoặc WSL bị rớt sẽ không tự nối lại mà chờ bạn bấm Kết nối lại.
- **Nhẹ hơn khi nhiều agent chạy cùng lúc:** năm thay đổi giảm việc cửa sổ phải làm khi nhiều agent chạy cùng lúc. Theo phép đo riêng với agent giả lập trên một máy, độ trễ p95 của chữ agent giảm từ khoảng 62 ms xuống khoảng 28 ms.
- **Bản beta có, bản này bỏ.** Bản này bỏ nút **Nén ngay** trong menu Ngữ cảnh và đồng hồ đếm thời gian chờ trên hàng tên phiên cũ. Trong chat Claude, bạn vẫn có thể gửi `/compact`. Codex tự nén khi gần chạm giới hạn.

### Thử nghiệm

- Phiên Terminal trên máy từ xa (WSL, SSH và Docker container) và tab terminal trong worktree WSL là tính năng thử nghiệm trong 0.3.0: đã qua test tự động nhưng chưa được chạy trên máy thật. Gặp lỗi, hãy báo trong mục Issues của repo.

### Giới hạn đã biết

- Bộ cài chưa ký số. Windows SmartScreen có thể cảnh báo trước lần chạy đầu.
- Termplex và bản dev (`npm run tauri dev`) dùng chung một thư mục dữ liệu và một cửa sổ: đóng bản này trước khi mở bản kia.
- Termplex cũ hơn dữ liệu sẽ không mở dữ liệu đó và để nguyên nó. Trước khi nâng cấp dữ liệu, Termplex giữ một bản sao trong thư mục `db-backups` cạnh dữ liệu ứng dụng.
- Bản beta Agent Console vẫn nằm cạnh Termplex cho tới khi bạn gỡ nó; đừng chọn **Delete the application data** khi gỡ.
- Trên máy từ xa (SSH hoặc WSL), phiên không lưu được sẽ bị gỡ worktree nhưng có thể để lại nhánh mới trên máy đó, và lần tạo hỏng giữa chừng có thể để lại một thư mục worktree ở đó. Gỡ chúng bằng `git worktree remove` và `git branch -d` trên máy đó.
- Trên máy từ xa, tab Thay đổi chỉ để xem trạng thái và diff: stage, bỏ stage, huỷ thay đổi và commit từ đó bị từ chối. Termplex cũng không tự dọn worktree hoặc nhánh còn sót trên máy từ xa; hãy dọn bằng tay.
- Phiên Terminal trong Docker container không tự nối lại sau khi rớt kết nối; bạn bấm Kết nối lại.
- Công tắc **Nhanh** chỉ được nhớ trong lúc Termplex chạy (kể cả qua Ngủ và Đánh thức). Sau khi mở lại ứng dụng, phiên theo mặc định của CLI cho tới khi bạn bật lại.
- Ctrl+Shift+T chỉ mở lại tab đã đóng từ lúc Termplex khởi động; danh sách tab vừa đóng không được giữ qua lần mở lại ứng dụng.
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
