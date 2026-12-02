# Kiểm tra HTML bản xuất bản

Đã mở trực tiếp `publish/reports/ORCA_TERMPLEX.html` từ tệp cục bộ trong Edge `158.0.4370.45`, profile tạm và chế độ ngoại tuyến. Bản có bổ sung ghi chú cảnh báo phụ thuộc, dùng xuống dòng LF và có dung lượng 1.667.578 byte. SHA-256 trước và sau kiểm tra cùng là `2f856fbf05070f5fa6ef5b099c809e4fc49d746b744402a752df38066c60548a`.

- **PASS**. Không có tài nguyên được tải khi mở trang. Đã đối chiếu ảnh màn hình phần kết luận ở 1440 px và hai sơ đồ bố cục ở 390 px. Không có tràn ngang cấp tài liệu ở cả hai kích thước.
- **PASS**. Tab đưa focus vào liên kết bỏ qua điều hướng. Liên kết nội bộ mở mục báo cáo tương ứng. Mở/đóng chi tiết hàng và chế độ mở báo cáo khi in hoạt động.
- **PASS**. Ma trận có 359 hàng. Bộ lọc S15 trả 32, `THIẾU` trả 110, nhóm Bố cục & UI trả 52 và `INFERRED` trả 349, khớp JSON trong gói. Tìm `OC-001` trả một hàng. Từ khóa không khớp hiện trạng thái rỗng. Xóa bộ lọc khôi phục đủ 359 hàng.
- **PASS**. Có đủ 11 mục báo cáo chi tiết. Edge dựng bản in 208 trang trong bộ nhớ.

Kiểm tra này xác nhận trình bày và tương tác của hồ sơ HTML. Các dẫn nguồn bên ngoài vẫn cần kết nối khi mở.
