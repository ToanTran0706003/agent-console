# M14 — Vận hành máy Ubuntu (Ubuntu host operations) Implementation Plan

Running the Ubuntu hosts that agents work on: prepare a WSL or SSH host in one click, start, stop, export, import and
clone a WSL distro, back up the work before a risky action, suggest a host and hold workers by load, find the dev servers
that sessions start, and free disk space on a host. Every action runs on a click, and the destructive ones are guarded.

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development or superpowers:executing-plans.
> Steps use checkbox (`- [ ]`) syntax.

**Goal:**
- Prepare (S-OPS-1, 2): a read-only check of what a host needs, and an install terminal for tmux, git and the work folder.
- WSL distros (S-OPS-3..5): list, start, stop (terminate), export, import and clone, with no replace and no unregister.
- Backups (S-OPS-6, 7): a git work backup of a host's worktrees, offered before stop, reboot and cleanup; the distro export
  as a full backup.
- Load (S-OPS-9, 10): a host suggestion in Create worktree, and workers that wait while the lead's host is CPU-bound.
  The remote-lead part waits for M11-T23 (BLOCKED).
- Dev servers (S-OPS-11): listening ports matched to their session, with Mở through the M11 port code.
- Disk (S-OPS-12, 13): what is big on a host, and an allowlist cleanup that the user confirms item by item.
- Safety (S-OPS-8, 14): the S-UB-8 busy check and holds, confirms with counts, logs, injected runners, live opt-in.

**Done criteria:**
- No test starts `wsl.exe`, reads `~/.ssh` or touches a real distro: `ops::tests::no_wsl_exe_outside_runner` (a grep
  test), plus the recording runner in every ops test.
- The destructive actions are refused while an agent works, and when the confirmed count or size is stale:
  `stop_refused_while_working`, `stop_refused_on_changed_count`, `cleanup_refused_on_changed_total`.
- Cleanup deletes only scanned allowlist items that pass the host-side re-check: `cleanup_script_rechecks_each_path`,
  `symlink_and_foreign_owner_skipped` (fixtures; live in T19).
- `npm run check` is green, and `node scripts/traceability.mjs --check` passes with S-OPS-1..14 covered or accepted.

**Architecture:**
- **Pure decisions and parsers**, tested without processes:
  - `valid_distro_name`, the `wsl -l -v` reader (reused from M11), and the export, import and clone argv;
  - `backup_need`, the provision report parser, `rank_hosts`, `parse_ss_ltnp`, `parse_netstat_ano`, and the dev server
    owner match;
  - the disk scan parser and the cleanup item check.
- **Remote reads and actions** each go through one constant script sent with `host_argv` (§13.4) and through `HostGate`
  (M13-T03). Paths and keys are only arguments. The scripts are the provision check (T07), the provision install (T07, in
  a PTY), the work backup (T04), the disk scan (T12) and the cleanup (T13).
- **Local programs** (`wsl.exe`, `netstat.exe`) start through the `OpsRunner` seam (T03), with `CREATE_NO_WINDOW`.
- **New core pieces:** `crates/ac-core/src/ops/` (`mod.rs`, `wsl.rs`, `backup.rs`, `provision.rs`, `placement.rs`,
  `devservers.rs`, `disk.rs`); `QueueReason::HighCpu` in `admit.rs`; `hold_for_op` and `working_on` in
  `hosts/maintenance.rs` (M13-T14). Their ts-rs types live in the module that owns them.
- **IPC** for M14 goes in one new command file, `src-tauri/src/commands/ops.rs`. Long actions are jobs that the UI polls;
  there is no new event.
- **One migration** (T02): the `backups` table.

**Tech stack:** Rust (ac-core, rusqlite, the existing `proc`, `hosts::exec`, `HostGate`, `git::Runner`, `TerminalRuntime`,
`MonitorService`, `Forwards`), Tauri 2, React 19 + TS, Vitest. On hosts: `sh`, `git`, `tar`, `du`, `find`, `ss`, `rm`,
`apt-get`, `sudo` (typed by the user only). On Windows: `wsl.exe`, `netstat.exe`, `ssh.exe`. **No new crate, no new
windows-sys feature and no npm package.** ARCHITECTURE §1 is unchanged.

**Spec:** `docs/product/SPEC.md` §22 S-OPS-1..14 (added by T00; the §0 out-of-scope line and the last line of §21 amended).
Reused: S-VM-6, 7, 8, 9, 10, 12, 14; S-UB-2, 3, 7, 8, 10, 14, 15; S-TEAM-8.

**Source:** the M14 proposal of the M13 plan ("M14 – Vận hành máy Ubuntu") and SPEC §21, approved by the user on
22/11/2026 with six items: provisioning, WSL distro management, backups before a risky action, worker placement by load,
dev server detection, disk cleanup.

## CEO rulings

The user approved M14 on 22/11/2026 ("duyệt hết"). The CEO took every recommended default for Q1–Q11 (bottom of this
file); each is binding:

- Q1 no delete and no import over an existing distro in M14; import and clone go to a new name only.
- Q2 plain `.tar`. Q3 exports under the app data `backups\wsl\`, imported distros under `wsl\<name>\`, each with an optional folder picker.
- Q4 provisioning installs only tmux, git (`apt-get install --no-upgrade`) and the work folder, in an app terminal where the user types the
  sudo password; never `wsl -u root`; Claude, Codex, sign-in and git identity are copy-only commands.
- Q5 cleanup deletes only the allowlist (git-ignored `target/` and `node_modules/` in app worktrees with no live process, `~/.cache`, the npm
  cache, the Cargo registry cache, the Trash, the user's own `/tmp` entries older than 7 days); no sudo, no `apt clean`, no `docker prune`.
- Q6 no WSL disk compaction, a note only. Q7 workers wait while the lead's host is CPU-bound, using the existing ≥ 90 % over 60 s warning;
  unknown CPU never holds a worker. Q8 suggest a host only ("Dùng máy này"), never pre-select.
- Q9 dev servers on this computer through `netstat.exe -ano`. Q10 work backup ≤ 2 GB, untracked files over 100 MB skipped and named, kept
  until the user deletes them. Q11 stopping a distro: two presses plus the count of sessions that will be lost.

## Global Constraints

- AGENTS.md applies in full:
  - test first;
  - exact names;
  - ts-rs for every IPC type;
  - FakeApi for every new command in the same task;
  - `t()` with vi and en keys;
  - `ac-core` without tauri;
  - `CREATE_NO_WINDOW`;
  - `PathBuf` only (export, import and backup paths, the app data folder).
- **No new dependency unless ARCHITECTURE §1 lists it.** Every program used is already on the machine.
- **Each UI task owns its i18n fragment** `ui/src/i18n/settings/op<nn>.{vi,en}.ts` (glob-merged), as M13 did with `ub<nn>`.
- **Tests never touch the user's real WSL distros or `~/.ssh`.**
  - Every process of `ops/` starts through `OpsRunner` (T03), and every test injects a recording runner.
  - No test reads or writes any `.ssh` file. The only `.ssh` read in the app stays the M11 alias list.
  - Live tests (`AC_LIVE=1`, `#[ignore]`) run only on a disposable host named in `AC_LIVE_OPS_HOST`: an SSH alias, or a
    WSL distro named `ac-test-*`. They refuse this computer, the default distro and every other name
    (`live_guard_refuses_user_distro`).
  - Stop, import, clone and cleanup live tests also need `AC_LIVE_OPS_DESTRUCTIVE` equal to that host name. Distros they
    create are named `ac-test-*`, and the test unregisters them itself.
  - Never `wsl --shutdown`, and never `wsl --terminate` or `--unregister` on a distro that is not `ac-test-*`, in any test.
- **Destructive operations** (distro stop, cleanup delete, provision install, and the M13 reboot):
  - always need an in-app confirm with two presses that says exactly what will happen (target, sessions that become lost,
    paths and sizes);
  - send the count or size that the user saw, and the core refuses when it changed;
  - take a backup first where the action can lose data (`backup_need`: `Required` blocks without a fresh complete backup;
    `Offered` is a default-on step when worktrees are dirty);
  - are refused while agent sessions on that host are working, reusing the M13 maintenance check (S-UB-8, M13-T14);
  - hold the S-UB-8 holds while they run.
- **Never** reboot or stop this computer. Never auto-delete, auto-backup, auto-place or auto-forward. Never write
  `~/.ssh/config` (M13 Q4). Never unregister a distro or import over one (Q1). No `sudo` except the user's own typing in the
  provision PTY.
- **Remote exec:** every remote command goes through `host_argv` and `HostGate`. Each script is a `const`, and paths, keys,
  refs and names are `$1…`, never spliced into it. SSH keeps `BatchMode=yes`, except the provision PTY, which needs a TTY
  for sudo's prompt and is built the way the M11 quick terminal is.
- **Logging:** every action writes one `ops_log` line (M13-T03) with fixed action and outcome keys, counts and sizes. Never
  a path, a password, typed text, a command line or terminal output. Each security task greps its diff for logging of
  `pty_write` data, paths or command lines.
