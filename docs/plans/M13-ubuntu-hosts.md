# M13 — Ubuntu hosts: recovery & safety Implementation Plan

What happens to the work on an Ubuntu host (a WSL distro or an SSH machine) when it reboots, slows down or drops the link.
The app knows the host restarted, lists what was lost and brings it back, conversation and agent team included. It reboots an
SSH host only after it has checked the agents and git on that host. It shows which session a heavy process belongs to and
lets the user freeze or stop it. It keeps a remote terminal usable and the SSH link alive.

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development or superpowers:executing-plans.
> Steps use checkbox (`- [ ]`) syntax.

**Goal:**
- Recovery (S-UB-1..5):
  - a boot id per host, Windows and WSL boots combined;
  - a list of lost sessions with one-click restore, which resumes the right Claude or Codex conversation;
  - restore of a whole agent team, with its queue and undelivered messages.
- Health and safety (S-UB-6..11):
  - Ubuntu health in the host panel;
  - a gated SSH reboot that follows the host until it is back;
  - agent-aware maintenance (wait for turns to finish, never cut one silently);
  - a watchdog per host and per session with explicit freeze, continue and stop;
  - per-session and per-team limits that only warn.
- Remote comfort (S-UB-12..14): tmux scrolling and selection, auto-reconnect, the "connected but no data" card, a per-host
  command limit with priority for user actions, and an SSH key helper.

**Done criteria:**
- Recovery: after a reboot of the disposable host, every lost session is listed, and Khôi phục tất cả brings each back on its
  own conversation (T26, live). Tests: `recovery::tests::lost_needs_missing_tmux_and_changed_boot` and
  `team_restore_lead_first_or_nothing`.
- Safety: the reboot gate refuses this computer, WSL and Docker and a wrong typed name (`reboot_refuses_local_wsl_docker`,
  `typed_name_must_match_exactly`). A watchdog action skips a pid whose start time or command line changed
  (`mismatch_skips_pid`, live in T26).
- The user's own WSL distro is never stopped, rebooted or changed by a test: `live_guard_refuses_user_distro` (T26).
- `npm run check` is green, and `node scripts/traceability.mjs --check` passes with S-UB-1..15 covered or accepted.

**Architecture:**
- **Pure decisions and parsers**, tested without processes:
  - the boot verdict and the lost rule;
  - the health parser and the process-scan parser;
  - the watchdog rules, the ownership of a process by a session tree and the match check of an action;
  - the reconnect backoff;
  - the maintenance state machine;
  - the `sudo -l` parser;
  - the conversation finder's output check.
- **Remote reads and actions** each go through one constant script, sent with `host_argv` (ARCHITECTURE §13.4); user,
  agent and host text is only ever an argument. The scripts are the health script (T04), the conversation finder (T07), the
  reboot check (T13), the process scan (T16) and the signal script (T18).
- **Every one-shot remote command** passes through one per-host gate (T03): at most 4 at a time, user actions first. A
  background read is skipped when it has gone stale.
- **New core pieces:**
  - `crates/ac-core/src/recovery/` (`RecoveryService`: the lost list, session restore and team restore);
  - in `crates/ac-core/src/hosts/`: `gate.rs`, `boot.rs`, `health.rs`, `conversation.rs`, `reboot.rs`, `maintenance.rs`,
    `watchdog.rs`, `sshkey.rs`.
  Their ts-rs types live in the module that owns them, as in M12.
- **IPC** for M13 goes in one new command file, `src-tauri/src/commands/ubuntu.rs`. The UI pulls, as in M11: the host panel
  polls every 5 s while visible, and there is no new event. A changed session still arrives as `session-changed`.
- **One migration** (T02) for every M13 column and table, so that M13 takes one migration number.

**Tech stack:** Rust (ac-core, rusqlite, the existing `proc`, `hosts::exec`, `git::Runner`, `TerminalRuntime`, `TeamService`,
`MonitorService`), Tauri 2, React 19 + TS, Vitest. On hosts: `sh`, `tmux`, `ps`, `kill`, `systemctl`, `sudo -n`, `git`. On
Windows: `ssh.exe`, `ssh-keygen.exe` (Windows OpenSSH, like `ssh.exe` in M11), `wsl.exe`, `reg.exe`. **No new crate, no new
windows-sys feature and no npm package.** ARCHITECTURE §1 is unchanged.

**Spec:** `docs/product/SPEC.md` §21 S-UB-1..15 (added by T00; the §0 out-of-scope line amended). Reused: S-VM-2, S-VM-3,
S-VM-4, S-VM-7, S-VM-9, S-VM-11 (hosts, cost, preflight, tmux) and S-TEAM-5, 8, 9, 10, 11 (team queue, limits, restart, budget).

**Source:** the behaviour analysis of TermNest 1.1.20 (MIT), section 4, items 1–8:
`~/.claude/dossiers/agent-console/2026-11-16-implement/work/termnest-rea/TERMNEST-FEATURES.md`. Only behaviour is taken, never
code. The extensions A, B and C come from the CEO message of 21/11/2026; they go beyond TermNest.

## CEO rulings (21/11/2026, binding)

- **Scope:**
  - items 1–8 of the report's section 4;
  - plus **A** team restore (T09, T10), **B** agent-aware maintenance (T14) and **C** a per-session watchdog with warn-only
    limits (T16–T18).
  - B and C are marked security review **and** data loss.
- **Not in M13:**
  - items 9 (a file dropped into a remote terminal) and 10 (encrypted chat backup);
  - VM lifecycle (create, start, stop or snapshot a VM, WSL distro or container); TermNest has none either;
  - applying apt updates: M13 only shows pending updates and gates the reboot (S-UB-6, S-UB-8).
- **M14 – Vận hành máy Ubuntu (approved by the user 22/11/2026; plan `docs/plans/M14-ubuntu-ops.md`, SPEC §22):** one-click Ubuntu host provisioning; WSL distro
  export/import/clone/start/stop; backups before a risky action; worker placement by load; detecting dev servers by
  themselves; disk cleanup on a host.
- **Migration number:** T02 takes the next free number when it runs. 0021 is the highest on `main` at the time of T00, and M12
  may take more.
- **Q1–Q5:** decided below ("CEO rulings 21/11/2026"); this plan is written to them.

## CEO rulings 21/11/2026

The CEO took every recommended default. Each ruling is binding, and ARCHITECTURE §15.5 repeats it.
- **Q1:** reboot only for SSH hosts, never for a WSL distro or this computer (T13, T22).
- **Q2:** no freeze on this computer in M13, and no new windows-sys feature. Local sessions get Stop only (T18, T23).
- **Q3:** the ed25519 key has no passphrase, and its ACL is restricted to the current user. SPEC S-UB-14 states the risk:
  whoever runs as that user, or an administrator, can use the key (T19, T25).
- **Q4:** the app never writes `~/.ssh/config`; there is a Copy button only (T19, T25).
- **Q5:** no automatic restore, one click only (T08, T21).

## Global Constraints

- AGENTS.md applies in full:
  - test first;
  - exact names;
  - ts-rs for every IPC type;
  - FakeApi for every new command in the same task;
  - `t()` with vi and en keys;
  - `ac-core` without tauri;
  - `CREATE_NO_WINDOW`;
  - `PathBuf` only (the key folder of T19 and the app data paths).
- **No new dependency.** `ssh-keygen.exe` is found the way `ssh.exe` is (`proc::resolve_program`), not bundled.
- **Each UI task owns its i18n fragment** `ui/src/i18n/settings/ub<nn>.{vi,en}.ts` (glob-merged), as M11 did with `vm<nn>`.
- **Remote exec:**
  - every remote command goes through `host_argv` and the gate of T03;
  - each script is a `const`, and paths, ids, pids, public keys and names are `$1…`, never spliced into it;
  - SSH keeps `BatchMode=yes`, except the password install terminal of T19, which is the only interactive ssh and runs in
    a PTY the user types into;
  - a stopped WSL distro is never started, except by the user's explicit Khôi phục (S-UB-3).
- **Destructive actions need an in-app confirm** with two presses, naming the target; no browser `alert` or `confirm`. The
  actions are reboot, freeze, continue, stop, force stop, clearing history, dismissing a team's saved work and deleting a
  key.
- **Logging (S-UB-15):** each such action writes one `tracing` line on target `ac::ops`. The line holds the time, host id,
  session id, action and outcome. It never holds a password, key material, typed text, a command line or terminal output.
  T03 adds the `ops_log` helper that every later task uses; each security task greps its diff for logging of
  `pty_write` data or command lines.
- **Tests never touch the user's own WSL distro.**
  - Unit tests use pretend hosts and injected transports.
  - Live tests (`AC_LIVE=1`, `#[ignore]`) run only on a disposable host named in `AC_LIVE_UB_HOST`: an SSH alias, or a WSL
    distro named `ac-test-*`. They refuse this computer and the default WSL distro (`live_guard_refuses_user_distro`).
  - The reboot live test also needs `AC_LIVE_UB_REBOOT` equal to that host name, on an SSH host.
  - Never `wsl --shutdown` and never `wsl --terminate` on a distro that is not `ac-test-*`.
- **Traceability:**
  - T00 adds every S-UB id with an "Accepted gap: planned in M13-Tnn" line;
  - the task whose test names the id deletes its gap line and regenerates `docs/product/TRACEABILITY.md`.
- **Lanes:**
  - **R** = Rust worker, **U** = UI worker, **L** = lead/CEO (docs, spike, live runs);
  - the UI lane is serial;
  - "∥M12" in the table below = **yes** only if the task touches no file of an open M12 task (T01b, T03, T08–T26) **and**
    waits for no such task; `src-tauri/src/main.rs`, `ui/src/ipc/*` and the generated bindings count as shared. ROADMAP
    marks M13 with the letter F for this.

## Edge cases (each has a red test in the task named)

- **Host offline mid-reboot:** normal while following. T15 `offline_mid_reboot_keeps_waiting`; 10 minutes → "not back"
  (`not_back_after_10min`).
- **Boot id unreadable:** Unknown is never "lost". T05 `verdict_table`; T06 `unknown_boot_never_lost`.
- **Sudo needs a password:** the reboot is unavailable with the reason; the app sends no password. T13 `parse_sudo_l_table`.
- **An agent still running at reboot:** the user waits for turns to finish or chooses "now" twice. T14
  `waits_for_15s_quiet_of_every_agent`, `now_needs_second_confirm_with_count`.
- **Partial restore:** each item has its own result, and a team report lists every member. T08 `failed_item_stays_in_ledger`;
  T10 `report_lists_every_member_and_item`.
- **Clock skew:** no host time is compared with the Windows clock, and waits use `Instant`. T05 `verdict_ignores_read_times`;
  T15 `follow_uses_monotonic_clock`.
- **A WSL distro stopped by the user:**
  - its sessions are lost ("WSL đã dừng") without starting the distro (T06 `stopped_distro_lost_without_starting_it`);
  - the distro starts only on Khôi phục (T08 `stopped_distro_started_only_by_restore`).
