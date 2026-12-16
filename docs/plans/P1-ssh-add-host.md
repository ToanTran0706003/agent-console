# P1 — Add an SSH machine by address and key file

Security review required. Source baseline at fc6d2a8d.

**Goal** — From Settings → Hosts, check direct machines and simple aliases before saving them. Mark configured routes that skip checks as unverified. Reuse the same identity and trust for later terminals, agents, git, probes and forwards. Keep the config alias choice.

## Lead decisions · D1–D4 approved for v1

1. **D1 · Windows OpenSSH.** Use the standard Windows ssh-agent service. For an unloaded encrypted key open a separate visible OpenSSH console. Only OpenSSH receives the passphrase. Remember leaves the key in that agent. Otherwise remove the identity loaded by Termplex at session end. All subsequent connections use BatchMode. A private agent is outside v1.
2. **D2 · No credential storage or new dependencies.** No SSH use of keyring or Credential Manager. The declared windows-sys features include Win32_Security but omit Win32_Security_Authorization (`crates/ac-core/Cargo.toml:39`). Plan the copyable manual ACL instructions below. Only substitute single-file handle-based repair if existing direct features demonstrably support it without dependency changes.
3. **D3 · Aliases and trust.** Keep existing aliases unchanged. Check resolvable simple aliases. Add ProxyJump, ProxyCommand, HostKeyAlias or Match routes by alias without pre-check, visibly “Not checked”. Retire the unchecked add IPC after migration. Accept ED25519, ECDSA and RSA with SHA-2. Show type and SHA256 fingerprint.
4. **D4 · Integration.** Disable VS Code for direct hosts with an explanation. Store the app-owned known_hosts under Core.data_dir (`lib.rs:115,341`). No internal feature flag. Revised estimates: T01 L, T02 L, T03 L, T04 L, T05 M. T04 grows for the agent and configured-route flows. Shared-agent cleanup replaces provider packaging in T02.

## Global Constraints

- Product paths below use C = `crates/ac-core/src`, U = `ui/src`, T = `src-tauri/src`. Keep Core independent of Tauri. Export Rust DTOs via ts-rs, regenerate bindings, never hand-edit. Use Api, TauriApi and FakeApi together. Translate through t() in both languages.
- No shell interpolation of endpoint, path or secret. No private-key import, copy, preview, sync or deletion. No raw diagnostics, command lines, credentials or sensitive paths in logs, analytics, test snapshots or error text. No writes to user SSH config or user known_hosts. Isolate all tests in temporary directories with injected fakes. Never touch a real agent, credential store, key, ACL or host.
- Preserve S-VM-7 through S-VM-13 (`docs/product/SPEC.md:317–323`) except approved amendments. Checking does not set a work folder, install tools, sign in, create sessions or replace subsequent preflight. No bulk import, trust reset, remote key installation, password-only login or new terminal implementation.
- Every task starts with failing assertions for the reason given. Verification after each task includes the focused suites, binding export where relevant and the repository full check before its proposed commit.

## Review Focus

Try changing the pinned key, replacing the selected file, cancelling a visible console, racing two saves and ending two sessions sharing a key. Never remove a preloaded key. Prove that a configured route cannot be used to bypass checks for a direct or simple host.

## P1-T01 · Persist and route a checked machine · L

Checked hosts set `hosts.ssh_requires_endpoint` to 1 in migration 0033 (INTEGER NOT NULL DEFAULT 0). Missing or inconsistent metadata requires rechecking. Legacy aliases retain 0.

**Files** — C/`model.rs`, `db/mod.rs`, new `db/migrations/0033_ssh_endpoints.sql`, `hosts/{mod,exec}.rs`, new `hosts/endpoint.rs`, `lib.rs`, `open.rs`, `crates/ac-core/tests/{hosts,open_editor}.rs`. Update Host literals only as required in C/`git/worktree.rs`, `hosts/{conversation,gate,health,ports,preflight,reboot,sshkey,watchdog}.rs`, `monitor/service.rs`, `ops/provision.rs`, `sessions/terminal.rs`. Verify migration number still follows `db/mod.rs:178`.

