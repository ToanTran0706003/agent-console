# Kiểm mẫu bộ phân loại changelog Orca

`VERIFIED` `orca_history_spotcheck.py` lấy 60 dòng từ các strata đã nhận diện, sắp xếp theo hash ổn định trên tag và line. Người nghiên cứu đã đọc cả 60 đoạn trích trong mẫu trước và sau cập nhật. Mẫu trước có 49 release desktop. Mẫu sau có 50 release desktop, bằng 60/48.146 dòng có nội dung trong toàn cache, khoảng 0,12%. Hai mẫu cùng cơ chế đầu vào nên có thể trùng dòng. Kết quả đánh giá chỉ dùng tìm lỗi parser. [Mẫu trước](../EVIDENCE.md#local-archive), [mẫu cuối](../EVIDENCE.md#local-archive).

- Conventional scope dành cho mobile trong full changelog desktop đã bị xếp desktop trong lần đầu. Parser sau nhận diện scope và cụm mô tả không thuộc nghiên cứu.
- Một số mục bắt đầu bằng remove hoặc drop là cleanup test và asset. Heuristic vẫn có thể đưa vào deprecation. Cần diff và caller trước khi suy ra capability bị loại.
- Sửa hành vi khi resize có keyword khiến mục được đưa vào UI. Khi đọc sâu giữ nghĩa regression của mục.
- Mô tả tính năng có từ security có thể nhận type security dù nội dung là UI hoặc tính năng chuẩn bị. Cần kiểm PR evidence trước khi coi là bản sửa bảo mật.
- Highlight narrative viết italic hoặc không có dấu bullet có thể vào context. Track JSONL vẫn lưu nội dung, API url và số dòng.
- Tags, release metadata và raw lines lấy trực tiếp từ API. `types`, `S-ID`, ước lượng production path và ghép PR trong free text là trường phân loại. PR trong link explicit, coverage của local tag và ngày publish có phép đối chiếu riêng.

`UNVERIFIED` Dòng semantic chưa đọc source, đường flag, target OS và regression test vẫn cần kiểm riêng. Số đếm được tổng hợp theo heuristic đã lưu, không chuyển thành số feature đã gặp trong sản phẩm. [Thống kê](../data/orca_history_release_stats.json), [ứng viên](../data/orca_history_all_release_candidates.json), [source đã kiểm sâu](../data/orca_history_candidates.json).