- **Many lost sessions:**
  - at most 2 restores per host at a time, Maximum terminals kept (T08 `restore_all_two_per_host`,
    `restore_respects_max_terminals`);
  - the list is paged at 50 (T21).
- **PID reuse** between a scan and an action: start time and command line are checked again in the same remote command. T18
  `mismatch_skips_pid`.
- **A conversation id from the host** is data: it must be a UUID. T07 `conversation_id_must_be_uuid`.
- **A double click** on restore, reboot or a watchdog action does the action once. T08 `double_restore_is_one`; T15
  `second_start_is_refused`.

## Risk flags

| Flag | Where |
|---|---|
| Security review | T03 (every remote one-shot is re-routed); T07 (an id from the host goes into a launch argv); T08 (a restore that resumes sessions); T10 (team restore resumes agents and issues tokens); T11 (new tmux commands); T13, T14, T15 (reboot); T16, T17, T18 (watchdog, actions); T19 (SSH key, password install terminal) |
| Data loss | T09, T10 (the team queue and messages are saved; dismissing deletes them); T14, T15 (reboot cuts work, so the gate must hold); T17, T18 (stop and force stop) |
| Migration / DB | T02 |
| Process leaks | the follow loop of T15 and the auto-reconnect of T12 end with the app and on Huỷ; the install terminal of T19 sits in a `JobGuard` |
| User's WSL | T01 and T26 run only on `AC_LIVE_UB_HOST`; T26 has `live_guard_refuses_user_distro` |

## Review Focus

1. **Nothing destructive without the user.**
   - Restore, reboot and the watchdog act only on a click. A reboot needs the typed name. Every action is confirmed in the
     app and logged without secrets.
   - Tests: T08 `restore_logs_without_command_lines`; T15 `typed_name_must_match_exactly`,
     `every_step_logged_without_secrets`; T16 `watchdog_never_acts_by_itself`; T18 `action_logged_without_cmdline`; T19
     `password_never_logged`.
2. **Injection.**
   - The five constant scripts take their data as arguments only. An id, pid, start time or public key from outside is
     validated before it reaches an argv.
   - Tests: T04 `health_script_is_constant_and_read_only`; T07 `cwd_is_an_argument_not_script_text`,
     `conversation_id_must_be_uuid`; T13 `reboot_argv_table`; T16 `scan_script_constant_read_only`; T18
     `signal_script_constant`; T19 `public_key_line_validated`, `keygen_argv_no_shell_ed25519`.
3. **The right target.**
   - A lost session needs a missing tmux session **and** a Changed boot or a stopped distro.
   - A restore resumes only the conversation of that worktree, and never twice.
   - A signal goes only to a pid whose start time and command line match the scan and that belongs to the SSH user.
   - Tests: T06 `same_boot_missing_tmux_is_ended_not_lost`; T07 `id_in_use_by_live_session_refused`; T18
     `mismatch_skips_pid`, `pid1_and_other_users_refused`, `session_tree_excludes_tmux_server`.
4. **No lost team work (data loss).**
   - The team queue and messages are written through, survive a restart, start nothing by themselves and are delivered
     once.
   - Tests: T09 `restart_keeps_pending_and_starts_nothing`; T10 `message_delivered_once`, `lead_first_or_nothing`.
5. **Cost.**
   - Health runs every 60 s and the watchdog scan every 20 s, only while the host is watched (or, for the scan, has a running
     session). There are at most 4 one-shots per host.
   - Tests: T04 `health_every_60s_only_while_watched`; T16 `scan_cadence_watched_or_running`; T03 `gate_caps_four_per_host`.

## Lanes and waves

| Task | Lane | Goal | Depends | ∥M12 | Flags |
|---|---|---|---|---|---|
| T00 | L | Docs: SPEC §21 + §0 line, plan, ROADMAP, TRACEABILITY gap lines | – | yes | – |
| T01 | L | Spike S4 on a disposable host: boot ids, health files, sudo, conversation layouts, tmux options, ps, signals, ssh-keygen, password ssh in ConPTY | T00 | yes | user's WSL |
| T02 | R | Migration (next free number): boots, lost flags, limits, `team_pending` | T00 | yes | DB |
| T03 | R | `hosts/gate.rs`: 4 per host, priorities, stale skip; re-route every remote one-shot; `ops_log` | T00; M11-T15..T19 | yes | SEC |
| T04 | R | `hosts/health.rs`: health script and parser, 60 s cadence, `HostSnapshot.health` + FakeApi | T01, T03; M11-T06/T07 | no (ipc) | – |
| T05 | R | `hosts/boot.rs`: combined boot id, verdict, recording per host and session | T02, T04; M11-T18 | yes | – |
| T06 | R | `recovery/`: lost rule, detection, `lost_list`, `lost_dismiss` + FakeApi | T05 | no (ipc) | – |
| T07 | R | `hosts/conversation.rs`: find the conversation of a worktree; resume argv for remote tmux | T01, T03; M11-T18 | yes | SEC |
| T08 | R | Restore: `lost_restore` (checks, 2 per host, results, once per boot) + FakeApi | T06, T07 | no (ipc) | SEC |
| T09 | R | Team queue and messages written through to `team_pending`; team stop reason | T02; M10 | yes* | data |
| T10 | R | `team_restore`, `team_pending_discard` + FakeApi | T08, T09 (remote teams: M11-T23) | no (ipc) | SEC · data |
| T11 | R | tmux options at create; `session_scroll`, `session_clear_history` + FakeApi | T01; M11-T18 | no (ipc) | SEC |
| T12 | R | Auto-reconnect backoff; probe "no data" + `monitor_reopen`; settings block `hosts_ops` + FakeApi | T03, T06; M11-T06/T18 | no (ipc) | – |
| T13 | R | `hosts/reboot.rs` check: sessions, tmux, git dirty/unpushed, `sudo -n -l` + FakeApi | T01, T03, T04; M11-T16/T17 | no (ipc) | SEC |
| T14 | R | `hosts/maintenance.rs`: pure state machine + holds (create, input, quick, restore, team queue) | T13, T08 | yes | SEC · data |
| T15 | R | Reboot runner and follow: `reboot_start`, `reboot_cancel`, `reboot_status` + FakeApi | T14, T05, T06 | no (ipc) | SEC · data |
| T16 | R | `hosts/watchdog.rs` scan, rules, session ownership, `watchdog_report` + FakeApi | T01, T03, T12; M11-T05/T06 | no (ipc) | SEC |
| T17 | R | Per-session and per-team limits (warn only): `session_set_limits`, `team_set_limits` + FakeApi | T02, T16 | no (ipc) | SEC · data |
| T18 | R | Watchdog actions: `watchdog_act` (freeze, continue, stop, force stop; match rule) + FakeApi | T16 | no (ipc) | SEC · data |
| T19 | R | `hosts/sshkey.rs`: create, list, delete; password install terminal + FakeApi | T01, T03 | no (ipc) | SEC |
| T20 | U | Host panel: health block, row badges, "no data" card | T04, T12; M11-T09 | no | – |
| T21 | U | Lost-session list, restore, team restore report | T08, T10 | no | – |
| T22 | U | Reboot dialog, waiting banner, follow, restore offer | T15, T21 | no | – |
| T23 | U | Watchdog tab, actions, rules settings, limits in Details and the lead tile | T17, T18 | no | – |
| T24 | U | Terminal: mouse-report filter, wheel to tmux, clear history, auto-reconnect card | T11, T12; M11-T22 | no | – |
| T25 | U | Settings › Hosts › SSH keys | T19 | no | – |
| T26 | L | Live on the disposable host (AC_LIVE), reboot behind its own opt-in | all R tasks | – | user's WSL |
| T27 | L | Close the milestone | all | – | – |

\*T09 edits `team/mod.rs`; no open M12 task lists it (M12-T13 changes the meeting side only). Check the M12 diff before merging.

**Waves:**
- **W0:** T00 → T01 ∥ T02 ∥ T03.
- **W1:** T04 → T05 → T06; in parallel T07, T09, T11.
- **W2:** T08 → T10; T12; T13 → T14 → T15.
- **W3:** T16 → (T17 ∥ T18); T19.
- **W4** (UI, serial): T20 → T21 → T22 → T23 → T24 → T25.
- **W5:** T26 → T27.

**Parallel with M12** (no shared files, waiting for no open M12 task): T01, T02, T03, T05, T07, T09, T14.

**Verification:** R tasks run `cargo test -p ac-core --all-features -- <tests>` and U tasks
`npm --prefix ui test -- <file>`; every task runs `npm run check`. Cargo takes one positional filter, so several go after `--`.

## Rejected

- **Automatic restore after a reboot** (TermNest has it as an option): it contradicts S-VM-11 and S-TEAM-10, which never
  re-attach or resume by themselves. Q5.
- **Automatic watchdog actions:** M13 only reports (S-UB-9); an action needs a click.
- **Rebooting a WSL distro or this computer:** that is VM lifecycle, M14. Q1.
- **The app editing `~/.ssh/config` or sudoers:** copy-only text (S-UB-7, S-UB-14). Q4.
- **Keeping the password in memory or passing it to `ssh` through `SSH_ASKPASS`:** the user types it into ssh's own prompt in
  a PTY (T19).
- **Matching processes by name only:** ownership comes from the session's tmux server, and a signal needs the start time and
  command line to match.
- **Freezing Windows processes:** this needs a new windows-sys feature (`Win32_System_Diagnostics_ToolHelp` + SuspendThread).
  Q2.