**Interfaces** — Keep HostKind::Ssh. Add internal `Host.ssh_endpoint: Option<SshEndpoint>` (serde and TS skip, default None). `SshEndpoint { address: String, port: u16, user: String, key_path: Option<PathBuf>, known_hosts: PathBuf }`. Only first four values persist. New `ssh_endpoints(host_id TEXT PRIMARY KEY REFERENCES hosts(id) ON DELETE CASCADE, address TEXT NOT NULL, port INTEGER NOT NULL CHECK(port BETWEEN 1 AND 65535), user TEXT NOT NULL, key_path TEXT, UNIQUE(address,port,user))`. Direct id `ssh:direct:<uuid-v4>`, target NULL, key_path required. Checked alias keeps `ssh:<alias>`, target alias, key_path NULL. Existing and new route-only aliases have no endpoint. Add `hosts.ssh_config_route INTEGER NOT NULL DEFAULT 0` and internal `Host.ssh_config_route: bool` (serde/TS skip) to distinguish newly classified routes from legacy rows. Set to 1 only on new route-only aliases. Render SSH rows with target and no endpoint as Not checked. Export `Host.ssh_checked: Option<bool>` (TS optional, serde omit None) derived from endpoint presence for SSH, absent otherwise. Regenerate U/`bindings/Host.ts`. No migration of existing aliases. See `db/migrations/0019_hosts_remote.sql:11–17`, `model.rs:272–280`, `hosts/mod.rs:273–285,391–425`.

**Steps · red → green**

1. [x] In hosts tests migrate a populated previous schema twice. Assert old IDs, links, targets, folders and disabled rows survive. Round-trip a direct row and a checked alias and a route-only alias. Assert duplicate tuples conflict across modes, different users coexist and removal cascades. In exec tests first show missing endpoint routing and failure on a direct target. Assert the route flag survives reload, simple and direct rows cannot opt out, and only checked rows report ssh_checked=true. Keep old alias, Docker and WSL vectors byte-for-byte.
2. [x] Add `normalize_endpoint(address: &str, port: u16, user: &str) -> Result<(String,u16,String)>`. Trim outer space. Canonicalise IP literals via IpAddr, strip paired IPv6 brackets, lowercase ASCII DNS and remove one trailing dot. Require 1–63 byte DNS labels with alphanumeric ends, internal hyphens, total ≤253. Reject malformed numeric IPs, zone IDs, embedded ports, control characters and options. Preserve user case, 1–64 ASCII letters, digits, dot, underscore or hyphen, first alphanumeric or underscore. Validate alias separately with existing valid_target and plain_name. Never loosen them.
3. [x] Add `HostService::find_endpoint(&self, endpoint: &SshEndpoint) -> Result<Option<Host>>` and internal `insert_checked(&self, host: &Host) -> Result<Host>`. Insert enabled host and endpoint atomically, work_root NULL. Recheck name and tuple in transaction. Return existing row unchanged on tuple collision, preserve its identity. Join in list/get, qualify duplicate column names, derive trust path from Core.data_dir. Refuse inconsistent modes, missing direct metadata or invalid stored values before spawning. No display-name parsing.
4. [x] Share `ssh_transport(host: &Host) -> Result<Vec<OsString>>` across host_argv and ssh_forward_argv (`hosts/exec.rs:144–177,228–252`). Keep existing keepalives, connection timeout, BatchMode, no multiplexing, loopback forwarding options and quoted remote words. Insert options before the existing end-of-options marker. Direct uses no user config, separate port, login and identity arguments, IdentitiesOnly, public-key-only authentication, the standard Windows OpenSSH agent when loaded. Checked modes require strict host checking against only the app file, disable global lookup, host-key updates and DNS trust. Restrict negotiation to the pinned key type, allowing only rsa-sha2-512 or rsa-sha2-256 for RSA. Validate OpenSSH path expansion and quoting, including spaces, percent and non-ASCII. Fail closed on unrepresentable values. Checked aliases must bind the saved endpoint and cannot silently follow config drift. Existing and route-only aliases retain their configured route and BatchMode. Never replace their alias with a resolved address. For new route-only aliases prevent silent user trust-file writes with strict read-only trust and UpdateHostKeys disabled.
5. [x] Verify git (`git/mod.rs:86–122`), probes (`monitor/remote.rs:69–79`), tmux and reconnect (`sessions/terminal.rs:518,564,723,2693`) receive the same options. Keep direct rows out of alias-only VS Code resolution (`open.rs:299–315`). Never repurpose the interactive public-key installer (`hosts/sshkey.rs:184–222`).

