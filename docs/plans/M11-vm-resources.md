# M11 — VMs and resources Implementation Plan

What the machine is doing, and where sessions can run: CPU, RAM, disk and network of this computer, of every WSL / Docker /
SSH host and of every session, with the VM facts that explain them; then Terminal sessions on those hosts.

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development or superpowers:executing-plans.
> Steps use checkbox (`- [ ]`) syntax.

**Goal:**
- CPU / RAM / disk / network of the machine running sessions, of each WSL / Docker / SSH host and of each session, plus VM
  info (S-VM-1..7).
- Then Terminal sessions on WSL / SSH / Docker hosts with preflight, ports, VS Code Remote and tmux reconnect (S-VM-8..14).

**Done criteria:**
- S-VM-1 status bar chip: `StatusBar.monitor.test.tsx`.
- S-VM-3 host panel: `HostPanel.test.tsx`.
- Per-session usage over the whole process tree: `proc::tests::job_usage_counts_descendants` (a real Windows test).
- Budget: idle for 10 minutes, 2 remote hosts watched, the app's CPU average is below 1 % of one core. The lead measures it
  with a `Get-Process` CPU delta (T24).
- `npm run check` green for every package.

**Architecture:**
- **Pure decisions and parsers**, tested without processes: CPU percent from tick deltas, virtualization classification,
  `.wslconfig`, the remote `/proc` / `df` / `ss` / docker output, the alert rules, shell quoting and argv building, the
  preflight output.
- **One core service, `MonitorService`** (`crates/ac-core/src/monitor/`, ARCHITECTURE §13):
  - a 5 s sampler thread for this computer, a 720-point ring (one hour), watch leases of 30 s;
  - a remote host is probed every 10 s only while its row or panel is on screen and the window is visible, through one
    long-lived process per host, stopped 30 s after it is no longer watched.
- **Remote exec** goes through `host_argv` (`crates/ac-core/src/hosts/exec.rs`), never through a spliced script. One exception
  until T15: the T06 probe process builds its WSL and Docker argv with a minimal private builder.
- **The UI pulls**, every 5 s and only while visible (`window-visible` + `document.hidden`). There is no new event.
- **Remote Terminal sessions** run inside tmux (`ac-<id8>`) on the host; the remote tmux is kept alive on purpose.
- Local history has a gap while the app is closed; temperatures are not shown (they need admin; deliberately dropped).

**Tech stack:** Rust (ac-core; windows-sys `GetSystemTimes`, `GlobalMemoryStatusEx`, `GetLogicalDrives` +
`GetDiskFreeSpaceExW`, `GetTickCount64`, PDH through the new feature `Win32_System_Performance`; `core::arch` cpuid;
`reg.exe query`; stdlib `UdpSocket::connect` for the primary IP, no packet is sent), Tauri 2, React 19 + TS, Vitest, a
hand-written SVG sparkline. On hosts: `wsl.exe`, `docker`, `ssh.exe`, `tmux`, `git`. No sysinfo, WMI or chart package.

**Spec:** `docs/product/SPEC.md` §19 S-VM-1..14 (added by T00; the §0 out-of-scope line and S-SB-2 amended). Reused:
S-TEAM-8 (limits and the queue), S-SB-2 (the Hosts section).

**Source:** the planner report for M11 (read from `main` at 363dc33), saved by the CEO on 19/11/2026:
`~/.claude/dossiers/agent-console/2026-11-16-implement/work/M11-planner-report.md`.

## CEO rulings (19/11/2026, binding)

- **B, order and forms:** option (a), WSL → Docker → SSH, **Terminal only**, with tmux. The user gave a blanket approval
  ("cứ thêm"). Chat on remote hosts stays out.
- **D1 APPROVED:** windows-sys feature `Win32_System_Performance` (the existing crate). T00 adds it to ARCHITECTURE §1.
- **D2 APPROVED only if** T05 proves that windows-sys lacks `JOBOBJECT_MEMORY_USAGE_INFORMATION`; the feature is then
  `Win32_System_ProcessStatus`. T00 does **not** add it.
- **D3 APPROVED:** the SPEC out-of-scope line (§0, line 13) and the S-SB-2 text as T00 writes them. No new crate, no new npm
  package.
- **Migration number:** 0018 is reserved for `rust/db-r3-tools` (another lane). T14 takes the next free number at the time
  it runs (0019 or later), **never 0018**.
- **T13 stays an empty slot:** ids are not renumbered.
- **Disk:** M11 Rust tasks share the Rust lane's single private target dir rule (C: needs ≥ 30 GB free to create one).

## Global Constraints

- AGENTS.md applies in full:
  - test first;
  - exact names;
  - ts-rs for every IPC type;
  - FakeApi for every new command in the same task;
  - `t()` with vi + en keys;
  - `ac-core` without tauri;
  - `CREATE_NO_WINDOW`;
  - `PathBuf` only.
- **No new crate.** D1 is the only new windows-sys feature (`Win32_System_Performance`, in ARCHITECTURE §1 since T00).
  `Win32_System_ProcessStatus` only under the D2 condition (T05).
- **Each UI task owns its i18n fragment** `ui/src/i18n/settings/vm<nn>.{vi,en}.ts` (glob-merged), so no M11 task edits M10's
  `ui/src/i18n/vi.ts` or `en.ts`.
- **Types live in `crates/ac-core/src/monitor/mod.rs`, not `model.rs`** (ARCHITECTURE §13.2), except T14 (`HostKind`, `Host`).
- **Every child process** starts through `proc::cmd` and sits in a `JobGuard`; a one-shot command also runs through
  `run_capture` with a timeout (the long-lived probe process of T06 streams instead). A stopped WSL distro and a stopped
  Docker engine are never started by the app.
- **Remote exec** (ARCHITECTURE §13.4):
  - everything through `host_argv`; the one exception is T06's minimal private builder for the WSL and Docker probe, which
    T15 replaces with `host_argv`;
  - the probe script is a constant, and user or agent text is never spliced into a script;
  - SSH never prompts (`BatchMode=yes`) and no credential file is read.
- Traceability (`npm run check` runs `scripts/traceability.mjs --check`):
  - T00 adds every S-VM id with an "Accepted gap: planned in M11-Tnn" line;
  - the task whose test names the id deletes its gap line and regenerates `docs/product/TRACEABILITY.md`.
- **Lanes:**
  - **R** = Rust worker, **U** = UI worker, **L** = lead/CEO (docs, spikes, live runs).
  - The UI lane is serial: one U task at a time.
  - "∥M10" in the table below = **yes** only if the task touches no file of an open M10 task (T14–T28) **and** does not
    wait for a task that waits for one; otherwise **no**. ROADMAP marks M11 with the letter D for this.
  - The `pub mod monitor;` line in `crates/ac-core/src/lib.rs` merges after M10-T14.

## Edge cases

- A **Stopped WSL distro is never probed**: `wsl.exe -d` would boot the VM. The state comes from `wsl -l -v`.
- `docker-desktop*` distros are hidden.
- WSL2 distros share one VM: the label is "VM WSL dùng chung".
- A stopped Docker engine or container → "đã dừng" (the same label as a stopped WSL distro), never auto-started.
- An SSH host that needs a password → `BatchMode=yes`, an error only, never a prompt.
- With VBS on, CPUID says "Microsoft Hv" even on bare metal: classify by the BIOS manufacturer and product.
- Remote probes pause while the window is hidden.
- Local history has a gap while the app is closed.
- Temperatures need admin: not shown (deliberately dropped).

## Risk flags

| Flag | Where |
|---|---|
| Security review | T15 (remote argv); T06 (remote argv: the private WSL / Docker probe builder, until T15); T14 (SSH alias / container name: an alias that starts with `-` becomes `-oProxyCommand`); T19 (a port forward binds 127.0.0.1 only); T18 (remote spawn, tmux name); T20 (VS Code Remote URI) |
| Migration / DB | T14 |
| Data loss | T17: a remote worktree is deleted only under the host's `work_root` |
| Process leaks | remote probes and forwards sit inside `JobGuard` (T19 `forward_in_job`); the remote tmux is kept alive on purpose |