- **Cropping the tmux status line in the UI** (TermNest's way): the app owns its tmux server, so `status off` is simpler.

## Open / unsure

- The source of the Windows boot part. The candidates are a registry boot counter read with `reg.exe` and the boot time from
  `GetTickCount64`. T01 measures both and picks one; the interfaces below call it `windows_boot_part()`.
- Where Claude keeps a remote transcript (the encoding of the folder name) and how Codex records the working folder of a
  rollout: believed from the TermNest report, proved in T01.
- Whether tmux with `mouse off` passes a pane's mouse-report requests to the outer terminal. The UI filter of T24 makes the
  answer irrelevant, but T01 records it.
- Update counts: the update-notifier file may be stale or absent (no `update-notifier-common`); "—" then.
- The planner did not read `team/wait.rs`, `sessions/hooks/spawn.rs` or `TerminalView.tsx`. The accessor names in T09, T10,
  T14 and T24 are proposals: the dev reads the code first.

---

### Task M13-T00 (L): Docs. SPEC §21, plan, ROADMAP, accepted gaps

**Files:** `docs/product/SPEC.md` (§0 out-of-scope line, new §21), `docs/architecture/ARCHITECTURE.md` (new §15),
`docs/plans/M13-ubuntu-hosts.md` (this file), `docs/plans/ROADMAP.md`, `docs/product/TRACEABILITY.md`.

- [x] SPEC §21 S-UB-1..15; §0 names host operations beyond §21 as out of scope.
- [x] One "Accepted gap: planned in M13-Tnn" line per S-UB id: S-UB-1→T05, S-UB-2→T06, S-UB-3→T08, S-UB-4→T07,
  S-UB-5→T10, S-UB-6→T04, S-UB-7→T15, S-UB-8→T14, S-UB-9→T16, S-UB-10→T18, S-UB-11→T17, S-UB-12→T11, S-UB-13→T12,
  S-UB-14→T19, S-UB-15→T26.
- [x] ARCHITECTURE §15 "Ubuntu hosts" (core layout, data, types, IPC, rules), written to the CEO rulings of 21/11/2026. The
  header of ARCHITECTURE.md asks for its own commit: commit it apart from the other T00 files.
- [x] CEO rulings Q1–Q5 recorded (above); SPEC S-UB-14 states the Q3 risk.
- [x] **Failing tests:** none (docs). With §21 in the SPEC and no gap lines, `node scripts/traceability.mjs --check` fails with
  "Requirements without a test: S-UB-1 … S-UB-15".
- [x] **Verify:** `node scripts/traceability.mjs`, then `node scripts/traceability.mjs --check` exits 0.
  Commit `docs(M13-T00): SPEC §21, plan, roadmap, accepted gaps`.

### Task M13-T01 (L, live): Spike S4, Ubuntu hosts

**Files:** `docs/architecture/PROTOCOLS.md` (new § "Ubuntu hosts (spike S4, M13-T01)"), `fixtures/protocol/ubuntu/`.

**Depends:** T00. **∥M12:** yes. **Flags:** user's WSL.

Run **only** on a disposable host: an SSH VM, or a WSL distro the user made for it and named `ac-test-*`. Never on the user's
own distros (`Ubuntu`, `Ubuntu-22.04`), never `wsl --shutdown`. As in M11-T12: no command line of another process is read or
printed, no credential file is opened, and demo names are used in the fixtures. Measure and record:
1. The Linux boot id (`/proc/sys/kernel/random/boot_id`): the same in two distros of one VM; a new value after a distro
   terminate and after a VM restart (only the `ac-test-*` distro).
   The Windows boot part: a registry boot counter with `reg.exe query`, against the boot time from `GetTickCount64`
   (stable across a clock change?). Pick one.
2. The health files on Ubuntu 22.04 and 24.04: `/etc/os-release`, `/var/run/reboot-required(.pkgs)`, the update-notifier
   file (its exact text), `systemctl --failed --no-legend --plain` (also with no systemd), `df -Pk`. Fixture: one health block.
3. `sudo -n -l reboot` for root, a NOPASSWD user, a user who needs a password and a user with no right (fixtures). Over ssh:
   the exit code and output of `sudo -n reboot` at the moment the link drops. How long until the new boot id can be read.
4. Claude (if installed on the host): the transcript path for a worktree folder, and `--resume <id>` inside tmux.
   Codex: the rollout path, the first-line field that holds the working folder, and `codex resume <id>`. If no CLI is
   installed: write NOT PROVED, and T07 builds from the documentation with fixtures marked unproven.
5. tmux 3.2a and 3.6:
   - `set -g window-size latest`, `status off` and `history-limit 50000` in the `new-session` call;
   - `copy-mode` with `send-keys -X -N <n> scroll-up/scroll-down/history-top/history-bottom` and `#{alternate_on}`;
   - `clear-history`;
   - whether the inner program's mouse-mode requests reach the outer terminal with `mouse off`.
6. `ps -eo pid=,ppid=,uid=,rss=,pcpu=,etimes=,comm=,args=` together with the start time from `/proc/<pid>/stat` field 22:
   one scan format that gives pid, ppid, uid, start time, RSS, CPU, comm and args, on 22.04 and 24.04 (fixture). Also SIGSTOP and SIGCONT on a process tree, and SIGTERM.
7. Windows `ssh-keygen.exe -t ed25519 -N "" -C <c> -f <path>`: where it lives, whether it prompts, the ACL of the files it
   writes (`icacls`), and the fingerprint output (`-l -f`).
8. `ssh.exe` with password login in a ConPTY: the prompt bytes, the host-key question, the exit code on a wrong password.

- [ ] **Failing tests:** none (a spike): measured and recorded.
- [ ] **Verify:** PROTOCOLS § "Ubuntu hosts" answers 1–8, each PROVED / NOT PROVED with the command shape, and lists
  "Consequences for M13 tasks" (DIFFERS marks where it contradicts this plan). Fixtures are committed. T04–T19 read them.

> BLOCKED: no disposable host (AC_LIVE_UB_HOST). Tasks that need T01 measurements use the plan's documented assumptions as named constants (comment "assumption until M13-T01") and synthetic fixtures listed in `fixtures/protocol/ubuntu/README.md`.

---

## Phase 1: foundations

### Task M13-T02 (R): Migration for M13

**Files:**
- `crates/ac-core/src/db/migrations/00NN_ubuntu_hosts.sql` (new; **NN = the next free number when T02 runs**, after 0021 and
  any M12 migration);
- `crates/ac-core/src/db/mod.rs` (registers it);
- `crates/ac-core/tests/db_m13.rs` (new).

**Depends:** T00. **∥M12:** yes (check that M12 has not taken the same number at merge). **Flags:** migration / DB.

**Interfaces** (planner-level; the dev may refine them in this block before the red tests):
```sql
CREATE TABLE host_boots (host_id TEXT PRIMARY KEY REFERENCES hosts(id) ON DELETE CASCADE, boot_id TEXT NOT NULL, read_at TEXT NOT NULL);
ALTER TABLE sessions ADD COLUMN boot_id TEXT;            -- the boot under which its tmux was last seen alive (S-UB-1)
ALTER TABLE sessions ADD COLUMN lost_boot_id TEXT;       -- the boot at which it was found lost; NULL = not lost (S-UB-2)
ALTER TABLE sessions ADD COLUMN lost_reason TEXT CHECK (lost_reason IN ('host_rebooted','wsl_restarted','wsl_stopped','app_stopped'));
ALTER TABLE sessions ADD COLUMN lost_dismissed INTEGER NOT NULL DEFAULT 0;
ALTER TABLE sessions ADD COLUMN ram_limit_mb INTEGER;    -- S-UB-11, NULL = off
ALTER TABLE sessions ADD COLUMN cpu_limit_pct INTEGER;   -- S-UB-11, averaged over 60 s; on a lead also the team limit columns below
ALTER TABLE sessions ADD COLUMN team_ram_limit_mb INTEGER;
ALTER TABLE sessions ADD COLUMN team_cpu_limit_pct INTEGER;
CREATE TABLE team_pending (id TEXT PRIMARY KEY, lead_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('worker','message')), worker_id TEXT REFERENCES sessions(id) ON DELETE CASCADE,
  ord INTEGER NOT NULL, payload TEXT NOT NULL, created_at TEXT NOT NULL);   -- S-UB-5
```

- [x] **Failing tests** (`crates/ac-core/tests/db_m13.rs`):
  - `migration_m13_keeps_rows` (a database with hosts, sessions and a team migrates; the old values are unchanged);
  - `new_columns_default_off` (lost flags NULL / 0, limits NULL);
  - `team_pending_cascades_with_lead`;
  - `lost_reason_check_rejects_unknown`.
- [x] **Verify:** `cargo test -p ac-core --all-features --test db_m13`; `npm run check`.

**Review:** migration on a database that has rows; the number is free on `main` at merge time.

### Task M13-T03 (R): Per-host gate, re-route the remote one-shots, `ops_log`

**Files:**
- `crates/ac-core/src/hosts/gate.rs` (new), `crates/ac-core/src/hosts/mod.rs` (`pub mod gate;`);
- the call sites of one-shot remote commands: `crates/ac-core/src/git/mod.rs` (the `Runner::Host` run),
  `crates/ac-core/src/hosts/preflight.rs`, `crates/ac-core/src/hosts/ports.rs`, `crates/ac-core/src/sessions/terminal.rs`
  (has-session / list / kill only; the interactive attach is not gated).

**Depends:** T00; M11-T15..T19 (done). **∥M12:** yes. **Flags:** security review.

**Interfaces:**
```rust
pub enum Priority { User, Background }          // S-UB-13
pub struct HostGate;                             // one per process, keyed by host id
impl HostGate {
    pub fn run(&self, host_id: &str, priority: Priority, period: Option<Duration>,
               command: std::process::Command, timeout: Duration) -> Result<Option<Captured>>;   // Ok(None) = skipped (stale background)
}
pub(crate) fn ops_log(host_id: &str, session_id: Option<&str>, action: &str, outcome: &str);  // S-UB-15, target "ac::ops"
```
- At most 4 one-shots run per host. A waiting `User` command goes before every waiting `Background` one. A `Background`
  command that has waited longer than its `period` returns `Ok(None)` and runs nothing.
- `ops_log` takes no free-form text other than `outcome`, which is a short fixed key (`"sent"`, `"refused:sudo"`, …).

- [x] **Failing tests** (`// S-UB-13` for the gate):
  - `gate_caps_four_per_host`;
  - `user_action_jumps_background`;
  - `stale_background_is_skipped`;
  - `hosts_are_independent`;
  - `attach_not_counted` (the interactive attach of `terminal.rs` does not take a slot);
  - `every_remote_one_shot_goes_through_the_gate` (a grep test: `run_capture` with a `host_argv` argv is called only from
    `gate.rs`);
  - `ops_log_has_no_free_text` (the signature, and a captured log line on a pretend action).
- [x] **Verify:** `cargo test -p ac-core --all-features -- hosts::gate every_remote_one_shot_goes_through_the_gate ops_log_has_no_free_text`;
  `npm run check`.

**Review:** security: no remote one-shot is left outside the gate; the gate changes no argv.

### Task M13-T04 (R): Ubuntu health: script, parser, 60 s cadence, `HostSnapshot.health`

**Files:**
- `crates/ac-core/src/hosts/health.rs` (new), `crates/ac-core/src/hosts/mod.rs`;
- `crates/ac-core/src/monitor/mod.rs` (`HostSnapshot.health`), `crates/ac-core/src/monitor/service.rs` (the 60 s read while
  watched);
- `ui/src/ipc/{fake,seed}.ts`, `ui/src/ipc/fake.health.test.ts` (new);
- generated `ui/src/bindings/` (`cargo test -p ac-core --all-features export_bindings`).

**Depends:** T01 (fixtures), T03; M11-T06, M11-T07. **∥M12:** no (ipc).

**Interfaces:**
```rust
pub const HEALTH_SCRIPT: &str = /* sections @@boot @@os @@reboot @@updates @@failed @@df, then @@end; reads files only */;
pub struct HostHealth { pub read_at_ms: u64, pub boot_id: Option<String>, pub os: Option<String>,
    pub reboot_required: Option<bool>, pub reboot_packages: Vec<String>,        // ≤ 20
    pub updates: Option<u32>, pub security_updates: Option<u32>,
    pub failed_units: Option<Vec<String>>,                                       // ≤ 50; None = systemctl absent
    pub disks: Vec<DiskUsage> }
pub fn parse_health(text: &str) -> Option<HostHealth>;   // None = incomplete block
// HostSnapshot gains: pub health: Option<HostHealth>
```
- It is read every 60 s while the host is watched (the leases of M11-T04), never for a stopped distro, and through the gate
  as `Background` with a 60 s period.
- An on-demand read (`hosts::health::read_now(host)`, used by T05, T06, T13 and T15) goes through the gate as `User`.

- [x] **Failing tests** (`// S-UB-6`):
  - `parse_health_ubuntu_2404`, `parse_health_ubuntu_2204` (T01 fixtures);
  - `parse_health_missing_files_are_none` (no systemd, no update-notifier → `None`, not 0);
  - `lists_are_capped` (20 packages, 50 units, 256 disks);
  - `health_script_is_constant_and_read_only` (no `apt`, `sudo`, write redirection, `rm` or network command; the script has
    no `$` other than its own variables);
  - `incomplete_block_keeps_last_good`;
  - `health_every_60s_only_while_watched`;
  - `stopped_distro_never_read`;
  - `fake_snapshot_has_health` (`ui/src/ipc/fake.health.test.ts`).
- [x] **Verify:** `cargo test -p ac-core --all-features -- hosts::health health_every_60s_only_while_watched stopped_distro_never_read`;
  `npm --prefix ui test -- src/ipc/fake.health.test.ts`; `npm run check`.

### Task M13-T05 (R): Combined boot id and verdict

**Files:** `crates/ac-core/src/hosts/boot.rs` (new), `crates/ac-core/src/hosts/mod.rs`,
`crates/ac-core/src/sessions/terminal.rs` (record `sessions.boot_id` after create, attach and has-session 0).

**Depends:** T02, T04; M11-T18. **∥M12:** yes.

**Interfaces:**
```rust
pub struct BootId { pub windows: Option<String>, pub linux: Option<String> }   // shown as "<windows>/<linux>"
pub enum BootVerdict { Same, Changed, Unknown }
pub fn windows_boot_part() -> Option<String>;          // the T01 source
pub fn verdict(kind: HostKind, recorded: &BootId, now: &BootId) -> BootVerdict;   // pure
pub fn parse_linux_boot_id(text: &str) -> Option<String>;   // a 36-char UUID or None
```
- For WSL, a changed Windows part is Changed even when `now.linux` is `None`. For SSH the Windows part is always `None`.
- Unknown is returned whenever a needed part is missing on either side. Read times are never inputs to `verdict`.

- [x] **Failing tests** (`// S-UB-1`):
  - `combined_boot_id_format`;
  - `verdict_table` (WSL and SSH rows: same, linux changed, windows changed with linux unknown, both unknown, recorded
    empty);
  - `boot_id_must_be_uuid`;
  - `verdict_ignores_read_times`;
  - `session_boot_recorded_on_attach` (a pretend host: launch and has-session 0 write `sessions.boot_id`; has-session 1 does
    not);
  - `host_boot_saved_on_read` (`host_boots`).
- [x] **Verify:** `cargo test -p ac-core --all-features -- hosts::boot session_boot_recorded_on_attach host_boot_saved_on_read`;
  `npm run check`.

### Task M13-T06 (R): Lost sessions: rule, detection, `lost_list`, `lost_dismiss`

**Files:**
- `crates/ac-core/src/recovery/mod.rs` (new), `crates/ac-core/src/lib.rs` (`pub mod recovery;`, `Core::recovery()`,
  created on first use like `Core::monitor()`);
- `crates/ac-core/src/sessions/hooks/lifecycle.rs` (start-up detection for owned remote sessions);
- `src-tauri/src/commands/ubuntu.rs` (new), `src-tauri/src/commands/mod.rs`, `src-tauri/src/main.rs`;
- `ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.recovery.test.ts` (new);
- generated `ui/src/bindings/`.

**Depends:** T05. **∥M12:** no (ipc).

**Interfaces:**
```rust
pub enum LostReason { HostRebooted, WslRestarted, WslStopped, AppStopped }   // snake_case
pub struct LostEntry { pub session_id: String, pub host_id: String, pub team_lead_id: Option<String>,
    pub reason: LostReason, pub found_at: String, pub conversation: Option<bool> }
pub fn is_lost(tmux_present: Option<bool>, verdict: BootVerdict, distro_stopped: bool) -> Option<LostReason>;  // pure
// IPC
lost_list() -> Vec<LostEntry>;            // not dismissed, ordered by host then found_at
lost_dismiss(session_ids: Vec<String>) -> ();
```
- Detection runs at start-up, on Kết nối lại and when the health read sees a new boot. At start-up it makes one
  `has-session` per owned remote session on a running host, through the gate as `Background`. A stopped distro is judged
  without being started.

- [x] **Failing tests** (`// S-UB-2`):
  - `lost_needs_missing_tmux_and_changed_boot`;
  - `same_boot_missing_tmux_is_ended_not_lost`;
  - `unknown_boot_never_lost`;
  - `stopped_distro_lost_without_starting_it`;
  - `entry_once_per_boot`;
  - `dismissed_stays_dismissed_for_that_boot`;
  - `startup_detection_runs_has_session_only_on_running_hosts`;
  - `fake_lost_list_and_dismiss` (`ui/src/ipc/fake.recovery.test.ts`).
- [x] **Verify:** `cargo test -p ac-core --all-features -- recovery startup_detection_runs_has_session_only_on_running_hosts`;
  `npm --prefix ui test -- src/ipc/fake.recovery.test.ts`; `npm run check`.

### Task M13-T07 (R): The right conversation: finder and resume argv

**Files:** `crates/ac-core/src/hosts/conversation.rs` (new), `crates/ac-core/src/hosts/mod.rs`,
`crates/ac-core/src/sessions/terminal.rs` (`remote_words` New takes an optional resume id).

**Depends:** T01, T03; M11-T18. **∥M12:** yes. **Flags:** security review.

**Interfaces:**
```rust
pub const FIND_CONVERSATION_SCRIPT: &str = /* $1 = agent ("claude"|"codex"), $2 = worktree path; prints one id or nothing */;
pub fn find_conversation(host: &Host, agent: AgentKind, worktree: &str) -> Result<Option<String>>;   // via the gate, User
pub fn valid_conversation_id(s: &str) -> bool;   // UUID only
// remote_words(host, session, RemoteTerminalAction::New) gains resume: Option<&str>:
//   claude → ["--resume", id]; codex → ["resume", id]; blank → refused
```
- The layouts are those that T01 proved: Claude, the newest `*.jsonl` of the worktree's project folder; Codex, the newest
  rollout whose session-meta working folder equals `$2` (fixed-string match, no regex built from the path).
- The id is stored with `SessionService::set_agent_ref`. An id that another live session of the app uses is refused.

- [x] **Failing tests** (`// S-UB-4`):
  - `find_claude_transcript_newest_for_cwd` and `find_codex_rollout_by_cwd` (the T01 fixtures, through a pretend host);
  - `conversation_id_must_be_uuid` (a table: path, `--x`, `;`, newline, 35 and 37 chars);
  - `cwd_is_an_argument_not_script_text`;
  - `remote_new_with_resume_argv` (claude and codex rows, beside the M11 `remote_terminal_argv_tmux`);
  - `no_id_no_resume_flag`;
  - `id_in_use_by_live_session_refused`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- hosts::conversation remote_new_with_resume_argv no_id_no_resume_flag id_in_use_by_live_session_refused`;
  `npm run check`.

**Review:** security: the host's answer is data; the only words added to the launch are a validated UUID.

### Task M13-T08 (R): Restore: `lost_restore`

**Files:** `crates/ac-core/src/recovery/mod.rs`, `crates/ac-core/src/sessions/terminal.rs` (a restore entry point over
`start_remote_locked(create = true)` with the resume id), `src-tauri/src/commands/ubuntu.rs`, `src-tauri/src/main.rs`,
`ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.recovery.test.ts`, generated `ui/src/bindings/`.

**Depends:** T06, T07. **∥M12:** no (ipc). **Flags:** security review.

**Interfaces:**
```rust
pub enum RestoreOutcome { Restored, AlreadyRunning, NoConversation, Waiting, Failed { reason: String } }  // tag "kind"
pub struct RestoreResult { pub session_id: String, pub outcome: RestoreOutcome }
lost_restore(session_ids: Vec<String>, fresh_agent: bool) -> Vec<RestoreResult>;
// fresh_agent = the explicit "Mở agent mới trong worktree này" for a NoConversation entry; never implied
```
- Per session: host enabled and reachable; preflight (tmux and the agent); M11 ownership; has-session 1 (0 → re-attach,
  `AlreadyRunning`); then create with the resume id.
- At most 2 per host at a time, Maximum terminals kept, 60 s timeout each. The result is written before the next session
  starts; a failed session keeps its entry.
- A restore of a session on a stopped WSL distro may start it: this is the only path in the app that does.

- [x] **Failing tests** (`// S-UB-3`):
  - `restore_checks_preflight_and_ownership`;
  - `restore_reattaches_when_tmux_still_there`;
  - `restore_all_two_per_host`;
  - `restore_respects_max_terminals`;
  - `double_restore_is_one`;
  - `failed_item_stays_in_ledger`;
  - `no_conversation_needs_explicit_fresh_agent`;
  - `stopped_distro_started_only_by_restore` (a grep test: no other caller starts a stopped distro);
  - `restore_logs_without_command_lines`;
  - `fake_lost_restore_results`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- recovery stopped_distro_started_only_by_restore`;
  `npm --prefix ui test -- src/ipc/fake.recovery.test.ts`; `npm run check`.

**Review:** security: resumes only the stored conversation of that session, once; no workload outside the owned worktree.

---

## Phase 2: teams, terminal, resilience

### Task M13-T09 (R): Save the team queue and messages (`team_pending`)

**Files:** `crates/ac-core/src/team/mod.rs` (write-through where the queue and the waiting messages change),
`crates/ac-core/src/team/wait.rs` (if the waiting messages live there; the dev reads it first),
`crates/ac-core/src/sessions/hooks/lifecycle.rs` (team members stopped by the app get `lost_reason = app_stopped`, or
`host_rebooted` when the boot of this computer changed).

**Depends:** T02; M10 (done). **∥M12:** yes*. **Flags:** data loss.

**Interfaces:** `team_pending` rows (T02): `kind = worker` holds a `Queued` worker (everything needed to start it later,
task included); `kind = message` holds one message for `worker_id`, with the id it is delivered under. They are written in
the same step as the in-memory change and deleted when the worker starts or the message is delivered. The caps are those of
S-TEAM-5 and S-TEAM-8 (32 queued, 20 messages), unchanged.

- [x] **Failing tests** (`// S-UB-5`):
  - `queue_written_through`;
  - `messages_written_through_and_cleared_on_delivery`;
  - `restart_keeps_pending_and_starts_nothing` (a restart of the core: rows kept, no worker started, no message sent;
    S-TEAM-10 still holds);
  - `pending_caps_unchanged`;
  - `team_stop_reason_reboot_vs_app_stop`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- queue_written_through messages_written_through_and_cleared_on_delivery restart_keeps_pending_and_starts_nothing pending_caps_unchanged team_stop_reason_reboot_vs_app_stop`;
  `npm run check`.

**Review:** data loss: a row is deleted only after the start or the delivery succeeded.

### Task M13-T08 (R): Restore: `lost_restore`

**Files:** `crates/ac-core/src/recovery/mod.rs`, `crates/ac-core/src/sessions/terminal.rs` (a restore entry point over
`start_remote_locked(create = true)` with the resume id), `src-tauri/src/commands/ubuntu.rs`, `src-tauri/src/main.rs`,
`ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.recovery.test.ts`, generated `ui/src/bindings/`.

**Depends:** T06, T07. **∥M12:** no (ipc). **Flags:** security review.

**Interfaces:**
```rust
pub enum RestoreOutcome { Restored, AlreadyRunning, NoConversation, Waiting, Failed { reason: String } }  // tag "kind"
pub struct RestoreResult { pub session_id: String, pub outcome: RestoreOutcome }
lost_restore(session_ids: Vec<String>, fresh_agent: bool) -> Vec<RestoreResult>;
// fresh_agent = the explicit "Mở agent mới trong worktree này" for a NoConversation entry; never implied
```
- Per session: host enabled and reachable; preflight (tmux and the agent); M11 ownership; has-session 1 (0 → re-attach,
  `AlreadyRunning`); then create with the resume id.
- At most 2 per host at a time, Maximum terminals kept, 60 s timeout each. The result is written before the next session
  starts; a failed session keeps its entry.
- A restore of a session on a stopped WSL distro may start it: this is the only path in the app that does.

- [ ] **Failing tests** (`// S-UB-3`):
  - `restore_checks_preflight_and_ownership`;
  - `restore_reattaches_when_tmux_still_there`;
  - `restore_all_two_per_host`;
  - `restore_respects_max_terminals`;
  - `double_restore_is_one`;
  - `failed_item_stays_in_ledger`;
  - `no_conversation_needs_explicit_fresh_agent`;
  - `stopped_distro_started_only_by_restore` (a grep test: no other caller starts a stopped distro);
  - `restore_logs_without_command_lines`;
  - `fake_lost_restore_results`.
- [ ] **Verify:** `cargo test -p ac-core --all-features -- recovery stopped_distro_started_only_by_restore`;
  `npm --prefix ui test -- src/ipc/fake.recovery.test.ts`; `npm run check`.

**Review:** security: resumes only the stored conversation of that session, once; no workload outside the owned worktree.

---

## Phase 2: teams, terminal, resilience

### Task M13-T09 (R): Save the team queue and messages (`team_pending`)

**Files:** `crates/ac-core/src/team/mod.rs` (write-through where the queue and the waiting messages change),
`crates/ac-core/src/team/wait.rs` (if the waiting messages live there; the dev reads it first),
`crates/ac-core/src/sessions/hooks/lifecycle.rs` (team members stopped by the app get `lost_reason = app_stopped`, or
`host_rebooted` when the boot of this computer changed).

**Depends:** T02; M10 (done). **∥M12:** yes*. **Flags:** data loss.

**Interfaces:** `team_pending` rows (T02): `kind = worker` holds a `Queued` worker (everything needed to start it later,
task included); `kind = message` holds one message for `worker_id`, with the id it is delivered under. They are written in
the same step as the in-memory change and deleted when the worker starts or the message is delivered. The caps are those of
S-TEAM-5 and S-TEAM-8 (32 queued, 20 messages), unchanged.

- [x] **Failing tests** (`// S-UB-5`):
  - `queue_written_through`;
  - `messages_written_through_and_cleared_on_delivery`;
  - `restart_keeps_pending_and_starts_nothing` (a restart of the core: rows kept, no worker started, no message sent;
    S-TEAM-10 still holds);
  - `pending_caps_unchanged`;
  - `team_stop_reason_reboot_vs_app_stop`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- queue_written_through messages_written_through_and_cleared_on_delivery restart_keeps_pending_and_starts_nothing pending_caps_unchanged team_stop_reason_reboot_vs_app_stop`;
  `npm run check`.

**Review:** data loss: a row is deleted only after the start or the delivery succeeded.

### Task M13-T10 (R): Team restore: `team_restore`, `team_pending_discard`

> CEO ruling 22/11: at-most-once delivery

**Files:** `crates/ac-core/src/recovery/mod.rs`, `crates/ac-core/src/team/mod.rs` (a restore entry point that goes through the
normal admission and issues new tokens), `src-tauri/src/commands/ubuntu.rs`, `src-tauri/src/main.rs`,
`ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.recovery.test.ts`, generated `ui/src/bindings/`.

**Depends:** T08, T09. Remote teams need M11-T23 (BLOCKED); the local part does not wait for it, and a remote team row
cannot occur until then. **∥M12:** no (ipc). **Flags:** security review, data loss.

**Interfaces:**
```rust
pub enum MemberOutcome { Restored, Queued, NotRestored { reason: String }, LeftStopped }   // tag "kind"
pub struct TeamRestoreReport { pub lead_id: String, pub members: Vec<(String, MemberOutcome)>,
    pub queue_restored: u32, pub queue_total: u32, pub messages_delivered: u32, pub messages_total: u32 }
team_restore(lead_id: String) -> TeamRestoreReport;
team_pending_discard(lead_id: String) -> ();   // the two presses are in the UI; this deletes team_pending rows of that lead
```
Order (S-UB-5):
1. The lead; if it fails, nothing else runs.
2. The workers that were running or waiting, through admission.
3. The queue, in `ord` order.
4. The messages, once each.
A cut turn gets the notice `notice.team_restored_cut`, and the lead's next `team_wait` carries the news.

- [x] **Failing tests** (`// S-UB-5`):
  - `team_restore_lead_first_or_nothing`;
  - `stopped_on_purpose_stay_stopped`;
  - `workers_through_admission_may_queue`;
  - `queue_order_kept`;
  - `message_delivered_once` (a second `team_restore` delivers nothing again);
  - `paused_budget_stays_paused`;
  - `interrupted_turn_notice_not_resent`;
  - `report_lists_every_member_and_item`;
  - `fresh_team_tokens`;
  - `discard_deletes_only_that_lead`;
  - `fake_team_restore_report`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- recovery team_restore`;
  `npm --prefix ui test -- src/ipc/fake.recovery.test.ts`; `npm run check`.

**Review:** security (agents resumed, tokens issued); data loss (discard is the only delete, and it is scoped to one lead).

### Task M13-T11 (R): tmux options, scroll and clear history

**Files:** `crates/ac-core/src/sessions/terminal.rs` (`remote_words` New: the options; new actions), `src-tauri/src/commands/ubuntu.rs`,
`src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.scroll.test.ts` (new), generated
`ui/src/bindings/`.

**Depends:** T01; M11-T18. **∥M12:** no (ipc). **Flags:** security review.

**Interfaces:**
```rust
pub enum ScrollOp { Up, Down, Top, Bottom, Exit }     // snake_case
pub struct ScrollState { pub in_copy_mode: bool, pub alternate: bool }
session_scroll(id: String, op: ScrollOp, lines: u32) -> ScrollState;   // lines clamped 1..=500; alternate screen → nothing entered
session_clear_history(id: String) -> ();                               // tmux clear-history on the exact target
```
- New sessions get `window-size latest`, `status off` and `history-limit 50000` in the same tmux call (as T01 proved). All
  actions use the isolated socket and the `=ac-<id8>` exact target of M11-T18, through the gate as `User`.

- [ ] **Failing tests** (`// S-UB-12`):
  - `new_session_sets_window_size_status_history`;
  - `scroll_ops_argv_table`;
  - `scroll_not_entered_on_alternate_screen`;
  - `lines_clamped_1_500`;
  - `clear_history_exact_target`;
  - `fake_session_scroll`.
- [ ] **Verify:** `cargo test -p ac-core --all-features -- new_session_sets_window_size_status_history scroll_ops_argv_table scroll_not_entered_on_alternate_screen lines_clamped_1_500 clear_history_exact_target`;
  `npm --prefix ui test -- src/ipc/fake.scroll.test.ts`; `npm run check`.

### Task M13-T12 (R): Auto-reconnect, "connected but no data", settings block

**Files:**
- `crates/ac-core/src/sessions/terminal.rs` (the backoff after a drop while attached);
- `crates/ac-core/src/model.rs` (`Session.reconnect: Option<ReconnectPlan>`, not persisted);
- `crates/ac-core/src/monitor/mod.rs` (`HostState::NoData`), `crates/ac-core/src/monitor/service.rs`;
- `crates/ac-core/src/settings_blocks/hosts_ops.rs` (new: `auto_reconnect`, default true; the watchdog of T16 joins it),
  `crates/ac-core/src/settings_blocks/mod.rs`, `crates/ac-core/src/settings.rs` (registration);
- `crates/ac-core/src/settings_blocks/terminal.rs` (`select_without_shift`, default true; used by T24);
- `src-tauri/src/commands/ubuntu.rs`, `src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake,seed}.ts`,
  `ui/src/ipc/fake.reconnect.test.ts`, generated `ui/src/bindings/`.

**Depends:** T03, T06; M11-T06, M11-T18. **∥M12:** no (ipc).

**Interfaces:**
```rust
pub struct ReconnectPlan { pub attempt: u32, pub next_in_s: u32 }
pub fn next_delay(attempt: u32, since_drop: Duration) -> Option<Duration>;   // 5,15,30,60 then 60 until 30 min; None = give up
monitor_reopen(host_id: String) -> ();   // ends the probe process and starts a fresh one
session_reconnect_stop(id: String) -> ();   // "Dừng tự nối"
```
- A retry is `has-session` first, then attach. When the session is gone the retry stops, and the session is ended or lost
  (T06).
- No retry after an app restart, and none when `auto_reconnect` is off.
- A probe with no block for 30 s, or two unreadable blocks in a row, gives `NoData`.

- [x] **Failing tests** (`// S-UB-13`):
  - `backoff_5_15_30_60_then_60_until_30min`;
  - `auto_reconnect_attach_only`;
  - `stops_when_tmux_gone_or_user_stops`;
  - `never_after_restart`;
  - `setting_off_no_retry`;
  - `no_data_after_30s_or_two_bad_blocks`;
  - `reopen_replaces_probe_process`;
  - `fake_monitor_reopen_and_reconnect_stop`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- backoff_5_15_30_60_then_60_until_30min auto_reconnect_attach_only stops_when_tmux_gone_or_user_stops never_after_restart setting_off_no_retry no_data_after_30s_or_two_bad_blocks reopen_replaces_probe_process`;
  `npm --prefix ui test -- src/ipc/fake.reconnect.test.ts`; `npm run check`.

---

## Phase 3: reboot and maintenance

### Task M13-T13 (R): Reboot check

**Files:** `crates/ac-core/src/hosts/reboot.rs` (new), `crates/ac-core/src/hosts/mod.rs`, `src-tauri/src/commands/ubuntu.rs`,
`src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.reboot.test.ts` (new), generated
`ui/src/bindings/`.

**Depends:** T01, T03, T04; M11-T16, M11-T17. **∥M12:** no (ipc). **Flags:** security review.

**Interfaces:**
```rust
pub enum RebootPermission { Root, Sudo, SudoNeedsPassword, Denied, Unknown }   // snake_case
pub struct DirtyWorktree { pub session_id: Option<String>, pub path: String, pub uncommitted: u32, pub not_on_remote: Option<u32> }
pub struct RebootCheck { pub host_id: String, pub allowed: bool, pub reason: Option<String>, pub permission: RebootPermission,
    pub sudoers_hint: Option<String>, pub sessions: Vec<String>, pub working: Vec<String>, pub live_tmux: u32,
    pub dirty: Vec<DirtyWorktree>, pub reboot_required: Option<bool>, pub updates: Option<u32>,
    pub security_updates: Option<u32>, pub checked_at_ms: u64 /* app monotonic, for the 60 s rule */ }
pub fn parse_sudo_l(stdout: &str, code: Option<i32>) -> RebootPermission;   // pure, T01 fixtures
reboot_check(host_id: String) -> RebootCheck;
```
- Refused (with `allowed: false`) for this computer, WSL and Docker.
- Git runs through `git::Runner::Host`: `status --porcelain=v2`; `rev-list --count HEAD --not --remotes`.
- The check never sends a reboot.

- [x] **Failing tests** (`// S-UB-7`):
  - `reboot_refuses_local_wsl_docker`;
  - `parse_sudo_l_table` (root, NOPASSWD, password needed, not allowed, garbage → Unknown);
  - `root_needs_no_sudo`;
  - `dirty_and_unpushed_counted_per_worktree`;
  - `no_upstream_counts_commits_not_on_remotes`;
  - `check_never_sends_reboot`;
  - `reboot_argv_table` (check words only; no user text);
  - `fake_reboot_check_shape`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- hosts::reboot`; `npm --prefix ui test -- src/ipc/fake.reboot.test.ts`;
  `npm run check`.

### Task M13-T14 (R): Agent-aware maintenance: state machine and holds

**Files:**
- `crates/ac-core/src/hosts/maintenance.rs` (new), `crates/ac-core/src/hosts/mod.rs`;
- the hold points (the dev reads each first):
  - `crates/ac-core/src/sessions/mod.rs` (create on the host);
  - `crates/ac-core/src/sessions/terminal.rs` (write to a terminal of the host; quick terminal);
  - `crates/ac-core/src/recovery/mod.rs` (restore);
  - `crates/ac-core/src/team/mod.rs` (queue pause and message hold for teams led on the host).

**Depends:** T13, T08. **∥M12:** yes. **Flags:** security review, data loss.

**Interfaces:**
```rust
pub enum WaitMode { AfterTurns { max_wait_min: u32 /* 1..=240, default 30 */ }, Now { confirmed_cut: u32 } }
pub enum Phase { Waiting, Sending, Following, Back, NotRebooted, NotBack, Cancelled, Failed }   // snake_case
pub struct Maintenance { pub host_id: String, pub phase: Phase, pub mode: WaitMode, pub working: Vec<String>,
    pub waited_s: u32, pub since_send_s: Option<u32>, pub error: Option<String> }
pub fn step(m: &Maintenance, input: MaintInput, now: Instant) -> (Maintenance, Vec<MaintEffect>);   // pure
pub fn held(host_id: &str) -> bool;   // read by every hold point
```
- `Now` is valid only when `confirmed_cut` equals the number of turns that are Working (the UI sends it after two presses).
- `AfterTurns` goes to `Sending` when no agent session on the host has been Working for 15 s in a row. After `max_wait_min`
  it emits `AskAgain` and stays in `Waiting`.
- Frozen sessions count as cut. Cancel undoes every hold and changes nothing else.

- [x] **Failing tests** (`// S-UB-8`):
  - `machine_table` (every phase and input);
  - `waits_for_15s_quiet_of_every_agent`;
  - `max_wait_asks_again_never_sends`;
  - `now_needs_second_confirm_with_count`;
  - `holds_block_create_quick_restore_worker`;
  - `terminal_input_refused_while_waiting`;
  - `team_queue_paused_messages_kept`;
  - `cancel_releases_everything_as_before`;
  - `frozen_session_counts_as_cut`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- hosts::maintenance holds_block_create_quick_restore_worker terminal_input_refused_while_waiting team_queue_paused_messages_kept`;
  `npm run check`.

**Review:** data loss: a turn is cut only with `Now` and a matching count; Cancel restores every queue exactly.

### Task M13-T15 (R): Reboot runner and follow

**Files:** `crates/ac-core/src/hosts/reboot.rs`, `crates/ac-core/src/hosts/maintenance.rs`, `crates/ac-core/src/recovery/mod.rs`
(mark lost when back), `src-tauri/src/commands/ubuntu.rs`, `src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake,seed}.ts`,
`ui/src/ipc/fake.reboot.test.ts`, generated `ui/src/bindings/`.

**Depends:** T14, T05, T06. **∥M12:** no (ipc). **Flags:** security review, data loss.

**Interfaces:**
```rust
reboot_start(host_id: String, typed_name: String, mode: WaitMode) -> Maintenance;
reboot_cancel(host_id: String) -> ();
reboot_status(host_id: String) -> Option<Maintenance>;
```
- `typed_name` must equal the host's name exactly (after trimming spaces at both ends). A check older than 60 s runs again
  before sending, and a second `reboot_start` while one runs is refused.
- The sent command is `reboot` (root) or `sudo -n reboot`, through `host_argv`, with no user text in it.
- The follow reads the boot every 5 s (`read_now`, gate `User`), timed with `Instant`:
  - a new Linux boot id → `Back`, then lost detection (T06);
  - the same id 3 minutes after sending → `NotRebooted`;
  - no answer for 10 minutes → `NotBack`.
- The follow is a thread of the app; it ends on Cancel and with the app.

- [x] **Failing tests** (`// S-UB-7`, `// S-UB-8`; an injected transport, no real host):
  - `typed_name_must_match_exactly`;
  - `stale_check_redone_before_send`;
  - `sudo_n_reboot_argv`;
  - `connection_drop_after_send_is_expected`;
  - `follow_until_linux_boot_changes`;
  - `same_boot_after_3min_not_rebooted`;
  - `not_back_after_10min`;
  - `offline_mid_reboot_keeps_waiting`;
  - `follow_uses_monotonic_clock`;
  - `back_marks_lost_and_offers_restore`;
  - `second_start_is_refused`;
  - `every_step_logged_without_secrets`;
  - `fake_reboot_flow` (`ui/src/ipc/fake.reboot.test.ts`: Waiting → Following → Back).