**Words en/vi** — Use SshEndpointInvalid for missing or inconsistent checked metadata and InvalidHostTarget for other rejected input. T04 supplies the direct-editor hint.

**Edge cases and acceptance** — Test option-shaped values, path spaces, a tampered DB row, concurrent saves, remove/re-add and lost metadata. No foreign-key violations, private path in Host JSON, or alternate forward destination. Verify core hosts, exec, open_editor and migration suites. Commit `feat(P1-T01): persist checked SSH endpoints and share transport options`.

## P1-T02 · Load a key in Windows OpenSSH and end temporary use · L

**Files** — C/`lib.rs`, `model.rs`, `hosts/{mod,sshkey}.rs`, new `hosts/ssh_identity.rs`, `sessions/terminal.rs`, T/`main.rs`. Use existing shutdown and session lifecycle (`lib.rs:1139`, `sessions/terminal.rs:2295`, T/`main.rs:346–365,404`). The interactive installer at `sessions/terminal.rs:3305–3329` streams PTY data through the app and is unsuitable here.

**Interfaces** — `CheckedKey` holds an open file handle, stable file ID and public fingerprint. `check_key_file(path: &Path) -> Result<CheckedKey,SshProblem>`. `SshAgent` implemented by `WindowsSshAgent` and `FakeSshAgent` exposes `status() -> Result<AgentStatus,SshProblem>`, `contains(key: &CheckedKey) -> Result<bool,SshProblem>`, `add_visible(key: &CheckedKey) -> Result<(),SshProblem>` and `remove_identity(fingerprint: &str) -> Result<(),SshProblem>`. `AgentStatus` = Running | Disabled | Stopped. Core owns `AgentLeases` keyed by public fingerprint with `acquire(owner: &str, key: &CheckedKey, remember: bool)`, `transfer(from: &str, to: &str)` and `release(owner: &str)` returning Result<(),SshProblem>. SshProblem is defined here using T03’s complete list.

**Steps · red → green**

1. [x] First fail with fake service, console, identity list and lifecycle events. Assert no console for plain keys or already-loaded identities. Verify no passphrase field, stdin pipe, captured console output, keyring call or secret-bearing log. Disabled/stopped service must not start an alternative agent.
2. [x] Require an absolute local regular file. Reject device paths, alternate streams, network paths, links, reparse ancestors, multiple hard links and identity changes. Reject .ppk and archives (.zip/.rar/.7z/.tar/.gz/.tgz/.bz2/.xz) case-insensitively before opening. Never extract. Have OpenSSH reject renamed/invalid keys without copying contents into the application. Hold identity stable through use. Require a fresh selection after replacement.
3. [x] For unsafe permissions return permissions. Show the T04 copyable Windows Security instructions scoped to the selected file. Do not invoke a shell, change ownership, edit parent permissions or follow links. If the existing API surface proves sufficient, require a distinct explicit repair confirmation, revalidate owner and file ID on the same handle, protect the DACL, restrict access to that owner, verify and restore on failure. No path-based automated fallback. The baseline UI and IPC below assume manual repair.
4. [x] Identify encryption and public fingerprint using bounded noninteractive OpenSSH metadata checks. Do not interpret generic login failure as encryption. For encrypted keys check service status before membership. Report disabled or stopped, never enable it automatically. If absent from the running agent require a user gesture. Launch trusted Windows OpenSSH ssh-add with only the validated file argument in its own visible console, no shell, app PTY, inherited redirected streams, recording or askpass. This is the sole visible process exception. Wait asynchronously, then require successful exit and exact fingerprint membership. Handle cancellation, failed add and replacement without guessing what the user typed.
5. [x] Serialize by fingerprint. Record membership before launch. Join an existing temporary lease before interpreting membership as preloaded. Never remove a preloaded or unrelated identity. Remember leaves the loaded key in Windows even on exit. Otherwise transfer the check lease to the saved host pending first use, then to active sessions. Release on failed/cancelled check, duplicate, removal, last dependent session end or normal shutdown (including saved but unused keys). Do not release on a transient reconnect or window recreation. A remembered lease wins over temporary leases. Remove only the exact public identity loaded by this app, never all keys. Verify absence and warn on failure. If ownership is uncertain, warn instead of deleting. A crash can leave a key loaded. Never promise agent cleanup after a crash.