- **UI:** no browser `alert`, `confirm` or `prompt`. Every string goes through `t()` with vi and en keys. No reference-app name in any
  string, name or comment that M14 adds.
- **Windows target:** `std::path::PathBuf`, never string-joined paths; spawn with `CREATE_NO_WINDOW`; long processes sit in
  a `JobGuard`, so they die with the app.
- **Traceability:**
  - T00 adds every S-OPS id with an "Accepted gap: planned in M14-Tnn" line;
  - the task whose test names the id deletes its gap line and regenerates `docs/product/TRACEABILITY.md`.
- **Lanes:**
  - **R** = Rust worker, **U** = UI worker, **L** = lead/CEO (docs, spike, live runs);
  - the UI lane is serial;
  - "∥M13" in the table below = **yes** only if the task touches no file of an open M13 task (T10, T12–T27) **and** waits for
    no such task. `src-tauri/src/main.rs`, `ui/src/ipc/*` and the generated bindings count as shared. ROADMAP marks M14
    with the letter G for this.

## Edge cases (each has a red test in the task named)

- **A distro stopped by someone else mid-action:** export and backup fail with the reason, and the partial file is
  deleted. T06 `export_failure_deletes_partial`; T04 `backup_cut_short_never_complete`.
- **Name collisions:** an import or clone to a name in use is refused before any process starts. T06
  `import_refuses_existing_name_before_running`.
- **Low Windows disk:** an export or clone that would not fit is refused with both numbers. T06 `export_needs_free_space`.
- **Count changed between dialog and press:** a new session appeared on the distro → refused, "kiểm tra lại". T05
  `stop_refused_on_changed_count`.
- **Scan gone stale or items changed:** the cleanup is refused. T13 `cleanup_refused_on_stale_scan`,
  `cleanup_refused_on_changed_total`.
- **A path swapped for a symlink between scan and delete:** skipped on the host. T13 `symlink_and_foreign_owner_skipped`.
- **A build folder of a live session:** not cleanable. T12 `live_session_build_dir_not_cleanable`.
- **tmux running while provisioning:** `--no-upgrade`, and refused while agents work. T07
  `provision_script_never_upgrades`.
- **The app closes during a job:** the process dies with its `JobGuard`, and the start-up sweep deletes the incomplete
  backup. T04 `startup_sweeps_incomplete`.
- **A double click** on stop, cleanup or export starts one action. T03 `second_op_on_host_refused`.
- **No reading for a host:** never suggested. T08 `no_fresh_reading_not_suggested`.
- **Unknown CPU:** never blocks a worker. T08 `unknown_cpu_never_queues`.
- **A port of another user** (SSH, `ss -p` hides its pid): listed as "ngoài app", never guessed. T10
  `foreign_socket_has_no_owner`.

## Risk flags

| Flag | Where |
|---|---|
| Security review | T03 (the seam, guard and holds); T05, T06 (`wsl.exe` argv from names and paths); T07 (provision PTY with sudo); T10, T11 (pid and owner parsing); T12, T13 (scan and delete scripts) |
| Data loss | T04 (the backup must be whole or marked incomplete); T05 (stop cuts every session on the distro); T06 (import or clone must never replace a distro; cancel must leave nothing); T13 (cleanup deletes) |
| Migration / DB | T02 |
| Process leaks | export, import, clone and backup jobs sit in a `JobGuard`; the provision PTY is ephemeral like the quick terminal; the 20 s dev server read stops when the host is no longer watched |
| User's WSL | T01 and T19 run only on `AC_LIVE_OPS_HOST`; T19 has `live_guard_refuses_user_distro`; every other task uses the recording runner |

## Review Focus

1. **Nothing destructive without the user.**
   - Stop, cleanup and install act only on a click, after a two-press confirm whose count or size the core checks again.
   - Tests: T05 `stop_refused_on_changed_count`; T13 `cleanup_refused_on_changed_total`; T03
     `guard_refuses_while_working`; T12 `scan_never_runs_by_itself`.
2. **Injection.**
   - The five constant scripts take data as arguments only. A distro name, path or key from the UI is validated before it
     reaches an argv.
   - Tests: T05 `distro_name_table`; T06 `import_argv_paths_are_arguments`; T07 `provision_keys_allowlist`; T12
     `disk_scan_script_constant_read_only`; T13 `cleanup_script_constant`.
3. **The right target.**
   - Stop names a distro from the current list. Cleanup deletes only scanned allowlist items, re-checked on the host
     (symlink, owner, root, git-ignored). A dev server belongs to a session only by pid ownership.
   - Tests: T05 `stop_needs_listed_distro`; T13 `cleanup_script_rechecks_each_path`; T11 `owner_by_session_tree_only`.
4. **No lost work (data loss).**
   - A backup is complete or marked incomplete and swept. Import and clone never replace. A failed backup stops the
     action.
   - Tests: T04 `backup_cut_short_never_complete`, `failed_backup_stops_action`; T06
     `import_refuses_existing_name_before_running`, `cancel_leaves_no_folder`.
5. **Tests never touch the user's machine.**
   - Tests: T03 `no_wsl_exe_outside_runner`; T19 `live_guard_table`.

## Lanes and waves

| Task | Lane | Goal | Depends | ∥M13 | Flags |
|---|---|---|---|---|---|
| T00 | L | Docs: SPEC §22 + §0 line, ARCHITECTURE §16, plan, ROADMAP, TRACEABILITY gap lines | – | yes | – |
| T01 | L | Spike S5 on a disposable host: `wsl --export/--import/--terminate`, `ss -ltnp`, `du`, git bundle to stdout, sudo prompt in a PTY | T00 | yes | user's WSL |
| T02 | R | Migration (next free number): `backups` | T00 | yes | DB |
| T03 | R | `ops/mod.rs`: `OpsService`, `OpsRunner`, guard, holds, jobs, `ops_jobs`, `ops_job_cancel` + FakeApi | T00; M13-T14 | no (ipc) | SEC |
| T04 | R | `ops/backup.rs`: work backup, `backup_need`, list, delete, sweep + FakeApi | T02, T03; M13-T13 (dirty count) | no (ipc) | data |
| T05 | R | `ops/wsl.rs`: list, start, stop + FakeApi | T03, T04 | no (ipc) | SEC · data |
| T06 | R | `ops/wsl.rs`: export, import, clone jobs + FakeApi | T05, T04 | no (ipc) | SEC · data |
| T07 | R | `ops/provision.rs`: check script and report; install PTY + FakeApi | T01*, T03; M11-T16, M11-T18 | no (ipc) | SEC |
| T08 | R | `ops/placement.rs` + `placement_suggest`; `QueueReason::HighCpu` for local leads + FakeApi | T03; M11-T04 | no (ipc) | – |
| T09 | R | High CPU admission for a lead on a remote host | T08; **M11-T23 (BLOCKED)** | yes | – |
| T10 | R | `ops/devservers.rs`: `netstat`/`ss -ltnp` parsers, local owner by job, host listing, `dev_servers` + FakeApi | T03; M11-T05, M11-T19 | no (ipc) | SEC |
| T11 | R | Dev server owner on a remote host by the session tree | T10; M13-T16 | yes | SEC |
| T12 | R | `ops/disk.rs`: scan script, parser, cleanable rule, `disk_scan`, `disk_report` + FakeApi | T03 | no (ipc) | SEC |
| T13 | R | `ops/disk.rs`: `disk_cleanup`, item check, cleanup script + FakeApi | T12, T04 | no (ipc) | SEC · data |
| T14 | U | Host panel › Chuẩn bị máy: checklist, install terminal, copy commands | T07 | no | – |
| T15 | U | Settings › Hosts › WSL: list, start, stop dialog, export, import, clone, job progress | T05, T06 | no | – |
| T16 | U | Settings › Hosts › Sao lưu; the shared backup step in stop, cleanup and (after M13-T22) reboot | T04, T15; M13-T22 for reboot | no | – |
| T17 | U | Create worktree Gợi ý; dev server chip on the card, Details and host panel ports | T08, T10 | no | – |
| T18 | U | Host panel › Đĩa: scan, big items, cleanup dialog, report | T12, T13, T16 | no | – |
| T19 | L | Live on the disposable host (AC_LIVE + AC_LIVE_OPS_HOST; destructive parts behind AC_LIVE_OPS_DESTRUCTIVE) | all R tasks | – | user's WSL |
| T20 | L | Close the milestone | all | – | – |

\*T01 is BLOCKED (no disposable host). Tasks that read its answers use the plan's assumptions as named constants (comment
"assumption until M14-T01") and synthetic fixtures under `fixtures/protocol/ops/`, listed in its `README.md`.

**Waves:**
- **W0:** T00 → T01 (BLOCKED) ∥ T02; T03 after M13-T14.
- **W1:** T04 → T05 → T06; in parallel T07, T08, T10, T12.
- **W2:** T13; T11 after M13-T16; T09 after M11-T23.
- **W3** (UI, serial): T14 → T15 → T16 → T17 → T18.
- **W4:** T19 (BLOCKED) → T20.