- [x] **Verify:** `cargo test -p ac-core --all-features -- hosts::reboot`; `npm --prefix ui test -- src/ipc/fake.reboot.test.ts`;
  `npm run check`.

**Review:** security (typed name, sudo without a password only, no user text in the argv); data loss (the gate of T14 holds
until the send).

---

## Phase 4: watchdog and SSH key

### Task M13-T16 (R): Watchdog scan, rules, session ownership

**Files:** `crates/ac-core/src/hosts/watchdog.rs` (new), `crates/ac-core/src/hosts/mod.rs`,
`crates/ac-core/src/settings_blocks/hosts_ops.rs` (`watchdog`: rules, per-host off list), `crates/ac-core/src/monitor/service.rs`
(20 s cadence), `src-tauri/src/commands/ubuntu.rs`, `src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake,seed}.ts`,
`ui/src/ipc/fake.watchdog.test.ts` (new), generated `ui/src/bindings/`.

**Depends:** T01, T03, T12; M11-T05, M11-T06. **∥M12:** no (ipc). **Flags:** security review.

**Interfaces:**
```rust
pub const SCAN_SCRIPT: &str = /* the ps format of T01; reads only */;
pub struct ProcInfo { pub pid: u32, pub ppid: u32, pub uid: u32, pub start_ticks: u64, pub rss_mb: u64, pub cpu_pct: f32,
    pub elapsed_s: u64, pub comm: String, pub args: String /* ≤ 200 chars, UI only */ }
pub enum Rule { RamMb(u64), CpuPctFor { pct: u32, secs: u32 }, CompilerCount { names: Vec<String>, max: u32 },
    SessionRam, SessionCpu, TeamRam, TeamCpu }
pub struct Finding { pub rule: Rule, pub pids: Vec<u32>, pub session_id: Option<String>, pub first_seen_ms: u64 }
pub struct WatchdogReport { pub host_id: String, pub ok: bool /* false = scan failed, shown "—" */, pub procs: Vec<ProcInfo>,
    pub owner: Vec<(u32, String)> /* pid → session id */, pub findings: Vec<Finding> }
pub fn owner_of(procs: &[ProcInfo], tmux_servers: &[(u32, String)]) -> Vec<(u32, String)>;   // pure: descendants of ac-<uuid> servers
watchdog_report(host_id: String) -> WatchdogReport;
```
- Defaults (S-UB-9): 6144 MB; 350 % for 120 s; more than 6 of `cc1 cc1plus clang rustc javac dotnet`.
- The scan runs every 20 s while the host is watched or has a running app session, through the gate as `Background`.
- Command lines live in memory for the report only (`args`, cut to 200) and a hash for T18. They are never logged or written
  to the database.

