# Orca × Termplex — Kết luận kỹ thuật

ORCA_SHA `5c723d9c7a6fa450a5903b1e208f5f2cf89199fe` · TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1`.
Snapshot nghiên cứu: 2026-12-02, Asia/Saigon. Source pin khác release artifact. Đây là nghiên cứu, chưa triển khai roadmap vào sản phẩm.

## 1. Executive summary

Orca là môi trường làm việc cho nhiều agent, gồm Electron desktop, runtime/RPC, terminal host, structured chat, Git/worktree catalog, orchestration, remote và nền tảng mở rộng. Lợi thế đáng học là **contract xuyên vòng đời agent → review → phục hồi**, cùng bố cục chứa nhiều loại nội dung. Độ rộng này cũng tạo nhiều đường tương thích và migration; không phải mô hình tối thiểu để sao chép nguyên khối. [04](04_orca_architecture.md), [05](05_orca_ui_layout.md), [06](06_orca_history.md).

Termplex đã có nền Tauri/Rust/Core, Claude/Codex chat và terminal, remote SSH/WSL/Docker/tmux, Team, NeedsQueue, ledger/handoff, transcript search và PostgreSQL workbench. Không có bằng chứng đủ để tuyên bố tổng thể tốt hơn Orca. Khoảng cách rõ nhất nằm ở vòng review, bố cục làm việc song song và độ sâu qualification/recovery. Không cần đổi sang Electron. [01](01_termplex_baseline.md), [07](07_termplex_audit.md), [09](09_comparison.md).

**359 facet đã tuyển chọn**: 110 THIẾU,139 MỘT PHẦN,1 LỖI,42 KHÁC CÁCH,31 CÓ,16 KHÔNG ÁP DỤNG,20 UNKNOWN. Đây không phải 359 tính năng độc lập. 10 khoảng cách ảnh hưởng cao: compensation Git/DB; qualification Windows/process; approval capability/identity; diff comments có anchor; feedback review gửi agent; hai pane agent+diff; resize Details; recovery/attach có bằng chứng; account/quota freshness; signed release pipeline khi sẵn sàng phát hành. Signing hiện là scope trì hoãn của M22, không phải lỗi P0. [08](08_gap_list.md), [10](10_security_reliability_perf.md).

**Năm vấn đề cần xử lý/kiểm chứng trước:** (1) fault injection xác nhận local checkout còn sau SQLite insert lỗi; (2) chưa có bằng chứng runtime đầy đủ cho crash/descendant cleanup/packaged Windows; (3) chat và terminal khác quyền approval, cần làm rõ capability contract; (4) thiếu vòng diff→anchor→feedback→agent; (5) grid giám sát và Details hiện tại chưa thay bố cục hai pane cho review. Chỉ (1) là lỗi được tái hiện ở nghiên cứu này; các mục khác là gap hoặc việc qualification. Orca cũng không chứng minh được atomic Git/metadata. [07](07_termplex_audit.md), [09](09_comparison.md).

**Mười cải tiến ưu tiên:** R01 repair/reconcile Git–DB; R02 qualification Windows; R03 approval contract; R04 anchored review; R05 hai pane; R06 attention ít nhiễu; R07 account freshness; R08 memory quyết định có kiểm chứng nhu cầu; R09 signed release sau M22; R10 GitHub read-only. Dài hạn: Windows-first, dữ liệu an toàn, Claude/Codex đáng tin, thao tác review rõ và ít nhiễu. Đo bằng journey và lỗi phục hồi, không chạy đua số plugin/provider. [11](11_strategy_roadmap.md).

### Gap theo nhóm — phép đếm từ inventory

| Nhóm | Tổng facet | THIẾU | MỘT PHẦN | LỖI | UNKNOWN |
|---|---:|---:|---:|---:|---:|

| Bảo mật | 35 | 2 | 13 | 0 | 3 |
| Bố cục & UI | 52 | 21 | 17 | 0 | 0 |
| Cơ chế kỹ thuật | 86 | 30 | 27 | 0 | 4 |
| Packaging & update | 8 | 6 | 2 | 0 | 0 |
| Test & CI | 19 | 0 | 14 | 0 | 1 |
| Tài liệu | 3 | 1 | 1 | 0 | 0 |
| Tính năng | 69 | 34 | 21 | 0 | 1 |
| Workflow | 36 | 12 | 18 | 1 | 1 |
| Độ tin cậy | 51 | 4 | 26 | 0 | 10 |

## 2. Final engineering verdict

1. **Termplex đang đứng ở đâu?** Đã có nhiều workflow thực sự, vượt mức terminal launcher đơn giản; bề rộng surface và review/layout còn ít hơn Orca. Bộ test lớn không chứng minh chất lượng runtime bằng hay kém Orca, vì chưa chạy Orca hoặc benchmark đối chứng. 359/359 hàng được đối chiếu; không phải toàn bộ implementation Orca được đọc hết.
2. **Cải tiến subsystem nào trước?** Worktree/session persistence và vòng đời process. R01 có lỗi fault injection làm căn cứ; R02 là qualification trước khi hứa hẹn recovery, không giả định có thêm vulnerability. Sau đó approval contract và review feedback.
3. **Có cần thiết kế lại không?** Sửa ranh giới ownership Git/SQLite và state create/recovery có mục tiêu; giữ Core, adapters, IPC. UI cần thử hai pane agent+diff và Details resize; không cần arbitrary split tree, app rail hay workspace kanban ngay. Xem 12 quyết định kiến trúc trong09.
4. **Tuyệt đối chưa nên làm gì?** Rewrite Electron, public plugin API/marketplace, cloud control plane, bots đa nền tảng, computer/browser control và thêm hàng loạt provider trước khi contracts hiện có ổn định. Chưa làm updater tự động khi chưa có signed artifact/revoke/recovery contract. Đây là quyết định scope theo evidence, không phải phủ nhận giá trị của các tính năng đó.
5. **Bao nhiêu giai đoạn?** Đề xuất bốn cổng chất lượng: A—data/process safety; B—review/approval/layout; C—attention/accounts/decision memory đã thử nhu cầu; D—distribution/integration có kiểm soát. Đây là thứ tự phụ thuộc, không phải dự báo số tuần hay cam kết đạt ngang Orca sau bốn đợt. Chỉ mở cổng sau acceptance/tests ở11 đạt.
6. **Khác biệt thực sự là gì?** Giả thuyết: Windows-first đáng tin, hai provider được hỗ trợ sâu, isolation/recovery rõ, review feedback trúng dòng và NeedsQueue ít nhiễu. Termplex đã có nền Team/ledger/remote để thử; chưa có khảo sát người dùng hay đo đối chứng để gọi là ưu thế thị trường.
7. **Ba quyết định kỹ thuật ngay?** (a) Ai sở hữu worktree và reconcile thế nào khi Git/DB lệch, tuyệt đối không auto-delete checkout mơ hồ/dirty; (b) contract sống/chết/attach và approval identity theo adapter; (c) anchor/version model cho feedback trước khi mở rộng UI. Không thêm abstraction chỉ vì Orca có.

## 3. Research coverage matrix

Discovered là lượng cơ học; Examined ghi rõ đọc thủ công hay xử lý cơ học; chỉ đọc thủ công mới được tính là deep review. VERIFIED / STATIC không có nghĩa đã chạy. Các hàng có đơn vị khác nhau và có thể chồng nhau, không cộng để suy ra phần trăm toàn dự án.

| Area | Discovered | Examined | Verified | Pending | Reason |
|---|---:|---|---|---|---|
| README | README pin + liên kết tài liệu | Đọc đầy đủ README pin | Positioning và claim được tách source proof ở02 | Claim chưa có code giữ nhãn docs-only | Không nâng marketing thành implementation |
| Documentation | 69 URL union;67 trong scope | 67/67 article trong scope đọc đầy đủ;61 pin MDX+6 live-only | Provenance/hash;71 archive blobs khớp Git;114 capability bindings | Docs live có thể đổi;1 attribution claim UNVERIFIED | 2 URL ngoài scope chỉ inventory, không tạo gap |
| Releases/tags | 1.044 release API;1.202 tags | Phân loại cơ học toàn bộ metadata/body;đọc thủ công60/48.146dòng qua50releases;987desktop(413stable/574pre) | 1.044 release tags tồn tại;158 tag-only;0 mismatch trong49API target40hex;không áp cho target branch/tag | Không đọc sâu mọi release implementation | 48.146 dòng không rỗng;41.608 change candidates không phải feature độc lập |
| Release feature/UI candidates | 5.346 candidate dedup | Phân nhóm27 SID+UNKNOWN;34 current-source bindings;23 candidate cùng PR với tập bindings | Chỉ các binding được kiểm source | 5.323 candidate ngoài curated PR set;ngay23 cùng PR cũng không bảo đảm toàn headline | Commit/path reachability là liên hệ cơ học, không proof semantic |
| Source modules | 32.572 file trong scope core | 118 core capability candidates;421 source anchors trong04;209 path | Entry/state/persistence/test được dẫn trong04 | Toàn bộ module không được line-by-line review | Regex inventory không có nghĩa đã đọc32.572 file |
| UI/layout | 31.755 path candidates;28.136 eligible source files;2.206 match | 48 capability UI;148 keybinding records (104 core/44 agent);settings/routes/views | Source và ảnh tham chiếu công khai;wireframes gắn loại nguồn | Không live click Orca;mọi wireframe không phải screenshot runtime | 05 ghi cụ thể từng region/layout suy từ code |
| Tests | Orca test inventory + Termplex suites | Đọc test mapping ở04/07/10;chạy full Termplex check | Termplex Rust2.610 pass/33ignored;UI4.076 pass/341files;fmt/clippy/typecheck exit0 | Orca test/runtime,live CLI,installed desktop | Test drift Rust rollout Orca là STATIC,không ghi như test đã fail |
| Issues | Search snapshots/thematic probes | 27 issue đọc sâu | Root cause/maintainer hypothesis phân biệt trong06 | Không đọc hết toàn bộ issues/comment history | Search API không phải toàn lượng discussion review |
| PRs | Release/history query và full Git history | 47 PR đọc sâu;46 merged reachable+1 open #55068 | SHA/reachability/path/test refs | Mọi PR khác chưa deep review | Không lấy open PR làm shipped capability |
| Security | S19 + cross-cutting surfaces | Threat model,credentials,IPC,approval,cleanup,update | Static controls;1 local worktree fault test | Pentest,signatures installed artifact,remote auth thực | Risk khác vulnerability |
| Build/CI | Workflow/source inventories hai repo | CI gates,Windows signing/update logic và full T check | T sandbox exit0;Orca workflow source verified | Không build/install Orca;không xác nhận signature artifact | Source policy không chứng minh artifact thực đã ký |
| Termplex | Tracked tree/manifests/specs/tests;211 IPC declarations | Baseline27 SID,deep audit07,UI05/note,negative probes29+17 | Static refs+fresh full check+fault injection | Desktop native/provider/remote/perf thực | Không coi roadmap chưa xong là tính năng đã có |
| Central comparison | 359 named facets | 359 reviewed overrides | 359 unique OC rows;110missing có query;250 decisions | 20 UNKNOWN;overlap giữa facets | Full coverage chỉ so với curated inventory |


### Source coverage theo S-ID

Tất cả SID có mặt ở inventory; số là số facet, không là số module đã kiểm hết. 04/05/07/09/10 giữ entry point, state/persistence và test mapping theo độ sâu. Lịch sử PR/release là tập chọn có chủ đích, vì vậy độ phủ toàn bộ subsystem vẫn PARTIAL.

| S-ID | Facet đã đối chiếu | Examined / verified | Pending |
|---|---:|---|---|

| S01 | 5 | Source/docs anchors trong 02/04/06 +07/09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S02 | 6 | Source/docs anchors trong 02/04/06 +07/09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S03 | 22 | Source/docs anchors trong 02/04/06 +07/09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S04 | 11 | Source/docs anchors trong 02/04/06 +07/09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S05 | 10 | Source/docs anchors trong 02/04/06 +07/09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S06 | 14 | Source/docs anchors trong 02/04/06 +07/09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S07 | 12 | Source/docs anchors trong 02/04/06 +07/09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S08 | 17 | Source/docs anchors trong 02/04/06 +07/09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S09 | 12 | Source/docs anchors trong 02/04/06 +07/09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S10 | 13 | Source/docs anchors trong 02/04/06 +07/09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S11 | 9 | Source/docs anchors trong 02/04/06 +07/09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S12 | 8 | Source/docs anchors trong 02/04/06 +07/09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S13 | 13 | Source/docs anchors trong 02/04/06 +07/09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S14 | 11 | Source/docs anchors trong 02/04/06 +07/09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S15 | 32 | Source/docs anchors trong 05 + UI note +09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S16 | 11 | Source/docs anchors trong 02/04/06 +07/09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S17 | 15 | Source/docs anchors trong 02/04/06 +07/09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S18 | 14 | Source/docs anchors trong 02/04/06 +07/09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S19 | 21 | Source/docs anchors trong 10 +07;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S20 | 14 | Source/docs anchors trong 10 +07;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S21 | 10 | Source/docs anchors trong 10 +07;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S22 | 8 | Source/docs anchors trong 10 +07;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S23 | 7 | Source/docs anchors trong 10 +07;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S24 | 23 | Source/docs anchors trong 02/04/06 +07/09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S25 | 22 | Source/docs anchors trong 02/04/06 +07/09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S26 | 16 | Source/docs anchors trong 02/04/06 +07/09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |
| S27 | 3 | Source/docs anchors trong 02/04/06 +07/09;trạng thái từng OC ở08 | Runtime và full semantic module review chưa bao phủ |

### Inventory cơ học theo loại

Core regex27 loại dưới đây tạo21.111 rows. Tất cả path/line được kiểm range trong lane C;18/18 purposive spot checks không phải mẫu thống kê. Distinct_names là distinct token của regex, không số API reachable. [Phương pháp](../notes/core_inventory_method.md), [thống kê](../data/orca_inventory_core_extraction_summary.json).

| Loại | Orca rows | Distinct token | Trạng thái |
|---|---:|---:|---|

| agent_picker_ids | 44 | 44 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| cli_allowed_flag_groups | 443 | 15 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| cli_allowed_flags | 1332 | 392 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| cli_commands | 445 | 445 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| cli_flags | 11 | 8 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| cli_global_flag_tokens | 82 | 80 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| database_tables | 254 | 217 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| electron_events | 129 | 100 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| electron_ipc | 983 | 967 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| electron_ipc_indirect | 78 | 68 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| electron_preload | 1314 | 1307 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| environment_references | 202 | 107 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| experimental_references | 274 | 28 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| experimental_settings_fields | 13 | 13 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| notification_or_event_types | 283 | 110 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| persisted_file_candidates | 106 | 72 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| runtime_rpc | 1103 | 1103 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| runtime_rpc_indirect | 42 | 42 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| rust_test_cases | 50 | 50 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| settings_defaults | 248 | 248 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| settings_fields | 249 | 249 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| structured_catalog_candidates | 30 | 17 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| structured_provider_references | 3 | 2 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| telemetry_capture | 147 | 103 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| telemetry_registry | 118 | 118 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| test_cases | 13084 | 13037 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |
| tui_agent_definitions | 44 | 44 | DISCOVERED;semantic review chọn mẫu,không tự thành VERIFIED |

Các loại UI và Termplex bổ sung: views,menus,commands,shortcuts,settings,IPC/CLI,agents,events/stores,UI strings,flags,telemetry và tests có file `orca_inventory_ui_*`/`termplex_inventory_*`. Counts/method ở từng JSON; cùng tên loại không bảo đảm cùng scope/parser, không so trực tiếp số lượng để chấm chất lượng. UI core và core source scopes chồng nhau.

## 4. Đọc hồ sơ

| Báo cáo | Nội dung |
|---|---|
| [01](01_termplex_baseline.md) | Pin, baseline Termplex,stack và27 SID |
| [02](02_orca_external.md) | Metadata,README,docs URL và feature map |
| [03](03_orca_releases.md) | Toàn lượng releases/tags,candidates,evolution |
| [04](04_orca_architecture.md) | Source map,agent lifecycle,worktree,IPC,3 sơ đồ |
| [05](05_orca_ui_layout.md) | Shell,views,interactions,themes,wireframes |
| [06](06_orca_history.md) | Issues,PRs,bug patterns,changed decisions |
| [07](07_termplex_audit.md) | Deep audit Termplex và fault injection |
| [08](08_gap_list.md) | 359 OC rows,layout/shortcuts/settings so sánh |
| [09](09_comparison.md) | T1 mechanism comparisons,journeys A–G,12 quyết định |
| [10](10_security_reliability_perf.md) | Threat model,11 failure modes,Windows,benchmark plan |
| [11](11_strategy_roadmap.md) | 250 decision rows,10 roadmap items,dependencies |

HTML `ORCA_TERMPLEX.html` gộp hồ sơ và có tìm kiếm/filter. Mermaid source giữ dạng text offline; không tải CDN hoặc chạy tài nguyên từ Orca. File Markdown/JSON là bản tra cứu ngoài dashboard khi cần diff hoặc tái kiểm phép đếm.

## 5. Quality gates, open questions và giới hạn

| Gate | Trạng thái / bằng chứng |
|---|---|
| Pin ở đầu reports | PASS qua validation cuối;hai SHA in mỗi01–11/FINAL |
| Working tree Termplex | Porcelain rỗng ở đầu và cuối (raw capture trong archive);chỉ xuất bản research ở checkout riêng |
| Release/docs inventory | PASS về thu thập metadata/phân loại và67article đọc;semantic history PARTIAL,03/02 |
| Capability→gap | PASS359/359,không mobile;110/110missing query;250/250 decisions cho thiếu/mộtphần/lỗi |
| UI wireframes | PASS vùng chính theo code/ảnh tham chiếu;runtime walkthrough PARTIAL,05 |
| T1 deep dive hai phía | Có mapping source/state/persistence/test ở04/05/07/09/10;không full runtime qualification |
| Citation paths/lines | Validator kiểm explicit pinned URL và path:line;manual random≥20% unique anchors mỗi lane,min5,ghi biên bản |
| Counts | Tính từ JSON/scripts/log;không cộng reruns hoặc facet overlap làm feature count |
| Windows | Phân biệt STATIC/TEST/INFERRED;compatibility installed artifact UNKNOWN |
| Journeys/lifecycle/roadmap | A–G,3 kiến trúc diagrams,12 quyết định;10 roadmap đầy đủ fields;11 |
| Whole Orca exhaustion | **PARTIAL**. Đã lưu toàn bộ kết quả trong phạm vi các nguồn và truy vấn đã nêu,không thể gọi là full semantic verification hoặc mọi lịch sử đã đọc |

- **Release/source drift:** Rust terminal default ở ORCA_SHA khác tag v1.4.287. Pin dùng default-on khi binary/policy cho phép;tag source opt-in mọi OS. Launch test ở pin còn kỳ vọng Windows opt-in: test/source drift đã đọc,không chạy Orca để kết luận failure. Windows Rust portable-pty không đồng nghĩa JS JobObject/taskkill;SCM_RIGHTS live handover là Unix-specific. [03](03_orca_releases.md), [10](10_security_reliability_perf.md).
- **Atomicity:** Termplex fault test có orphan local checkout khi DB insert lỗi. Orca add Git trước metadata scheduleSave và catalog có thể stamp identity tối thiểu;chưa có fault test chứng minh restore prompt/model/agent payload hay Git/DB atomic. Không suy Orca miễn nhiễm và không dọn checkout mù. [07](07_termplex_audit.md), [09](09_comparison.md).
- **Negative search:**29 nhóm query root+17 probes bổ sung có scope source/tests/UI strings/commit subjects. Đây không phải đọc mọi historical diff. 110 THIẾU là kết luận trong scope pin/probe,không phải theorem absence toàn lịch sử. 20 UNKNOWN giữ nguyên;1 docs attribution claim Orca UNVERIFIED,không mở ưu tiên như feature có thật.
- **Không đo bịa:** Chưa có benchmark đối chứng1/3/5/10/20agents;10 đưa plan/metrics/thresholds đề xuất. Số thao tác UX là đếm entry flow tĩnh với giả định,không thời gian đo người dùng. Chưa có real provider/remote/network fault/installed Windows smoke. 33ignored không phải pass.
- **Coverage semantics:**359facet,nghìn release headlines hoặc chục nghìn regex rows không thể thay bằng nhận định “đã đọc hết”. Các facet có thể chồng nhau;OC-IDs ổn định,exact-name dedupe không gộp semantic trùng. Bảng counts chỉ mô tả corpus đã đối chiếu.
- **Publication:** Gói GitHub chỉ gồm phân tích,derived metadata,provenance và probe tự viết. Raw API bodies,full source/docs mirrors,author emails,caches/log có đường dẫn máy giữ ở archive local. Link bản gạn được ghi rõ;upstream permalink là nguồn sự thật tại pin. Không có thay đổi product code hoặc dependency từ nghiên cứu.

Điểm cần kiểm tiếp khi triển khai: R01 fault matrix/recovery với ownership proof;R02 packaged Windows kill/restart/reattach;R03 stale permission identity/provider boundaries;R04 anchor drift khi agent sửa tiếp;Orca attribution claim;artifact signature/update integrity thực;giá trị người dùng của memory/remote/cloud/layout nâng cao.