**Parallel with M13** (no shared files, waiting for no open M13 task): T01, T02, and later T09 and T11 (they touch no IPC
file). Every other R task adds IPC and waits for the open M13 IPC tasks, or rebases on them.

**Verification:** R tasks run `cargo test -p ac-core --all-features -- <tests>`, and U tasks run
`npm --prefix ui test -- <file>`. Every task runs `npm run check`. Cargo takes one positional filter, so several go after
`--`.

## Rejected

- **Unregistering a distro, or importing over an existing one:** the only WSL actions that lose data for good. The user
  does them in a terminal. Q1.
- **Running `wsl -u root` to install packages without a password:** a root path into the user's distro that the app would
  own. The sudo prompt in a PTY is the same for WSL and SSH. Q4.
- **Installing Claude or Codex from the app** (`curl … | bash`, `npm i -g`): it runs third-party code as the user, and
  sign-in needs the user anyway. Copy only. Q4.
- **Deleting any big folder from the scan:** only allowlist kinds can be deleted; the rest get Copy path. Q5.
- **Compacting a WSL disk** (`wsl --manage --set-sparse`, `Optimize-VHD`): admin rights and a stopped distro. Q6.
- **Automatic backups, cleanups or placement:** S-OPS says click only, in line with S-UB-15 and S-VM-11.
- **A new event for job progress:** polling `ops_jobs` every 1 s while a job is on screen is enough, as in M11 and M13.
- **Workers on a different host than the lead's:** §0. S-OPS-10 only delays a worker on the lead's host.

## Open / unsure

- Whether `wsl --export` works on a running distro without stopping it, how long it takes, and which `--format` values
  this WSL accepts: believed "works while running, tar only"; proved in T01. If export stops the distro, T06 applies the
  guard and confirm of a stop to it.
- Whether a failed `wsl --import` can leave a registered distro: believed no; proved in T01.
- `ss -ltnHp` output with `users:(("node",pid=…,fd=…))` on Ubuntu 22.04 and 24.04: believed; T01 fixtures, synthetic until
  then.
- `git bundle create - <refs>` writing to stdout (git 2.40+), and `git ls-files -o --exclude-standard -z | tar --null -T -
  -cf -`: believed; T01.
- `netstat.exe -ano -p TCP` columns on Windows 11 in Vietnamese and English (the state word is translated?): T10 records a
  fixture on this computer. This is a read-only command, and the fixture holds ports and pids only.
- The planner did not read `hosts/maintenance.rs` (M13-T14, not built yet) or `team/mod.rs` admission. The names
  `hold_for_op`, `working_on` and the `Load.high_cpu` plumbing are proposals: the dev reads the code first.

---

### Task M14-T00 (L): Docs. SPEC §22, ARCHITECTURE §16, plan, ROADMAP, accepted gaps

**Files:** `docs/product/SPEC.md` (§0 out-of-scope line, last line of §21, new §22), `docs/architecture/ARCHITECTURE.md`
(new §16), `docs/plans/M14-ubuntu-ops.md` (this file), `docs/plans/M13-ubuntu-hosts.md` (the M14 bullet now points here),
`docs/plans/ROADMAP.md`, `docs/product/TRACEABILITY.md`.

- [x] SPEC §22 S-OPS-1..14; §0 names host operations beyond §21 and §22 as out of scope.
- [x] One "Accepted gap: planned in M14-Tnn" line per S-OPS id: S-OPS-1→T07, S-OPS-2→T07, S-OPS-3→T05, S-OPS-4→T06,
  S-OPS-5→T06, S-OPS-6→T04, S-OPS-7→T04, S-OPS-8→T03, S-OPS-9→T08, S-OPS-10→T08, S-OPS-11→T10, S-OPS-12→T12,
  S-OPS-13→T13, S-OPS-14→T19.
- [x] ARCHITECTURE §16 "Ubuntu host operations", committed apart from the other T00 files.
- [x] Questions Q1–Q11 with recommended defaults (bottom); the "CEO rulings" block is a placeholder.
- [x] **Failing tests:** none (docs). With §22 in the SPEC and no gap lines, `node scripts/traceability.mjs --check` fails with
  "Requirements without a test: S-OPS-1 … S-OPS-14".
- [x] **Verify:** `node scripts/traceability.mjs`, then `node scripts/traceability.mjs --check` exits 0.
  Commit `docs(M14-T00): SPEC §22, plan, roadmap, accepted gaps`.

### Task M14-T01 (L, live): Spike S5, host operations

**Files:** `docs/architecture/PROTOCOLS.md` (new § "Host operations (spike S5, M14-T01)"), `fixtures/protocol/ops/`.

**Depends:** T00. **∥M13:** yes. **Flags:** user's WSL.

Run **only** on a disposable host: an SSH VM, or a WSL distro named `ac-test-*` that the user made for it. Never on the
user's own distros (`Ubuntu`, `Ubuntu-22.04`), and never `wsl --shutdown`. No credential file is opened, no command line of
another process is read, and the fixtures use demo names. Measure and record:
1. `wsl.exe --export ac-test-x <file>` on a running and on a stopped distro: does it stop the distro, how long does it take
   for 1, 5 and 10 GB, which `--format` values are accepted, and what is written (exit code, stderr text, UTF-16?) when the
   target drive is full or the file exists.
2. `wsl.exe --import ac-test-y <dir> <file> --version 2`: the exit code and text for a name in use, a non-empty folder and
   a broken tar; whether a failure ever leaves the name registered; and `wsl -l -v` while an import runs (`Installing`?).
3. `wsl.exe --terminate ac-test-x`: the distro's tmux servers die, and the M13 lost rule says "WSL đã dừng".
   `wsl.exe -d ac-test-x --exec true` starts it.
4. `ss -ltnHp` as a normal user on 22.04 and 24.04: the `users:(...)` field for one's own sockets and for another user's.
5. `du -xk --max-depth=2` on a home folder with 100 k files: time and output; `find … -user … -mtime +7` in `/tmp`.
6. `git bundle create - <refs> --not --remotes` to stdout; the patch of `git diff --binary HEAD`; the untracked tar.
7. `sudo apt-get install --no-upgrade tmux` in an app PTY (WSL `wsl.exe -d … --exec`, SSH like the quick terminal): the
   prompt bytes, and the exit code on a wrong password.

- [ ] **Failing tests:** none (a spike): measured and recorded.
- [ ] **Verify:** PROTOCOLS § "Host operations" answers 1–7, each PROVED / NOT PROVED with the command shape, and lists
  "Consequences for M14 tasks" (DIFFERS marks where it contradicts this plan). Fixtures are committed.

> BLOCKED: no disposable host (AC_LIVE_OPS_HOST). Tasks that need T01 measurements use the plan's documented assumptions as named constants (comment "assumption until M14-T01") and synthetic fixtures listed in `fixtures/protocol/ops/README.md`.

---

## Phase 1: foundations

### Task M14-T02 (R): Migration for M14

**Files:**
- `crates/ac-core/src/db/migrations/0024_host_ops.sql` (new; 0023 is taken by M13-T10, which merges first; the vec
  position decides the schema version);
- `crates/ac-core/src/db/mod.rs` (registers it);
- `crates/ac-core/tests/db_m14.rs` (new).

**Depends:** T00. **∥M13:** yes (check at merge that no M12 or M13 task took the same number). **Flags:** migration / DB.

**Interfaces** (planner-level; the dev may refine them in this block before the red tests):
```sql
CREATE TABLE backups (id TEXT PRIMARY KEY, host_id TEXT REFERENCES hosts(id) ON DELETE SET NULL, host_name TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('work','distro')),
  reason TEXT NOT NULL CHECK (reason IN ('manual','before_stop','before_reboot','before_cleanup')),
  path TEXT NOT NULL, bytes INTEGER NOT NULL DEFAULT 0, complete INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL, manifest TEXT NOT NULL DEFAULT '[]');   -- S-OPS-6
```

- [x] **Failing tests** (`crates/ac-core/tests/db_m14.rs`):
  - `migration_m14_keeps_rows` (a database with hosts and sessions migrates; the old values are unchanged);
  - `backup_survives_host_removal` (`host_id` becomes NULL, `host_name` stays);
  - `backup_kind_and_reason_checked`.
- [x] **Verify:** `cargo test -p ac-core --all-features --test db_m14`; `npm run check`.

**Review:** migration on a database that has rows; the number is free on `main` at merge time.

### Task M14-T03 (R): `OpsService`, runner seam, guard, holds, jobs

**Files:**
- `crates/ac-core/src/ops/mod.rs` (new), `crates/ac-core/src/lib.rs` (`pub mod ops;`, `Core::ops()`);
- `crates/ac-core/src/hosts/maintenance.rs` (`hold_for_op`, `working_on`);
- `src-tauri/src/commands/ops.rs` (new), `src-tauri/src/commands/mod.rs`, `src-tauri/src/main.rs`;
- `ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.ops.test.ts` (new);
- generated `ui/src/bindings/`.