## Review Focus

1. **CPU budget.**
   - The monitor averages below 1 % of one core with the app idle for 10 minutes and 2 remote hosts watched.
   - Remote probes pause while the window is hidden; a lease ends 30 s after the last `monitor_watch`.
   - Tests: T04 `ring_keeps_last_hour`; T07 `watch_lease_expires`; T08 (hidden → no poll); T24 measurement.
2. **Injection (security).**
   - Every remote command goes through `host_argv` (until T15, T06's private WSL and Docker probe builder, with the same
     target regex and no shell); a target matches `^[A-Za-z0-9][A-Za-z0-9._@-]{0,63}$`.
   - Security review: T06, T14, T15, T18, T19, T20 (Risk flags).
   - Tests: T06 `probe_argv_wsl_no_shell`, `probe_argv_docker_no_shell`, `probe_target_regex`; T14
     `target_rejects_dash_space_meta`; T15 `sh_quote_injection_table`, `wsl_uses_exec_no_shell`,
     `ssh_batchmode_and_double_dash`, `docker_exec_no_shell`, `probe_uses_host_argv`; T18 `remote_terminal_argv_tmux`;
     T20 `vscode_remote_uri_table`.
3. **No process leaks.**
   - Remote probes and forwards live inside `JobGuard`; a restart never re-attaches a remote session by itself.
   - Tests: T19 `forward_in_job`; T18 `restart_never_reattaches`.
4. **`SAFETY` comments on windows-sys fields.** Every `unsafe` call and every union or field access (T01, T03, T05) has a
   `// SAFETY:` comment.

## Lanes and waves

| Task | Lane | Goal | Depends | ∥M10 |
|---|---|---|---|---|
| T00 | L | Docs: SPEC §19, the §0 out-of-scope line, S-SB-2; ARCHITECTURE §13 + §1; ROADMAP; plan; TRACEABILITY gap lines | D1–D3 | yes |
| T01 | R | Local probe | T00 | yes* |
| T02 | R | Local host info, WSL version, .wslconfig, docker info | T01 | yes |
| T03 | R | PDH per-core CPU, network rates | T01, D1 | yes |
| T04 | R | `MonitorService`: 5 s thread, 720 ring, pure alerts | T01 | yes |
| T05 | R | Per-tree usage (job accounting) | T04, M10-T15 + T24 merged | no |
| T06 | R | `monitor::remote` parsers + probe script + `wsl -l -v` + docker stats + the long-lived WSL / Docker probe process (private argv builder) | T04 | yes · SEC |
| T07 | R | Monitor IPC + Core + setting | T02–T04, T06; after M10-T16/T23 | no (ipc) |
| T08 | U | Status bar chips + sparkline popover | T07 | no |
| T09 | U | Hosts row numbers + HostPanel | T08 | no |
| T10 | U | Per-session usage in Details | T05, T07 | no |
| T11 | U | Low-resource warning in the create dialog, two presses | T07, after M10-T19 | no |
| T12 | L | Spike S3: WSL/SSH/Docker in ConPTY, tmux, login check, VS Code URI, WSL localhost forward, `ssh -L` | T00 | yes |
| T13 | – | (empty slot) | – | – |
| T14 | R | Migration (next free number, NOT 0018): kind ssh/docker, `target`, `work_root`, `project_hosts`; add/update host; ssh config aliases (Host lines only, no wildcards) | T12; after M10-T23 | no · SEC |
| T15 | R | `hosts/exec.rs`: `host_argv`, `sh_quote`; SSH probing; T06's probe builder replaced by `host_argv` | T14, T06 | no · SEC |
| T16 | R | Preflight | T15 | no |
| T17 | R | Git + worktree on a host (`git::Runner {Local, Host}`) | T15 | no · data |
| T18 | R | Remote terminal session + tmux + reconnect + quick terminal | T16, T17, M10-T24 | no · SEC |
| T19 | R | Ports + forward | T15 | no · SEC |
| T20 | R | Open in VS Code Remote (quick terminal belongs to T18) | T15 | no · SEC |
| T21 | U | Settings › Hosts: add/enable/work folder/preflight | T14, T16 | no |
| T22 | U | Host picker in create, host chip, Kết nối lại, ports + VS Code in panel | T18–T21 | no |
| T23 | R | Workers on the lead's host; admission uses that host's load | M10-T28, T18 | no |
| T24 | L | Live (AC_LIVE) on WSL Ubuntu + Docker, CPU budget, close milestone | all | – |

\*T01 edits one `lib.rs` line; merge after M10-T14.

**Waves:**
- **W0:** T00 ∥ T12.
- **W1:** T01 → (T02 ∥ T03 ∥ T04) → T06.
- **W2:** T07 (after M10-T16) → T08 → T09.
- **W3** (after M10 T15, T19, T24): T05 → T10 → T11; in parallel T14 → T15 → (T16 ∥ T19 ∥ T20) → T17 → T18 → T21 → T22.
- **W4:** T23 → T24.

**Parallel with M10 (no shared files, waiting for no M10 task):** T01–T04, T06, T12.

**Verification:** R tasks `cargo test -p ac-core --all-features <module>`; U tasks `npm --prefix ui test -- <file>`; always
`npm run check`; the T24 CPU budget is measured by the lead. Cargo takes one positional test filter: several filters go after
`--` (`cargo test -p ac-core --all-features -- a b c`).

## Rejected

- sysinfo / WMI / chart packages (ARCHITECTURE §1).
- A fresh `wsl.exe` per probe (cost, and it boots stopped distros) → one long-lived process per lease.
- `netsh portproxy` (needs admin).
- Workers on a different host than the lead's (the MCP loopback, S-TEAM-5, cannot reach it) → M12.
- Hard-blocking Create on low resources (it contradicts S-TEAM-8 "never refused") → a warning and two presses.

## Open / unsure

- windows-sys 0.61 `JobObjectMemoryUsageInformation` has not been checked. T05 checks first, else D2.
- The planner did not read `sessions/terminal.rs`, `runtime_chat`, `open.rs` or `DetailsPane.tsx`. Accessor names for
  T05, T18, T20 and T10 are proposals: the dev reads the code first.
- `HostsSection` hides itself with one host. Keep it: the local machine is reached through S-VM-1.

---

### Task M11-T00 (L): Docs. SPEC §19, ARCHITECTURE §13, ROADMAP, accepted gaps

**Files:** `docs/product/SPEC.md` (amend §0 line 13, S-SB-2 and S-SE-1; add §19), `docs/architecture/ARCHITECTURE.md` (§1 Windows
API row, §2 hosts line, new §13), `docs/plans/ROADMAP.md`, `docs/plans/M11-vm-resources.md` (this file),
`docs/product/TRACEABILITY.md`.

- [x] Paste the SPEC, ARCHITECTURE and ROADMAP text from the planner report. The windows-sys line in §1 gets
  `Win32_System_Performance` only (D1); `Win32_System_ProcessStatus` is not added (D2 is conditional, see T05).
- [x] Add one "Accepted gap: planned in M11-Tnn" line per S-VM id under "Accepted gaps" in `docs/product/TRACEABILITY.md`:
  S-VM-1→T08, S-VM-2→T09, S-VM-3→T09, S-VM-4→T05, S-VM-5→T02, S-VM-6→T11, S-VM-7→T07, S-VM-8→T21, S-VM-9→T16,
  S-VM-10→T17, S-VM-11→T18, S-VM-12→T19, S-VM-13→T20, S-VM-14→T23.
- [x] Fix round 1 (19/11/2026): the owner of the probe process (T06, T15), the type lists and return types (ARCHITECTURE
  §13.2, §13.3), complete file lists, one label ("đã dừng"), a consistent ∥M10 column, the stale text (SPEC S-SE-1, ROADMAP
  "Sau v1", ARCHITECTURE §2) and the ROADMAP letter D.
