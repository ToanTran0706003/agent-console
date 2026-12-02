# 11 — Chiến lược và roadmap có điều kiện

ORCA_SHA 5c723d9c7a6fa450a5903b1e208f5f2cf89199fe · TERMPLEX_SHA 6343fa613ba896f1443e2416b857a119e5cc92f1.


Đây là đề xuất INFERRED, không phải authorization sửa sản phẩm trong nghiên cứu. Giữ Tauri/Rust/Core và hai adapter hiện có; học invariants/recovery/review của Orca, không sao chép IDE/bot/control-plane surface. Effort XS/S/M/L/XL là độ lớn tương đối của task dưới giả định ghi kèm, không phải thời gian/chi phí đã đo.

Ba lựa chọn cần chốt trước triển khai: ownership/recovery giữa Git và SQLite; contract sống/chết/attach của process và approval; model anchored feedback để UI không gửi sai dòng. Out of scope: rewrite Electron, marketplace, bot cloud, browser/computer-control, arbitrary DAG engine, tất cả provider mới cùng lúc và updater trước signed artifact contract.

## Sổ quyết định các mục THIẾU, MỘT PHẦN và LỖI

| OC-ID | Hiện trạng | Quyết định | Lý do / confidence |
|---|---|---|---|
| OC-083 · Runtime RPC độc lập Electron IPC | THIẾU | DEFER | Chỉ mở API desktop nếu có nhu cầu CLI/remote đã xác định, kèm giới hạn quyền. · MEDIUM |
| OC-084 · Renderer error boundary remount | MỘT PHẦN | ADAPT | Giữ fallback theo vùng; xác minh chi phí reload bằng journeys desktop. · MEDIUM |
| OC-085 · Daemon backend độc lập với UI | THIẾU | INVESTIGATE | Đo nhu cầu giữ tiến trình local khi app đóng/update trước khi thêm host riêng. · MEDIUM |
| OC-002 · Hiển thị worktree ngoài Orca | MỘT PHẦN | ADAPT | Adopt local checkout hiện có có thể giảm migrate nếu xác nhận quyền cleanup rõ. · MEDIUM |
| OC-003 · Import script setup Conductor | THIẾU | DEFER | Chỉ thêm importer khi có người dùng chuyển từ Conductor. · MEDIUM |
| OC-090 · Tạo worktree theo lifecycle và host | LỖI | ADAPT | Định nghĩa state create/compensation rõ rồi kiểm recovery local. Probe Rust và log ở report 07. · MEDIUM |
| OC-094 · Git worktree preparation có lock | MỘT PHẦN | INVESTIGATE | Cân nhắc lock nếu cần ngăn hệ thống khác prune checkout pending. · MEDIUM |
| OC-095 · Ẩn worktree chưa ghi metadata khỏi catalog | MỘT PHẦN | ADAPT | Giữ lifecycle state rõ khi mở rộng catalog ngoài app. · MEDIUM |
| OC-096 · Preview nested removal và quan sát terminal | MỘT PHẦN | ADAPT | Dùng preview bảo thủ và hiện lý do giữ từng worktree. · MEDIUM |
| OC-098 · Dọn registration còn sót sau gián đoạn add | MỘT PHẦN | ADAPT | Ghi receipt và kiểm reconcile theo đúng mục sở hữu. · MEDIUM |
| OC-099 · Regression remove: dirty Unicode, missing/reappearing, locked checkout | MỘT PHẦN | INVESTIGATE | Bổ sung matrix regression sau khi xác nhận ảnh hưởng runtime. · MEDIUM |
| OC-165 · Workspace pending create có hai surface | MỘT PHẦN | ADAPT | Chỉ tách surface nếu thời gian kiểm tra/chuẩn bị cần hiện khi điều hướng. · MEDIUM |
| OC-214 · Xóa cây worktree với danh sách đã duyệt | MỘT PHẦN | ADAPT | Nếu cần thêm xóa cây, giữ mặc định bảo toàn dữ liệu và stale-plan rejection. · MEDIUM |
| OC-306 · Catalog stamp identity cho checkout Git mới phát hiện | MỘT PHẦN | ADAPT | Adopt external checkout cần contract ownership trước cleanup. · MEDIUM |
| OC-308 · Đăng ký identity tối thiểu cho checkout được Git catalog phát hiện | MỘT PHẦN | ADAPT | Xác định external checkout ownership trước khi discover writable. · MEDIUM |
| OC-359 · Real-Git test bảo toàn branch và identity khi xóa | MỘT PHẦN | ADAPT | Ưu tiên regression identity swap và branch preservation trong temp repos. · MEDIUM |
| OC-006 · Agent catalog bản địa hóa theo platform | MỘT PHẦN | DEFER | Chọn provider từ nhu cầu thực thay mở rộng đồng loạt. · MEDIUM |
| OC-100 · Catalog TUI theo provider với mode argv hoặc stdin | MỘT PHẦN | DEFER | Ổn định adapter hiện có trước thêm provider ngoài catalog. · MEDIUM |
| OC-103 · Structured providers có registry và capability theo location | MỘT PHẦN | INVESTIGATE | Mở rộng capability model sau khi có native remote Chat thực tế. · MEDIUM |
| OC-106 · ACP structured adapter | THIẾU | DEFER | Thử theo một provider có người dùng trước khi thêm protocol adapter. · MEDIUM |
| OC-107 · Command override và binary discovery cho structured agents | MỘT PHẦN | INVESTIGATE | Test stale PATH khi vừa cài agent. · MEDIUM |
| OC-108 · Model catalog discovery per provider | MỘT PHẦN | ADAPT | Giữ fallback offline và cải thiện provenance/freshness của catalog theo provider. · MEDIUM |
| OC-007 · Agent hibernation theo trạng thái pane và host | MỘT PHẦN | ADAPT | Giữ policy tùy chọn, xem xét visibility/span bên cạnh state và không gián đoạn approval. · MEDIUM |
| OC-109 · Spawn admission theo pane và provider readiness | MỘT PHẦN | ADAPT | Nhận diện owner per session hiện có trước khi nghiên cứu warm restart. · MEDIUM |
| OC-110 · Session identity và environment của pane có ownership | MỘT PHẦN | ADAPT | Giữ source-of-truth Core và schema ownership có thể test khi thêm pairing. · MEDIUM |
| OC-111 · Ràng buộc PTY vào pane có rollback | MỘT PHẦN | INVESTIGATE | Kiểm spawn failure lần lượt ở bind, persist và attach trước đề xuất rollback. · MEDIUM |
| OC-112 · Giữ terminal daemon khi app update hoặc restart | THIẾU | INVESTIGATE | Chỉ xây local owner độc lập nếu data loss khi update/quit đáng kể. · MEDIUM |
| OC-113 · Attach lại daemon owner và cold restore | MỘT PHẦN | ADAPT | Tách mục tiêu giữ raw history khỏi mục tiêu giữ tiến trình. · MEDIUM |
| OC-114 · Codex app-server shared hoặc dedicated có relay | MỘT PHẦN | DEFER | Dedicated giữ isolation, đo RAM/startup trước gộp app-server. · MEDIUM |
| OC-233 · Sleep workspace ở runtime | MỘT PHẦN | ADAPT | Định nghĩa team/active prompt carveout nếu thêm workspace sleep. · MEDIUM |
| OC-119 · Rust Windows named-pipe, ConPTY và binary framing test | MỘT PHẦN | ADAPT | Kiểm boundary mở portable-pty và data channel. · MEDIUM |
| OC-234 · Bulk terminal close được host xác nhận | MỘT PHẦN | ADAPT | Thiết kế bulk chỉ khi session/prompt đang làm được loại trừ. · MEDIUM |
| OC-236 · Quick Command mở terminal tab mới | MỘT PHẦN | ADAPT | Tách shortcut trong current workspace khỏi create session. · MEDIUM |
| OC-010 · Chat và terminal dùng route switching | THIẾU | INVESTIGATE | Xác định adapter nào giữ conversation khi đổi surface. · MEDIUM |
| OC-138 · Onboarding chọn Chat hoặc Terminal | MỘT PHẦN | ADAPT | Nếu cần, thêm lựa chọn vào luồng đã có. · MEDIUM |
| OC-237 · Chat nhận MCP tool config từng lần launch | MỘT PHẦN | ADAPT | Định nghĩa scope credentials và launch snapshot trước UX. · MEDIUM |
| OC-265 · Structured chat và thao tác hội thoại | MỘT PHẦN | ADAPT | Ưu tiên guard state, không suy ra Git checkpoint từ transcript grouping. · MEDIUM |
| OC-267 · Đọc transcript của terminal agent | MỘT PHẦN | ADAPT | Phân biệt screen/raw history, provider conversation và analytics. · MEDIUM |
| OC-268 · Sửa, sắp xếp và resume queue gửi | MỘT PHẦN | INVESTIGATE | Kiểm UI thao tác queue trong turn đang chạy. · MEDIUM |
| OC-269 · Native transcript có lớp virtualized items | MỘT PHẦN | ADAPT | Đo transcript JS render trước chọn virtualization. · MEDIUM |
| OC-355 · Đổi native chat và terminal trên cùng leaf | THIẾU | INVESTIGATE | Xác nhận provider nào có thể giữ conversation qua chuyển raw/native trước khi thêm toggle. · MEDIUM |
| OC-011 · Approval cho lệnh repository hook | MỘT PHẦN | ADAPT | Định nghĩa trust riêng cho repository scripts. · MEDIUM |
| OC-230 · Approval worker chuyển terminal-only theo bằng chứng | MỘT PHẦN | INVESTIGATE | Làm rõ chỗ user cần trả lời và tránh nhân đôi requests. · MEDIUM |
| OC-274 · Codex command, file và question approval | MỘT PHẦN | INVESTIGATE | Mở fixture cases theo provider command schema. · MEDIUM |
| OC-277 · Giữ và trả lời Claude TUI permission hook | MỘT PHẦN | ADAPT | Điều hướng rõ hook-active vs terminal-native prompts. · MEDIUM |
| OC-315 · Receipt cho câu hỏi hoặc approval đã xử lý | MỘT PHẦN | ADAPT | Giữ trạng thái rõ cho transcript imported/legacy. · MEDIUM |
| OC-316 · Dừng launch theo chặng và thu lại worktree đã tạo | MỘT PHẦN | ADAPT | Thử cancellation+fault riêng cho checkout, DB và provider spawn. · MEDIUM |
| OC-356 · Gắn approval đang chờ vào đúng owner và revision | MỘT PHẦN | ADAPT | Kiểm stale prompt sau stop/restart trước bổ sung API revision. · MEDIUM |
| OC-357 · Ghi approval receipt rồi phản hồi provider | MỘT PHẦN | ADAPT | Fault-test lỗi sau persist và hiện state chưa xác nhận theo semantics adapter. · MEDIUM |
| OC-358 · Kiểm revision approval lại tại journal writer queue | MỘT PHẦN | ADAPT | Giữ single settle và xác định durable retry contract trước journal revision. · MEDIUM |
| OC-012 · Đọc terminal checkpoint durable | MỘT PHẦN | ADAPT | Xác định có cần raw screen replay sau restart. · MEDIUM |
| OC-164 · Session history overlay | MỘT PHẦN | ADAPT | Mở rộng search khi cần browse/resume nhiều nguồn. · MEDIUM |
| OC-221 · Session journal khôi phục read-only | MỘT PHẦN | ADAPT | Đánh giá có thể cứu khả năng tra cứu DB lỗi. · MEDIUM |
| OC-280 · SQLite profile state và revision | MỘT PHẦN | ADAPT | Giữ backups/restore phù hợp local app. · MEDIUM |
| OC-282 · Cách ly database profile hỏng | MỘT PHẦN | ADAPT | Cân nhắc quarantine bảo toàn chẩn đoán khi app startup. · MEDIUM |
| OC-283 · Session records, receipts và lease | MỘT PHẦN | ADAPT | Định nghĩa ownership nếu có remote Chat. · MEDIUM |
| OC-013 · GitHub Actions checks | THIẾU | ADAPT | Đọc checks trước khi mở write scope. · MEDIUM |
| OC-014 · GitHub PR review và phản hồi | THIẾU | ADAPT | Ưu tiên review read-only và identity mapping. · MEDIUM |
| OC-238 · GitHub stacked pull request creation | THIẾU | DEFER | Đưa PR đơn vào workflow trước stack. · MEDIUM |
| OC-239 · Source Control AI action recipes | MỘT PHẦN | ADAPT | Tái dùng built-in recipe trước public custom commands. · MEDIUM |
| OC-288 · Git status có hủy request | MỘT PHẦN | ADAPT | Hủy theo caller nếu đo có backlog Git khi đổi phiên. · MEDIUM |
| OC-289 · Stage, unstage, bulk và discard | MỘT PHẦN | ADAPT | Dùng list paths có sẵn nếu thêm bulk, giữ review cho discard. · MEDIUM |
| OC-290 · Commit và hoàn tất merge | MỘT PHẦN | ADAPT | Chọn merge state và user confirmation trước thiết kế. · MEDIUM |
| OC-291 · Tạo nhánh Git từ ứng dụng | MỘT PHẦN | ADAPT | Chỉ mở branch action riêng nếu workflow review cần. · MEDIUM |
| OC-292 · Push/pull và cập nhật nhánh | THIẾU | ADAPT | Bắt đầu read-only upstream state và dẫn đường terminal. · MEDIUM |
| OC-293 · Fetch và đồng bộ fork | MỘT PHẦN | ADAPT | Tái dùng runner đã có nếu cần manual sync. · MEDIUM |
| OC-294 · Agent sinh commit message và nội dung PR | MỘT PHẦN | ADAPT | Ưu tiên reuse prompt và giới hạn diff nếu có PR surface. · MEDIUM |
| OC-295 · Pull request check observations | THIẾU | ADAPT | Đọc checks trước khi thêm write/review actions. · MEDIUM |
| OC-296 · Prompt khắc phục lỗi Git | THIẾU | ADAPT | Ưu tiên chuyển lỗi được chọn vào composer và cho user sửa. · MEDIUM |
| OC-015 · Inline diff note có anchor line range | THIẾU | ADAPT | Giải quyết anchors stale dưới chỉnh file trước UI. · MEDIUM |
| OC-016 · Persist diff comments về worktree host | THIẾU | ADAPT | Các bình luận cần identity worktree và version hunk. · MEDIUM |
| OC-298 · Chú thích theo file và khoảng dòng | THIẾU | ADAPT | Prototype anchors và persistence trước UI. · MEDIUM |
| OC-299 · Parse dòng review PR từ patch hunk | THIẾU | ADAPT | Thêm mapping khi đã chọn workflow PR comments. · MEDIUM |
| OC-300 · Giữ PR thread outdated ngoài current inline diff | THIẾU | DEFER | Scope outdated behavior theo provider review được chọn. · MEDIUM |
| OC-301 · Chuyển review comments thành prompt sửa code | THIẾU | ADAPT | Triển khai khi anchors và source provenance có sẵn. · MEDIUM |
| OC-317 · Approval Codex có chi tiết file change | MỘT PHẦN | INVESTIGATE | Thử provider fixture thiếu path hoặc nhiều files. · MEDIUM |
| OC-141 · Attention pill tách failed và unconfirmed | MỘT PHẦN | ADAPT | Làm trạng thái cần hành động rõ trong vùng hiện có. · MEDIUM |
| OC-146 · Activity page thử nghiệm | MỘT PHẦN | DEFER | Tránh trùng placement với Split/sidebar/Needs. · MEDIUM |
| OC-018 · Coordinator khởi chạy worker qua orchestration RPC | MỘT PHẦN | ADAPT | Giữ admission và isolation, mở remote khi use case rõ. · MEDIUM |
| OC-154 · Settings ai orchestration và integrations | MỘT PHẦN | ADAPT | Thêm settings khi có knobs tác động thực. · MEDIUM |
| OC-219 · Orchestration SQLite store | MỘT PHẦN | ADAPT | Định nghĩa delivery semantics trước persistent mailbox. · MEDIUM |
| OC-324 · Task DAG phụ thuộc trong cùng run | MỘT PHẦN | ADAPT | Chỉ thêm DAG khi cần tự dispatch công việc có dependencies rõ. · MEDIUM |
| OC-325 · Coordinator dispatch theo slot và hội tụ | MỘT PHẦN | ADAPT | Tái dùng admission và bổ sung orchestrator từng phần theo use case. · MEDIUM |
| OC-326 · Worker local hoặc federated có receipt | MỘT PHẦN | ADAPT | Giữ host ownership rõ trước mở federated workers. · MEDIUM |
| OC-327 · Worker dùng workspace sẵn hoặc worktree mới | MỘT PHẦN | ADAPT | Chỉ thêm reuse với switch ownership và bảo vệ local changes. · MEDIUM |
| OC-328 · Transactional task claim và retry circuit breaker | MỘT PHẦN | ADAPT | Tái dùng idempotent delivery rồi đo failure lặp trước tự retry. · MEDIUM |
| OC-329 · Decision gates và run stop | MỘT PHẦN | ADAPT | Tách user approval agent khỏi gate workflow nếu thêm DAG. · MEDIUM |
| OC-330 · Inbox orchestration | MỘT PHẦN | ADAPT | Chỉ thêm inbox khi cần đợi/thanh tra message nhiều chiều. · MEDIUM |
| OC-331 · Dừng worker và helpers theo fence | MỘT PHẦN | ADAPT | Giữ generation và ownership guard khi thêm nested workers. · MEDIUM |
| OC-332 · Stale base refusal và nested worker depth | MỘT PHẦN | ADAPT | Đo stale-base lỗi trước khi thêm mutable task queue và nested worker. · MEDIUM |
| OC-163 · Native chat account usage overlay | MỘT PHẦN | ADAPT | Cân nhắc usage surface per session nếu switch profile thường xuyên. · MEDIUM |
| OC-217 · Vòng đời Codex managed account theo danh tính credential | MỘT PHẦN | INVESTIGATE | Kiểm credential đổi dưới profile trước khi mở rộng auth. · MEDIUM |
| OC-320 · Xác nhận chuyển account Claude giới hạn theo PTY | MỘT PHẦN | ADAPT | Giữ transition explicit, xác minh refs/ownership. · MEDIUM |
| OC-334 · Account management Claude và Codex | MỘT PHẦN | ADAPT | Giữ account profile per provider và rõ host scope. · MEDIUM |
| OC-335 · Host sign-in bằng code | MỘT PHẦN | ADAPT | Giữ sign-in state scoped, chỉ thêm remote login cùng identity pairing. · MEDIUM |
| OC-336 · Usage và rate limit của Codex chat | MỘT PHẦN | ADAPT | Hiện account áp dụng cho snapshot và thời điểm lần đọc gần nhất. · MEDIUM |
| OC-337 · Account launch env theo host | MỘT PHẦN | ADAPT | Tách credential dữ liệu nhạy cảm và host launch readiness. · MEDIUM |
| OC-338 · Claude account switch policy cho phiên sống | MỘT PHẦN | ADAPT | Duy trì explicit switch; xác nhận UX về context khi restart provider. · MEDIUM |
| OC-020 · Dictation trong pane | THIẾU | DEFER | Text composer hiện đã đáp ứng luồng agent đầu vào. Đo nhu cầu nhận giọng nói trước khi thêm đường xử lý âm thanh. · MEDIUM |
| OC-021 · Jump Palette theo worktree và tab | MỘT PHẦN | ADAPT | Giữ navigation nhất quán theo session ID, bổ sung đích tab nếu workbench mở rộng. · MEDIUM |
| OC-121 · Rail điều hướng song song sidebar dự án | THIẾU | DEFER | Thử phân vùng theo tần suất dùng trước khi đặt cột điều hướng thứ hai. · MEDIUM |
| OC-123 · Vùng workbench và panel phải độc lập | MỘT PHẦN | ADAPT | Giữ terminal host khi chuyển view, chỉ nới scope inspector theo journey có ích. · MEDIUM |
| OC-124 · Nhóm tab hỗn hợp dạng split tree có resize | MỘT PHẦN | INVESTIGATE | Đo giá trị một split review-chat trước khi mở rộng sang pane tree đa loại. · MEDIUM |
| OC-125 · App rail tùy biến và menu overflow | THIẾU | DEFER | Giữ ít điểm đến cho shell hiện tại. Chỉ thêm overflow khi số điểm đến tăng thật. · MEDIUM |
| OC-126 · Activity strip panel phải sắp xếp lại | THIẾU | DEFER | Giữ bộ inspector hiện có. Chỉ thêm tùy biến nếu xuất hiện thêm loại panel. · MEDIUM |
| OC-127 · Panel phải có chiều rộng chỉnh được | THIẾU | ADAPT | Thử resize inspector trong hành trình diff/chat rồi kiểm tra width restore và màn hình hẹp. · MEDIUM |
| OC-128 · Baseline và generation cho ghi trạng thái UI | MỘT PHẦN | DEFER | Duy trì serialization hiện có. Chỉ mở rộng protocol nếu layout có thêm nhiều writer cần đồng bộ. · MEDIUM |
| OC-132 · Shortcut theo hệ điều hành và profile | MỘT PHẦN | ADAPT | Tiếp tục dùng một registry action IDs và xác định yêu cầu profile trước khi thêm tầng cấu hình. · MEDIUM |
| OC-134 · Menu native có kiểm tra cập nhật và điều khiển bố cục | MỘT PHẦN | DEFER | Giữ menu renderer nhất quán với Palette khi chưa có nhu cầu native menu đa nền tảng. · MEDIUM |
| OC-136 · Onboarding nhiều bước tùy platform | MỘT PHẦN | ADAPT | Tập trung làm rõ bước nào bắt buộc để bắt đầu phiên đầu tiên. · MEDIUM |
| OC-137 · Landing có preflight có thể dismiss | MỘT PHẦN | ADAPT | Chỉ hiển thị lỗi môi trường có cách xử lý, gắn scope project khi dữ liệu cần thiết. · MEDIUM |
| OC-142 · Status bar surface bố trí theo window scope | MỘT PHẦN | ADAPT | Giữ shell status và chỉ tách scope khi xuất hiện nhiều window runtime. · MEDIUM |
| OC-143 · Workspace Kanban drawer | THIẾU | DEFER | Giữ worktree là đơn vị vận hành. Xác nhận nhu cầu quản lý task theo cột trước khi thêm board. · MEDIUM |
| OC-149 · Workspace Space manager page | THIẾU | DEFER | Giữ tổ chức project/host hiện tại đến khi có requirement workspace spaces tách biệt. · MEDIUM |
| OC-156 · Settings cho browser và floating workspace | THIẾU | DEFER | Chỉ thêm setting khi có browser hoặc floating workspace thực sự trong phạm vi sản phẩm. · MEDIUM |
| OC-157 · Cửa sổ workspace nổi | THIẾU | DEFER | Giữ đơn cửa sổ tới khi cần kéo workspace ra màn hình khác và đo chi phí restore. · MEDIUM |
| OC-160 · Phiên đang chạy và tab pinned có confirm riêng | MỘT PHẦN | INVESTIGATE | Bảo vệ phiên chạy trước. Đo rủi ro mất ý định khi đóng phiên đã ghim trước khi thêm confirm thứ hai. · MEDIUM |
| OC-222 · Artifacts Workbench rail | THIẾU | DEFER | Xem thêm nhu cầu browser artifacts nếu file/detail scoped theo phiên không còn đủ. · MEDIUM |
| OC-241 · Mở HTML preview từ editor | THIẾU | INVESTIGATE | Nếu có nhu cầu preview, xác định nguồn nội dung, sandbox và ranh giới link trước. · MEDIUM |
| OC-242 · Warp theme import discovery | THIẾU | DEFER | Chỉ thêm migration nếu có nhóm người dùng cần chuyển theme từ Warp. · MEDIUM |
| OC-309 · Workspace board tải content khi cần | THIẾU | DEFER | Dùng lazy mounting cho surface thực tế cần tối ưu; không thêm Kanban vì kỹ thuật lazy có sẵn. · MEDIUM |
| OC-318 · Dictation với ba chế độ shortcut | THIẾU | DEFER | Trì hoãn cùng tính năng dictation; lựa chọn gesture theo nhu cầu khi có thiết kế capture. · MEDIUM |
| OC-322 · Close shortcut cho Agent Dashboard pop-out | THIẾU | DEFER | Xác định lifecycle cửa sổ phụ trước khi định nghĩa phím đóng riêng. · MEDIUM |
| OC-022 · Bot dọn memory bằng nhiệm vụ định kỳ | THIẾU | DEFER | Giữ duyệt Markdown của user và thiết kế audit trước tự động. · MEDIUM |
| OC-023 · Bot memory history và undo | THIẾU | DEFER | Định nghĩa version cần quản nếu thêm bot memory. · MEDIUM |
| OC-024 · SOUL.md và MEMORY.md của bot | THIẾU | DEFER | Tái dùng memory ticket trước khi thêm identity store. · MEDIUM |
| OC-147 · Skills page và share links | THIẾU | DEFER | Chờ nhu cầu tái dùng skill qua UI và xác định model tin cậy trước khi mở hệ chia sẻ. · MEDIUM |
| OC-148 · Artifacts page có paging và retry | THIẾU | DEFER | Chọn browser artifact chỉ khi file viewer nhắm theo phiên không đáp ứng luồng tìm lại kết quả. · MEDIUM |
| OC-231 · Store MEMORY.md theo bot | THIẾU | DEFER | Xác định entity bot và kiểm concurrent writes trước store. · MEDIUM |
| OC-243 · Handoff session qua snapshot đúng host | MỘT PHẦN | ADAPT | Giữ provenance file/paths trước remote handoff. · MEDIUM |
| OC-339 · Bot SOUL và MEMORY cross-turn | THIẾU | DEFER | Tái dùng ledger trước bot identity memory. · MEDIUM |
| OC-340 · Bot memory edit, forget, history và undo | THIẾU | DEFER | Chỉ thêm history/undo nếu cần sửa memory thường xuyên. · MEDIUM |
| OC-342 · AI Vault tìm history phiên | MỘT PHẦN | ADAPT | Mở rộng local search trước federated vault. · MEDIUM |
| OC-025 · CLI browser control và snapshot | THIẾU | DEFER | Không mở control plane nếu không có browser workspace use case. · MEDIUM |
| OC-026 · CLI command registry và exit codes | THIẾU | ADAPT | Nếu cần automation desktop, thiết kế command scope nhỏ. · MEDIUM |
| OC-027 · CLI computer use | THIẾU | DEFER | Xác định trust và action recording nếu mở host controls. · MEDIUM |
| OC-028 · CLI exit code theo loại thất bại | THIẾU | ADAPT | Định nghĩa exit codes cùng CLI contract. · MEDIUM |
| OC-029 · Orca CLI local và paired runtime | THIẾU | DEFER | Ưu tiên scope local nếu CLI là nhu cầu có thật. · MEDIUM |
| OC-030 · Terminal wait theo trạng thái CLI | MỘT PHẦN | ADAPT | Tái dùng event-based waiting trước CLI wrapper. · MEDIUM |
| OC-153 · Settings cho Computer Use và Voice | THIẾU | DEFER | Chờ nhu cầu Computer Use/Voice theo provider và hợp đồng permission trước khi đưa vào UI. · MEDIUM |
| OC-244 · Agent list/show/read/send/wait qua RPC | MỘT PHẦN | ADAPT | Tách authority read/send trước thêm CLI. · MEDIUM |
| OC-245 · Artifact publishing theo nguồn tài liệu | THIẾU | DEFER | Xác định artifact destination và access trước phát hành. · MEDIUM |
| OC-246 · Skill package transaction và preview | THIẾU | DEFER | Thêm importer sau provenance và compatibility plan. · MEDIUM |
| OC-343 · CLI chọn runtime đích và caller context | THIẾU | DEFER | Chỉ thêm CLI scoped local nếu có external automation use case. · MEDIUM |
| OC-344 · CLI JSON envelope và human formatter | THIẾU | DEFER | Định nghĩa output contract khi CLI scope đã rõ. · MEDIUM |
| OC-345 · CLI plugin exit codes | THIẾU | DEFER | Phụ thuộc quyết định thêm extension host. · MEDIUM |
| OC-346 · Computer command surface | THIẾU | DEFER | Chỉ mở nếu cần user-approved desktop control workflow. · MEDIUM |
| OC-347 · Browser command surface | THIẾU | DEFER | Yêu cầu use case browser trước thêm browser tab/CLI. · MEDIUM |
| OC-031 · Pair và quản lý remote runtime | MỘT PHẦN | ADAPT | Giữ shell/worktree remote và làm rõ mục tiêu pairing. · MEDIUM |
| OC-032 · Scheduler sống trên daemon orcad | MỘT PHẦN | ADAPT | Tách timer state và lifecycle nếu cần chạy UI-off. · MEDIUM |
| OC-155 · Settings Servers và developer permissions | MỘT PHẦN | ADAPT | Tiếp tục tách dashboard host và quyền remote. · MEDIUM |
| OC-215 · Kết nối SSH với owner theo host | MỘT PHẦN | ADAPT | Đo connection reuse với isolation/cleanup. · MEDIUM |
| OC-348 · Lifecycle deploy và maintenance Orcad | MỘT PHẦN | ADAPT | Giữ lifecycle host và terminal hiện có; chỉ thêm daemon khi cần. · MEDIUM |
| OC-350 · SSH reconnect backoff và restart sau wake | MỘT PHẦN | ADAPT | Tận dụng ladder hiện có, xác minh network-return reset trước thêm policy. · MEDIUM |
| OC-352 · Runtime port forwards | MỘT PHẦN | ADAPT | Ưu tiên thông báo mapping khi port đổi sau restart. · MEDIUM |
| OC-353 · Chuẩn bị và mở recipe VM | MỘT PHẦN | DEFER | Không thêm cloud VM provisioning khi WSL/local chưa đủ use case. · MEDIUM |
| OC-354 · Tailscale unreachable diagnostics | MỘT PHẦN | DEFER | Thêm network hint theo transport được hỗ trợ, giữ lỗi gốc. · MEDIUM |
| OC-173 · Giới hạn file operations theo root đã canonicalize | MỘT PHẦN | ADAPT | Kiểm symlink/junction và liên kết remote theo command. · MEDIUM |
| OC-174 · Chặn xóa worktree có Git identity hoặc home authority không hợp lệ | MỘT PHẦN | ADAPT | Giữ fixture junction/foreign checkout, bổ sung fixture ownership edge. · MEDIUM |
| OC-175 · Ghim checkout marker khi xóa worktree Windows | MỘT PHẦN | ADAPT | Ưu tiên checkout được tạo lại giữa validation và cleanup. · MEDIUM |
| OC-182 · Đánh giá mức niêm phong của OS keychain | MỘT PHẦN | INVESTIGATE | Đánh giá từng loại credential và owner của storage. · MEDIUM |
| OC-183 · Claim approval theo identity và hủy theo provider signal | MỘT PHẦN | ADAPT | Kiểm stale answer, cancel và retry theo adapter. · MEDIUM |
| OC-184 · Secure staged publication cho file credential | MỘT PHẦN | ADAPT | Kiểm lỗi ACL/write giữa chừng và cleanup file token. · MEDIUM |
| OC-229 · Path containment và đường dẫn khác ổ Windows | MỘT PHẦN | ADAPT | Giữ canonical guard và kiểm reparse, drive và UNC trên native Windows. · MEDIUM |
| OC-034 · E2E Electron trong Actions | MỘT PHẦN | ADAPT | Đưa golden acceptance đúng WebView2/Windows vào quy trình release. · MEDIUM |
| OC-035 · Site docs được kiểm tra qua CI | MỘT PHẦN | DEFER | Giữ docs/spec CI và bổ sung site pipeline khi product cần publication. · MEDIUM |
| OC-185 · Chọn test theo change và fan-out Vitest shards | MỘT PHẦN | DEFER | Đo bước CI tốn thời gian trước khi thêm planner. · MEDIUM |
| OC-187 · Golden journey kiểm worktree qua UI và terminal | MỘT PHẦN | ADAPT | Bổ sung đúng invariant vào release workflow đang có. · MEDIUM |
| OC-188 · Windows packaged smoke kiểm PTY native | MỘT PHẦN | ADAPT | Chốt native PTY smoke trên artifact Windows phát hành. · MEDIUM |
| OC-189 · Windows WSL E2E có kiểm test thực sự tham gia | MỘT PHẦN | ADAPT | Đưa guest fixture opt-in vào Windows acceptance nếu thường dùng WSL. · MEDIUM |
| OC-191 · Native Rust CI trên nhiều hệ | MỘT PHẦN | DEFER | Windows-first ưu tiên native acceptance của platform đích. · MEDIUM |
| OC-193 · Automated performance contracts đa hệ | MỘT PHẦN | ADAPT | Dùng baseline có manifest trước khi mở rộng runner. · MEDIUM |
| OC-194 · Native terminal daemon handover integration test | MỘT PHẦN | INVESTIGATE | Định nghĩa contract live local terminal qua app restart nếu cần. · MEDIUM |
| OC-195 · Test auth desktop khi registry thay đổi trên disk | MỘT PHẦN | DEFER | Giữ test revoke và scope hiện tại cho Team. · MEDIUM |
| OC-196 · Kiểm thử tích hợp native Windows cho ConPTY và binary named pipe | MỘT PHẦN | ADAPT | Dùng smoke ConPTY đúng architecture Termplex. · MEDIUM |
| OC-198 · Virtualize native chat transcript theo viewport | MỘT PHẦN | INVESTIGATE | Đo DOM/memory dài với fixture transcript hiện có. · MEDIUM |
| OC-199 · Virtualize các section trong combined diff | MỘT PHẦN | INVESTIGATE | Đo trải nghiệm large diff và yêu cầu multi-file trước. · MEDIUM |
| OC-201 · Rust daemon fence bằng PTY incarnation khi hủy | MỘT PHẦN | INVESTIGATE | Kiểm stale kill vs replacement PTY theo lifecycle hiện có. · MEDIUM |
| OC-250 · Chia sẻ một stdio MCP process | MỘT PHẦN | DEFER | Giữ Team scopes; chỉ thêm process pool khi có nhu cầu external MCP với isolation/identity. · MEDIUM |
| OC-037 · Release cắt và đóng gói đa nền tảng | MỘT PHẦN | DEFER | Giữ Windows-first gate và inventory của một artifact. · MEDIUM |
| OC-038 · Windows SignPath release policy | THIẾU | DEFER | Giữ minh bạch unsigned và kiểm SHA-256, installer smoke; ký thuộc mốc release sau. · MEDIUM |
| OC-166 · Thông báo lỗi update agent CLI | THIẾU | ADAPT | Bổ sung hướng chẩn đoán phiên bản tương thích trước khi tự quản lý update CLI. · MEDIUM |
| OC-203 · Windows installer NSIS x64 và ARM64 | MỘT PHẦN | DEFER | Hoàn thành acceptance artifact x64 theo scope. · MEDIUM |
| OC-204 · SignPath ký inner executables và NSIS installer Windows | THIẾU | DEFER | Giữ release gate M22 gồm nguồn build, hash, smoke và hướng dẫn SmartScreen. · MEDIUM |
| OC-205 · Diễn tập signing và silent install Windows không phát hành | THIẾU | DEFER | Giữ release gate M22 gồm nguồn build, hash, smoke và hướng dẫn SmartScreen. · MEDIUM |
| OC-206 · Tạo blockmap và update SHA512 sau khi ký | THIẾU | DEFER | Giữ release gate M22 gồm nguồn build, hash, smoke và hướng dẫn SmartScreen. · MEDIUM |
| OC-207 · Updater Windows giữ Authenticode publisher verification | THIẾU | DEFER | Giữ release gate M22 gồm nguồn build, hash, smoke và hướng dẫn SmartScreen. · MEDIUM |
| OC-039 · Renderer shutdown checkpoint trước reload | MỘT PHẦN | ADAPT | Kiểm draft preservation, hung reload và PTY reattach; mở rộng flush dựa trên lỗi ghi nhận. · MEDIUM |
| OC-209 · Crash reports lưu local với payload sanitize và kiểm gửi lặp | MỘT PHẦN | INVESTIGATE | Chỉ mở submission flow khi có rõ opt-in và data classes. · MEDIUM |
| OC-210 · Event-loop stall probe và subprocess churn diagnostics | MỘT PHẦN | ADAPT | Định nghĩa tín hiệu latency cần production trước khi thêm probes. · MEDIUM |
| OC-211 · Trace sink có rotation, bounded queue và drop markers | MỘT PHẦN | INVESTIGATE | Kiểm giới hạn log churn và observable loss trên release build. · MEDIUM |
| OC-040 · Automation run history và cancel | MỘT PHẦN | ADAPT | Nếu có generic scheduler, tái dùng receipt shape và kiểm cancel giữa các bước. · MEDIUM |
| OC-041 · Bot Look around | THIẾU | DEFER | Nêu use case và cost trước background agent runs. · MEDIUM |
| OC-042 · Bot access gate và yêu cầu cấp quyền | THIẾU | DEFER | Chỉ xây grant khi có bot entity và pairing. · MEDIUM |
| OC-043 · Bot automation wiring với hàng đợi và timers | MỘT PHẦN | ADAPT | Tách Bot entity khỏi session queue trước khi port. · MEDIUM |
| OC-044 · Bot groups và group home | THIẾU | DEFER | Tách collaboration scope khỏi bot identity. · MEDIUM |
| OC-045 · Bot import plan trước khi áp dụng | THIẾU | DEFER | Bot import chỉ sau schema/ownership ổn định. · MEDIUM |
| OC-046 · Bot items và trạng thái cần người | MỘT PHẦN | DEFER | Kiểm reuse thẻ needs-you nếu workflow bot có thật. · MEDIUM |
| OC-047 · Bot registry và lưu config trên host | THIẾU | DEFER | Xác định bot identity trước configuration store. · MEDIUM |
| OC-048 · Bot share preview và create | THIẾU | DEFER | Yêu cầu review provenance khi có sharing. · MEDIUM |
| OC-049 · Bot take-over | THIẾU | DEFER | Ưu tiên handoff đang dùng trước bot takeover. · MEDIUM |
| OC-050 · Bot templates | THIẾU | DEFER | Dùng project/session defaults cho nhu cầu hiện tại. · MEDIUM |
| OC-051 · Bot định danh và Home chat | THIẾU | DEFER | Đặt use case khác workflow session trước Bot Home. · MEDIUM |
| OC-053 · Import bot từ thư mục hoặc nguồn được nhận diện | THIẾU | DEFER | Không mở import ngoài schema hỗ trợ. · MEDIUM |
| OC-054 · Scheduled automations trên runtime | MỘT PHẦN | ADAPT | Mở rộng primitives theo một use case có thể đo. · MEDIUM |
| OC-055 · Webhook host ledger, reconcile và recovery | THIẾU | ADAPT | Chỉ thêm webhook có replay/idempotency bảo thủ. · MEDIUM |
| OC-056 · Webhook trigger và quản lý key | THIẾU | ADAPT | Nếu webhook cần, scope signed token và revoke theo event input. · MEDIUM |
| OC-145 · Automations page | MỘT PHẦN | DEFER | Chỉ thêm page khi có nhiều automation có thể quản cùng nơi. · MEDIUM |
| OC-161 · Flows chia sẻ bot, template và giao task | THIẾU | DEFER | Giữ team/session trực tiếp, chỉ thêm bot identity khi cần durable sharing và ACL riêng. · MEDIUM |
| OC-251 · Bot opt-in dùng host MCP | THIẾU | DEFER | Cần bot identity và scopes trước host grants. · MEDIUM |
| OC-252 · Parser lịch cron và RRULE | THIẾU | DEFER | Chọn lịch tối thiểu nếu có automation use case. · MEDIUM |
| OC-253 · Precheck lịch automation với giới hạn thời gian | MỘT PHẦN | ADAPT | Chuẩn hóa precheck outcome nếu mở scheduler policy. · MEDIUM |
| OC-254 · Reuse chat cho các lượt automation | MỘT PHẦN | ADAPT | Giữ chat ownership và idempotency nếu reusing. · MEDIUM |
| OC-057 · Bot GitHub connector | THIẾU | DEFER | Bắt đầu PR read-only nếu delivery là nhu cầu. · MEDIUM |
| OC-058 · Bot Linear connector | THIẾU | DEFER | Đánh giá Linear scope nếu task source được ưu tiên. · MEDIUM |
| OC-059 · Bot Slack connector | THIẾU | DEFER | Xác định channels và permission scopes trước. · MEDIUM |
| OC-060 · Composio connector và trigger | THIẾU | DEFER | Đánh giá third-party auth và replay contract trước. · MEDIUM |
| OC-061 · Google app trigger trên bot host | THIẾU | DEFER | Chỉ thêm trigger có workload thật và account scope rõ. · MEDIUM |
| OC-062 · Native GitHub Projects view | THIẾU | DEFER | Ưu tiên read-only work items nếu cần. · MEDIUM |
| OC-063 · Native GitHub issues và PR | THIẾU | ADAPT | Chọn integration delivery nhỏ như PR/check read-only đầu tiên. · MEDIUM |
| OC-064 · Native GitLab MR, issues và CI | THIẾU | DEFER | Chọn provider theo nhu cầu thực. · MEDIUM |
| OC-065 · Native Jira drawer | THIẾU | DEFER | Giữ ticket references lightweight tới khi có integration. · MEDIUM |
| OC-066 · Native Linear items | THIẾU | DEFER | Chọn read-only trước write scope. · MEDIUM |
| OC-067 · Orca Cloud connector poll từ host | THIẾU | DEFER | Chỉ xây polling nếu có external dispatch substrate. · MEDIUM |
| OC-144 · Tasks page | MỘT PHẦN | DEFER | Tách task agent nội bộ và task tracker external. · MEDIUM |
| OC-158 · Prompt browser xác thực và cài extension | THIẾU | DEFER | Chỉ xem browser scope khi có workflow browser cụ thể. · MEDIUM |
| OC-218 · Linear issues gắn workspace | THIẾU | ADAPT | Tái dùng ticket extraction và open-in shortcut nếu cần. · MEDIUM |
| OC-255 · Azure DevOps lookup PR theo branch | THIẾU | DEFER | Chọn provider dựa vào user workflow. · MEDIUM |
| OC-256 · Bitbucket Cloud credential và hosted review | THIẾU | DEFER | Chỉ hỗ trợ hosted connector theo nhu cầu. · MEDIUM |
| OC-257 · Catalog MCP của bot cho Vercel, Sentry và Notion | THIẾU | DEFER | Xác định trust metadata trước catalog. · MEDIUM |
| OC-258 · Gitea lookup PR theo branch | THIẾU | DEFER | Giữ VCS support qua CLI hiện tại. · MEDIUM |
| OC-259 · MCP servers theo execution host | MỘT PHẦN | ADAPT | Giữ scope core và làm rõ secrets trước registry. · MEDIUM |
| OC-260 · MCP sign-in theo host | THIẾU | DEFER | Định nghĩa provider and server scopes trước auth. · MEDIUM |
| OC-261 · Migrate MCP config agent kèm backup | THIẾU | DEFER | Nếu triển khai migrate, chọn copy mặc định và test rollback. · MEDIUM |
| OC-313 · Board GitHub Projects drag-drop | THIẾU | DEFER | Xem read-only projects nếu có use case quan trọng. · MEDIUM |
| OC-068 · Plugin auto-update giới hạn scope | THIẾU | DEFER | Phụ thuộc quyết định thêm extension host. · MEDIUM |
| OC-069 · Plugin consent fingerprint và enable/disable | THIẾU | DEFER | Yêu cầu consent trước extension installation. · MEDIUM |
| OC-070 · Plugin discovery nhiều nguồn | THIẾU | DEFER | Giữ compile-time surface khi chưa cần extensibility. · MEDIUM |
| OC-072 · Plugin install và rollback | THIẾU | DEFER | Định nghĩa restore contract trước package manager. · MEDIUM |
| OC-073 · Plugin manifest có schema và host parsing | THIẾU | DEFER | Chọn minimal schema khi có use case extension. · MEDIUM |
| OC-074 · Plugin marketplace catalog service | THIẾU | DEFER | Không thêm marketplace trước nhu cầu operator. · MEDIUM |
| OC-076 · Plugin theme, editor, language và panel contributions | THIẾU | DEFER | Tránh API extension trước stabilizing browser/editor surfaces. · MEDIUM |
| OC-077 · Plugin từ local/Git/catalog | THIẾU | DEFER | Chỉ có thể sau trust/provenance contract. · MEDIUM |
| OC-150 · Plugins page | THIẾU | DEFER | Chờ extension contracts và permission rõ trước khi mở ecosystem. · MEDIUM |
| OC-168 · App theme và icon theme từ plugin | THIẾU | DEFER | Giữ theme tokens áp dụng xuyên cửa sổ; cân nhắc provider chỉ khi có plugin contract ổn định. · MEDIUM |
| OC-262 · CLI scaffold và kiểm panel plugin | THIẾU | DEFER | Chỉ thêm dev tools khi có extension schema. · MEDIUM |
| OC-263 · Chia sẻ skill package có review | THIẾU | DEFER | Tách local install và external publish authorization. · MEDIUM |
| OC-264 · Contribute MCP servers từ plugin | THIẾU | DEFER | Định nghĩa MCP lifecycle trước plugin contribution. · MEDIUM |
| OC-080 · Docs searchable từ app site | MỘT PHẦN | DEFER | Chỉ dựng site khi tài liệu cần audience ngoài repo. · MEDIUM |
| OC-081 · Sitemap công khai sinh từ docs source | THIẾU | REJECT | Không cần sitemap cho docs nội bộ chưa xuất bản. · MEDIUM |