**Words en/vi** — T04 supplies agent, permissions, console and cleanup messages. No secret input in any language.

**Edge cases and acceptance** — Exercise concurrent sessions, preloaded keys, terminal closure, service disabled, denied ACL, stale file handles, cleanup failure and app shutdown. Verify ssh_identity tests with no Windows service interaction. Commit `feat(P1-T02): manage temporary Windows OpenSSH identities`.

## P1-T03 · Check, confirm trust and save · L

**Files** — C/`model.rs`, `lib.rs`, `hosts/mod.rs`, new `hosts/{ssh_check,ssh_trust}.rs`, T/`commands/hosts.rs`, `main.rs`, U/`ipc/{api,tauri,fake}.ts`, `ipc/fake.hosts.test.ts`, new `ipc/tauri.ssh.test.ts`, generated U/`bindings/` for the following DTOs. Existing paths: `commands/hosts.rs:24,43`, `main.rs:181–184`, `ipc/api.ts:228,266,489`, `ipc/tauri.ts:347,391,871`, `ipc/fake.ts:1306–1307,1475–1478,3616`.

**Interfaces** — Rust serde snake_case wire values, ts-rs exports. Use tagged unions with tag `kind`. Optional fields below are nullable. All IDs are strings.

- `SshDraft` = `direct {address, port:u16, user, key_path, name}` or `alias {alias}`. Other fields are strings. No secret in a draft.
- `SshStep` = port | fingerprint | login | system | tools. `SshFacts {os:String, cpu:u32, ram_mib:u32, disk_free_mib:u32, tmux:bool, claude:bool, codex:bool}`.
- `SshProblem` (T02) = invalid | name_taken | ppk | archive | key_invalid | alias_unresolved | unavailable | unreachable | timeout | changed | trust_failed | login | permissions | agent_disabled | agent_stopped | agent_add_failed | agent_cleanup_failed | probe_failed | stale | save_failed. These are the complete new domain error codes. Return typed failures, never parse translated text or expose stderr.
- `SshCheck` = next {id, step:SshStep} | trust {id, address, port:u16, algorithm, fingerprint} | needs_agent {id} | configured_route {id, alias} | failed {id:Option<String>, step:SshStep, problem:SshProblem} | existing {host:Host} | ready {id, facts:SshFacts} | saved {host:Host}. `SshAction` = advance | confirm | load_key | save_route | save. Core owns `SshChecks` and private `PendingSshCheck` per opaque UUID and invoking window. New Core and Tauri functions share the snake names below. Api, TauriApi and FakeApi use the corresponding camel names and Promise of the listed result.

| Command | Method and positional arguments | Result |
| --- | --- | --- |
| ssh_check_start | sshCheckStart(draft: SshDraft) | SshCheck |
| ssh_check_step | sshCheckStep(id: string, action: SshAction, remember: boolean) | SshCheck |
| ssh_check_cancel | sshCheckCancel(id: string) | void |
| ssh_host_load_key | sshHostLoadKey(hostId: string, remember: boolean) | SshProblem or null |

Only load_key accepts Remember during check. Require false for other actions. Existing direct hosts use sshHostLoadKey with the stored path and the same visible console. No IPC accepts a passphrase, console keystrokes or arbitrary command. Bind owner from the native window. FakeApi mirrors transitions without processes. Reuse pickFiles, sshAliases, sshKeyList, hostRemove and hostsDetect. No client-supplied route override or replacement fingerprint. Use finite machine deadlines and cancellable waits for user interaction.

**Steps · red → green**