- [x] **Failing tests** (`// S-UB-9`):
  - `parse_ps_fixture` (T01, 22.04 and 24.04);
  - `scan_script_constant_read_only`;
  - `rule_ram_6gb`, `rule_cpu_350_for_120s`, `rule_compiler_count`;
  - `process_maps_to_session_by_tmux_socket`, `outside_app_when_no_session`;
  - `watchdog_never_acts_by_itself`;
  - `cmdline_never_logged_or_stored`;
  - `failed_scan_is_unknown_not_clean`;
  - `scan_cadence_watched_or_running`;
  - `host_switched_off_not_scanned`;
  - `fake_watchdog_report`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- hosts::watchdog scan_cadence_watched_or_running`;
  `npm --prefix ui test -- src/ipc/fake.watchdog.test.ts`; `npm run check`.

### Task M13-T17 (R): Limits per session and per team (warn only)

**Files:** `crates/ac-core/src/hosts/watchdog.rs` (limit rules), `crates/ac-core/src/sessions/mod.rs` (limit columns),
`crates/ac-core/src/model.rs` (`SessionLimits`), `src-tauri/src/commands/ubuntu.rs`, `src-tauri/src/main.rs`,
`ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.watchdog.test.ts`, generated `ui/src/bindings/`.

**Depends:** T02, T16. **∥M12:** no (ipc). **Flags:** security review, data loss (a wrong rule must never act).

**Interfaces:**
```rust
pub struct SessionLimits { pub ram_mb: Option<u32>, pub cpu_pct: Option<u32> }   // None or 0 = off
session_set_limits(id: String, limits: SessionLimits) -> Session;
team_set_limits(lead_id: String, limits: SessionLimits) -> Session;   // lead + workers summed
```
- Local usage comes from `JobGuard::usage` (M11-T05), remote usage from the session tree of T16. CPU is averaged over 60 s.
- Passing a limit adds a finding and one notification. It never signals.

- [x] **Failing tests** (`// S-UB-11`):
  - `session_limit_warns_only`;
  - `team_limit_sums_lead_and_workers`;
  - `cpu_limit_uses_60s_average`;
  - `zero_is_off`;
  - `one_notification_per_crossing`;
  - `local_and_remote_usage_sources`;
  - `fake_set_limits`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- session_limit_warns_only team_limit_sums_lead_and_workers cpu_limit_uses_60s_average zero_is_off one_notification_per_crossing local_and_remote_usage_sources`;
  `npm --prefix ui test -- src/ipc/fake.watchdog.test.ts`; `npm run check`.

### Task M13-T18 (R): Watchdog actions

**Files:** `crates/ac-core/src/hosts/watchdog.rs`, `crates/ac-core/src/sessions/terminal.rs` (frozen flag on the card: a
`Session` notice or field, as the dev finds simplest), `src-tauri/src/commands/ubuntu.rs`, `src-tauri/src/main.rs`,
`ui/src/ipc/{api,tauri,fake,seed}.ts`, `ui/src/ipc/fake.watchdog.test.ts`, generated `ui/src/bindings/`.

**Depends:** T16. **∥M12:** no (ipc). **Flags:** security review, data loss.

**Interfaces:**
```rust
pub const SIGNAL_SCRIPT: &str = /* $1 = STOP|CONT|TERM|KILL, then triples pid start_ticks cmdline;
                                   per pid: skip unless /proc/pid/stat field 22 == start, cmdline equal, uid == $(id -u), pid != 1 */;