## Bảng ưu tiên

| Roadmap / OC-ID | Proposed feature | User value / technical value | Effort | Dependencies | Risk | Recommendation |
|---|---|---|---|---|---|---|
| R01 / OC-090, OC-094, OC-095, OC-098, OC-099, OC-308 | Phục hồi local create qua ranh giới Git/SQLite | DB insert abort đã được tái hiện để lại checkout không có session/worktree row. / Chốt invariant và fault test trước; thêm creation intent/reconcile hoặc compensation có ownership proof. Giữ checkout khi có dữ liệu mới/identity mơ hồ, trả recovery action rõ. | M; giả định giữ API create và không daemon mới; confidence MEDIUM. | Không có dependency tính năng mới; dùng archived probe làm regression trong task triển khai riêng. | Cleanup nhầm file là rủi ro chính; ưu tiên giữ dữ liệu và cảnh báo. | P0 |
| R02 / OC-112, OC-113, OC-188, OC-190, OC-196, OC-221 | Windows recovery qualification cho app/process/PTY | Đã có unit/integration/E2E tools nhưng chưa có fresh packaged crash drill chứng minh owner/descendant/recovery ở pin. / Dùng harness có sẵn, thêm golden journeys và fault boundary; định nghĩa attach/detach/terminate/reconcile identity trước khi quyết định daemon riêng. | L; giả định thêm deterministic probes trên harness hiện có, không viết supervisor mới; confidence MEDIUM. | R01 cho lỗi create trong journey; không cần provider live để kiểm phần deterministic. | Native flakes/hardware variance; không khóa CI vào thời gian quá chặt. | P0 |
| R03 / OC-139, OC-230, OC-273, OC-274, OC-275, OC-278, OC-279, OC-315 | Công khai capability permission theo provider và mode | Native card, TUI inference và terminal-only không có cùng khả năng Allow/Deny; generic UI dễ hứa quá capability. / Bảng capability ở adapter contract, state stale/cancel/terminal-only rõ, render action theo contract hiện có; kiểm CSP/capabilities trong packaged boundary như hardening task. | M; không thêm provider thứ ba; confidence MEDIUM. | R02 identity/restart semantics. | Provider version drift; fixture gắn CLI protocol version. | P1 |
| R04 / OC-015, OC-016, OC-298, OC-300, OC-301 | Vòng inline diff review → feedback → agent | Diff/stage/commit đã có nhưng feedback phải tự gõ lại path/dòng vào chat. / Định nghĩa comment/anchor backend trước UI: path/base/content/context, draft/sent/stale, chọn agent và send idempotency. Khi diff đổi, mark stale cho user reattach. | L; local diff only và dùng viewer hiện có; confidence MEDIUM. | R01 data integrity, R03 session target capability. | Sai line mapping gây agent sửa nhầm; conservative stale tốt hơn fuzzy attach im lặng. | P1 |
| R05 / OC-123, OC-124, OC-127, OC-128 | Hai pane cho agent và review, giữ grid theo dõi | Session peeks grid giúp giám sát nhưng không thay mixed-content editor/diff layout; Pane Details chưa có resize như sidebar. / Thêm layout nhỏ cho agent + diff, persistence/focus contract trước khi UI; không xây split tree tùy ý ở bước đầu. | M; chỉ một split cố định; confidence MEDIUM. | R04 review model; R03 actions đúng capability. | Focus/PTY size regressions; giữ layout default đơn giản. | P1 |
| R06 / OC-141, OC-302, OC-303, OC-304 | Attention ít nhiễu và có thể truy vết | NeedsQueue/grid/notification đã có; failure versus unread/working có thể gây hiểu nhầm nếu capability khác nhau. / Chốt canonical predicate và reason code, test transitions/dedupe/focus mute trước khi thêm Activity page. | S; giữ surfaces sẵn có; confidence MEDIUM. | R03 permission lifecycle; R02 crash cases. | Quá nhiều thông báo; ưu tiên opt-in chi tiết. | P1 |
| R07 / OC-019, OC-163, OC-217, OC-320 | Account/usage freshness và chuyển đổi giải thích rõ | Có account/quota/usage; refresh, credential identity và switch live phải phân biệt cached versus authoritative. / Nêu timestamp/source/stale/error theo provider, preview chuyển account khi process còn sống và xác nhận theo session/PTY identity. | M; chỉ sửa freshness đã có; confidence MEDIUM. | R02/R03 identity/capability contracts. | Provider endpoint/protocol drift; live opt-in validation riêng. | P1 |
| R08 / OC-022, OC-023, OC-024, OC-243 | Decision handoff đọc được và không lặp hướng thất bại | Ticket ledger/handoff là nền tảng khác bot MEMORY.md; chưa đo hiệu quả tiếp tục công việc. / Giữ ledger gắn ticket, làm explicit failed-attempt/decision/source links và user-reviewed handoff nhỏ; kiểm provider/account resume semantics. | M; cần user validation trước code; confidence LOW. | R01 persistence; R07 switch identity. | Brief lỗi làm tăng hallucination; cần preview và scope. | P2 |
| R09 / OC-038, OC-204, OC-205, OC-206, OC-207 | Release integrity/signing sau scope M22 | Unsigned/manual release là lựa chọn M22, không defect; chưa có app-owned signed updater. / Hoàn tất manual release rehearsal/hash trước. Khi có chứng thư/authority, ký inner binaries/installer, kiểm publisher/integrity và rollback; updater UI làm sau contract. | L; signing service/credentials chưa có, confidence LOW. | R02 installed golden journey, credentials/signing account là dependency bên ngoài cần user cấp ở task triển khai. | Certificate/SmartScreen/provider cost; chưa cam kết timeline khi authority chưa có. | P2 |
| R10 / OC-299, OC-300, OC-301 | GitHub review context chỉ đọc trước connector platform | Git local đầy đủ phần lớn; app-owned PR/checks/review feedback là gap workflow. / Nếu cần shipping review, thêm read-only PR/check context gắn exact repo/head, rồi gửi selected feedback sang agent; tạo/push/merge là task riêng có consent. | L; read-only GitHub scope, confidence LOW. | R04 anchors/feedback; connector credential/revocation contract riêng, không phụ thuộc signing/updater. | API drift and extra support surface; DEFER until measured need. | P3 |