1. [x] Start with `FakeSshRunner` implementing `SshRunner` in ssh_check tests. Fail on login before trust, granting trust by advance, save before ready, changed key after confirm and overlong output. Inject `resolve_alias`, `reach_port`, `scan_key`, `login`, `read_system`, `find_tools` and `cancel` operations. Each takes the pending check by reference and an absolute deadline, returns its typed result or SshProblem. Use a fake monotonic clock and scripted completions.
2. [x] Validate immutable draft and selected file. Check duplicate tuple before name collision. Trim required name (1–80 characters, no controls, unique). `classify_alias(alias: &str) -> Result<AliasRoute,SshProblem>` returns Simple(SshEndpoint) or Configured. Require an existing validated alias. Bound config and host-key source reads to 5 s and 64 KiB each. Inspect applicable directives without executing hooks. Simple must resolve uniquely. Unknown, unreadable or ambiguous entries fail alias_unresolved. For ProxyJump, ProxyCommand, HostKeyAlias or Match return configured_route, skip direct TCP, scan, login and probes. Only explicit save_route on that ID may reclassify and call `HostService::insert_configured_alias(&self, alias: &str) -> Result<Host>` atomically with the route flag. If classification changed, return stale. Dedupe these by alias ID and preserve the configured route. Never grant this exception to direct or simple input.
3. [x] For checked flows return next(port). One advance runs one step. Each machine step has a 10 s wall-clock budget including DNS, spawn and output. Never reset on partial data. Drain stdout and stderr concurrently, cap each at 64 KiB, reject overflow, invalid encoding and malformed records. Except for the separate T02 user console, hide windows, use kill-on-close jobs, terminate and reap children on cancellation, expiry or timeout. Discard late replies. No network or user wait under a database lock.
4. [x] Reach the exact TCP endpoint. `scan_key` collects bounded public candidates and SHA256 fingerprints from OpenSSH. Accept ED25519, ECDSA and RSA with SHA-2 signatures only. Distinguish RSA public blob encoding from signature algorithm. Reject SHA-1 negotiation, malformed keys and conflicting blobs of one type. Treat discovery as untrusted. `compare_host_key` matches normalised address and port across users, using plain hostname at 22 and bracketed host with port otherwise. Prefer the exact existing pin across offered types. Missing or changed pinned key blocks even when another type is offered. For first use select one supported key in client preference order, show actual type, endpoint and SHA256 digest for independent comparison. Never pin the entire scan. Unreadable or corrupt trust → trust_failed.
5. [x] Only explicit confirm calls `pin_host_key`. Under an app lock reread, compare, and atomically replace `Core.data_dir/ssh/known_hosts` via a same-directory temporary file, preserving unrelated entries. Reject links, fail closed on write failure and clean temporary files. Pin the exact candidate shown. Cancellation before confirm writes nothing. A confirmed pin survives later login failure or host removal. Retry uses strict verification at every actual connection, including after a scan/login race.
6. [x] Login proves public-key authentication with a fixed harmless remote operation. For an unloaded encrypted direct key return needs_agent and pause. Only load_key starts T02. After verified load resume login in BatchMode with a fresh step deadline. User typing time is outside the 10 s machine budget. Never prompt via later SSH calls. On permissions stop for manual correction and a new check. Read OS, online CPU count, total RAM and free disk at the login home using a fixed POSIX probe, then check executable presence of tmux, claude and codex. Parse bounded numeric fields and plain text, never evaluate remote output. Missing tools are false, failed probe is probe_failed. Return ready. No added host until save.
7. [x] Save consumes ready once, revalidates key identity, alias resolution and pin, calls T01/T02, returns saved or existing. Serialize same-ID transitions. Expire idle checks after five minutes, excluding the active user console, invalidate on edit, cancellation, window teardown or completion. Trust and visible console waits outside the 10 s execution budget. Cancel is idempotent. Close only the console launched for this request and reconcile membership even after cancellation. Failed agent loading or save cannot masquerade as success. New attempts require a new check. Keep transport errors separate from typed problems.

**Words en/vi** — T04 defines all SshProblem and SshStep strings. **Edge cases and acceptance** — Verify wrong-window IDs, stale confirmations, denied writes, concurrent pins, cancellation during each step, deadline at 10 s, route reclassification, all three key families, no downgrade and no host on any failure. Regenerate bindings and verify Core ssh_check, ssh_trust and both IPC suites. Commit `feat(P1-T03): check SSH endpoints and classify configured routes`.

## P1-T04 · Address form, configured routes and agent recovery · L