pub enum WatchTarget { Process { pid: u32 }, Session { session_id: String } }   // tag "kind"
pub enum WatchAction { Freeze, Continue, Stop, ForceStop }                       // snake_case
pub struct ActReport { pub signalled: Vec<u32>, pub skipped_changed: Vec<u32>, pub refused: Vec<u32>, pub still_alive_after_stop: Option<bool> }
watchdog_act(host_id: String, target: WatchTarget, action: WatchAction) -> ActReport;
```
- The expected start time and command line come from the core's last scan, not from the UI. A target not in the last scan
  is refused.
- A session tree is the processes below its tmux server, never the server itself. Freeze runs from the top down and
  Continue from the bottom up.
- `ForceStop` is allowed only after a `Stop` of the same target 10 s or more earlier, and only when the target is still
  alive.
- This computer: `Stop` on a session only (the existing session stop). The other actions are refused with "không hỗ trợ
  trên máy này".

- [x] **Failing tests** (`// S-UB-10`):
  - `signal_script_constant`;
  - `mismatch_skips_pid` (a changed start time, a changed command line);
  - `pid1_and_other_users_refused`;
  - `target_not_in_last_scan_refused`;
  - `session_tree_excludes_tmux_server`;
  - `freeze_order_top_down_continue_bottom_up`;
  - `force_stop_only_after_stop_and_10s`;
  - `local_session_stop_only`;
  - `action_logged_without_cmdline`;
  - `fake_watchdog_act`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- hosts::watchdog`; `npm --prefix ui test -- src/ipc/fake.watchdog.test.ts`;
  `npm run check`.

**Review:** security (no `sudo`, the user's own processes only, a match before every signal); data loss (stop and force stop
only on a click, with the count shown).

> NOTE (25/11, CEO rulings on review 1): the targets carry the identity the user saw —
> `WatchTarget::Process { pid, start_ticks, fingerprint }`, `WatchTarget::Session { session_id, procs: Vec<ProcIdentity> }`,
> `ProcIdentity { pid, start_ticks, fingerprint }`, and `ProcInfo.fingerprint: Option<String>` (sha256 of the command line,
> never the line itself). The core still checks them against its last scan and refuses the whole action when any differs
> (`watchdog_processes_changed`). The final start-time re-read and `kill` run on one line of one remote script; a
> microsecond window remains (no pidfd from a shell over ssh) — accepted. ForceStop re-checks the identities stored by the
> earlier Stop, so a child reparented out of the tmux tree is still reached. Pids without a scan fingerprint are refused.
> Accepted limits: the frozen flag lives in the core's memory only (lost on app restart; the plan does not require
> persistence). For T23: the local Stop is `sleep_session`; for a team lead or worker it also clears that member's queued
> team work, so the T23 confirm must say so.

### Task M13-T19 (R): SSH key helper

**Files:** `crates/ac-core/src/hosts/sshkey.rs` (new), `crates/ac-core/src/hosts/mod.rs`,
`crates/ac-core/src/sessions/terminal.rs` (the install PTY, an ephemeral key like the M11 quick terminal),
`src-tauri/src/commands/ubuntu.rs`, `src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake,seed}.ts`,
`ui/src/ipc/fake.sshkey.test.ts` (new), generated `ui/src/bindings/`.

**Depends:** T01, T03. **∥M12:** no (ipc). **Flags:** security review.

**Interfaces:**
```rust
pub struct SshKey { pub name: String, pub path: String, pub public_key: String, pub fingerprint: String,
    pub install_command: String, pub config_snippet: String, pub used_by: Vec<String> /* alias names whose IdentityFile is this path */ }
