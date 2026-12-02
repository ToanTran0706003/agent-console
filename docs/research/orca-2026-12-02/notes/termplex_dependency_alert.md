# Termplex · Dependabot alert #2

**Kết luận tại pin `6343fa613ba896f1443e2416b857a119e5cc92f1`.** GitHub báo đúng phiên bản dependency nằm trong dải cảnh báo. **STATIC · Không áp dụng cho bản desktop Windows x64 tại pin này.** Advisory của maintainer loại trừ Windows. Graph Cargo của target Windows cũng không bật tính năng mã hóa private cookie mà advisory đề cập. Phạm vi kết luận là dependency trong binary Termplex. Các chương trình bên thứ ba chạy qua WSL, Docker hay SSH có dependency riêng. [Advisory của maintainer](https://github.com/rwf2/cookie-rs/security/advisories/GHSA-8wcq-xq25-7fhm) · [Lệnh chạy trên host](https://github.com/ToanTran0706003/agent-console/blob/6343fa613ba896f1443e2416b857a119e5cc92f1/crates/ac-core/src/hosts/exec.rs#L90-L100) · [Windows NSIS](https://github.com/ToanTran0706003/agent-console/blob/6343fa613ba896f1443e2416b857a119e5cc92f1/src-tauri/tauri.conf.json#L27-L39).

- **VERIFIED · Alert API.** Alert #2 trạng thái `open`, tạo `2026-12-02T00:13:00Z`, scope `runtime`, severity `medium`, manifest `Cargo.lock`. GHSA-8wcq-xq25-7fhm / CVE-2026-140014 liệt kê dải liên quan `>= 0.14.0, < 0.18.3`, bản vá `0.18.3`. Termplex pin `0.18.2`. Điều kiện chính theo maintainer là Unix-like `fork()` không thực hiện `exec()`, sau đó các tiến trình kết quả dùng đường mã hóa private cookie với cùng key trên luồng đã fork. [Dependabot #2](https://github.com/ToanTran0706003/agent-console/security/dependabot/2) · [GitHub Advisory Database](https://github.com/advisories/GHSA-8wcq-xq25-7fhm) · [Lockfile](https://github.com/ToanTran0706003/agent-console/blob/6343fa613ba896f1443e2416b857a119e5cc92f1/Cargo.lock#L593-L601).
- **VERIFIED · STATIC · Cargo features.** Dependency ngược trực tiếp là `tauri 2.12.6`, `tauri-runtime 2.12.3` và `wry 0.57.2`. `cargo tree` hiện cạnh feature `default`. `cargo metadata` cho `resolve.nodes[].features = []` đối với `cookie 0.18.2`. Trong crate đã phát hành, `Cargo.toml:39–55` khai báo `private` và meta-feature `secure`. `src/secure/mod.rs:23–24` chỉ biên dịch và export private jar khi bật `private`. [Tauri manifest](https://github.com/ToanTran0706003/agent-console/blob/6343fa613ba896f1443e2416b857a119e5cc92f1/src-tauri/Cargo.toml#L9-L15) · [Mã nguồn gói cookie 0.18.2](https://static.crates.io/crates/cookie/cookie-0.18.2.crate).
- **VERIFIED · STATIC · Đường gọi.** Tìm trong mã app ở pin không thấy gọi `CookieJar`, `PrivateJar`, `set_cookie` hay `document.cookie`. Trong nguồn dependency đã resolve, `tauri::Webview::set_cookie` chuyển `Cookie` tới dispatcher. Nhánh `WebviewMessage::SetCookie` của `tauri-runtime-wry` chuyển tiếp đến Wry. Trên Windows, `wry/src/webview2/mod.rs:1846–1853` gọi `ICoreWebView2CookieManager::AddOrUpdateCookie`. Đây là đường API quản lý cookie của WebView2. [Tauri WebView](https://github.com/tauri-apps/tauri/blob/4acdc0a2230ced11567a90962b07eedfa53dc3d2/crates/tauri/src/webview/mod.rs#L2451-L2462) · [Runtime dispatcher](https://github.com/tauri-apps/tauri/blob/4acdc0a2230ced11567a90962b07eedfa53dc3d2/crates/tauri-runtime-wry/src/lib.rs#L3814-L3827) · [Mã nguồn gói Wry 0.57.2](https://static.crates.io/crates/wry/wry-0.57.2.crate).

## Kiểm tra lại

Chạy PowerShell từ root checkout ở pin, với Cargo cache đã có dependency. `gh api` cần quyền đọc alert của repository. `git grep` trả mã 1 khi không có match. Các phép kiểm tra trên là đọc tĩnh, chưa chạy binary.

```powershell
$pin = '6343fa613ba896f1443e2416b857a119e5cc92f1'
git rev-parse HEAD
git diff --quiet $pin -- Cargo.lock Cargo.toml src-tauri/Cargo.toml
gh api repos/ToanTran0706003/agent-console/dependabot/alerts/2 --jq '{number,state,created_at, dependency: {package: .dependency.package.name, scope: .dependency.scope, manifest: .dependency.manifest_path}, advisory: {ghsa: .security_advisory.ghsa_id, severity: .security_advisory.severity, range: .security_vulnerability.vulnerable_version_range, patch: .security_vulnerability.first_patched_version.identifier}}'
git grep -n -E '^(name = "cookie"|\s*"cookie",)' $pin -- Cargo.lock
cargo tree --locked --offline --target x86_64-pc-windows-msvc -e normal,features -i cookie@0.18.2 -p agent-console
$m = cargo metadata --locked --offline --filter-platform x86_64-pc-windows-msvc --format-version 1 | ConvertFrom-Json
$c = $m.packages | Where-Object { $_.name -eq 'cookie' -and $_.version -eq '0.18.2' }
$n = $m.resolve.nodes | Where-Object { $_.id -eq $c.id }
ConvertTo-Json -InputObject @($n.features) -Compress
git grep -inE '^ *"(cookie|cookies|set_cookie|delete_cookie)|\bcookies_for_url\b|\bset_cookie\b|document\.cookie|\.private(_mut)?\(|\bCookieJar\b|\bPrivateJar\b|\badd_private\b|\bfork\(' $pin -- src-tauri crates ui/src ':!*.lock'
foreach ($spec in @('cookie|Cargo.toml','cookie|src/secure/mod.rs','tauri|src/webview/mod.rs','tauri-runtime-wry|src/lib.rs','wry|src/webview2/mod.rs')) {
    $name, $part = $spec.Split('|', 2)
    $dep = $m.packages | Where-Object { $_.name -eq $name }
    $source = Join-Path (Split-Path -Parent $dep.manifest_path) $part
    Get-Content -LiteralPath $source | Select-String -Pattern 'private|^secure|fn set_cookie|\.set_cookie\(|AddOrUpdateCookie'
}
```