**Files** — U/`features/settings/panes/hosts/{index.tsx,HostsPane.remote.test.tsx}`, `features/settings/HostsSection.test.tsx`, new `features/hosts/{SshAddForm.tsx,SshAddForm.test.tsx}`, `features/hosts/{HostPanel.tsx,HostPanel.test.tsx,host-panel.css}`, `features/bar/{sessionActions.tsx,CommandsMenu.test.tsx}`, `i18n/{en,vi}.ts`. Also T/`{main,commands/hosts}.rs`, U/`ipc/{api,tauri,fake}.ts` and the alias fixtures in `ipc/{fake.hosts,fake.watchdog,fake.git,fake.reboot}.test.ts`. Migrate fixture setup to `FakeApi.seedSshAlias(alias: string): Promise<Host>` and enrollment assertions to the new flow. Then remove hostsAddSsh from Api, TauriApi and FakeApi, hosts_add_ssh from commands and registration. Verify zero remaining callers.

**Interfaces** — `SshAddForm({onOpen, onCancel})`, `onOpen(host: Host, prepare: boolean): void`, `onCancel(): void`. Extend HostPanel with optional `initialPrepare?: boolean` default false, passed to its overview state. Use existing overview and PrepareHost, no new tab (`HostPanel.tsx:57,87–93,112–114`). Replace local-only panel selection with the chosen host and tab (`index.tsx:116,192`). Keep Docker independent (`index.tsx:158–181`).

**Steps · red → green**

1. [x] Fail a Settings test opening Add SSH, expecting the direct form and no initial connection. Cover the form with scripted FakeApi, replacing the password state with the external console flow. Assert the legacy unchecked IPC is absent after migration. Test simple alias checks and a separate Not checked path for all four directive classes.
2. [x] Direct defaults to port 22. Suggest user@address until name edited. Require one selected private file via pickFiles, reject multiple selections, preserve previous selection on picker cancel. Show basename, path-only explanation and public-key prerequisite. Reuse existing key creation UI via the SSH tab. Never enumerate arbitrary key contents. Alias mode uses sshAliases with loading, empty, retry and selection states. Never fabricate a key path for an alias.
3. [x] Never render a passphrase field. At needs_agent show an unchecked Remember box, explain temporary cleanup and the shared Windows agent, then offer Open OpenSSH terminal. Wait for verified completion. On disabled or stopped service show the administrator instructions and Retry. Existing direct hosts offer Load key through sshHostLoadKey. For configured_route display Not checked, explain that OpenSSH will use the configured route, and offer explicit Add without checking or Cancel. Keep the badge on the saved row after reload. Never show check success or fabricated facts for this path.
4. [x] Enter in the form starts Check only. Render ordered progress in a live region and errors as alerts. Auto-advance only next. Pause at trust, show address, port, algorithm and full digest. Default focus Cancel. Only the explicit confirmation resumes. On change block with Back only. For permissions show the selected filename and selectable, copyable manual instructions, then offer a fresh check. For console failure offer reopening, for login focus user, for timeout offer retry. Cancel pending ID on edits or dismissal, ignore stale callbacks by generation, including a delayed start. Disable repeated submission.
5. [x] Show existing with Open, never append duplicates. On ready render facts and individual tool availability, focus Add, allow Edit or Add and open Prepare. Missing tools do not block Add. Only saved updates useHosts by ID and opens the selected panel. Refresh list for a race winner. Show translated success. Direct hosts are recognisable as SSH with null target. Apply D4 to both editor entry points (`HostPanel.tsx:86`, `sessionActions.tsx:57–58`). Keep the work-folder control and subsequent preflight unchanged.

**Words en/vi** — Each suffix below has literal prefix `sshAdd.`. Use identical placeholders. Reuse existing vm21.addSsh, vm21.sshAlias, vm21.noSsh and vm21.selectOption.