ssh_key_create(name: String, alias: String, host_name: String, user: String) -> SshKey;   // name ^[a-z0-9-]{1,32}$; never overwrites
ssh_key_list() -> Vec<SshKey>;
ssh_key_delete(name: String) -> ();
ssh_key_install_terminal(target: String /* user@host[:port] validated */, name: String, cols: u16, rows: u16,
    on_data: Channel<PtyChunk>) -> String;   // ephemeral PTY key; pty_write/resize/kill accept it
pub const INSTALL_SCRIPT: &str = /* $1 = the public key line; mkdir -p ~/.ssh, chmod 700, add once, chmod 600, print OK */;
```
- Keys go in `<data_dir>/ssh/` (PathBuf). `ssh-keygen.exe -t ed25519 -N "" -C agent-console -f <path>` runs through
  `proc::cmd`. The ACL is then checked (only the current user, SYSTEM and Administrators may read); otherwise both files are
  deleted and an error is returned.
- The install terminal runs `ssh.exe -o PubkeyAuthentication=no -o PreferredAuthentications=password,keyboard-interactive
  -o ControlMaster=no -o ControlPath=none -- <user@host> sh -c <INSTALL_SCRIPT> sh <public key>`, in a `JobGuard`. It is the
  only ssh without BatchMode.
- What goes into that PTY is never logged. `ssh_aliases` (M11) is used to fill `used_by`; no other `.ssh` file is read.

- [x] **Failing tests** (`// S-UB-14`):
  - `keygen_argv_no_shell_ed25519`;
  - `name_regex`;
  - `never_overwrites`;
  - `acl_checked_user_only` (a real Windows test in a `TempDir`);
  - `public_key_line_validated`;
  - `install_command_text`, `config_snippet_text`;
  - `install_terminal_argv_password_auth_key_as_argument`;
  - `target_validated_user_at_host`;
  - `password_never_logged` (a captured log during a pretend install with typed bytes holds none of them);
  - `fake_ssh_key_create`.
- [x] **Verify:** `cargo test -p ac-core --all-features -- hosts::sshkey`; `npm --prefix ui test -- src/ipc/fake.sshkey.test.ts`;
  `npm run check`.

**Review:** security (the key file ACL, no passphrase by design (Q3), the password only in ssh's own prompt, no `.ssh/config`
write).

---

## Phase 5: UI (serial)

### Task M13-T20 (U): Host panel health, row badges, "no data" card

**Files:** `ui/src/features/hosts/HostPanel.tsx`, `ui/src/features/hosts/HostHealth.tsx` (new),
`ui/src/features/sidebar/HostsSection.tsx`, `ui/src/i18n/settings/ub20.{vi,en}.ts` (new).

**Depends:** T04, T12; M11-T09. **∥M12:** no.

**Behaviour:** S-UB-6 (OS, Cần khởi động lại with packages, updates split into security and other, failed units, every disk,
"—" for unknown, the age of a stale reading); the badges on the Hosts row; S-UB-13 "Đã kết nối nhưng không có dữ liệu" with
"Đóng và mở lại" (`monitor_reopen`).

- [ ] **Failing tests:** `HostPanel.health.test.tsx` (new; `// S-UB-6`): every field; `None` shows "—"; the badge; the no-data
  card calls `monitorReopen`.
- [x] **Verify:** `npm --prefix ui test -- src/features/hosts src/features/sidebar`; `npm run check`.

### Task M13-T21 (U): Lost sessions, restore, team restore report

**Files:** `ui/src/features/hosts/LostSessions.tsx` (new), `ui/src/features/hosts/HostPanel.tsx`,
`ui/src/features/sidebar/HostsSection.tsx` ("Phiên đã mất · n"), `ui/src/features/palette/` (one Ctrl K entry, the file
that lists host commands), `ui/src/i18n/settings/ub21.{vi,en}.ts` (new).

**Depends:** T08, T10. **∥M12:** no.

**Behaviour:**
- S-UB-2: the list grouped by host, the reasons, paging at 50.
- S-UB-3:
  - Khôi phục and Khôi phục tất cả;
  - the stopped-WSL wording on the button;
  - one result per session;
  - "Mở agent mới trong worktree này" only for a NoConversation result;
  - a double click does nothing more.
- S-UB-5:
  - the "Nhóm <lead>" row and Khôi phục nhóm;
  - the report lists every member and the queue and message counts;
  - discarding takes two presses and names the counts.

- [x] **Failing tests:** `LostSessions.test.tsx` (new; `// S-UB-2`, `// S-UB-3`, `// S-UB-5`).
- [x] **Verify:** `npm --prefix ui test -- src/features/hosts`; `npm run check`.

### Task M13-T22 (U): Reboot dialog, waiting banner, follow

**Files:** `ui/src/features/hosts/RebootDialog.tsx` (new), `ui/src/features/hosts/HostPanel.tsx` (the menu item, SSH hosts
only), `ui/src/features/terminal/TerminalView.tsx` (the waiting banner, input refused), `ui/src/i18n/settings/ub22.{vi,en}.ts`
(new).

**Depends:** T15, T21. **∥M12:** no.

**Behaviour:**
- S-UB-7:
  - the check list: sessions, tmux, dirty and not-on-remote counts, reboot required, updates;
  - sudo needs a password → unavailable, with the sudoers hint and a Copy button;
  - the typed name enables the button;
  - the follow states with m:ss;
  - Back → the restore offer (T21).
