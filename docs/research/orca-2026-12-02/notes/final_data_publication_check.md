# Kiểm tra cuối dữ liệu và phạm vi xuất bản

> Biên bản snapshot trước khi chốt. Các đề nghị sửa đã được tích hợp; nguồn hiện hành là reports/FINAL_REPORT.md và data/artifact_validation.json. Những đường dẫn raw nêu trong biên bản giữ ngoài Git; gói này dùng bản gạn theo EVIDENCE.md.

Kiểm tra snapshot cuối tại `termplex-research`; danh sách gói và quy tắc đổi link đầy đủ có trong `notes/publication_scope_review.md`.

## Kết quả dữ liệu

- PASS. `data/gap_analysis.json` có 359 OC-ID riêng biệt và cả 359 hàng đặt `reviewed_override: true`. Báo cáo 08 chứa đủ 359 OC-ID; mọi OC-ID được roadmap nhắc tới thuộc bảng gap.
- PASS. 110 hàng THIẾU dùng 25 query ID có thật. 13 ID nằm trong `negative_findings.json`, 12 ID nằm trong `termplex_inventory_comparison_probes.json`. Các scope được tham chiếu có dữ liệu; SHA Termplex khớp giữa ba tệp, SHA Orca khớp giữa bảng gap và probes. Kiểm tra này xác nhận tham chiếu tồn tại. Độ phù hợp của từng truy vấn là nội dung review.
- PASS. OC-240 về gán tác giả AI theo dòng giữ nhãn Orca UNVERIFIED và đối chiếu UNKNOWN. `roadmap.json`, `gap_analysis.json`, `oc_registry.json` và các override qua quét mẫu home path, email, token và ký tự thay thế; không khớp mẫu nào.
- Cần làm mới `citation_validation.json`. Bản cache có một lỗi cũ ở link Orca của báo cáo 09, thiếu đoạn thư mục `worker/` trước `worker-start-method.ts`. Báo cáo hiện không còn link cũ và path đầy đủ có ở SHA pin. Chạy lại kiểm chứng sau các chỉnh sửa báo cáo. Xuất bản số liệu, path/dòng và trạng thái; bỏ trường source/excerpt.

## Chỉnh ở bản xuất bản

| Vị trí | Hành động |
|---|---|
| Báo cáo 08 | Giữ các link báo cáo và wireframe. Đưa bản gọn `negative_findings` và `termplex_inventory_comparison_probes` chứa đầy đủ 25 query ID được viện dẫn cùng scope, lệnh hoặc regex, số kết quả và nguồn đã gạn. Raw hai tệp có 215 và 85 mẫu home path, tệp đầu còn 52 mẫu email. Bỏ command output thô; giữ giới hạn kết luận âm tính. |
| Bảng phụ trợ 08 | `orca_inventory_core_cli_commands.json` và `orca_inventory_core_runtime_rpc.json` chứa tên/path/dòng và SHA; giữ nhãn inventory cơ học. Bỏ trường `source` từ `orca_inventory_ui_settings.json` và các registry `termplex_inventory_{commands,settings,shortcuts}.json` khi dựng bản derived hoặc dẫn tới permalink theo path/dòng. |
| Báo cáo 09/10 | Đổi link log thô thành một tệp tóm tắt kiểm thử đã gạn, ghi lệnh, môi trường, pin, exit, số lượng và lần chạy lại. `termplex_full_check.log` có 6 mẫu home path, log chạy lại có 4, log fault injection và UI mỗi tệp có 1. Probe Rust tự viết qua quét mẫu đơn giản; nếu gói giữ mã probe thì giữ link, nếu chỉ giữ tóm tắt thì đổi link. |
| Phụ lục 10 | `orca_inventory_quality_coverage.json` là inventory static gồm phương pháp, path và số liệu; có thể giữ. Ghi chú `comparison_quality_review.md`, `orca_security.md`, `quality_comparison.md` không khớp mẫu home/email/token trong lượt kiểm. Nếu kèm ghi chú review, sửa liên kết đi tiếp tới log fault injection. |
| Báo cáo 11 | Không tìm thấy liên kết file cục bộ hoặc mẫu dữ liệu nhạy cảm. Giữ bản Markdown cùng roadmap JSON; mọi OC-ID trong roadmap JSON tồn tại ở bảng gap. |
| Citation export | Không mở rộng bản GitHub bằng `citation_manual_samples.json` hoặc `notes/citation_samples.md`. Mẫu JSON có một chuỗi giống email và các đoạn trích nguồn. `citation_validation.json` thô có 2.522 trường `text`; chỉ mang sang kết quả validation và source path/anchor đã gạn nếu cần. |

Các báo cáo 08–11 qua quét mẫu home path/email/token, ký tự thay thế và các liên kết Markdown cục bộ đều tồn tại trong thư mục nghiên cứu. Snapshot HTML có 2.557 thuộc tính liên kết, 101 đích tương đối riêng biệt, tất cả đích và anchor hiện tồn tại. HTML vẫn dẫn tới hai file raw probes và shortlog tên–email ở thời điểm quét. Sửa các link đó cùng các link raw đã liệt kê trong review trước rồi xác minh trên đúng staging tree của GitHub.