| Suffix | English | Tiếng Việt |
| --- | --- | --- |
| direct | Enter address | Nhập địa chỉ |
| config | From SSH config | Từ cấu hình SSH |
| address | Host address | Địa chỉ máy |
| port | Port | Cổng |
| user | Username | Tài khoản |
| name | Display name | Tên hiển thị |
| pick | Choose private key… | Chọn tệp khoá riêng… |
| keyHelp | Only the path is saved. Add the public key to authorized_keys on the server first. | Chỉ lưu đường dẫn. Hãy thêm khoá công khai vào authorized_keys trên máy chủ SSH trước. |
| create | Create SSH key | Tạo khoá SSH |
| load | Load key in OpenSSH terminal | Nạp khoá trong cửa sổ OpenSSH |
| agentHelp | Type the passphrase only in OpenSSH. Windows shares this agent. Temporary keys are removed after the last session ends normally. | Chỉ nhập mật khẩu khoá trong OpenSSH. Windows dùng chung dịch vụ này. Khoá tạm được gỡ khi phiên cuối kết thúc bình thường. |
| notChecked | Not checked | Chưa kiểm tra |
| remember | Leave key in Windows ssh-agent | Giữ khoá trong ssh-agent của Windows |
| addRoute | Add without checking using the configured SSH route | Thêm theo cấu hình SSH mà không kiểm tra trước |
| loading | Reading aliases… | Đang đọc bí danh… |
| check | Check connection | Kiểm tra kết nối |
| step.port | Reach port {port} | Kết nối tới cổng {port} |
| step.fingerprint | Check fingerprint | Đối chiếu dấu vân tay |
| step.login | Sign in | Đăng nhập |
| step.system | Read system information | Đọc thông tin hệ thống |
| step.tools | Find tmux, Claude and Codex | Tìm tmux, Claude và Codex |
| trust | First connection to {endpoint}. Verify this fingerprint with your administrator. | Lần đầu kết nối tới {endpoint}. Hãy đối chiếu dấu vân tay với quản trị viên. |
| confirm | I verified it. Trust this key | Đã đối chiếu, tin cậy |
| cancel | Cancel | Huỷ |
| back | Back | Quay lại |
| retry | Retry | Thử lại |
| aclHelp | For {file} only, open Properties → Security → Advanced. Confirm you own the file. Disable inheritance, remove inherited entries and grant only your account read access. If unsure, ask an administrator. | Chỉ với tệp {file}, mở Thuộc tính → Bảo mật → Nâng cao. Xác nhận bạn sở hữu tệp. Tắt kế thừa, bỏ quyền kế thừa và chỉ cấp quyền đọc cho tài khoản của bạn. Nếu chưa rõ, hãy hỏi quản trị viên. |
| duplicate | This address, port and username already exist. | Địa chỉ, cổng và tài khoản này đã có trong danh sách. |
| open | Open {name} | Mở {name} |
| facts | {os} · {cpu} CPUs · {ram} MiB RAM · {disk} MiB free | {os} · {cpu} CPU · {ram} MiB RAM · Đĩa trống {disk} MiB |
| present | {tool} found | Đã có {tool} |
| missing | {tool} missing | Chưa có {tool} |
| add | Add machine | Thêm máy |
| prepare | Add and open Prepare machine | Thêm và mở Chuẩn bị máy |
| edit | Edit details | Sửa thông tin |
| saved | Added {name} | Đã thêm máy {name} |
| editor | VS Code requires an SSH alias. | VS Code cần bí danh SSH. |
| error.invalid | Check address, port, username, name and key selection. | Kiểm tra địa chỉ, cổng, tài khoản, tên và tệp khoá đã chọn. |
| error.name_taken | Choose a different display name. | Hãy chọn tên hiển thị khác. |
| error.ppk | Export the PuTTY key as an OpenSSH private key. | Hãy xuất khoá PuTTY sang khoá riêng định dạng OpenSSH. |
| error.archive | Extract the archive yourself and select an OpenSSH private key. | Hãy giải nén trước rồi chọn tệp khoá riêng định dạng OpenSSH. |
| error.key_invalid | Select one valid local private key. | Chọn một tệp khoá riêng hợp lệ trên máy này. |
| error.alias_unresolved | Cannot resolve this alias. Review the configuration. | Không xác định được bí danh. Hãy kiểm tra cấu hình. |
| error.unavailable | Required SSH tools are unavailable. | Thiếu công cụ SSH cần thiết. |
| error.unreachable | Cannot reach the port. Check the network and VPN. | Không tới được cổng. Kiểm tra mạng và VPN. |
| error.timeout | This step timed out. Retry the check. | Bước này đã hết thời gian. Hãy kiểm tra lại. |
| error.changed | Connection blocked. Contact your administrator. | Đã chặn kết nối. Hãy liên hệ quản trị viên. |
| error.trust_failed | Cannot verify or save the host key. | Không thể xác minh hoặc lưu khoá máy chủ SSH. |
| error.login | Check the username and public key on the server. | Kiểm tra tài khoản và khoá công khai trên máy chủ SSH. |
| error.agent_disabled | An administrator must enable OpenSSH Authentication Agent in Windows Services, set startup to Manual and start it. | Quản trị viên cần mở Dịch vụ Windows, đặt OpenSSH Authentication Agent sang kiểu khởi chạy thủ công rồi khởi chạy dịch vụ. |
| error.permissions | Other users can read this key. Restrict access to its owner. | Người khác có thể đọc tệp khoá. Hãy giới hạn quyền cho chủ sở hữu. |
| error.agent_stopped | Ask an administrator to start OpenSSH Authentication Agent in Windows Services. | Nhờ quản trị viên khởi chạy OpenSSH Authentication Agent trong Dịch vụ Windows. |
| error.agent_add_failed | OpenSSH did not load the selected key. Retry in its terminal. | OpenSSH chưa nạp khoá đã chọn. Hãy thử lại trong cửa sổ OpenSSH. |
| error.agent_cleanup_failed | The key may still be in the Windows agent. Check it before leaving this computer. | Khoá có thể vẫn còn trong ssh-agent của Windows. Hãy kiểm tra trước khi rời máy. |
| error.probe_failed | Cannot read machine details. Retry. | Không đọc được thông tin máy. Hãy thử lại. |
| error.stale | Details changed or expired. Check again. | Thông tin đã đổi hoặc hết hạn. Hãy kiểm tra lại. |
| error.save_failed | Could not save the machine. Check again. | Không lưu được máy. Hãy kiểm tra lại. |