- S-UB-8:
  - "Chờ các lượt đang chạy xong" or Huỷ;
  - "Khởi động lại ngay" takes two presses and names the count;
  - the max wait in minutes;
  - the banner on that host's terminals;
  - "ask again" after the max wait.
- An app modal (S-GL-5).

- [x] **Failing tests:** `RebootDialog.test.tsx` (new; `// S-UB-7`, `// S-UB-8`): not offered for local, WSL or Docker; a wrong
  name keeps the button disabled; the two presses for Now; Huỷ calls `rebootCancel`; the banner.
- [x] **Verify:** `npm --prefix ui test -- src/features/hosts src/features/terminal`; `npm run check`.

> NOTE (25/11, CEO): the Now count is the number of host sessions in the states the core cuts (starting, working,
> needs_permission, sleeping, disconnected), read from the session list; a change before the send is refused by the core
> (`reboot_confirmation_changed`) and the check is read again. Restart stays disabled until the backup step knows whether
> a backup is offered (BackupStep now reports `onPlan` only once the need is loaded — before, a fast click did nothing).
> Preview: `?scenario=ssh-host` adds an SSH host. Shots: Desktop/agent-console-screenshots-25-11/M13/T22.

### Task M13-T23 (U): Watchdog tab, actions, rules, limits

**Files:** `ui/src/features/hosts/Watchdog.tsx` (new), `ui/src/features/hosts/HostPanel.tsx` (the tab),
`ui/src/features/settings/panes/hosts/index.tsx` (Watchdog rules), `ui/src/features/details/DetailsPane.tsx` (session
limits), `ui/src/features/team/` (team limits on the lead tile: the file that renders the lead tile),
`ui/src/features/sidebar/SessionCard.tsx` (the amber chip and "Đã đóng băng"), `ui/src/i18n/settings/ub23.{vi,en}.ts` (new).

**Depends:** T17, T18. **∥M12:** no.

**Behaviour:**
- S-UB-9: the findings with program, pid, RAM, CPU, time, rule and owner; "—" for a failed scan; the rules editor.
- S-UB-10:
  - "thuộc <session> (<agent>)" or "ngoài app";
  - actions on a process or a session tree;
  - the in-app confirm names the target and the count, with two presses for Dừng and Buộc dừng;
  - "đã đổi, bỏ qua" in the result;
  - this computer: Dừng only.
- S-UB-11: the limit inputs and the amber chip.

- [x] **Failing tests:** `Watchdog.test.tsx` (new; `// S-UB-9`, `// S-UB-10`), `DetailsPane.limits.test.tsx` (new; `// S-UB-11`).
- [x] **Verify:** `npm --prefix ui test -- src/features/hosts src/features/details src/features/sidebar`; `npm run check`.

> NOTE (25/11, CEO): the host panel has no tabs, so Watchdog is a section of it (Ubuntu hosts and this computer).
> The amber chip reads the host's last watchdog report (limit findings by session id); a card polls only when its session
> or team has a limit, one shared 20 s timer per host. Team limits sit in the lead's TeamHeader next to the budget. The
> frozen notice is also shown in the terminal (S-UB-10; TerminalView.tsx). FakeApi now returns the core's ok report for
> this computer (limit findings only, watchdog.rs compute_limits). Preview: `?scenario=watchdog`.
> Shots: Desktop/agent-console-screenshots-25-11/M13/T23.

### Task M13-T24 (U): Terminal: mouse filter, wheel to tmux, clear history, auto-reconnect card

**Files:** `ui/src/features/terminal/TerminalView.tsx`, `ui/src/features/settings/panes/terminal/` (the
`select_without_shift` switch: the pane file that lists terminal settings), `ui/src/features/chat/ChatHeader.tsx` or the
card that shows "Mất kết nối" today (the dev finds it from M11-T22), `ui/src/i18n/settings/ub24.{vi,en}.ts` (new).

**Depends:** T11, T12; M11-T22. **∥M12:** no.

**Behaviour:**
- S-UB-12:
  - for a remote tmux session with `select_without_shift` on, xterm's CSI `?1000/1002/1003/1005/1006/1015 h` handlers
    swallow the request (`term.parser.registerCsiHandler`; no new package);
  - the wheel calls `sessionScroll` (throttled, at most one call per animation frame);
  - Xoá lịch sử cuộn takes two presses (terminal menu and Ctrl K), then `sessionClearHistory` and `term.clear()`.
- S-UB-13: "Mất kết nối · tự nối lại sau n s" with Thử ngay and Dừng tự nối, from `Session.reconnect`.

- [x] **Failing tests:** `TerminalView.tmux.test.tsx` (new; `// S-UB-12`, `// S-UB-13`): the mouse-mode request is swallowed only for a
  remote tmux session with the setting on; the wheel → `sessionScroll`; the clear takes two presses; the countdown card.
- [x] **Verify:** `npm --prefix ui test -- src/features/terminal`; `npm run check`.

> NOTE (25/11, CEO): there was no terminal menu, so the first press of Xoá lịch sử cuộn is Ctrl K in the terminal or
> the session menu item (SessionMenu.tsx); the bar in the terminal holds the second press, Esc or 4 s takes it back. The
> select_without_shift switch sits with the clipboard rows (labels in i18n/settings/t.*.ts, which the settings tests read).
> The reconnect card lives in TerminalView; ChatHeader hides its Kết nối lại while the card shows Thử ngay. The shared
> xterm stubs (test/setup.ts and four test files) gained registerCsiHandler. Preview: `?scenario=tmux`.
> Shots: Desktop/agent-console-screenshots-25-11/M13/T24.

### Task M13-T25 (U): Settings › Hosts › SSH keys

**Files:** `ui/src/features/settings/panes/hosts/SshKeys.tsx` (new), `ui/src/features/settings/panes/hosts/index.tsx`,
`ui/src/i18n/settings/ub25.{vi,en}.ts` (new).

**Depends:** T19. **∥M12:** no.

**Behaviour:**
- S-UB-14: Tạo khoá SSH (name, alias, address, user); the public key, fingerprint, install command and config block, each
  with Copy.
- Cài bằng mật khẩu một lần opens an app terminal (the existing TerminalView) on the returned PTY key, under the notice "Gõ
  mật khẩu vào terminal; app không lưu mật khẩu".
- The check ("Kiểm tra") runs `hostPreflight` of the alias.
- Deleting takes two presses and names `used_by`.

- [x] **Failing tests:** `SshKeys.test.tsx` (new; `// S-UB-14`): an invalid name is an inline error; Copy; the install terminal
  opens; no password field exists anywhere in the pane.
- [x] **Verify:** `npm --prefix ui test -- src/features/settings/panes/hosts`; `npm run check`.
> NOTE (25/11, CEO): the install terminal is `features/hosts/HostTerminal.tsx` (the app's ephemeral-PTY terminal with an
> `open` callback, as Chuẩn bị máy chủ uses), not the session TerminalView, which needs a session. Kiểm tra is offered per
> alias in `used_by` whose SSH host is in the host list; otherwise the row says to add that host first (hostPreflight
> takes a host id). `HostCheck` in `panes/hosts/index.tsx` is exported for reuse. Shots:
> Desktop/agent-console-screenshots-25-11/M13/T25.

---

## Phase 6: live and closeout

### Task M13-T26 (L, live): Live on a disposable host

**Files:** `crates/ac-core/tests/live_ubuntu.rs` (new, `#[ignore]`, runs with `AC_LIVE=1`), docs.

**Depends:** all R tasks; a disposable host in `AC_LIVE_UB_HOST`. Agent resume needs Claude or Codex signed in on that host,
the same need as M11-T24.

1. **Guard first:**
   - `live_guard_refuses_user_distro` (`// S-UB-15`): the test refuses when `AC_LIVE_UB_HOST` is unset, names this computer,
     names a WSL distro whose name does not start with `ac-test-`, or names the default WSL distro;
   - a pure version runs in the normal suite: `live_guard_table`.
2. **Health and boot** (`live_health_and_boot`): a reading with a boot id. For a WSL `ac-test-*` distro only: `wsl
   --terminate <it>`, then the verdict is Changed and its sessions are lost.
3. **Restore** (`live_restore_resumes_conversation`): a Claude or Codex Terminal session is created, its tmux is killed with
   the session's own socket, and after the boot changes it is restored. The resumed conversation id is checked.
4. **Watchdog** (`live_watchdog_freeze_continue_stop`): `sleep` children in a session tree are frozen (state `T`), continued
   and stopped. A pid whose command line was changed is skipped.
5. **Reboot** (`live_reboot_follow`, also needs `AC_LIVE_UB_REBOOT` equal to the host name, SSH only): the check, a Now
   reboot of an idle host, the follow until Back, then Khôi phục tất cả.

- [ ] **Verify:** `$env:AC_LIVE='1'; $env:AC_LIVE_UB_HOST='<host>'; cargo test -p ac-core --all-features --test live_ubuntu -- --ignored --nocapture`
  is green; the reboot part runs with `$env:AC_LIVE_UB_REBOOT='<host>'`. Paste the pass lines into this task.
- [ ] `cargo test -p ac-core --all-features live_guard_table` is green without `AC_LIVE`.

> BLOCKED: no disposable host (AC_LIVE_UB_HOST).

### Task M13-T27 (L): Close the milestone

- [x] Every S-UB gap line removed or rewritten with a reason (live-only parts stay as accepted gaps naming T26);
  `node scripts/traceability.mjs --check` green.
- [x] ARCHITECTURE §15 matches what was built.
- [x] ROADMAP ticked.
- [x] CEO re-runs `npm run check`.
> NOTE (25/11, CEO): closed without T01 and T26, which need a disposable host and stay open (TRACEABILITY "Checked by
> hand" names them). The only S-UB gap line (S-UB-10, "planned in M13-T18") was stale and is removed; every S-UB id has
> tests. ARCHITECTURE §15 describes the core (scripts, types, IPC) and matches what was built; the UI placements are in
> each task's NOTE (T22 RebootDialog, T23 Watchdog.tsx, T24 TerminalView + tmux.ts + SessionMenu item, T25 SshKeys.tsx
> with HostTerminal). `npm run check` ran in the merge gate of this branch.

---

## Questions Q1–Q5 (decided: CEO rulings 21/11/2026, at the top of this file)

1. **Q1. Reboot only for SSH hosts?** **Yes.** A WSL distro is restarted with `wsl --terminate`, which is VM lifecycle
   (M14), and a restart of this computer stays outside the app.
2. **Q2. Freeze and continue for sessions on this computer?** **Not in M13.** It would need the windows-sys feature
   `Win32_System_Diagnostics_ToolHelp` (+ `SuspendThread`), which ARCHITECTURE §1 does not list. Local sessions get Dừng and
   the warn-only limits.
3. **Q3. An SSH key without a passphrase**, with a user-only ACL? **Yes**, with the risk stated in S-UB-14.
4. **Q4. Does the app write `~/.ssh/config`?** **Never**: Copy only.
5. **Q5. Automatic restore after a reboot?** **No**: one click only, in line with S-VM-11 and S-TEAM-10.