**Depends:** T00; M13-T14 (maintenance holds). **∥M13:** no (ipc, `maintenance.rs`). **Flags:** security review.

**Interfaces:**
```rust
pub trait OpsRunner: Send + Sync {
    fn local(&self, program: &Path, args: &[OsString], timeout: Duration) -> Result<Captured>;            // CREATE_NO_WINDOW
    fn remote(&self, host: &Host, priority: Priority, script: &'static str, args: &[&str], timeout: Duration) -> Result<Captured>; // host_argv + HostGate
    fn spawn_to_file(&self, program: &Path, args: &[OsString], out: &Path, cap_bytes: u64) -> Result<JobHandle>; // JobGuard
}
pub fn guard(host_id: &str) -> std::result::Result<(), Busy>;   // working_on() empty, no op running on host, not held by reboot
pub enum OpKind { … }  pub enum JobPhase { … }  pub struct OpJob { … }  pub struct Busy { … }   // ARCHITECTURE §16.3
ops_jobs() -> Vec<OpJob>;          // running and finished in the last 10 minutes
ops_job_cancel(id: String) -> ();  // kills the job's process tree; the job's own clean-up runs
```
- `guard` holds a per-host (and per-distro) slot for the whole action: a second action is refused with `Busy.op_running`.
- `hold_for_op` returns an RAII `HoldGuard`; every M13 hold point sees `held(host_id)` as true while it lives.

- [x] **Failing tests** (`// S-OPS-8`):
  - `guard_refuses_while_working` (a pretend Working session and a team with a queued worker);
  - `second_op_on_host_refused`;
  - `hold_released_on_error_and_panic`;
  - `holds_block_create_while_op_runs` (reuses the M13 hold points);
  - `cancel_kills_job_and_runs_cleanup`;
  - `no_wsl_exe_outside_runner` (grep test: `wsl.exe` and `netstat.exe` appear only in `ops/wsl.rs` and
    `ops/devservers.rs`, and only as runner arguments);
  - `ops_log_keys_fixed` (captured log lines hold no path and no free text);
  - `fake_ops_jobs_and_cancel` (`ui/src/ipc/fake.ops.test.ts`).
- [x] **Verify:** `cargo test -p ac-core --all-features -- ops:: holds_block_create_while_op_runs`;
  `npm --prefix ui test -- src/ipc/fake.ops.test.ts`; `npm run check`.

**Review:** security: no process of `ops/` starts outside the runner; a hold can never leak (RAII, panic).

### Task M14-T04 (R): Work backup and the backup-before rule

**Files:** `crates/ac-core/src/ops/backup.rs` (new), `crates/ac-core/src/ops/mod.rs`, `src-tauri/src/commands/ops.rs`,
`src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.backup.test.ts` (new), generated
`ui/src/bindings/`.

**Depends:** T02, T03; M13-T13 (the dirty and unpushed count per worktree). **∥M13:** no (ipc). **Flags:** data loss.

**Interfaces:**
```rust
pub const WORK_BACKUP_SCRIPT: &str = /* $1 = part (patch|untracked|bundle), $2 = worktree; writes that part to stdout; read-only */;
pub fn backup_need(action: OpKind, host: &Host, dirty_worktrees: usize) -> BackupNeed;   // pure; M14: never Required (Q1)
pub(crate) fn require_backup(host_id: &str, need: BackupNeed, backup_id: Option<&str>, now: SystemTime) -> Result<()>;
backup_need(host_id: String, action: OpKind) -> BackupNeed;
backup_create(host_id: String, reason: BackupReason) -> OpJob;
backup_list() -> Vec<Backup>;
backup_delete(id: String) -> ();
```
- Each part streams through `OpsRunner::spawn_to_file` into `<data_dir>/backups/<host>/<yyyyMMdd-HHmmss>/<worktree slug>/`.
  The total cap is 2 GB, and an untracked file over 100 MB is skipped and listed (Q10).
- The row is written `complete = 0` first and set to 1 only after every part succeeded. At start-up, rows with
  `complete = 0` are deleted together with their folder.
- `backup_delete` removes the folder only when it is under `<data_dir>/backups/`, and an export file only when its size
  equals `bytes`.

- [x] **Failing tests** (`// S-OPS-6`, `// S-OPS-7`; the recording runner):
  - `backup_parts_per_worktree` (patch, untracked, bundle; paths are arguments);
  - `work_backup_script_constant_read_only` (no `rm`, `>`, `sudo` or network command);
  - `cap_and_big_file_skipped`;
  - `backup_cut_short_never_complete`;
  - `startup_sweeps_incomplete`;
  - `backup_need_table` (stop, cleanup and reboot with 0 and 2 dirty worktrees; never Required in M14);
  - `required_needs_fresh_complete_backup` (pure, for the rule a future action uses);
  - `failed_backup_stops_action`;
  - `delete_only_inside_backups_root`;
  - `fake_backup_create_list_delete` (`ui/src/ipc/fake.backup.test.ts`).
- [x] **Verify:** `cargo test -p ac-core --all-features -- ops::backup`; `npm --prefix ui test -- src/ipc/fake.backup.test.ts`;
  `npm run check`.

**Review:** data loss: a backup is never shown complete unless every part was written; delete cannot leave the backups
root.

---

## Phase 2: WSL distros

### Task M14-T05 (R): Distro list, start, stop

**Files:** `crates/ac-core/src/ops/wsl.rs` (new), `crates/ac-core/src/ops/mod.rs`, `src-tauri/src/commands/ops.rs`,
`src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.wsl.test.ts` (new), generated
`ui/src/bindings/`.

**Depends:** T03, T04. **∥M13:** no (ipc). **Flags:** security review, data loss.

**Interfaces:**
```rust
pub fn valid_distro_name(s: &str) -> bool;   // ^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$
wsl_distros() -> Vec<Distro>;                // `wsl.exe -l -v` (the M11 reader), joined with hosts and sessions
wsl_start(name: String) -> ();               // `wsl.exe -d <name> --exec true`; only for a listed, stopped distro
wsl_stop(name: String, confirmed_sessions: u32, backup_id: Option<String>) -> ();   // `wsl.exe --terminate <name>`
```
- `wsl_stop`: the name must be listed; `guard` passes; `confirmed_sessions` equals the app's live sessions on that distro
  now; `require_backup` passes; a `HoldGuard` is held; after the terminate, M13 lost detection runs for that host (S-UB-2).
- Never `--shutdown`, never `--unregister`.

- [x] **Failing tests** (`// S-OPS-3`; the recording runner):
  - `distro_name_table` (`-x`, spaces, `;`, `..`, 65 chars, empty → refused);
  - `list_joins_hosts_and_sessions`;
  - `start_only_listed_stopped`;
  - `stop_needs_listed_distro`;
  - `stop_refused_while_working`;
  - `stop_refused_on_changed_count`;
  - `stop_runs_terminate_argv_only` (the recorded argv is exactly `--terminate <name>`);
  - `stop_marks_sessions_lost_wsl_stopped`;
  - `never_shutdown_or_unregister` (grep test over `ops/`);
  - `fake_wsl_list_start_stop` (`ui/src/ipc/fake.wsl.test.ts`).
- [x] **Verify:** `cargo test -p ac-core --all-features -- ops::wsl`; `npm --prefix ui test -- src/ipc/fake.wsl.test.ts`;
  `npm run check`.

**Review:** security (name validated and listed, argv fixed); data loss (count check, guard, lost sessions restorable).

### Task M14-T06 (R): Export, import, clone

**Files:** `crates/ac-core/src/ops/wsl.rs`, `crates/ac-core/src/ops/backup.rs` (export rows), `src-tauri/src/commands/ops.rs`,
`src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.wsl.test.ts`, generated
`ui/src/bindings/`.

**Depends:** T05, T04; T01 (assumptions until then). **∥M13:** no (ipc). **Flags:** security review, data loss.

**Interfaces:**
```rust
wsl_export(name: String, folder: Option<String>) -> OpJob;   // <data_dir>/backups/wsl/<name>-<ts>.tar unless folder (Q2, Q3)
wsl_import(name: String, tar_path: String, folder: Option<String>) -> OpJob;   // <data_dir>/wsl/<name>/ unless an empty folder (Q3)
wsl_clone(source: String, name: String) -> OpJob;            // export to a temp file, import, delete the temp file
```
- Free space (`GetDiskFreeSpaceExW`) must cover the distro's disk use (its `ext4.vhdx` size) before export or clone.
- Import and clone: the new name must be valid and not listed; the folder must be empty or absent; `--version 2`.
- Cancel or failure deletes the partial `.tar` and the import folder. A file is never overwritten.
- If T01 shows that export stops a running distro, export takes the guard and confirm of `wsl_stop`.

