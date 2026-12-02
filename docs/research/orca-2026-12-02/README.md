# Orca × Termplex — dossier 2026-12-02

Mở [ORCA_TERMPLEX.html](reports/ORCA_TERMPLEX.html) sau khi tải file để đọc offline. HTML chứa toàn bộ11báo cáo,kết luận,wireframes và359mục gap có tìm kiếm/filter;không cần server/CDN. GitHub hiển thị source HTML, vì vậy dùng Download raw file rồi mở bằng trình duyệt. Chỉ cần một HTML cho phần nội dung chính;JSON/bằng chứng dẫn ngoài cần tải gói hoặc mở trên GitHub.

Đọc nhanh bằng Markdown: [FINAL_REPORT](reports/FINAL_REPORT.md), [gap list](reports/08_gap_list.md), [roadmap](reports/11_strategy_roadmap.md). [Phạm vi bằng chứng và tái lập](EVIDENCE.md).

Orca pin `5c723d9c7a6fa450a5903b1e208f5f2cf89199fe`;Termplex pin `6343fa613ba896f1443e2416b857a119e5cc92f1`. Thu thập 1.044releases/1.202tags,67docs trong scope đọc đầy đủ;21.111core regex rows/27loại;5.346release feature/UI candidates vẫn có backlog semantic review. 359curated facets đều được đối chiếu:110THIẾU,139MỘT PHẦN,1LỖI,42KHÁC CÁCH,31CÓ,16KHÔNG ÁP DỤNG,20UNKNOWN. Số facet không phải số tính năng độc lập.

Full Termplex `npm run check` exit0:Rust2.610pass/33ignored,UI4.076pass/341files,fmt/clippy/typecheck pass. HTML qua strict assertions,Edge offline1440/390,keyboard/filter/navigation vàprint207pages. Không chạy Orca/runtime hoặc benchmark đối chứng;coverage semantic toàn dự án vẫn PARTIAL. Các đề xuất ở11 chưa được triển khai vào sản phẩm.

Thay đổi Git chỉ nằm trong dossier nghiên cứu. Source checkout ban đầu được giữ nguyên;không đưa raw Orca source/API bodies,full docs mirrors,author email,caches hoặc raw machine logs vào GitHub. Manifest hash mọi artifact ở `data/publication_manifest.json`(trừ chính manifest).

Publication base: `32b239d407aa0f35e6b7b485c0f7d79360b5577e` (latest main lúc mở branch). Bốn commit sau research pin chỉ liên quan Details CSS/test/docs;phân tích vẫn tại TERMPLEX_SHA đã ghi. Kết quả kiểm tra tích hợp trên publication base được lưu riêng ở notes/integration_verification.md.
