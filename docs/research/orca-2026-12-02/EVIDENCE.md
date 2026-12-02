# Evidence and reproduction

ORCA_SHA `5c723d9c7a6fa450a5903b1e208f5f2cf89199fe` · TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1`.

Các báo cáo phân biệt VERIFIED/STATIC, VERIFIED/TEST, INFERRED và UNKNOWN. Bản công bố gạn raw source matches/expressions khỏi inventory, raw API bodies và thông tin máy khỏi logs. File cùng tên trong data là derived metadata; không phải bản dump nguyên trạng. Path/line/ID, query scopes/counts, release/tag/time, SHA, URL và quyết định nghiên cứu vẫn được giữ khi phù hợp. Nguồn Orca dẫn tới upstream tại pin; không kèm source/media/font của Orca.

## Local archive

Link này thay cho dữ liệu thô hoặc script thu thập không đưa lên GitHub. Archive địa phương `termplex-research` giữ full-history clone, pinned tarball, raw API/release/issue/PR response, docs mirrors, output truy vấn và test logs. Những file đó không thuộc gói công bố. Không diễn giải link này là bằng chứng đã đọc sâu mọi record. Source/release candidates vẫn UNKNOWN cho tới khi trace implementation.

Nguồn công khai để lấy lại: [Orca repository](https://github.com/stablyai/orca), [releases](https://github.com/stablyai/orca/releases), [issues](https://github.com/stablyai/orca/issues), [pull requests](https://github.com/stablyai/orca/pulls), [docs source pin](https://github.com/stablyai/orca/tree/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/docs/site/content/docs), [Termplex pin](https://github.com/ToanTran0706003/agent-console/tree/6343fa613ba896f1443e2416b857a119e5cc92f1).

## Rebuild

Python3 + Python-Markdown có sẵn trong môi trường nghiên cứu; Node dùng cho syntax check HTML. Không thêm dependency vào ứng dụng. Từ thư mục dossier, `python data/build_html.py --strict` dựng lại một HTML từ reports/data/screens/notes. Không cần source Orca cho bước này.

`python data/build_comparison.py`, `python data/build_reports.py`, `python data/build_final.py` dựng lại bảng từ feeds/overrides đã freeze. File sinh lại là working research output; nếu xuất bản lại cần kiểm link raw archive như gói hiện tại. `python data/orca_inventory_core_extract.py <PINNED_ORCA_SOURCE> <OUTPUT_DATA>` tái trích inventory. Nguồn phải đúng SHA, không chạy app/postinstall Orca.

Để kiểm explicit citations, đặt `ORCA_REPO` và `TERMPLEX_REPO` trỏ full-history repos tương ứng rồi chạy `python data/audit_refs.py`. Summary trong gói kiểm2.522 citations/793(repo,SHA,path),zero invalid bounds. Leader đã tự mở226 final random anchors qua6lanes(≥20% unique anchors/lane,min5);277 review records gồm cả mẫu cũ được giữ. Manual scope là anchor+bounded context, không phải toàn module/runtime.

Test commands/results và hai lỗi môi trường đã xử lý nằm trong [verification summary](notes/verification_summary.md). `npm run check` exit0 tại pin;không chạy Orca,provider live hoặc installed Windows app. Không cộng rerun làm số test độc lập.

Publication rebuild additionally verified359stable ID/status/decision/query tuples and byte-identical offline HTML from only the sanitized inputs;see [integration verification](notes/integration_verification.md).

Post-push dependency advisory:source-only Windows applicability check added to report10;all four addendum Termplex ranges reopened by leader,besides the226random baseline anchors. [Addendum](notes/termplex_dependency_alert.md).