- [x] **Failing tests** (`// S-OPS-4`, `// S-OPS-5`; the recording runner):
  - `export_argv_and_default_path`;
  - `export_needs_free_space`;
  - `export_never_overwrites`;
  - `export_failure_deletes_partial`;
  - `export_row_complete_only_on_success`;
  - `import_refuses_existing_name_before_running`;
  - `import_argv_paths_are_arguments`;
  - `import_folder_must_be_empty`;
  - `cancel_leaves_no_folder`;
  - `clone_is_export_then_import_then_temp_deleted`;
  - `fake_wsl_jobs` (`ui/src/ipc/fake.wsl.test.ts`).
- [x] **Verify:** `cargo test -p ac-core --all-features -- ops::wsl`; `npm --prefix ui test -- src/ipc/fake.wsl.test.ts`;
  `npm run check`.

**Review:** data loss: nothing is replaced or overwritten, and failures clean up; security: paths are `PathBuf` arguments.

---

## Phase 3: prepare, load, dev servers

### Task M14-T07 (R): Prepare a host: check and install terminal

**Files:** `crates/ac-core/src/ops/provision.rs` (new), `crates/ac-core/src/ops/mod.rs`, `crates/ac-core/src/sessions/terminal.rs`
(the provision PTY, an ephemeral key like the M11 quick terminal), `src-tauri/src/commands/ops.rs`, `src-tauri/src/main.rs`,
`ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.provision.test.ts` (new), generated `ui/src/bindings/`.

**Depends:** T01 (assumptions until then), T03; M11-T16 (preflight), M11-T18 (quick terminal). **∥M13:** no (ipc).
**Flags:** security review. **Question:** Q4.

**Interfaces:**
```rust
pub const PROVISION_CHECK_SCRIPT: &str = /* $1 = work root; sections @@git @@tmux @@workroot @@identity @@apt @@sudo @@end; read-only */;
pub const PROVISION_SCRIPT: &str = /* $@ = keys from {git, tmux, work_root}, then the work root; sudo apt-get update;
                                      sudo apt-get install -y --no-upgrade <pkgs>; mkdir -p -- "$WORK_ROOT" */;
pub fn parse_provision(text: &str, preflight: &Preflight) -> ProvisionReport;   // pure
provision_check(host_id: String) -> ProvisionReport;
provision_terminal(host_id: String, items: Vec<ProvisionKey>, cols: u16, rows: u16, on_data: Channel<PtyChunk>) -> String;
```
- `provision_terminal` takes the guard and a `HoldGuard` for the life of the PTY. Keys outside `{Git, Tmux, WorkRoot}` are
  refused. What goes into the PTY is never logged.
- `copy_command` holds the official install command for Claude and Codex, and `git config --global user.name "<name>"` with
  a placeholder. These are constants, never run by the app.

- [x] **Failing tests** (`// S-OPS-1`, `// S-OPS-2`):
  - `parse_provision_table` (all ready, tmux missing, no apt, sudo needs a password, unreadable → Unknown);
  - `provision_check_script_constant_read_only`;
  - `provision_keys_allowlist`;
  - `provision_script_never_upgrades` (`--no-upgrade` present, no `upgrade`, no `curl`, no `| sh`);
  - `provision_terminal_refused_while_working`;
  - `pty_input_never_logged` (captured log during a pretend install with typed bytes holds none of them);
  - `agent_clis_are_copy_only`;
  - `fake_provision_check` (`ui/src/ipc/fake.provision.test.ts`).
- [x] **Verify:** `cargo test -p ac-core --all-features -- ops::provision pty_input_never_logged`;
  `npm --prefix ui test -- src/ipc/fake.provision.test.ts`; `npm run check`.

**Review:** security: sudo only through the user's own typing; the install script never upgrades and never fetches code.

### Task M14-T08 (R): Host suggestion and local high-CPU admission

**Files:** `crates/ac-core/src/ops/placement.rs` (new), `crates/ac-core/src/ops/mod.rs`, `crates/ac-core/src/admit.rs`
(`QueueReason::HighCpu`, `Load.high_cpu`), `crates/ac-core/src/team/mod.rs` (fills `high_cpu` from the lead's host
snapshot, local only), `src-tauri/src/commands/ops.rs`, `src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake,seed}.ts`,
`ui/src/ipc/fake.placement.test.ts` (new), generated `ui/src/bindings/`.

**Depends:** T03; M11-T04 (snapshots and alerts). **∥M13:** no (ipc). **Questions:** Q7, Q8.

**Interfaces:**
```rust
pub fn rank_hosts(inputs: &[PlacementInput], now_ms: u64) -> Vec<HostChoice>;   // pure; at most one suggested
placement_suggest(agent: AgentKind, repo_id: String) -> Vec<HostChoice>;
// admit.rs: QueueReason::HighCpu; Load { …, high_cpu: Option<bool> }; checked after LowDisk; None never blocks
```
- Eligible: enabled, running, a snapshot ≤ 30 s old, the last preflight passed for the agent, a repo mapping (S-VM-10), not
  held, no alert. The most headroom wins: free RAM share first, then CPU. A tie goes to `local`.

- [x] **Failing tests** (`// S-OPS-9`, `// S-OPS-10`):
  - `rank_table` (blocked reasons; headroom order; tie → local; at most one suggested);
  - `no_fresh_reading_not_suggested`;
  - `held_host_not_suggested`;
  - `high_cpu_queues_worker` (admit table gains rows);
  - `unknown_cpu_never_queues`;
  - `local_lead_gets_high_cpu_from_snapshot`;
  - `fake_placement_suggest` (`ui/src/ipc/fake.placement.test.ts`).
- [x] **Verify:** `cargo test -p ac-core --all-features -- ops::placement admit:: local_lead_gets_high_cpu_from_snapshot`;
  `npm --prefix ui test -- src/ipc/fake.placement.test.ts`; `npm run check`.
> NOTE (26/11, CEO): `HostChoice` is camelCase like the other ops types. Headroom compares free RAM share, then idle
> CPU, both in whole percent, so near-equal hosts tie and a tie goes to `local`; blocked hosts follow in input order.
> Local is always preflight-ok and mapped; its free disk is read at the repo path, a remote host's from the `/` disk of
> its snapshot. `high_cpu` is the S-VM-6 `Alert::HighCpu` of this computer's latest snapshot, read through
> `TeamService::set_local_snapshot`, which `Core::monitor()` sets when the sampler starts (no reading = unknown, never
> holds). Outside the listed files: `monitor/service.rs` (`local_reader`), `lib.rs` (the one wiring line), i18n
> `team.queue.high_cpu` and the exhaustive reason table in `MeetingView.workers.test.tsx`. Red: Rust 6/7
> (`unknown_cpu_never_queues` passes on the stub by design), UI 1/1.

### Task M14-T09 (R): High-CPU admission for a lead on a remote host

**Files:** `crates/ac-core/src/team/mod.rs` (the remote admission path that M11-T23 adds).

**Depends:** T08; M11-T23. **∥M13:** yes.

**Behaviour (S-OPS-10):** for a lead on a remote host, `Load.high_cpu` comes from that host's snapshot (the S-VM-6 alert).
No reading → `None`.

- [ ] **Failing tests** (`// S-OPS-10`): `remote_lead_high_cpu_from_host_snapshot`; `remote_no_reading_never_queues`.
- [ ] **Verify:** `cargo test -p ac-core --all-features -- remote_lead_high_cpu_from_host_snapshot remote_no_reading_never_queues`;
  `npm run check`.