**Edge cases and acceptance** — UI tests cover keyboard-only dismissal, validation focus, absence of secret inputs, service guidance, manual ACL instructions, route badges, English/Vietnamese parity, unsupported files, stale results, missing tools, duplicate open, both success destinations and retained Docker/alias behavior. Verify the listed UI suites and typecheck. Commit `feat(P1-T04): check and add SSH machines from Settings`.

## P1-T05 · Prove enrollment survives reload and failure · M

**Files** — C/`hosts/ssh_check.rs` test module, `crates/ac-core/tests/hosts.rs`, C/`monitor/remote.rs`, `git/worktree.rs`, `sessions/terminal.rs` tests, U/`ipc/fake.hosts.test.ts`, `features/hosts/SshAddForm.test.tsx`. **Interfaces** — Reuse FakeSshRunner, FakeSshAgent and FakeApi. No public surface or new words.

**Steps · red → green**

1. [x] First reproduce a fake that loses the direct endpoint after reload or accepts a late ready result. Assert the saved ID, strict pin, identity, port and user still reach git, monitor, forward, terminal and reconnect builders after dropping and reopening Core in a TempDir. Never invoke the resulting programs. Check independent simultaneous terminal requests without shared mutable selection.
2. [x] Script changed key before and after trust, two users sharing a pin, malicious scan output, crossed check IDs, double Add, lost response after commit, failed temporary identity removal and cancel during login. Assert at most one row per tuple, zero secret-bearing log records, zero pending jobs after teardown, no writes outside the fixture. Drop Core before TempDir.
3. [x] Fix only a demonstrated omission in the owning task, rerun focused tests and full repository checks. A fake never proves Windows behavior. Owner-only packaged checks cover visible OpenSSH, shared-agent retention and removal, manual ACL recovery and login/terminal flows. No internal feature flag.

**Edge cases and acceptance** — Reopen with remembered, preloaded and missing identities. Confirm no automatic prompt, file deletion, extra connection or trust replacement. Verify route badges and unchanged legacy aliases. Both locales pass. Commit `test(P1-T05): cover SSH enrollment races and reload with fake transports`.

## Delivery scope

P3-T04 delivers enrollment in Machines. Legacy Settings still uses hostsAddSsh until its callers migrate. Machines shows readiness after saving. Full preparation and key creation move to P3-T14. A changed key blocks login, but the current failure response does not include both fingerprints.

## Verification remaining

D1–D4 are settled. Windows console ownership, shared-agent races, real ACL behavior and packaged client compatibility still require owner verification. Abnormal exit can leave an identity loaded in the shared Windows agent.