## R01 · P0 · Phục hồi local create qua ranh giới Git/SQLite

OC-ID: OC-090, OC-094, OC-095, OC-098, OC-099, OC-308.

**Problem:** DB insert abort đã được tái hiện để lại checkout không có session/worktree row.

**Proposed solution:** Chốt invariant và fault test trước; thêm creation intent/reconcile hoặc compensation có ownership proof. Giữ checkout khi có dữ liệu mới/identity mơ hồ, trả recovery action rõ.

**Scope:** Local Git create, retry và startup reconciliation; không thay Git layer và không tự xóa orphan bất định.

**Files/modules likely affected:** sessions/mod.rs; git/worktree.rs; db migrations/queries nếu intent cần; create UI chỉ thêm recovery error sau contract.

**Dependencies:** Không có dependency tính năng mới; dùng archived probe làm regression trong task triển khai riêng.

**Acceptance criteria:** Mỗi fault point có một kết quả rõ: session hợp lệ hoặc residue có identity/recovery; retry không spawn trùng; dữ liệu user tạo sau Git add được giữ.

**Tests:** Insert abort, process kill giữa Git/DB, failed compensation, dirty residue, replaced path/junction, duplicate request, non-Git create.

**Migration:** Nếu intent table mới: migration có backup và đọc schema cũ; không suy xóa mọi checkout chưa có DB.