> BLOCKED: waits for M11-T23 (workers on a remote lead's host), itself BLOCKED on the remote Team launch and connection. The local part (T08) does not wait.

### Task M14-T10 (R): Dev servers: parsers, local owner, host listing

**Files:** `crates/ac-core/src/ops/devservers.rs` (new), `crates/ac-core/src/ops/mod.rs`, `crates/ac-core/src/hosts/ports.rs`
(reuses the address check; `ss -ltnHp` beside `-ltnH`), `src-tauri/src/commands/ops.rs`, `src-tauri/src/main.rs`,
`ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.devservers.test.ts` (new), `fixtures/protocol/ops/netstat-ano.txt`
(recorded on this computer, ports and pids only), generated `ui/src/bindings/`.

**Depends:** T03; M11-T05 (session job pids), M11-T19 (ports, forwards). **∥M13:** no (ipc). **Flags:** security review.
**Question:** Q9.

**Interfaces:**
```rust
pub fn parse_netstat_ano(stdout: &str) -> Vec<(ListeningPort, u32 /* pid */)>;   // LISTENING rows only, any UI language
pub fn parse_ss_ltnp(stdout: &str) -> Vec<(ListeningPort, Option<u32>, Option<String>)>;   // pid and program when shown
pub fn match_owner(pid: Option<u32>, owners: &HashMap<u32, String>) -> Option<String>;      // pure
dev_servers(host_id: String) -> Vec<DevServer>;   // "local" or a WSL/SSH host; last read, ≤ 20 s old
```
- Read every 20 s while the host is watched or has a running session: local through `OpsRunner::local` (`netstat.exe -ano
  -p TCP`), remote through `HostGate` as `Background` with a 20 s period. Remote owners stay `None` until T11.
- Mở reuses `port_forward` (SSH) or the direct URL (local, WSL); nothing is forwarded by the read.

- [x] **Failing tests** (`// S-OPS-11`):
  - `parse_netstat_ano_fixture` (IPv4, IPv6, non-LISTENING rows dropped);
  - `parse_ss_ltnp_users_field`;
  - `foreign_socket_has_no_owner`;
  - `local_owner_by_session_job`;
  - `read_only_while_watched_or_running`;
  - `read_never_forwards`;
  - `fake_dev_servers` (`ui/src/ipc/fake.devservers.test.ts`).
- [x] **Verify:** `cargo test -p ac-core --all-features -- ops::devservers`; `npm --prefix ui test -- src/ipc/fake.devservers.test.ts`;
  `npm run check`.
> NOTE (26/11, CEO): read when asked, not by a timer: `Core::dev_servers` returns the last listing while it is younger
> than 20 s, else reads again only while the host is watched or runs a session of the app, else returns nothing and
> reads nothing (`DevServerCache`); the UI asks every 20 s while it shows dev servers. A background reader can come if
> something must react to a port with nothing on screen. This computer runs `netstat.exe -ano` (no `-p TCP`: that one
> hides IPv6) through `OpsRunner::local`; a listener is a TCP row whose foreign port is 0, so a translated state word does
> not matter. Owners come from the pids of each session's job: `JobUsage` gained `pids` (no longer `Copy`), filled by the
> query that already listed them. WSL/SSH hosts read the existing `ss -ltnH` through `ports::host_ports` (owners `None`
> until T11, which switches to `ss -ltnHp` with `parse_ss_ltnp`). `read_never_forwards` checks that the reading code names
> no forward and that a watched local read starts nothing else. Outside the listed files: `proc.rs` (`JobUsage.pids`),
> `watchdog.rs` and `monitor/mod.rs` (test literals), `fixtures/protocol/ops/README.md`. Red: Rust 6/6, UI 1/1.

### Task M14-T11 (R): Dev server owner on a remote host

**Files:** `crates/ac-core/src/ops/devservers.rs`.

**Depends:** T10; M13-T16 (`owner_of`, the scan). **∥M13:** yes (after M13-T16). **Flags:** security review.

**Behaviour (S-OPS-11):** a remote socket's pid is matched to a session only through the last watchdog scan's session tree
(`owner_of`); a pid not in it is "ngoài app".

- [x] **Failing tests** (`// S-OPS-11`): `owner_by_session_tree_only`; `stale_scan_gives_no_owner`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- ops::devservers`; `npm run check`.

> NOTE (26/11, CEO): a WSL or SSH host now reads `ss -ltnHp` (through `host_argv` and the host gate, like `host_ports`).
> `remote_rows` gives each socket its pid and matches it only against `watchdog::session_tree`: the `owner_of` list of
> the host's last watchdog scan, while that scan is at most two scan periods (40 s) old. A pid in it is that session's;
> a pid outside it is "ngoài app"; without a fresh scan (none yet, a failed one, the watchdog off or no longer scanning)
> no pid is given, so nothing says "ngoài app". `ss -p` names only the SSH user's own sockets; another user's socket
> stays without a pid. The pid is the line's last `pid=`: `ss` prints a process name as it is, before its pid, so a
> process named `a",pid=4321,` cannot borrow a session's pid; a socket shared by several processes gives the last one's
> (the T10 test `parse_ss_ltnp_users_field` expects 98 now). The system resolvers stay out (`is_resolver`). No IPC
> change: the T17 UI shows the owners as they come. Outside the list: `crates/ac-core/src/hosts/watchdog.rs`
> (`History.scanned`, set by every scan; `session_tree`), `crates/ac-core/src/hosts/ports.rs` (`is_resolver` is
> `pub(crate)`). Security review (CEO): one constant command with no user text, nothing of the output logged, read only
> while the host is watched or runs a session. Red run: both tests failed on their assertions against empty stubs; the
> name case failed against the first-`pid=` parsing.

---

## Phase 4: disk

### Task M14-T12 (R): Disk scan

**Files:** `crates/ac-core/src/ops/disk.rs` (new), `crates/ac-core/src/ops/mod.rs`, `src-tauri/src/commands/ops.rs`,
`src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.disk.test.ts` (new), generated
`ui/src/bindings/`.

**Depends:** T03; T01 (assumptions until then). **∥M13:** no (ipc). **Flags:** security review. **Question:** Q5.

**Interfaces:**
```rust
pub const DISK_SCAN_SCRIPT: &str = /* $1 = work root; @@top: du -xk --max-depth=2 "$HOME" "$1" | sort -nr | head -n 50;
                                      @@cand: the allowlist kinds of S-OPS-13 with du -sk; @@ignored: git check-ignore results; @@end */;
pub fn parse_disk_scan(text: &str, worktrees: &[(String, String, bool /* live */)]) -> DiskReport;   // pure
disk_scan(host_id: String) -> OpJob;              // through HostGate as User, at most 120 s
disk_report(host_id: String) -> Option<DiskReport>;
```
- An item is cleanable only if its kind is on the allowlist and, for `target/` and `node_modules/`, git ignores it and its
  worktree's session has no live process.

- [x] **Failing tests** (`// S-OPS-12`):
  - `parse_disk_scan_fixture`;
  - `disk_scan_script_constant_read_only`;
  - `live_session_build_dir_not_cleanable`;
  - `tracked_build_dir_not_cleanable`;
  - `timeout_gives_partial_report` (`complete: false`);
  - `scan_never_runs_by_itself`;
  - `fake_disk_scan_report` (`ui/src/ipc/fake.disk.test.ts`).
- [x] **Verify:** `cargo test -p ac-core --all-features -- ops::disk`; `npm --prefix ui test -- src/ipc/fake.disk.test.ts`;
  `npm run check`.
> NOTE (26/11, CEO): the script stops each part on its own clock (biggest folders 70 s, candidate sizes 30 s, git answers
> 10 s; coreutils `timeout`, none on a host without it) and prints `@@partial` when one was cut, because
> `OpsRunner::remote` returns no output once its own 120 s run out: that case is `ok: false` with empty lists and the
> job's error key `op_disk_scan_failed`. The work folder is `$1`, echoed as `@@root`, and goes to `du` before `$HOME`:
> GNU `du` counts a folder once across its arguments, so a work folder inside the home still gets its own two levels. The
> home and the work folder themselves are left out of the 50. Live = the session has a process (`is_running`) or a state
> that may still have one (starting, working, needs permission, waiting input, disconnected). A scan takes the ops slot
> through `guard_snapshot` with no sessions: it only reads, so working agents do not block it; another op or a hold does.
> Refused: `disk_scan_host` (not an enabled WSL or SSH host), `disk_scan_work_root` (no valid work folder). Reports stay
> in memory, the last one per host. Extra test `failed_scan_is_reported_and_refusals`. The UI words for these keys come
> with T18.

### Task M14-T13 (R): Cleanup

**Files:** `crates/ac-core/src/ops/disk.rs`, `src-tauri/src/commands/ops.rs`, `src-tauri/src/main.rs`,
`ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.disk.test.ts`, generated `ui/src/bindings/`.

**Depends:** T12, T04. **∥M13:** no (ipc). **Flags:** security review, data loss. **Question:** Q5.

**Interfaces:**
```rust
pub const CLEANUP_SCRIPT: &str = /* $1 = work root, then pairs <kind> <path>; per path: absolute, no "..", not -L, owned by
                                    $(id -u), under $HOME, $1 or /tmp, build kinds still git-ignored; then rm -rf --one-file-system -- "$p";
                                    prints @@deleted / @@skipped <reason> per path */;
disk_cleanup(host_id: String, items: Vec<CleanupItem>, confirmed_kb: u64, backup_id: Option<String>) -> CleanupReport;
```
- The core refuses unless every item is in the last report's `cleanable` with the same kind, the report is ≤ 10 minutes old,
  and `confirmed_kb` equals the sum. Then `guard`, `require_backup` and a `HoldGuard`, and one remote call.

- [x] **Failing tests** (`// S-OPS-13`):
  - `cleanup_refused_on_stale_scan`;
  - `cleanup_refused_on_changed_total`;
  - `cleanup_refused_for_unscanned_path`;
  - `cleanup_refused_while_working`;
  - `cleanup_script_constant` (paths only as arguments; no `sudo`; `--one-file-system`);
  - `cleanup_script_rechecks_each_path` (run with `sh` in a `TempDir` fake home, as M13-T07's finder tests do);
  - `symlink_and_foreign_owner_skipped`;
  - `report_parsed_and_logged_without_paths`;
  - `fake_disk_cleanup` (`ui/src/ipc/fake.disk.test.ts`).
- [x] **Verify:** `cargo test -p ac-core --all-features -- ops::disk`; `npm --prefix ui test -- src/ipc/fake.disk.test.ts`;
  `npm run check`.
> NOTE (26/11, CEO): items travel as `<kind> <path>` pairs after `$1`, and the output names them by number
> (`@@deleted <n>`, `@@skipped <n> <reason>`, then `@@end`), so no path is printed or logged. Reasons: `outside`, `kind`,
> `link`, `missing`, `owner`, `recent`, `tracked`, `failed`, and `not_reached` for an item without a line. Each kind has
> one exact shape: `$HOME/.cache`, `$HOME/.npm/_cacache`, `$HOME/.cargo/registry/cache`, `$HOME/.local/share/Trash`,
> `$1/.../target` and `$1/.../node_modules` (still ignored by git), `/tmp/<one name>` (still older than 7 days); a path
> with a `.`, `..` or empty segment is `outside`. No link on the way: the physical folder of the path (`cd -P`) lies under
> the physical base. Owner: `stat -c %u` equals `id -u` (the test fakes `id`; on Windows a junction plays the link). No
> item starts after 240 s: the script then ends without `@@end` and the rest is `not_reached`; the call has 300 s.
> Refused by the core: `cleanup_items` (empty, or a path twice), `cleanup_too_many` (over 24 KiB of kinds and paths: one
> Windows command line), `cleanup_scan_stale` (no scan, or older than 10 minutes), `cleanup_not_scanned`,
> `cleanup_total_changed`, `cleanup_session_live` (a build folder whose session is live again or gone); then the guard,
> the backup rule, a hold, and the working check again under the hold. A failed call is `op_cleanup_failed`. Whatever the
> host did, the scan is used up: the next cleanup needs a new one. One `ac::ops` line with counts and freed KB, never a
> path. The host refusals `disk_scan_host` and `disk_scan_work_root` are reused. Extra test
> `cleanup_script_stops_on_its_clock`. `seed.ts` unchanged: the fake cleans what a fake scan stored. Outside the list:
> `crates/ac-core/src/testing.rs` gets `dir_link` (the test junction), because no file of `ops/` may start a process,
> tests included (T03 guard `no_wsl_exe_outside_runner`). The UI words for these keys come with T18.

**Review:** security and data loss: nothing outside the scanned allowlist, re-checked on the host in the same command, no
sudo, no symlink, one file system.

---

## Phase 5: UI (serial)

### Task M14-T14 (U): Host panel › Chuẩn bị máy

**Files:** `ui/src/features/hosts/PrepareHost.tsx` (new), `ui/src/features/hosts/HostPanel.tsx` (menu item),
`ui/src/i18n/settings/op14.{vi,en}.ts` (new).

**Depends:** T07. **∥M13:** no.

**Behaviour:** S-OPS-1 checklist (ready, missing, "—"); S-OPS-2 Cài phần còn thiếu opens the existing TerminalView on the
returned PTY key under the notice "Gõ mật khẩu sudo vào terminal; app không lưu mật khẩu"; Copy for each copy command;
Terminal nhanh; the check runs again when the terminal ends; a Busy refusal lists the working sessions.

- [x] **Failing tests:** `PrepareHost.test.tsx` (new; `// S-OPS-1`, `// S-OPS-2`): every state; only fixable items are
  offered for install; Copy; no password field anywhere.
- [x] **Verify:** `npm --prefix ui test -- src/features/hosts`; `npm run check`.

### Task M14-T15 (U): Settings › Hosts › WSL

**Files:** `ui/src/features/settings/panes/hosts/WslDistros.tsx` (new), `ui/src/features/settings/panes/hosts/index.tsx`,
`ui/src/features/ops/JobProgress.tsx` (new), `ui/src/i18n/settings/op15.{vi,en}.ts` (new).

**Depends:** T05, T06. **∥M13:** no.

**Behaviour:** S-OPS-3 list; Khởi động; Dừng dialog (names the distro, lists the sessions that become lost, two presses,
sends the count; the backup step slot is filled by T16); S-OPS-4 Xuất (folder picker optional); S-OPS-5 Nhập and Nhân
bản (name validated inline, existing names refused); `JobProgress` polls `opsJobs` every 1 s while on screen, with Huỷ.

- [x] **Failing tests:** `WslDistros.test.tsx` (new; `// S-OPS-3`, `// S-OPS-4`, `// S-OPS-5`): stop needs two presses and
  sends the shown count; a Busy refusal shows the sessions; an invalid or existing name is an inline error; job progress
  and Huỷ.
- [x] **Verify:** `npm --prefix ui test -- src/features/settings/panes/hosts src/features/ops`; `npm run check`.

### Task M14-T16 (U): Backups pane and the backup step

> NOTE: reboot backup step waits M13-T22 (not merged on 2026-11-24)

**Files:** `ui/src/features/settings/panes/hosts/Backups.tsx` (new), `ui/src/features/ops/BackupStep.tsx` (new),
`ui/src/features/settings/panes/hosts/WslDistros.tsx` (the stop dialog uses `BackupStep`), the M13 reboot dialog (after
M13-T22; the dev reads its file first), `ui/src/i18n/settings/op16.{vi,en}.ts` (new).

**Depends:** T04, T15; M13-T22 for the reboot step. **∥M13:** no.

**Behaviour:** S-OPS-6 list (host, kind, reason, size, time, per worktree content), Mở thư mục, Copy restore commands, Xoá
(two presses, names the size). S-OPS-7 `BackupStep`: asks `backupNeed`; "Sao lưu công việc trước" on when dirty;
"Xuất toàn bộ distro" for WSL, off; runs the backup job and passes `backup_id` to the action; a failure stops it and offers
Bỏ qua sao lưu as a second choice. If M13-T22 is not merged, the reboot step is left out, with a `> NOTE:` under this task.

- [x] **Failing tests:** `Backups.test.tsx`, `BackupStep.test.tsx` (new; `// S-OPS-6`, `// S-OPS-7`): default on only when
  dirty; the action waits for the job; a failure stops it; Bỏ qua needs its own press; delete takes two presses.
- [x] **Verify:** `npm --prefix ui test -- src/features/settings/panes/hosts src/features/ops`; `npm run check`.

### Task M14-T17 (U): Host suggestion and dev server chips

**Files:** `ui/src/features/create/CreateWorktreeDialog.tsx` (Run on), `ui/src/features/sidebar/SessionCard.tsx`,
`ui/src/features/details/` (the Details pane file; the dev reads it first), `ui/src/features/hosts/HostPanel.tsx` (port
owner), `ui/src/i18n/settings/op17.{vi,en}.ts` (new).

**Depends:** T08, T10. **∥M13:** no.

**Behaviour:** S-OPS-9 loads per host and one Gợi ý with "Dùng máy này"; "chưa có số liệu"; the selection never changes by
itself; the dialog takes `monitorWatch` leases while open. S-OPS-11 "Dev server :<port>" chip with Mở on the card and in
Details; the port list's owner column. The new queue reason "Máy đang bận CPU" (S-OPS-10) where queue reasons show.

- [x] **Failing tests:** `CreateWorktreeDialog.placement.test.tsx`, `SessionCard.devserver.test.tsx` (new; `// S-OPS-9`,
  `// S-OPS-11`): suggestion shown, not selected; Dùng máy này selects; chip opens via `portForward` for SSH and the direct
  URL for local and WSL; the HighCpu reason text.
- [x] **Verify:** `npm --prefix ui test -- src/features/create src/features/sidebar src/features/hosts`; `npm run check`.
> NOTE (26/11, CEO): one shared reader per host (`ui/src/state/devservers.ts`: `useHostDevServers`, `openDevServer`) asks
> `devServers` every 20 s while a card, Details or the host panel shows that host and the window is visible; a failed read
> shows no port. The card chip "Dev server :<port>" ("+n" for more ports; ":<port>" in the compact layout) follows the
> host name and opens on a mouse click only, because it sits inside the card's button; keyboard users open it from
> Details, which has a Dev server row with one Mở per port. The card's accessible name gets the chip text before the
> counts. Beside the chip the host name keeps up to 40% of the line and the ticket gives way. The host panel names an
> owner only when the core gives one: session → "thuộc <title>", pid without session → "ngoài app", no pid → nothing
> (SSH and WSL until T11). Run on (Terminal mode, more than one enabled host) asks `placementSuggest` every 10 s and
> lists each host on two lines (name with Gợi ý or the block reason, then CPU, free RAM, free disk) so nothing is cut
> beside Dùng máy này; it leases each remote host with `monitorWatch` while open; Chat mode shows no list. Ports go to
> `t()` as strings (a number gets locale grouping: "5.173"). Outside the list: `ui/src/state/devservers.ts` (the shared
> reader); `cards.css`, `create.css`, `host-panel.css` (styles of the new elements); base `vi.ts`/`en.ts`
> (`team.queue.high_cpu` takes the SPEC S-OPS-10 text "Máy đang bận CPU" / "The CPU is busy");
> `MeetingView.workers.test.tsx` (its exhaustive reason table holds the vi text); `ui/src/ipc/preview.ts`
> (`?scenario=placement` for the screenshots). Red run: 14 failing; the Chat-mode test passes before the code by design
> (it checks that nothing shows).

### Task M14-T18 (U): Host panel › Đĩa

**Files:** `ui/src/features/hosts/DiskTab.tsx` (new), `ui/src/features/hosts/HostPanel.tsx` (tab),
`ui/src/i18n/settings/op18.{vi,en}.ts` (new).

**Depends:** T12, T13, T16. **∥M13:** no.

**Behaviour:** S-OPS-12 Quét (job), the 50 biggest with session, cleanable items with checkboxes and the total, the WSL
compaction note; other items get Copy path and Terminal nhanh. S-OPS-13 Dọn dẹp dialog lists exactly the picked paths and
sizes, the `BackupStep`, two presses, sends the total; the report (deleted, skipped with reason, refused, freed).

- [x] **Failing tests:** `DiskTab.test.tsx` (new; `// S-OPS-12`, `// S-OPS-13`): nothing scans on open; only cleanable items
  have a checkbox; the confirm lists the paths and sends the total; the report.
- [x] **Verify:** `npm --prefix ui test -- src/features/hosts`; `npm run check`.
> NOTE (26/11, CEO): the panel of a WSL or SSH host has two tabs, Tổng quan (the panel as before) and Đĩa; other hosts
> keep the single view. Opening Đĩa only reads (`diskReport`, and `opsJobs` to follow a scan of this host still running);
> Quét starts `diskScan` and reads `opsJobs` every second until the job ends; Huỷ quét calls `opsJobCancel`. A partial or
> failed scan says so above the lists. Có thể dọn lists the cleanable items with a checkbox (path, kind, session, size)
> and the total; Thư mục lớn nhất lists every top item with Copy path and Terminal nhanh, which opens a quick terminal
> (M11-T18) under the lists and `cd`s into the folder (the path in POSIX single quotes; disabled while the host is not
> running). Dọn dẹp… opens the confirm dialog: exactly the picked paths and sizes, the total, `BackupStep` with action
> `cleanup` (the button reads "Sao lưu rồi xoá <size>" while a backup is checked), two presses (disarmed after 5 s), then
> `diskCleanup(host, items, totalKb, backupId)`. The report lists the deleted items and the kept ones with their reason
> and the space freed; the scan is used up, so the lists stay away until Quét lại. Refusals and failures use
> `op15.error.*` words. The dialog sets its live flag on mount: under React StrictMode (development) the cleanup ran but
> the dialog stayed at "Đang dọn…". Outside the list: `ui/src/features/ops/JobProgress.tsx` (the ten T12/T13 error keys
> in `opsErrorKeys`), `ui/src/features/hosts/host-panel.css` (styles of the tab). Red run: the first 10 tests failed (no
> Đĩa tab); the StrictMode test failed against the dialog before that fix; the backup-label test came after the code.

---

### Follow-ups (CEO rulings 24/11, after the T04 audit)

- [ ] **FU-1 (U):** the Backups list flags a work backup whose worktrees have Git LFS files: "tệp LFS chỉ lưu con trỏ" /
  "LFS files saved as pointers only" (pointers-only is accepted; core must report which worktrees use LFS).
- [ ] **FU-2 (R):** a failed work backup names the worktree that failed. Today a failing `git status`/`diff` (for example a
  required global filter) ends the job with `op_backup_status_failed` and no worktree; the job stays cancellable (Huỷ).
  Return the worktree path (fixed key + path field, never output) and show it in BackupStep and JobProgress.

## Phase 6: live and closeout

### Task M14-T19 (L, live): Live on a disposable host

**Files:** `crates/ac-core/tests/live_ops.rs` (new, `#[ignore]`, runs with `AC_LIVE=1`), docs.

**Depends:** all R tasks; a disposable host in `AC_LIVE_OPS_HOST`.

1. **Guard first:**
   - `live_guard_refuses_user_distro` (`// S-OPS-14`): refuses when `AC_LIVE_OPS_HOST` is unset, names this computer,
     names a WSL distro that does not start with `ac-test-`, or names the default distro; the destructive parts refuse
     unless `AC_LIVE_OPS_DESTRUCTIVE` equals the host name;
   - a pure version runs in the normal suite: `live_guard_table` (`// S-OPS-14`).
2. **Read-only:** `live_provision_check`, `live_work_backup` (a dirty worktree → patch, untracked tar, bundle),
   `live_disk_scan`, `live_dev_server_owner` (a `python3 -m http.server` in a session).
3. **Destructive** (also `AC_LIVE_OPS_DESTRUCTIVE`): `live_wsl_stop_marks_lost`, `live_export_import_clone` (creates
   `ac-test-*-clone`, then unregisters it), `live_cleanup_allowlist` (a planted `node_modules` and a symlink to a file outside
   home: the first is deleted, the second skipped).

- [ ] **Verify:** `$env:AC_LIVE='1'; $env:AC_LIVE_OPS_HOST='<host>'; cargo test -p ac-core --all-features --test live_ops -- --ignored --nocapture`
  is green; the destructive part runs with `$env:AC_LIVE_OPS_DESTRUCTIVE='<host>'`. Paste the pass lines into this task.
- [ ] `cargo test -p ac-core --all-features live_guard_table` is green without `AC_LIVE`.

> BLOCKED: no disposable host (AC_LIVE_OPS_HOST).

### Task M14-T20 (L): Close the milestone

- [x] Every S-OPS gap line removed or rewritten with a reason (live-only parts stay as accepted gaps naming T19; S-OPS-10's
  remote part names T09 while M11-T23 is BLOCKED); `node scripts/traceability.mjs --check` green.
- [x] ARCHITECTURE §16 matches what was built.
- [x] ROADMAP ticked.
- [x] CEO re-runs `npm run check`.
> NOTE (26/11, CEO): closed without T01, T09 and T19: T01 and T19 need a disposable host, T09 waits for M11-T23
> (BLOCKED). TRACEABILITY: the S-OPS-14 line gives its reason now (the injected runner is checked under S-OPS-8, the live
> tests are T19), a new line names T09 for the remote part of S-OPS-10, and the live parts of S-OPS-1..14 are under
> "Checked by hand" as waiting for T01 and T19. ARCHITECTURE §16 was checked against the build and updated: the guard and
> maintenance signatures, migration 0024, the dev server owners (job pids on this computer, the watchdog's session tree
> on a host, the 20 s cache), the watchdog additions, `OpKind::Reboot`, `WorktreeBackup.status_skipped`, the cleanup
> report types, the wire casing, the host tools, and the one seam exception (a host's port listing). The IPC list of
> §16.4 matched as it was. The done criteria's tests all exist. `npm run check`: the full merge gate of M14-T11 ran it on
> this same code (only docs change here): Rust 75 test results ok, 0 failed; UI 274 of 274 test files. This branch's own
> gate re-runs the docs checks.

---

## Questions Q1–Q11 (open; recommended default in bold, this plan is written to it)

1. **Q1. Unregister (delete) a distro, or import over an existing one?** **Not in M14.** Import and clone go to a new name
   only; the user deletes a distro in a terminal. If the CEO wants it: only for distros the app created, typed name,
   `backup_need = Required` (a full export from the last 10 minutes).
2. **Q2. Export format?** **`.tar` (plain `--export`).** VHD export only if T01 shows it is much faster and works on a
   running distro.
3. **Q3. Where do exports and imported distros go?** **Exports in `<data_dir>\backups\wsl\`, imports in
   `<data_dir>\wsl\<name>\`, each with an optional folder picker.** No setting.
4. **Q4. How far does provisioning go?** **Only tmux, git (`apt-get install --no-upgrade`) and the work folder, in a PTY where
   the user types the sudo password. No `wsl -u root`. Claude, Codex, sign-in and git identity are copy-only.**
5. **Q5. What can cleanup delete?** **Only the S-OPS-13 allowlist**: git-ignored `target/` and `node_modules/` in app
   worktrees without a live process, `~/.cache`, the npm cache, the Cargo registry cache, the Trash, and the user's own
   `/tmp` entries older than 7 days. No `apt clean`, no `docker prune`, no journal vacuum, no sudo.
6. **Q6. Compact the WSL disk so Windows gets space back?** **No: a one-line note in the Đĩa tab.**
7. **Q7. Hold workers while the lead's host is CPU-bound?** **Yes, with the S-VM-6 alert (≥ 90 % over 60 s), no new
   setting.** Unknown CPU never holds.
8. **Q8. Placement: suggest or pre-select?** **Suggest only** (Gợi ý + Dùng máy này); the user's last choice stays
   selected.
9. **Q9. Dev servers on this computer?** **Yes, with `netstat.exe -ano`** (a system tool, no dependency), matched by the
   session's job.
10. **Q10. Work backup limits and retention?** **2 GB per backup, untracked files over 100 MB skipped and named; kept until
    the user deletes them**, with the total size shown in the pane.
11. **Q11. Confirm for Dừng (distro stop)?** **Two presses plus the count of sessions that become lost** (stop can be undone
    with Khởi động and Khôi phục). No typed name; that stays for the SSH reboot (S-UB-7).
