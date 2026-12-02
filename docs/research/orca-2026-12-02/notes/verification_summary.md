# Kết quả kiểm chứng — 2026-12-02

Source pin Termplex: `6343fa613ba896f1443e2416b857a119e5cc92f1`. Windows NT10.0.26200, Git2.54.0, Node26.3.0/npm11.16.0, Rust/cargo1.96.1; disposable sandbox clone, `AC_LIVE=0`.

- Full command `npm run check`: **exit0**, fmt check + clippy `--workspace --all-targets -- -D warnings` + Rust workspace tests + TypeScript + Vitest. Rust 81 result blocks tổng 2.610 pass, 0 fail, 33 ignored (không phải 81 suite nghiệp vụ độc lập); Vitest341 files,4.076 tests pass.
- Lượt đầu full check exit101: bốn `ops_backup_scope` tests không tìm được `sh`. Thêm Git\bin vào PATH trong sandbox, không đổi source. Rerun riêng bốn test exit0, sau đó full check exit0. TMP/TEMP/TMPDIR trỏ folder fixture ngoài Git checkout.
- Các lượt kiểm core trước đó: lib1.746 pass/2ignored; 295 integration test duy nhất pass. Một lỗi fixture Git do đặt TEMP trong checkout được xác định và sửa môi trường, không coi là lỗi sản phẩm. Không cộng các lượt rerun vào số full check.
- Fault injection riêng: BEFORE INSERT trigger ép lỗi SQLite khi create local session. Trước1/sau2 Git worktrees; DB sessions0/worktrees0. Lỗi trả về `database: research fixture forced insert failure`. Chỉ chứng minh worktree thừa trong điều kiện này; không chứng minh mất dữ liệu hay mọi create đều lỗi. Probe tự viết được lưu ở [mã thử](../data/termplex_inventory_fault_probe.rs).
- HTML được kiểm offline/viewport/keyboard; kết quả cụ thể nằm trong README gói sau build cuối.

Không chạy Orca install/build/test/runtime. Không chạy real provider CLI (các live test ignored), installed NSIS smoke, native WinRT toast, remote host thật, PostgreSQL live hoặc benchmark hiệu năng mới. Test harness không thay được các kiểm tra này. Log thô giữ trong archive local; bản công bố ghi kết quả và cách tái lập, không chép log có đường dẫn máy.

Original checkout integrity: raw porcelain ở đầu và cuối đều rỗng;data/termplex_inventory_git_status_start.txt vàdata/termplex_status_after.txt là hai captures rỗng. data/termplex_inventory_git_status_end.txt là metadata summary,không phải raw capture.