**Security:** Canonical path + Git ownership + host/repo identity, không force-delete theo tên.

**Risk:** Cleanup nhầm file là rủi ro chính; ưu tiên giữ dữ liệu và cảnh báo.

**Effort/assumptions/confidence:** M; giả định giữ API create và không daemon mới; confidence MEDIUM.

**Current evidence:** [worktrees:create](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/main/ipc/worktrees/create/register-worktree-create-handlers.ts#L45) ↔ `crates/ac-core/src/sessions/mod.rs:790` — `SessionService::create_inner`; TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1` (TEST); [addLockedWorktreePreparation](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/main/git/worktrees/creation/worktree-preparation-add.ts#L52) ↔ `crates/ac-core/src/sessions/mod.rs:608` — `SessionService::create_inner`; TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1` (STATIC).

**Definition of Done:** acceptance ở trên có bằng chứng reproducible; regression tests + full npm run check xanh trên Windows/sandbox; source/types/FakeApi/i18n/docs đồng bộ; không thay đổi ngoài scope, rollback/recovery được kiểm; live/provider/installed gaps được ghi rõ.

## R02 · P0 · Windows recovery qualification cho app/process/PTY

OC-ID: OC-112, OC-113, OC-188, OC-190, OC-196, OC-221.

**Problem:** Đã có unit/integration/E2E tools nhưng chưa có fresh packaged crash drill chứng minh owner/descendant/recovery ở pin.

**Proposed solution:** Dùng harness có sẵn, thêm golden journeys và fault boundary; định nghĩa attach/detach/terminate/reconcile identity trước khi quyết định daemon riêng.

**Scope:** Windows installed app, Claude/Codex fake deterministic, native grandchild và local/remote-tmux detach semantics; không rollout daemon ngay.

**Files/modules likely affected:** agents/process.rs; pty.rs; sessions/runtime_chat; terminal; recovery; tools/e2e-*; CI Windows.

**Dependencies:** R01 cho lỗi create trong journey; không cần provider live để kiểm phần deterministic.

**Acceptance criteria:** Main kill/GUI reload/child crash không làm auto-start trùng, stale approval, cross-session attach; test ghi artifact và kiểm process descendants thật.

**Tests:** PID reuse/create time, grandchild marker, Unicode/PowerShell/CMD, PTY resize/replay/stale ACK, sleep/wake, host reboot/remote disconnect.

**Migration:** Không đổi schema nếu chỉ test/contract; daemon prototype nếu sau này cần phải version IPC và ownership migration riêng.

**Security:** Không chạy test trên repo user; dùng TempDir, marker và graceful cleanup; kill chỉ process có identity proof.

**Risk:** Native flakes/hardware variance; không khóa CI vào thời gian quá chặt.

**Effort/assumptions/confidence:** L; giả định thêm deterministic probes trên harness hiện có, không viết supervisor mới; confidence MEDIUM.

**Current evidence:** [daemonTeardown](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/main/startup/quit/main-process-quit.ts#L59) ↔ `crates/ac-core/src/sessions/hooks/lifecycle.rs:93` — `recover_after_restart_with_boot_marker`; TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1` (STATIC); [freezeForRecovery](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/main/daemon/providers/adapter/daemon-pty-session-spawn.ts#L158) ↔ `crates/ac-core/src/sessions/terminal.rs:2621` — `remote tmux attach`; TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1` (STATIC).

**Definition of Done:** acceptance ở trên có bằng chứng reproducible; regression tests + full npm run check xanh trên Windows/sandbox; source/types/FakeApi/i18n/docs đồng bộ; không thay đổi ngoài scope, rollback/recovery được kiểm; live/provider/installed gaps được ghi rõ.

## R03 · P1 · Công khai capability permission theo provider và mode

OC-ID: OC-139, OC-230, OC-273, OC-274, OC-275, OC-278, OC-279, OC-315.

**Problem:** Native card, TUI inference và terminal-only không có cùng khả năng Allow/Deny; generic UI dễ hứa quá capability.

**Proposed solution:** Bảng capability ở adapter contract, state stale/cancel/terminal-only rõ, render action theo contract hiện có; kiểm CSP/capabilities trong packaged boundary như hardening task.

**Scope:** Hai provider/mode hiện có, không policy DSL hoặc enterprise manager.

**Files/modules likely affected:** agents/mod.rs + provider adapters; runtime_chat/asks.rs; SessionRuntime; permission cards/NeedsQueue; generated bindings/FakeApi; Tauri config nếu boundary test yêu cầu.

**Dependencies:** R02 identity/restart semantics.

**Acceptance criteria:** Unsupported action hiển thị lý do và đường quay terminal; response sau restart/timeout không tác động request mới; không broaden worker quyền.

**Tests:** Concurrent Allow/Deny, duplicate reply, provider abort, stale generation, timeout race, escaping/untrusted repo text, capability/FakeApi parity.

**Migration:** Capabilities additive, regenerate TS, preserve saved modes; CSP thay đổi cần packaged regression.

**Security:** Default deny/least privilege, không tự bật bypass, token scope và request identity giữ nguyên.

**Risk:** Provider version drift; fixture gắn CLI protocol version.

**Effort/assumptions/confidence:** M; không thêm provider thứ ba; confidence MEDIUM.

**Current evidence:** [NativeChatApprovalCard](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/components/native-chat/prompts/NativeChatApprovalCard.tsx#L62) ↔ `ui/src/features/chat/PermissionCard.tsx:205` — `PermissionCard inline action buttons`; TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1` (STATIC); [TerminalWorkerApprovalHolds](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/main/runtime/orchestration/workers/approvals/terminal-worker-approval-holds.ts#L50) ↔ `crates/ac-core/src/team/hooks.rs:225` — `Claude terminal hooks`; TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1` (STATIC).

**Definition of Done:** acceptance ở trên có bằng chứng reproducible; regression tests + full npm run check xanh trên Windows/sandbox; source/types/FakeApi/i18n/docs đồng bộ; không thay đổi ngoài scope, rollback/recovery được kiểm; live/provider/installed gaps được ghi rõ.

## R04 · P1 · Vòng inline diff review → feedback → agent

OC-ID: OC-015, OC-016, OC-298, OC-300, OC-301.

**Problem:** Diff/stage/commit đã có nhưng feedback phải tự gõ lại path/dòng vào chat.

**Proposed solution:** Định nghĩa comment/anchor backend trước UI: path/base/content/context, draft/sent/stale, chọn agent và send idempotency. Khi diff đổi, mark stale cho user reattach.

**Scope:** Local working diff với một session target; hosted PR threads/line attribution và hunk staging hoãn.

**Files/modules likely affected:** model.rs, new focused diff-comment storage/service; git diff; Api/commands/FakeApi/generated bindings; ChangesView/DiffPage/Composer; i18n vi/en.

**Dependencies:** R01 data integrity, R03 session target capability.

**Acceptance criteria:** Note gửi đúng path/range và selected session, restore qua restart, không gửi stale anchor âm thầm, duplicate click không gửi hai lần.

**Tests:** Rename/delete/binary/large diff, inserted lines before anchor, branch/base change, concurrent refresh, storage fail, keyboard focus và screen reader.

**Migration:** Additive table/versioned anchor, old clients không xóa comment mới; draft export/recover.

**Security:** Untrusted diff content escaped, canonical paths, không execute content; outbound prompt preview rõ.

**Risk:** Sai line mapping gây agent sửa nhầm; conservative stale tốt hơn fuzzy attach im lặng.

**Effort/assumptions/confidence:** L; local diff only và dùng viewer hiện có; confidence MEDIUM.

**Current evidence:** [function toDiffCommentLineTarget](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/components/diff-comments/diff-comment-line-range.ts#L44) ↔ `ui/src/features/changes/DiffPage.tsx:18` — `DiffPage`; TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1` (STATIC); [async function writeDiffCommentsToHost](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/store/slices/diff-comments/diff-comment-host-write.ts#L18) ↔ `ui/src/features/changes/ChangesView.tsx:86` — `ChangesView`; TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1` (STATIC).

**Definition of Done:** acceptance ở trên có bằng chứng reproducible; regression tests + full npm run check xanh trên Windows/sandbox; source/types/FakeApi/i18n/docs đồng bộ; không thay đổi ngoài scope, rollback/recovery được kiểm; live/provider/installed gaps được ghi rõ.

## R05 · P1 · Hai pane cho agent và review, giữ grid theo dõi

OC-ID: OC-123, OC-124, OC-127, OC-128.

**Problem:** Session peeks grid giúp giám sát nhưng không thay mixed-content editor/diff layout; Pane Details chưa có resize như sidebar.

**Proposed solution:** Thêm layout nhỏ cho agent + diff, persistence/focus contract trước khi UI; không xây split tree tùy ý ở bước đầu.

**Scope:** Hai pane, resize, reset, keyboard focus và restore; không browser/IDE/rail/kanban/floating.

**Files/modules likely affected:** App/ChatView/DetailsPane/DiffPage; layout state + settings schema nếu cần; bindings/FakeApi; responsive CSS/i18n.

**Dependencies:** R04 review model; R03 actions đúng capability.

**Acceptance criteria:** Mở diff cạnh agent giữ đúng session; resize/reset/restore ổn trên narrow window; stale layout không che composer/approval.

**Tests:** Keyboard/IME, focus restore, hidden terminal resize, settings load race, old persisted layout, narrow/zoom/high DPI.

**Migration:** Versioned optional layout, fallback an toàn về layout cũ.

**Security:** Không tạo browser guest/new content execution surface.

**Risk:** Focus/PTY size regressions; giữ layout default đơn giản.

**Effort/assumptions/confidence:** M; chỉ một split cố định; confidence MEDIUM.

**Current evidence:** [AppWorkspaceShell](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/app-shell/AppWorkspaceShell.tsx#L277) ↔ `ui/src/app/App.tsx:210` — `AppBody TerminalStackScope and DetailsPane`; TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1` (STATIC); [SplitNode](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/components/tab-group/TabGroupSplitNodeTree.tsx#L45) ↔ `ui/src/features/grid/SplitView.tsx:163` — `SplitView`; TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1` (STATIC).

**Definition of Done:** acceptance ở trên có bằng chứng reproducible; regression tests + full npm run check xanh trên Windows/sandbox; source/types/FakeApi/i18n/docs đồng bộ; không thay đổi ngoài scope, rollback/recovery được kiểm; live/provider/installed gaps được ghi rõ.

## R06 · P1 · Attention ít nhiễu và có thể truy vết

OC-ID: OC-141, OC-302, OC-303, OC-304.

**Problem:** NeedsQueue/grid/notification đã có; failure versus unread/working có thể gây hiểu nhầm nếu capability khác nhau.

**Proposed solution:** Chốt canonical predicate và reason code, test transitions/dedupe/focus mute trước khi thêm Activity page.

**Scope:** Needs/failed/completed surfaces hiện có; không feed/social dashboard.

**Files/modules likely affected:** sidebar/status.ts; needs; state/wire; notify.rs; agent event mapping.

**Dependencies:** R03 permission lifecycle; R02 crash cases.

**Acceptance criteria:** Một needs request có một canonical identity/reason; focus/read không làm mất active request; completion không phát do permission transition.

**Tests:** Working→permission→working→done, burst, duplicate/out-of-order, focus/language settings, provider exit.

**Migration:** Không đổi persisted user policy trừ khi thêm reason schema có default.

**Security:** OS toast không rò prompt/secret/path không cần thiết.

**Risk:** Quá nhiều thông báo; ưu tiên opt-in chi tiết.

**Effort/assumptions/confidence:** S; giữ surfaces sẵn có; confidence MEDIUM.

**Current evidence:** [StatusBarAttentionPill](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/components/status-bar/attention/StatusBarAttentionPill.tsx#L65) ↔ `ui/src/features/needs/NeedsQueue.tsx:29` — `NeedsQueue`; TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1` (STATIC); [installMainWindowAgentStatusListeners](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/main/startup/main-window/main-window-agent-status.ts#L16) ↔ `crates/ac-core/src/sessions/terminal.rs:1952` — `terminal status tracking`; TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1` (STATIC).

**Definition of Done:** acceptance ở trên có bằng chứng reproducible; regression tests + full npm run check xanh trên Windows/sandbox; source/types/FakeApi/i18n/docs đồng bộ; không thay đổi ngoài scope, rollback/recovery được kiểm; live/provider/installed gaps được ghi rõ.

## R07 · P1 · Account/usage freshness và chuyển đổi giải thích rõ

OC-ID: OC-019, OC-163, OC-217, OC-320.

**Problem:** Có account/quota/usage; refresh, credential identity và switch live phải phân biệt cached versus authoritative.

**Proposed solution:** Nêu timestamp/source/stale/error theo provider, preview chuyển account khi process còn sống và xác nhận theo session/PTY identity.

**Scope:** Claude/Codex hiện có; không dashboard tài chính hoặc thêm connector.

**Files/modules likely affected:** accounts.rs; agent_switch; usage services; account UI and StatusBar; provider fixtures.

**Dependencies:** R02/R03 identity/capability contracts.

**Acceptance criteria:** Không gán cached quota cho account mới; switch thất bại giữ session/history và lỗi có thể retry; secrets không xuất diagnostics.

**Tests:** Credential rotation/PID live, expiry/rate-limit, concurrent refresh, missing CLI, stale callback và wrong account sentinel.

**Migration:** Cache version nhẹ; không di chuyển credential sang JSON.

**Security:** OS keyring, env allowlist, no token in logs.

**Risk:** Provider endpoint/protocol drift; live opt-in validation riêng.

**Effort/assumptions/confidence:** M; chỉ sửa freshness đã có; confidence MEDIUM.

**Current evidence:** [function createUsageService](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/main/backend/usage-service.ts#L88) ↔ `crates/ac-core/src/usage.rs:21` — `UsageTracker::record`; TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1` (STATIC); [AppRootSurfaces](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/app-shell/AppRootSurfaces.tsx#L218) ↔ `ui/src/features/statusbar/StatusBar.tsx:31` — `StatusBar`; TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1` (STATIC).

**Definition of Done:** acceptance ở trên có bằng chứng reproducible; regression tests + full npm run check xanh trên Windows/sandbox; source/types/FakeApi/i18n/docs đồng bộ; không thay đổi ngoài scope, rollback/recovery được kiểm; live/provider/installed gaps được ghi rõ.

## R08 · P2 · Decision handoff đọc được và không lặp hướng thất bại

OC-ID: OC-022, OC-023, OC-024, OC-243.

**Problem:** Ticket ledger/handoff là nền tảng khác bot MEMORY.md; chưa đo hiệu quả tiếp tục công việc.

**Proposed solution:** Giữ ledger gắn ticket, làm explicit failed-attempt/decision/source links và user-reviewed handoff nhỏ; kiểm provider/account resume semantics.

**Scope:** Mở rộng workflow có sẵn nếu nghiên cứu user xác nhận; không bot soul/run platform.

**Files/modules likely affected:** ledger service/model; agent_switch/handoff; transcript/session index; ledger UI.

**Dependencies:** R01 persistence; R07 switch identity.

**Acceptance criteria:** Brief chỉ dùng record đúng ticket/project/session, hiển thị nguồn và phần bị cắt; resume fail không nhận là success.

**Tests:** Wrong ticket sentinel, concurrent sessions, long context compaction, account/provider switch và undo/edit decision.

**Migration:** Additive optional fields, giữ ledger cũ và export.

**Security:** Không tự publish memory hoặc trộn secret từ session khác.

**Risk:** Brief lỗi làm tăng hallucination; cần preview và scope.

**Effort/assumptions/confidence:** M; cần user validation trước code; confidence LOW.

**Current evidence:** [function runtimeTidyUpRunner](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/main/bots/bot-memory-tidy-up-runtime.ts#L102) ↔ `crates/ac-core/src/ledger/service.rs:157` — `LedgerService`; TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1` (STATIC); [function createBotMemoryHistory](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/main/bots/bot-memory-history.ts#L130) ↔ `crates/ac-core/src/ledger/service.rs:157` — `LedgerService`; TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1` (STATIC).

**Definition of Done:** acceptance ở trên có bằng chứng reproducible; regression tests + full npm run check xanh trên Windows/sandbox; source/types/FakeApi/i18n/docs đồng bộ; không thay đổi ngoài scope, rollback/recovery được kiểm; live/provider/installed gaps được ghi rõ.

## R09 · P2 · Release integrity/signing sau scope M22

OC-ID: OC-038, OC-204, OC-205, OC-206, OC-207.

**Problem:** Unsigned/manual release là lựa chọn M22, không defect; chưa có app-owned signed updater.

**Proposed solution:** Hoàn tất manual release rehearsal/hash trước. Khi có chứng thư/authority, ký inner binaries/installer, kiểm publisher/integrity và rollback; updater UI làm sau contract.

**Scope:** Windows x64 trước; chưa đa OS/ARM64 hoặc self-updater ở P0.

**Files/modules likely affected:** CI release workflow; tauri bundle; release scripts/docs; updater only in later approved implementation.

**Dependencies:** R02 installed golden journey, credentials/signing account là dependency bên ngoài cần user cấp ở task triển khai.

**Acceptance criteria:** Artifact liên kết source commit, hash độc lập; signature/publisher verified nếu ký; interrupted upgrade giữ dữ liệu và rollback rõ.

**Tests:** Clean VM install/upgrade/uninstall, tampered bytes/publisher mismatch, locked file/disk full và interrupted apply.

**Migration:** Giữ user data dir/schema compatibility; installer không xóa data khi uninstall mặc định.

**Security:** Secrets CI protected, least privilege, provenance; không tải/chạy binary unsigned tự động.

**Risk:** Certificate/SmartScreen/provider cost; chưa cam kết timeline khi authority chưa có.

**Effort/assumptions/confidence:** L; signing service/credentials chưa có, confidence LOW.

**Current evidence:** [Gate SignPath artifact requests](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/.github/workflows/release-cut.yml#L1202) ↔ `docs/plans/M22-first-release.md:22` — `M22 excludes code signing and auto-update`; TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1` (STATIC); [sign-and-publish-windows](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/.github/workflows/release-cut.yml#L2170) ↔ `docs/plans/M22-first-release.md:22` — `First release scope`; TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1` (STATIC).

**Definition of Done:** acceptance ở trên có bằng chứng reproducible; regression tests + full npm run check xanh trên Windows/sandbox; source/types/FakeApi/i18n/docs đồng bộ; không thay đổi ngoài scope, rollback/recovery được kiểm; live/provider/installed gaps được ghi rõ.

## R10 · P3 · GitHub review context chỉ đọc trước connector platform

OC-ID: OC-299, OC-300, OC-301.

**Problem:** Git local đầy đủ phần lớn; app-owned PR/checks/review feedback là gap workflow.

**Proposed solution:** Nếu cần shipping review, thêm read-only PR/check context gắn exact repo/head, rồi gửi selected feedback sang agent; tạo/push/merge là task riêng có consent.

**Scope:** GitHub trước; không Slack/Linear/Composio/plugin marketplace/cloud bot.

**Files/modules likely affected:** New narrow integration service + credential handling; Git/review DTOs; Api/FakeApi; Changes UI.

**Dependencies:** R04 anchors/feedback; connector credential/revocation contract riêng, không phụ thuộc signing/updater.

**Acceptance criteria:** Hiện đúng PR/head/check timestamp, stale thread tách khỏi current diff, revoke hoạt động; không write ngoài scope.

**Tests:** Fork/rename/outdated thread, token scopes/expiry, pagination/rate-limit, malicious URLs, retry/idempotency.

**Migration:** Optional connector records; no token in project metadata.

**Security:** Minimum OAuth/PAT scopes, explicit network consent, do not trust repo-provided commands.

**Risk:** API drift and extra support surface; DEFER until measured need.

**Effort/assumptions/confidence:** L; read-only GitHub scope, confidence LOW.

**Current evidence:** [getPRReviewCommentLineNumbersFromPatch](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/main/github/pull-requests/files/pr-review-comment-lines.ts#L3) ↔ `ui/src/features/changes/diff.ts:4` — `diff parser`; TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1` (STATIC); [getPRInlineCommentPlacement](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/shared/github/comments/pr-inline-comment-placement.ts#L10) ↔ `ui/src/features/changes/DiffPage.tsx:18` — `DiffPage`; TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1` (STATIC).

**Definition of Done:** acceptance ở trên có bằng chứng reproducible; regression tests + full npm run check xanh trên Windows/sandbox; source/types/FakeApi/i18n/docs đồng bộ; không thay đổi ngoài scope, rollback/recovery được kiểm; live/provider/installed gaps được ghi rõ.

## Dependency graph

~~~mermaid
flowchart LR
 R01["R01 Git/DB recovery"] --> R02["R02 Windows qualification"]
 R02 --> R03["R03 capability/approval contract"]
 R01 --> R04["R04 anchored feedback backend"]
 R03 --> R04
 R04 --> R05["R05 two-pane UI"]
 R03 --> R06["R06 low-noise attention"]
 R02 --> R07["R07 account freshness"]
 R07 --> R08["R08 decision handoff"]
 R02 --> R09["R09 release integrity"]
 R04 --> R10["R10 GitHub read-only"]
 R01 --> R08
 R02 --> R06
 R03 --> R05
 R03 --> R07
~~~

P0 chỉ chứa lỗi/invariant data safety đã có evidence hoặc qualification để chứng minh boundary này. P1 cải thiện coding/review bằng primitives có sẵn. P2/P3 đều có discovery gate; không bắt đầu vì đếm được nhiều gap ở đối thủ.

## Top opportunities

Mười mục R01–R10 là danh sách cơ hội ưu tiên, đã có OC/permalink/current state/outcome/difficulty/priority/confidence ở từng item. R08–R10 cần xác minh nhu cầu/authority trước implementation. Khác biệt đáng kiểm là Windows recovery dễ hiểu, permission có capability rõ, decision memory đúng scope và ít nhiễu; chưa có phép đo chứng minh Termplex vượt Orca.