- [x] Fix round 2 (19/11/2026): the security-review flag on T06, `--` before several cargo test filters in every Verify line,
  the ROADMAP dependency cell, and one named FakeApi test each for T14, T16, T18 and T19.
- [x] **Failing tests:** none (docs). `node scripts/traceability.mjs --check` is the red test: with §19 in the SPEC and no gap
  lines it fails with "Requirements without a test: S-VM-1 … S-VM-14".
- [x] **Verify:** `node scripts/traceability.mjs` (regenerates the table), then `node scripts/traceability.mjs --check` exits 0.
  Commit `docs(M11-T00): SPEC §19, ARCHITECTURE §13, plan, roadmap, accepted gaps`.

---

## Phase 1: measuring (CPU, RAM, disk, network, sessions)

### Task M11-T01 (R): Local probe

**Files:** `crates/ac-core/src/monitor/mod.rs` (new), `crates/ac-core/src/monitor/local.rs` (new),
`crates/ac-core/src/lib.rs` (one line, `pub mod monitor;`: merge it after M10-T14).

**Depends:** T00. **∥M10:** yes.

**Probes** (ARCHITECTURE §13.1): `GetSystemTimes`, `GlobalMemoryStatusEx`, `GetLogicalDrives` + `GetDiskFreeSpaceExW`,
`GetTickCount64`. The types of §13.2 live in `monitor/mod.rs`; T01 adds `Sample` and `DiskUsage`.

- [x] **Failing tests:** (`monitor/local.rs`)
  - `cpu_percent_from_deltas` (a table; a zero tick delta gives `None`);
  - `disks_skip_unready`;
  - `local_probe_some_on_windows`.
- [x] **Verify:** `cargo test -p ac-core --all-features monitor::local`; `npm run check`.

**Review:** `SAFETY` comments on every windows-sys call and field.

### Task M11-T02 (R): Local host info, WSL version, .wslconfig, docker info
> NOTE (T12): read PROTOCOLS "Remote hosts" › "Consequences for M11 tasks" first; its DIFFERS items override this task's text (UTF-16LE no BOM; no .wslconfig or Docker fixture; T19: also read localhostForwarding).

**Files:**
- `crates/ac-core/src/monitor/info.rs` (new);
- `crates/ac-core/src/monitor/mod.rs` (`pub mod info;` and the types below);
- `crates/ac-core/src/hosts.rs`: the UTF-16LE decode is inline in `parse_wsl_list` (no `decode_wsl_output` exists at
  363dc33); extract it into a `pub(crate)` helper named `decode_wsl_output`, and `parse_wsl_list` keeps its signature and tests.

**Depends:** T01. **∥M10:** yes.

**Interfaces:** `HostInfo` (ARCHITECTURE §13.2) and its `Virt`, `WslConfig` and `DockerInfo` (planner-level fields: the dev may
refine them in this block before the red tests):
```rust
pub enum Virt { BareMetal, HyperV, Vmware, VirtualBox, KvmQemu, Wsl2, Container, Unknown }   // snake_case
pub struct WslConfig { pub memory_mb: Option<u64>, pub processors: Option<u32>, pub swap_mb: Option<u64>, pub networking_mode: Option<String>, pub localhost_forwarding: Option<bool> }
pub struct DockerContainer { pub name: String, pub cpu_limit: Option<f32>, pub mem_limit_mb: Option<u64> }
pub struct DockerInfo { pub engine_cpus: Option<u32>, pub engine_mem_mb: Option<u64>, pub containers: Vec<DockerContainer> }
```
S-VM-5 says what they hold:
- OS name / version / build, kernel (WSL / SSH / Docker), CPU model, logical cores, RAM total, uptime, primary IP
  (stdlib `UdpSocket::connect`, no packet);
- virtualization: "Máy thật", "Hyper-V", "VMware", "VirtualBox", "KVM/QEMU", "WSL2", "Container", from `core::arch` cpuid and
  `reg.exe query`. With VBS on, CPUID says "Microsoft Hv" even on bare metal, so the classification uses the BIOS
  manufacturer and product;
- the WSL version and the `.wslconfig` limits (memory, processors, swap);
- Docker CPU / memory limits per container and of the engine VM.

- [x] **Failing tests:** (`// S-VM-5`)
  - `virt_classify_table` (VBS on + bare metal is not Hyper-V);
  - `parse_wslconfig`;
  - `parse_os_reg`;
  - `docker_info_json` (a fixture).
- [x] **Verify:** `cargo test -p ac-core --all-features monitor::info`; `npm run check`.

### Task M11-T03 (R): PDH per-core CPU and network rates
> NOTE (T01 review): T01's `Sample.swap_used_mb` is only an upper estimate (commit charge minus RAM in use). T03 also reads `\Paging File(_Total)\% Usage` (test `page_file_pct_some_on_windows`); T04 sets `swap_used_mb = swap_total_mb * pct / 100` when it is known.

**Files:** `crates/ac-core/src/monitor/pdh.rs` (new), `crates/ac-core/src/monitor/mod.rs` (`pub mod pdh;`),
`crates/ac-core/Cargo.toml` (windows-sys features: add `Win32_System_Performance`, D1).

**Depends:** T01, D1. **∥M10:** yes.

- [x] **Failing tests:**
  - `pdh_per_core_len_eq_cores` (Windows only);
  - `net_rate_from_counters`.
- [x] **Verify:** `cargo test -p ac-core --all-features monitor::pdh`; `npm run check`.

**Review:** `SAFETY` comments on the PDH calls and buffers.

### Task M11-T04 (R): `MonitorService`: 5 s sampler, 720-point ring, pure alerts

**Files:** `crates/ac-core/src/monitor/service.rs` (new), `crates/ac-core/src/monitor/mod.rs` (`pub mod service;`, `HostSnapshot`,
`HostState`, `Alert`).

**Depends:** T01. **∥M10:** yes.

**Interfaces:**
- `MonitorService`: a 5 s sampler thread, a 720-point ring (one hour), watch leases.
- `HostSnapshot` and `Alert { HighCpu, LowRam, LowDisk }` (ARCHITECTURE §13.2), and `HostState` (planner-level, the dev may
  refine it in this block before the red tests):
  ```rust
  pub enum HostState { Running, Stopped, Unreachable, Unknown }   // snake_case
  ```
- Pure alert rules (S-VM-6): CPU ≥ 90 % averaged over 60 s; free RAM below Team › min free RAM; free disk below Team › min
  free disk (`Settings.team.min_free_ram_mb`, `min_free_disk_gb`).

- [x] **Failing tests:**
  - `ring_keeps_last_hour`;
  - `alerts_cpu_60s_avg`;
  - `alerts_ram_disk_use_team_thresholds`;
  - `zero_threshold_off` (a Team threshold of 0 is off, as in `admit`).
- [x] **Verify:** `cargo test -p ac-core --all-features monitor::service`; `npm run check`.

### Task M11-T05 (R): Per-tree usage (job accounting)
> NOTE (Step 0): windows-sys 0.61.2 (the version `ac-core` builds with; sources in `D:\dev\cargo\registry\src\index.crates.io-1949cf8c6b5b557f\windows-sys-0.61.2\`) was searched whole for `JobObjectMemoryUsageInformation` and `JOBOBJECT_MEMORY_USAGE_INFORMATION`: 0 files match. In `src\Windows\Win32\System\JobObjects\mod.rs` information class 28 exists only as `JobObjectReserved11Information` (line 491). So D2 applies: the feature `Win32_System_ProcessStatus` is added to `crates/ac-core/Cargo.toml` (its ARCHITECTURE §1 row came first, commit `ec8e44a7`), and a session's RAM is the sum of the working sets (`K32GetProcessMemoryInfo`) of the processes in `JobObjectBasicProcessIdList`.

**Files:** `crates/ac-core/src/proc.rs` (`JobGuard::usage`), `crates/ac-core/src/pty.rs` (`usage_all`),
`crates/ac-core/src/agents/process.rs`, `crates/ac-core/src/sessions/runtime_chat/mod.rs` (accessor),
`crates/ac-core/src/monitor/mod.rs` (`SessionUsage`).

**Depends:** T04, M10-T15 + M10-T24 merged. **∥M10:** no.

- **Step 0, before the red tests:** check whether windows-sys 0.61 has `JobObjectMemoryUsageInformation` /
  `JOBOBJECT_MEMORY_USAGE_INFORMATION`. Write the proof (what was searched, and where) as a `> NOTE:` under this task.
  - If it has it: add no feature.
  - If it lacks it: D2 is approved. Add the windows-sys feature `Win32_System_ProcessStatus` to `crates/ac-core/Cargo.toml`
    and its line to ARCHITECTURE §1 (the table first, as that file's rule asks), and say so in the commit message.
- The accessor names are the planner's proposals; the dev reads the code first.

**Interfaces:** `SessionUsage { session_id, cpu_pct, ram_mb, processes }` (ARCHITECTURE §13.2). A session's CPU % and RAM
count its whole process tree (S-VM-4); a session whose process is not assigned to a job has no usage.

- [x] **Failing tests:**
  - `// S-VM-4` `proc::tests::job_usage_counts_descendants` (`tree_fixture`; a real Windows test);
  - `usage_none_when_unassigned`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- job_usage_counts_descendants usage_none_when_unassigned`; `npm run check`.

**Review:** `SAFETY` comments on the job-object calls and structs; no new process leaks.

### Task M11-T06 (R): `monitor::remote`: parsers, probe script, the WSL / Docker probe process, `wsl -l -v`, docker stats
> NOTE (T12): read PROTOCOLS "Remote hosts" › "Consequences for M11 tasks" first; its DIFFERS items override this task's text (-d boots distro not VM; probe per VM; sh -c argv; debounce).

**Files:**
- `crates/ac-core/src/monitor/remote.rs` (new);
- `crates/ac-core/src/monitor/mod.rs` (`pub mod remote;`);
- `crates/ac-core/src/monitor/service.rs` (the lease hook: start and stop the probe process of a host, see below);
- `crates/ac-core/src/hosts.rs` (hide `docker-desktop*`).

**Depends:** T04. **∥M10:** yes. **Flags:** security review.

**Interfaces:**
- A constant probe script and pure parsers for `/proc`, `df`, `ss` and docker output (ARCHITECTURE §13.1).
- The state of a WSL distro from `wsl -l -v` (UTF-16). A Stopped distro is never probed, and `docker-desktop*` distros are hidden.
- **The long-lived probe process of a host (S-VM-7) is owned by this task, for WSL and Docker only.**
  - It builds its argv with a minimal private builder in `monitor/remote.rs`:
    `wsl.exe -d <distro> --exec <argv>` for WSL and `docker exec <name> <argv>` for Docker. No shell; the target must match
    `^[A-Za-z0-9][A-Za-z0-9._@-]{0,63}$` (ARCHITECTURE §13.4); the script is the constant script above.
  - It starts through `proc::cmd` inside a `JobGuard` and streams its output to the parsers (a streaming process, so it does not
    go through `run_capture`).
  - Its lifetime follows the 30 s watch leases of T04 (S-VM-7): started on the first lease, stopped 30 s after the last one.
  - **SSH is not in this task.** M11-T15 adds SSH probing and replaces this builder with `host_argv`.

- [x] **Failing tests:**
  - `parse_proc_stat`, `parse_proc_meminfo`, `parse_df`, `parse_net_dev`, `parse_uptime`, `parse_ss` (one test per parser);
  - `probe_block_reading`, `probe_block_incomplete_is_none` (`parse_block`, `reading`);
  - `wsl_lv_states_utf16`;
  - `running_debounced_over_3_reads`;
  - `stopped_distro_never_probed`;
  - `docker_stats_json`;
  - `probe_argv_wsl_no_shell`, `probe_argv_docker_no_shell`, `probe_target_regex`, `probe_script_reads_only_proc_df_ss`
    (names proposed by T00; the dev may rename them in this block before the red tests);
  - part B (`monitor/service.rs`, a pretend host, no WSL): `probe_starts_on_lease_and_stops_after`,
    `probe_not_restarted_while_not_running`, `probe_restarts_only_after_a_read_that_lists_the_distro`,
    `probe_that_cannot_start_waits_for_the_next_read`, `stopped_distro_never_spawned`,
    `failed_running_read_starts_nothing`, `service_runs_probes_on_its_tick`; `probe_child_drop_ends_the_process`
    (a real cmd + ping tree, Windows);
  - security review: `read_blocks_splits_stream_and_resyncs`, `oversize_block_dropped`, `parsers_take_at_most_256`,
    `host_numbers_are_clamped`, `list_hides_docker_desktop_rows_already_in_the_db` (`tests/hosts.rs`); the live
    `live_probe_argv_roundtrip_wsl` is `#[ignore]` (`AC_LIVE=1`, a distro that already runs);
  - fix round 1: `read_blocks_from_a_real_pipe` (Windows), `host_watched_later_is_judged_by_a_fresh_read`,
    `forced_read_judges_only_new_hosts`, `detached_reader_does_not_publish_after_forget`,
    `blocks_faster_than_1s_are_dropped`, `failed_running_read_is_an_empty_list`, `df_mount_is_cut_at_256_chars`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- monitor::remote hosts`; `npm run check`.

**Review:** security (remote argv): no shell in the probe argv; a target that fails the regex never reaches a process.

### Task M11-T07 (R): Monitor IPC, `Core.monitor`, status bar setting

**Files:**
- `src-tauri/src/commands/monitor.rs` (new), `src-tauri/src/commands/mod.rs`, `src-tauri/src/main.rs`;
- `crates/ac-core/src/lib.rs` (`Core.monitor`);
- `crates/ac-core/src/settings_blocks/statusbar.rs` (`show_monitor`, default on: Settings › Status bar › "Tài nguyên máy");
- `ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.monitor.test.ts` (new; holds `fake_monitor_snapshot_shape`);
- the generated `ui/src/bindings/` (`cargo test -p ac-core --all-features export_bindings`).

**Depends:** T02–T04, T06; after M10-T16/T23. **∥M10:** no (ipc).

**Interfaces** (ARCHITECTURE §13.3):
- `monitor_snapshot() -> Vec<HostSnapshot>`;
- `monitor_history(host_id) -> Vec<Sample>`;
- `monitor_sessions() -> Vec<SessionUsage>`;
- `host_info(host_id) -> HostInfo`;
- `monitor_watch(host_id) -> ()`: a 30 s lease.

> NOTE (lead): `monitor_sessions` / `SessionUsage` are outside T07; M11-T05 adds the type, command, FakeApi implementation and test.
> NOTE (lead): `Core.monitor` starts lazily on the first monitor call. Sampler callbacks capture independent `Arc<SettingsService>` / `Arc<HostService>` handles, never a Core lock: settings supply current Team limits and the worktree-root drive mount (`PathBuf` prefix, unknown → `None`); `HostService::list()` supplies every WSL row as (`wsl:<distro>`, distro), including disabled rows (Docker Desktop rows are already hidden).

- [x] **Failing tests:**
  - `fake_monitor_snapshot_shape`;
  - `statusbar_defaults_include_show_monitor`;
  - `// S-VM-7` `watch_lease_expires`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- statusbar_defaults_include_show_monitor watch_lease_expires`;
  `npm --prefix ui test -- src/ipc`; `npm run check`.

### Task M11-T08 (U): Status bar chips and the sparkline popover

**Files:** `ui/src/features/statusbar/StatusBar.tsx`, `ui/src/features/statusbar/MonitorChips.tsx` (new),
`ui/src/state/monitor.ts` (new), `ui/src/ui/Sparkline.tsx` (new, hand-written SVG), `ui/src/i18n/settings/vm08.{vi,en}.ts` (new).

**Depends:** T07. **∥M10:** no (waits for T07, which waits for M10-T16/T23).

**Behaviour (S-VM-1):**
- Status bar, right: "CPU n% · RAM used/total GB · Đĩa n GB trống" for this computer (disk = the drive of the worktree root).
- Amber / red per S-VM-6; a click opens the host panel of this computer.
- The UI polls every 5 s only while visible (`window-visible` + `document.hidden`).

- [x] **Failing tests:** `StatusBar.monitor.test.tsx` (new, beside `StatusBar.tsx`; `// S-VM-1`):
  - hidden → no poll;
  - amber / red;
  - off in Settings → the chip is absent.
- [x] **Verify:** `npm --prefix ui test -- src/features/statusbar`; `npm run check`.

### Task M11-T09 (U): Hosts row numbers and the host panel

**Files:** `ui/src/features/sidebar/HostsSection.tsx`, `ui/src/features/hosts/HostPanel.tsx` (new),
`ui/src/i18n/settings/vm09.{vi,en}.ts` (new).

**Depends:** T08. **∥M10:** no (waits for T08).

**Behaviour:**
- S-VM-2: each Hosts row shows live CPU % and RAM %; a stopped WSL distro or stopped Docker shows "đã dừng" and is never
  started by the app; the row's info button opens the host panel.
- S-VM-3: the host panel shows per-core CPU bars, RAM, swap / page file, every disk (free / total), network rx / tx per
  second, uptime, a 1-hour CPU and RAM sparkline and the top sessions by RAM on that host. No temperatures.
- The panel renews its `monitor_watch` lease while it is open.

> NOTE (lead): "top sessions by RAM" in the host panel moved to M11-T10 (needs monitor_sessions from T05).

- [x] **Failing tests:** `HostPanel.test.tsx` (new; `// S-VM-2`, `// S-VM-3`):
  - per core;
  - disks;
  - "đã dừng";
  - the `monitor_watch` lease.
- [x] **Verify:** `npm --prefix ui test -- src/features/hosts src/features/sidebar`; `npm run check`.

### Task M11-T10 (U): Per-session usage in Details

**Files:** `ui/src/features/details/DetailsPane.tsx`, `ui/src/i18n/settings/vm10.{vi,en}.ts` (new).

**Depends:** T05, T07. **∥M10:** no (waits for T05 and T07).

**Behaviour (S-VM-4):** the session's CPU % and RAM over its whole process tree, in Details (and in the host panel). A remote
session shows "—".

- [x] **Failing tests:** `DetailsPane.usage.test.tsx` (new): a remote session shows "—".
- [x] **Verify:** `npm --prefix ui test -- src/features/details`; `npm run check`.

### Task M11-T11 (U): Low-resource warning in the create dialog, two presses

**Files:** `ui/src/features/create/CreateWorktreeDialog.tsx`, `ui/src/i18n/settings/vm11.{vi,en}.ts` (new).

**Depends:** T07, after M10-T19. **∥M10:** no.

**Behaviour (S-VM-6):** while a warning is on (CPU ≥ 90 % over 60 s, free RAM or free disk below the Team thresholds), the
dialog shows it and Create takes two presses. Create is never blocked (S-TEAM-8: never refused); workers keep queuing.

- [x] **Failing tests:** `CreateWorktreeDialog.lowres.test.tsx` (new; `// S-VM-6`).
- [x] **Verify:** `npm --prefix ui test -- src/features/create`; `npm run check`.

---

## Phase 2: remote hosts (Terminal sessions)

### Task M11-T12 (L, live): Spike S3, remote hosts

**Files:** `docs/architecture/PROTOCOLS.md` (new § "Remote hosts"), `fixtures/protocol/remote/`.

**Depends:** T00. **∥M10:** yes.

Measure and record:
1. WSL, SSH and Docker in a ConPTY;
2. tmux;
3. the login check;
4. the VS Code Remote URI;
5. the WSL localhost forward;
6. `ssh -L`.

- [x] **Failing tests:** none (a spike): measured and recorded.
- [x] **Verify:** PROTOCOLS § "Remote hosts" answers 1–6; fixtures committed. T02, T06 and T14–T24 read it.

### Task M11-T13: (empty slot)

No task. The id stays unused so that the numbers keep their meaning (CEO ruling, 19/11/2026).

### Task M11-T14 (R): Migration, remote host kinds, work folder, SSH aliases
> NOTE (T12): read PROTOCOLS "Remote hosts" › "Consequences for M11 tasks" first; its DIFFERS items override this task's text (ssh_aliases is [] without config; read no other .ssh file; parse_wsl_list fixture).

**Files:**
- `crates/ac-core/src/db/migrations/00NN_hosts_remote.sql` (new; **NN = the next free number when T14 runs: 0019 or later,
  never 0018**);
- `crates/ac-core/src/db/mod.rs` (registers the migration: `M::up(include_str!("migrations/…"))`);
- `crates/ac-core/src/hosts.rs` → `crates/ac-core/src/hosts/mod.rs`;
- `crates/ac-core/src/model.rs` (`HostKind`, `Host`);
- `src-tauri/src/commands/hosts.rs`, `src-tauri/src/main.rs`;
- `ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.hosts.test.ts` (the FakeApi test; the file exists);
- the generated `ui/src/bindings/` (`cargo test -p ac-core --all-features export_bindings`).

**Depends:** T12; after M10-T23. **∥M10:** no. **Flags:** security review, migration / DB.

> NOTE (T00, read at 363dc33): the highest migration on `main` is 0017.
> NOTE (lead): migration took 0019; the 0018 reservation is released (CEO 13:01): a revived rust/db-r3-tools takes the next free number and appends at the end.

**Interfaces:**
- The migration adds: host kind ssh / docker, `target`, `work_root`, and `project_hosts`.
- `HostKind` gains `Ssh` and `Docker`, and `Host` gains `target` and `work_root` (planner-level: the dev may refine them in
  this block before the red tests; `Host` is `{ id, kind, name, distro, enabled }` at 363dc33):
  ```rust
  pub enum HostKind { Local, Wsl, Ssh, Docker }   // snake_case
  pub struct Host { pub id: String, pub kind: HostKind, pub name: String, pub distro: Option<String>, pub enabled: bool,
                    pub target: Option<String>, pub work_root: Option<String> }
  ```
- IPC (ARCHITECTURE §13.3): `hosts_add_ssh(alias) -> Host`, `hosts_add_docker(container) -> Host`, `host_update(id, patch) -> Host`,
  `ssh_aliases() -> Vec<String>`.
- `ssh_aliases()` reads `Host` lines of `~/.ssh/config` only, with no wildcards.
- A `target` (SSH alias, container name) matches `^[A-Za-z0-9][A-Za-z0-9._@-]{0,63}$`. An alias that starts with `-` would
  become `-oProxyCommand`.

- [x] **Failing tests:**
  - `target_rejects_dash_space_meta`;
  - `ssh_config_aliases_only`;
  - `migration_keeps_rows`;
  - `fake_hosts_add_ssh_and_docker` (`ui/src/ipc/fake.hosts.test.ts`: the FakeApi `hosts_add_ssh` and `hosts_add_docker`
    each add a host of the right kind and return it).
- [x] **Verify:** `cargo test -p ac-core --all-features -- target_rejects_dash_space_meta ssh_config_aliases_only migration_keeps_rows`;
  `npm --prefix ui test -- src/ipc/fake.hosts.test.ts`; `npm run check`.

**Review:** security (alias / container name); migration on a database that has rows.

### Task M11-T15 (R): `hosts/exec.rs`, `host_argv` and `sh_quote`, SSH probing
> NOTE (T12): read PROTOCOLS "Remote hosts" › "Consequences for M11 tasks" first; its DIFFERS items override this task's text (--cd missing folder is no error: needs guard; sh_quote table; exit codes).

**Files:**
- `crates/ac-core/src/hosts/exec.rs` (new);
- `crates/ac-core/src/hosts/mod.rs` (`pub mod exec;`);
- `crates/ac-core/src/monitor/remote.rs` (SSH probing; T06's private argv builder is replaced by `host_argv`).

**Depends:** T14, T06. **∥M10:** no. **Flags:** security review.

**Interfaces** (ARCHITECTURE §13.4): `host_argv`, `sh_quote`.
- WSL: `wsl.exe -d D --cd C --exec …`; Docker: `docker exec -w C name …` (no shell).
- SSH: `ssh.exe -o BatchMode=yes -o ConnectTimeout=8 -- alias <each arg single-quoted>`.
- The target matches `^[A-Za-z0-9][A-Za-z0-9._@-]{0,63}$`; the probe script is a constant; user and agent text is never
  spliced into a script.

**Probe step (after `host_argv` is green):**
- SSH probing: the long-lived probe process of T06 also starts for an SSH host, with its argv from `host_argv` and the same
  constant script (S-VM-7: BatchMode, no prompt, no credential file read).
- Replace T06's private WSL / Docker argv builder with `host_argv`, so that one builder is left. T06's `probe_argv_wsl_no_shell`,
  `probe_argv_docker_no_shell` and `probe_target_regex` go with the builder: `wsl_uses_exec_no_shell`, `docker_exec_no_shell`
  and T14's `target_rejects_dash_space_meta` cover the same rules.

- [x] **Failing tests:**
  - `sh_quote_injection_table`;
  - `wsl_uses_exec_no_shell`;
  - `ssh_batchmode_and_double_dash`;
  - `docker_exec_no_shell`;
  - `probe_uses_host_argv` (the probe argv of a WSL, a Docker and an SSH host equal the output of `host_argv`; no other
    builder is left in `monitor/remote.rs`).
- [x] **Verify:** `cargo test -p ac-core --all-features -- hosts::exec probe_uses_host_argv`; `npm run check`.

**Review:** security (remote argv); a grep shows `host_argv` is the only builder of a remote argv.

### Task M11-T16 (R): Preflight
> NOTE (T12): read PROTOCOLS "Remote hosts" › "Consequences for M11 tasks" first; its DIFFERS items override this task's text (df is virtual: min with Windows drive; skip /mnt/ hits; user-action preflight).

**Files:**
- `crates/ac-core/src/hosts/preflight.rs` (new);
- `crates/ac-core/src/hosts/mod.rs` (`pub mod preflight;`);
- `crates/ac-core/src/monitor/mod.rs` (`Preflight`, `SignedIn`);
- `src-tauri/src/commands/hosts.rs` (`host_preflight`), `src-tauri/src/main.rs`;
- `ui/src/ipc/{api,tauri,fake,seed}.ts` (the FakeApi of `host_preflight`), `ui/src/ipc/fake.hosts.test.ts` (the FakeApi test);
- the generated `ui/src/bindings/` (`cargo test -p ac-core --all-features export_bindings`).

**Depends:** T15. **∥M10:** no.

**Interfaces:** `host_preflight(id) -> Preflight` (ARCHITECTURE §13.3). S-VM-9, per host: reachable, git, claude, codex
(versions), signed in, tmux, free disk of the work folder. A session cannot be created on a host whose preflight fails,
and the reason is shown. A timeout fails closed. The fields are planner-level: the dev may refine them in this block before
the red tests.
```rust
pub struct SignedIn { pub claude: Option<bool>, pub codex: Option<bool> }
pub struct Preflight { pub ok: bool, pub reachable: bool, pub git: Option<String>, pub claude: Option<String>, pub codex: Option<String>,
                       pub signed_in: SignedIn, pub tmux: Option<String>, pub free_disk_gb: Option<f32>, pub reason: Option<String> }
```

- [x] **Failing tests:** (`// S-VM-9`)
  - `parse_preflight_output` (the T12 fixture);
  - `fails_closed_on_timeout`;
  - `fake_host_preflight_shape` (`ui/src/ipc/fake.hosts.test.ts`: the FakeApi `host_preflight` returns a `Preflight` with every
    field of §13.2).
- [x] **Verify:** `cargo test -p ac-core --all-features -- parse_preflight_output fails_closed_on_timeout`;
  `npm --prefix ui test -- src/ipc/fake.hosts.test.ts`; `npm run check`.

### Task M11-T17 (R): Git and worktree on a host
> NOTE (T12): read PROTOCOLS "Remote hosts" › "Consequences for M11 tasks" first; its DIFFERS items override this task's text (no git version gate; Files path starts stopped distro; use T15 guard).

> DECISION (2026-11-21): Store a distinct remote path for each selected repository and host, including group projects.
> Migration 0021 copies an old mapping when its project has exactly one repository. Worktrees persist the remote
> repository used at creation. Old worktrees remain local even if their session stored a remote host ID.
> Removal requires the app-owned path and exact canonical descendant, and uses unforced Git without a recursive
> filesystem fallback. Retrying an already removed worktree does not delete its branch. Automatic cleanup stays local.
> T18 enables the remote terminal lifecycle. T22 adds repository-path entry and host controls to the UI.

> REVIEW FOLLOW-UP (2026-11-21): Deletion checks a readable/searchable canonical
> root, exact direct child, physical checkout, matching common Git directory and linked-worktree registration,
> including ignored files and immediate revalidation. Bound Changes reads (including no-index) use the same guard;
> WSL Files verifies ownership before UNC conversion for an already-running distro. Legacy local labels stay local.
> An atomic SQL condition refuses changing/clearing work_root while remote-backed sessions exist. Creation checks
> host existence/enabled state, the original raw work_root and selected repo-host path in the same database lock
> as insertion, after remote Git completes. No database mutex spans a remote process, including compensating
> removal after any check/query/insert failure; that removal uses the attempt's original validated root/repository.
> Uncertain remote add results log escaped host ID and worktree UUID for manual reconciliation; no guessed cleanup.
> A crash or uncertain transport result can leave an unrecorded worktree/branch, which the settings lock cannot track.
> A persisted remote transaction broker is outside T17. Lead verified the physical-top/backlink normalization
> correction in a disposable Windows Git Bash fixture with absolute and worktree.useRelativePaths=true backlinks.
> The in-repo TempDir fixture now exercises both formats, ignored data, actual deletion refusal for symlinks/wrong
> repositories, clean removal and missing retry, with fixture-only exit-code/stderr diagnostics. A fixture-only stat
> seam exercises POSIX writable/unreadable modes on Windows, where native chmod cannot produce mode 777.
> Add, verify/read and remove (including missing retry) share a fixed trusted_work_root check: canonical existing
> private root owned by the current UID or root; ancestors through / must have trusted ownership and no group/world
> write unless sticky. Shared/group-writable roots and untrusted parents are refused. Guarded reads retain their
> verified cwd through exec. Same-UID/root replacement remains a residual TOCTOU race; shell Git cannot eliminate it.
> Traceability remains limited to these fixture/guard paths, not live SSH/Docker/WSL or crash/transport reconciliation.

**Files:** `crates/ac-core/src/git/mod.rs`, `crates/ac-core/src/git/status.rs`, `crates/ac-core/src/git/diff.rs`,
`crates/ac-core/src/git/worktree.rs`, `crates/ac-core/src/sessions/hooks/worktree.rs`, `src-tauri/src/commands/git.rs`.
The selected-repository mapping also touches migration 0021, the host and session services, Files and cleanup guards,
the bounded process capture helper, the host/session commands and their TypeScript Api implementations.

**Depends:** T15. **∥M10:** no. **Flags:** data loss.

**Interfaces:** `git::Runner { Local, Host }`. S-VM-10: the worktree is created on the host under its work folder
(`work_root`), from the project's repo path on that host; Changes works through git on the host; the Files tab works on
WSL only. A remote worktree is deleted only under the host's `work_root`.

- [x] **Failing tests:** (`// S-VM-10`)
  - `runner_local_unchanged`;
  - `remote_worktree_under_work_root_only`;
  - `remote_delete_outside_root_refused`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- runner_local_unchanged remote_worktree_under_work_root_only remote_delete_outside_root_refused`;
  `npm run check`.

**Review:** data loss: a delete outside `work_root` is refused.

### Task M11-T18 (R): Remote Terminal session, tmux, reconnect and quick terminal
> NOTE (T12): read PROTOCOLS "Remote hosts" › "Consequences for M11 tasks" first; its DIFFERS items override this task's text (wsl exit 0 ended, 1 terminated; has-session reconnect, never new-session -A; remain-on-exit).
> NOTE (lead): "Terminal nhanh" moves to M11-T18 (it is a remote Terminal session; T20 has no remote spawn).

**Files:** `crates/ac-core/src/sessions/terminal.rs`, `crates/ac-core/src/sessions/hooks/lifecycle.rs`,
`src-tauri/src/commands/sessions.rs` (`session_reconnect`), `src-tauri/src/main.rs`,
`ui/src/ipc/{api,tauri,fake,seed}.ts` (the FakeApi of `session_reconnect`), `ui/src/ipc/fake.reconnect.test.ts` (new: the FakeApi
test; named after the command, as `fake.send.test.ts`, `fake.sleep.test.ts` and `fake.permission.test.ts` are).

**Depends:** T16, T17, M10-T24. **∥M10:** no. **Flags:** security review.

**Interfaces implemented:** `session_reconnect(id) -> ()` and
`host_quick_terminal(id, cols, rows, on_data: Channel<PtyChunk>) -> String` (the ephemeral PTY key;
ARCHITECTURE §13.3–13.4). S-VM-11:
- a remote Terminal session runs inside tmux named `ac-<last8>` (the last eight hexadecimal digits of the session UUID),
  in an isolated socket named `ac-<full-session-UUID>`; all operations use that socket and exact session targets;
- explicit launch checks preflight, persisted worktree ownership and the remote work root before creating the workload;
  reconnect checks the existing session and attaches only, never creates a replacement;
- a dropped SSH connection (exit 255) becomes `disconnected`; opening/listing a session stays offline, and restart recovery
  uses persisted `worktrees.remote_repo_path` ownership rather than the host label and never auto-attaches;
- host quick terminal is a direct ephemeral interactive shell under the validated host work root, with no durable session,
  worktree or tmux server. Api, Tauri and FakeApi expose it; T22 supplies the host-panel renderer and controls;
- persisted ownership also guards remote worktree deletion. Deletion stops the owned workload first and refuses unsafe
  paths; host removal is blocked while referenced, and its work root cannot change while remote worktrees use it;
- app shutdown stops local transports/jobs only, leaves remote tmux alive and sends no remote cleanup operation.

**Accepted follow-up:** T22 owns the create host picker, host chip, reconnect controls and host quick-terminal renderer.
No live WSL/SSH/Docker host verification was performed for T18; T24 retains real-host verification. The historical T12
`remain-on-exit` note is not a claim of live-verified T18 behavior.

- [x] **Failing tests:** (`// S-VM-11`)
  - `remote_terminal_argv_tmux`;
  - `ssh_255_is_disconnected`;
  - `restart_never_reattaches`;
  - `fake_session_reconnect` (`ui/src/ipc/fake.reconnect.test.ts`: the FakeApi `session_reconnect(id)` resolves).
- [x] **Verify:** `cargo test -p ac-core --all-features -- remote_terminal_argv_tmux ssh_255_is_disconnected restart_never_reattaches`;
  `npm --prefix ui test -- src/ipc/fake.reconnect.test.ts`; `npm run check`.

**Review:** security (remote spawn, isolated tmux socket and exact target, persisted ownership and deletion guards).
T18 completion records the lead-authorized backend/review checks; this documentation pass does not rerun Cargo or claim
live-host verification.

### Task M11-T19 (R): Listening ports and port forward
> NOTE (T12): read PROTOCOLS "Remote hosts" › "Consequences for M11 tasks" first; its DIFFERS items override this task's text (ss -ltnH formats; Mở via localhost, default config only; ssh -L unmeasured).

**Files:**
- `crates/ac-core/src/hosts/ports.rs` (new);
- `crates/ac-core/src/hosts/mod.rs` (`pub mod ports;`);
- `crates/ac-core/src/monitor/mod.rs` (`ListeningPort`);
- `src-tauri/src/commands/hosts.rs`, `src-tauri/src/main.rs`;
- `ui/src/ipc/{api,tauri,fake,seed}.ts` (the FakeApi of `host_ports`, `port_forward`, `port_forward_stop`),
  `ui/src/ipc/fake.hosts.test.ts` (the FakeApi test);
- the generated `ui/src/bindings/` (`cargo test -p ac-core --all-features export_bindings`).

**Depends:** T15. **∥M10:** no. **Flags:** security review.

**Interfaces** (ARCHITECTURE §13.3): `host_ports(id) -> Vec<ListeningPort>`, `port_forward(id, port) -> u16`,
`port_forward_stop(id, port) -> ()`. `ListeningPort` is planner-level: the dev may refine it in this block before the red tests.
```rust
pub struct ListeningPort { pub port: u16, pub address: String, pub process: Option<String> }
```
S-VM-12: the host panel lists listening TCP ports; "Mở" opens `http://localhost:<port>`:
- WSL: directly;
- SSH: through a forward bound to 127.0.0.1 that ends with the app;
- Docker: published ports only.

- [x] **Failing tests:** (`// S-VM-12`)
  - `parse_ss_ltn`;
  - `forward_binds_loopback_only`;
  - `forward_in_job`;
  - `fake_port_forward_loopback` (`ui/src/ipc/fake.hosts.test.ts`: the FakeApi `port_forward` returns a local port number for
    127.0.0.1, and `port_forward_stop` resolves).
- [x] **Verify:** `cargo test -p ac-core --all-features -- parse_ss_ltn forward_binds_loopback_only forward_in_job`;
  `npm --prefix ui test -- src/ipc/fake.hosts.test.ts`; `npm run check`.

**Review:** security (the forward binds 127.0.0.1 only); the forward process sits inside `JobGuard`.

### Task M11-T20 (R): Open in VS Code Remote (quick terminal belongs to T18)
> NOTE (T12): read PROTOCOLS "Remote hosts" › "Consequences for M11 tasks" first; its DIFFERS items override this task's text (absolute paths only; attached-container spelling open, best effort; forms only believed).
> NOTE (lead): "Terminal nhanh" moves to M11-T18 (it is a remote Terminal session; T20 has no remote spawn).

**Files:**
- `crates/ac-core/src/open.rs`, `crates/ac-core/tests/open_editor.rs` (fake launcher);
- `crates/ac-core/src/hosts/mod.rs`, `crates/ac-core/src/hosts/exec.rs`, `crates/ac-core/src/hosts/ports.rs` (host lookup and shared validation);
- `src-tauri/src/commands/hosts.rs`, `src-tauri/src/main.rs` (IPC and registration);
- `ui/src/ipc/{api,tauri,fake}.ts`, `ui/src/ipc/fake.hosts.test.ts`;
- `docs/architecture/ARCHITECTURE.md`, `docs/plans/M11-vm-resources.md`, `docs/plans/ROADMAP.md`,
  `docs/product/TRACEABILITY.md` (generated only).

**Depends:** T15. **∥M10:** no. **Flags:** security review.

**Interfaces:** S-VM-13: "Mở trong VS Code" opens the worktree with VS Code Remote (WSL / SSH / attached container). "Terminal
nhanh" is not in this task (the NOTE above). The accessor names below are the ones the dev settled on, after reading `open.rs`:
- `open::vscode_remote_uri(host: &Host, path: &str) -> Result<String>`: `vscode-remote://<authority><path>`, the authority
  `wsl+<distro>`, `ssh-remote+<alias>` or `attached-container+<hex of {"containerName":"/<name>"}>` (the last one is best effort:
  not officially supported, PROTOCOLS answer 8), the path percent-encoded outside `A-Z a-z 0-9 - . _ ~ /`. The row is checked
  again on every call: this computer and a host that is switched off are refused, the name passes the rules of `host_argv`, and
  `path` is an absolute POSIX path that is the host's `work_root` or under it (normalized `/` segments: `/srv/w` is not under
  `/srv/w2`; `..` is refused).
- `open::open_remote_in_editor(host: &Host, path: &str) -> Result<()>`: `code --folder-uri <uri>`, the URI one argument, through
  the same `code` launcher and the same wait as `open_in_editor`.
- IPC `host_open_vscode(id: String, path: String) -> ()` and `Api.hostOpenVscode(id, path)` with its FakeApi
  (`fake_host_open_vscode`); no new ts-rs type. `HostService::open_vscode(id, path)` looks the host up by id.

> Supported exception (Windows batch launchers): `.cmd`/`.bat` (case-insensitive) remote opens are refused before spawn when
> a conservative command-line estimate exceeds cmd's 8191 UTF-16-unit limit: ASCII URI length + seven units per percent
> (Rust 1.96 batch escaping) + launcher OsStr length + 1024 units for fixed flags, quoting and the path prefix. The fixed
> error contains no path. Larger URIs require a non-batch launcher; short URIs and local opens retain their behavior.
> References: [Microsoft limit](https://learn.microsoft.com/en-us/troubleshoot/windows-client/shell-experience/command-line-string-limitation),
> [Rust 1.96.1 append_bat_arg](https://raw.githubusercontent.com/rust-lang/rust/1.96.1/library/std/src/sys/args/windows.rs).

- [x] **Implementation:** URI validation and encoding, host lookup, IPC registration, Api and FakeApi are implemented.
- [x] **Test implementation:** `// S-VM-13` `vscode_remote_uri_table` (rows for `wsl+`, `ssh-remote+`, `attached-container+<hex>`),
  path containment and target refusals, `vscode_remote_batch_length_limit`, `open_vscode_looks_the_host_up_by_id`,
  `fake_host_open_vscode` and persisted-name refusals. The fake launcher in `open_in_editor_runs_code_through_cmd` checks
  argument preservation (including encoded Unicode) and refusal of oversized batch arguments before spawn.
- [x] **Verify:** `cargo test -p ac-core --all-features vscode_remote_uri_table`; `npm run check`.

**Evidence boundary:** the fake launcher checks argument preservation and oversize refusal.
The attached-container URI is best effort. Actual VS Code, SSH, WSL and Docker compatibility remains open.
"Terminal nhanh" remains pending in T18.

**Review:** security (the VS Code Remote URI).

### Task M11-T21 (U): Settings › Hosts: add, enable, work folder, preflight
> NOTE (T12): read PROTOCOLS "Remote hosts" › "Consequences for M11 tasks" first; its DIFFERS items override this task's text (T16: user-action preflight only; T14: ssh_aliases is [] without config).

**Files:** `ui/src/features/settings/panes/hosts/index.tsx`, `ui/src/i18n/settings/vm21.{vi,en}.ts` (new).

The existing API covers discovery, preflight, adding and updating. Add `host_remove(id) -> ()` through HostService,
Tauri and FakeApi. The local computer and hosts referenced by sessions or project mappings cannot be removed.
Select Docker containers from the running list in `host_info("local")`.

**Depends:** T14, T16. **∥M10:** no (waits for T14, which waits for M10-T23).

**Behaviour (S-VM-8):** enable a detected WSL distro; add an SSH host by its alias from `~/.ssh/config`; add a running Docker
container; each has a work folder on the host; remove only deletes the row. A host shows its preflight result (S-VM-9).

- [x] **Failing tests:** `HostsPane.remote.test.tsx` (new; `// S-VM-8`).
- [x] **Verify:** `npm --prefix ui test -- src/features/settings/panes/hosts`; `npm run check`.

### Task M11-T22 (U): Host picker, host chip, reconnect, ports and VS Code in the panel
> NOTE (T12): read PROTOCOLS "Remote hosts" › "Consequences for M11 tasks" first; its DIFFERS items override this task's text (T18 reconnect, T19 Mở, T20 VS Code items apply).

**Files:** `ui/src/features/create/CreateWorktreeDialog.tsx`, `ui/src/features/hosts/HostPanel.tsx`,
`ui/src/features/chat/ChatHeader.tsx`, `ui/src/i18n/settings/vm22.{vi,en}.ts` (new).

**Depends:** T18–T21. **∥M10:** no.

**Behaviour:**
- the create dialog picks the host (only enabled hosts, S-CW-2);
- a host chip in the session header;
- "Kết nối lại" for a disconnected remote session (S-VM-11);
- the host panel lists listening ports with "Mở" (S-VM-12) and offers "Mở trong VS Code" and "Terminal nhanh" (S-VM-13).

- [x] **Failing tests:**
  - `CreateWorktreeDialog.host.test.tsx` (new);
  - `HostPanel.ports.test.tsx` (new).
- [x] **Verify:** focused create, hosts, ChatHeader, sidebar SessionCard, Terminal and Modal tests (lead): `Test Files 19 passed (19)`, `Tests 252 passed (252)`; typecheck and diff-check exit 0.

The Edge preview exercised six synthetic sessions across WSL and SSH at 1440 × 900 and 960 × 600 in light and
dark mode. It checked explicit reconnect, SSH port forwarding through FakeApi, temporary PTY cleanup, branch
selection, and a host disabled during creation. The UI/docs merge gate covers root checks, traceability, typecheck,
and the full UI suite. Real hosts are tracked in T24.

---

## Phase 3: teams on a host, live runs, closeout

### Task M11-T23 (R): Workers on the lead's host; admission uses that host's load
> NOTE (T12): read PROTOCOLS "Remote hosts" › "Consequences for M11 tasks" first; its DIFFERS items override this task's text (free disk: min with Windows drive (T16); RAM is VM-wide (T06)).

> BLOCKED: `sessions/mod.rs` refuses remote Team session creation and `sessions/terminal.rs` rejects team
> metadata for remote Terminal launches. `team/http.rs` accepts traffic on Windows loopback and validates the HTTP
> Host header. `team/launch.rs` uses Windows-local configuration, `curl.exe`, and callback addresses.
> A revised task needs remote lead startup, an authenticated Team connection, and per-host resource admission.

**Files:** `crates/ac-core/src/team/` (the files where `admit` is called).

**Depends:** M10-T28, T18. **∥M10:** no.

**Behaviour (S-VM-14):** a team lead on a remote host runs its workers on the same host; admission uses that host's free
RAM and disk. Workers on a different host than the lead's are out (Rejected; M12).

- [ ] **Failing tests:** (`// S-VM-14`)
  - `worker_inherits_lead_host`;
  - `admit_uses_host_load`.
- [ ] **Verify:** `cargo test -p ac-core --all-features -- worker_inherits_lead_host admit_uses_host_load`; `npm run check`.

### Task M11-T24 (L, live): Live runs, CPU budget, closeout
> NOTE (T12): read PROTOCOLS "Remote hosts" › "Consequences for M11 tasks" first; its DIFFERS items override this task's text (needs user-installed claude, codex; no Docker or SSH here; never wsl --shutdown).

> BLOCKED: Depends on T23 and an isolated WSL test distro with native, authenticated Claude and Codex (PROTOCOLS).
> The WSL inventory listed `Ubuntu` and `Ubuntu-22.04` without starting them. Native CLI availability and sign-in
> still need verification. Docker CLI, Docker Desktop service, and `.ssh/config` were absent on this machine.
> The live run and 10-minute idle CPU measurement remain open.

**Files:** `crates/ac-core/tests/live_remote.rs` (new, `#[ignore]`, runs with `AC_LIVE=1`), docs.

**Depends:** all.

1. Live runs on a WSL Ubuntu distro and on Docker.
2. The CPU budget: idle for 10 minutes, 2 remote hosts watched, the app's CPU average is below 1 % of one core. The lead
   measures it with a `Get-Process` CPU delta.

- [ ] **Verify:** `$env:AC_LIVE='1'; cargo test -p ac-core --all-features --test live_remote -- --ignored --nocapture` is green.
  Paste the measured CPU figure and the pass lines into the task.
- [ ] Every S-VM gap line removed; `node scripts/traceability.mjs --check` green.
- [ ] ROADMAP ticked.
- [ ] CEO re-runs `npm run check`.
