# Rust review — `crates/ac-core` + `src-tauri` (17/11/2026, main = 471220d)

Method: two Codex review passes (slice A: processes/agents/runtime; slice B: storage/fs/git/accounts/shell) plus the Rust lead's own read of `proc.rs`, `agents/process.rs`, `runtime_chat.rs`, `pty.rs`, `db/`, `settings.rs`, `files.rs`, `git/`. Every item below was checked against the code by the lead; claims that did not hold were dropped (e.g. "`git worktree remove` fails when the folder is already gone": verified false on git 2.4x, it succeeds).

Status column: package that fixes it (see bottom), or `open`.

## P0 — data loss, code execution, leaks in normal use

| # | Where | Failure scenario | Fix | Status |
|---|---|---|---|---|
| 1 | `git/diff.rs:24,76` (`is_tracked`, `stage`, `unstage`, `discard`) | File names go to git as **pathspecs** (glob magic). Discard `a[1].txt` → `git restore -- a[1].txt` also restores `a1.txt`: the user loses edits in a file they did not pick. | `GIT_LITERAL_PATHSPECS=1` in `git::run` (no caller uses pathspec magic). Test with `a[1].txt` + `a1.txt`. | **fixed** c77ffa9 |
| 2 | `open.rs:25-29,76` | "Open in VS Code" runs `cmd /C code <path>`; Rust only quotes args with spaces, so a folder named `x&calc` executes `calc`. Folder names come from cloned repo names. | Resolve `code` to `code.cmd` via PATH×PATHEXT and spawn it directly (std escapes `.cmd` args safely, refuses unsafe ones). | **fixed** 5c2a1e6 |
| 3 | `projects.rs:199` + `commands/projects.rs:62` | Removing a project deletes its sessions by FK cascade **without stopping them**: the agent keeps running (and spending tokens) in a worktree; terminals stay alive; no `SessionRemoved` event, UI keeps stale rows. | `Core::remove_project`: stop every runtime of the project, delete, emit `SessionRemoved` per session. | **fixed** 63956fb |
| 4 | `login.rs:50-140`, `lib.rs:283` (`Core::shutdown`) | Closing the app during sign-in leaves `claude auth login` / `codex login` running; Codex's login holds its localhost OAuth callback port, so the **next sign-in fails** until the orphan is killed by hand. | `LoginService::shutdown()` sets every cancel flag and waits for `run_hidden` to return; `Core::shutdown` calls it. | **fixed** 63956fb |

## P1 — real bugs on less common paths, notable performance

| # | Where | Failure scenario | Fix | Status |
|---|---|---|---|---|
| 5 | `agents/claude.rs:480`, `ledger/draft.rs:97`, `agents/codex.rs:530`, `proc.rs:24`, `sessions/terminal.rs:359`, `lib.rs:297` | CLI lookup is implemented 6 ways. Claude chat uses bare `CreateProcess("claude")`: an **npm-installed Claude (`claude.cmd`) cannot start any chat** while Health says it is installed; ledger draft same. | One `proc::resolve_program` (PATH×PATHEXT); spawn the resolved path; delete the inline cmd.exe copy in codex.rs and dead `Core::app_info`/`first_line_of`. | **fixed** 5c2a1e6 |
| 6 | `runtime_chat.rs:416-439`, `claude.rs:424` | `UserMessage` is stored and state set to Working **before** `handle.send`; if encoding fails (image unreadable/huge — read whole, no size cap) the error returns but the session stays Working forever and every later message is queued. First-message prefix is consumed too. | Encode/validate before changing state; on write error append an `Error` event and go back to WaitingInput; cap image size. | **fixed** 63956fb |
| 7 | `runtime_chat.rs:348` + `agents/process.rs:91` | `send` holds the per-session `operation` lock across a blocking `write_all` to stdin (no timeout). A CLI that stops reading stdin makes **Stop/Sleep/app exit hang** (they need the same lock). | Keep a kill handle outside `operation`; `stop` kills first (breaks the pipe, the writer fails and releases the lock), then takes the lock. | **fixed** 89c41dc |
| 8 | `codex.rs:568-648`, `claude.rs:575-582` | Codex: writer holds the process mutex across `write_line`; the stdout reader needs that mutex to send rejects → both pipes full = deadlock. Claude: `answer_permission` holds `pending` across the write; reader needs `pending`. | Release locks before I/O; reader enqueues protocol replies to a writer instead of writing. | **fixed** 89c41dc |
| 9 | `agents/process.rs:104`, `ledger/draft.rs:104` | `kill_tree` returns early when the root process already exited → its node/tool children are orphaned. Draft timeout uses `kill_on_drop` (root only). Nothing survives an app **crash** cleanup. | Windows Job Object with `KILL_ON_JOB_CLOSE` per spawned agent tree (windows-sys feature `Win32_System_JobObjects`, already a dependency). | **fixed** 63956fb |
| 10 | `proc.rs:92-93`, `login.rs:139` | `run_capture` deadline only covers the root; `join` on the pipe readers waits forever if a grandchild inherited stdout. | Deadline on the readers too (channel + `recv_timeout`), kill tree on expiry. | **fixed** 63956fb |
| 11 | `sessions/terminal.rs:223-350` | Terminal `wake` and `sleep` are not serialized: sleep during a start sees no PTY, returns OK, then the shell starts anyway. | Per-session operation lock like ChatRuntime. | **fixed** 9c4929c |
| 12 | `sessions/mod.rs:590` | `delete` stops the agent and releases the lock before deleting; a concurrent `send` restarts the agent, then the row and worktree go. | Hold the chat `operation` across stop+delete (`sleep_then`-style), refuse send on a deleting session. | **fixed** 63956fb |
| 13 | `pty.rs:226,274` | PTY entries are never removed: each deleted terminal session/login keeps its 256 KiB backlog, child handle and subscriber until exit. | `PtyManager::forget(key)` on session delete / login close / exit after drain. | **fixed** 63956fb |
| 14 | `pty.rs` (13× `.lock().unwrap()`) | A panic in a subscriber callback poisons the entry locks; every later write/resize/is_alive panics the IPC thread. Rest of the core uses `unwrap_or_else(PoisonError::into_inner)`. | Same pattern in pty.rs. | **fixed** 63956fb |
| 15 | `commands/pty.rs:35`, `commands/auth.rs:75`, `commands/sessions.rs:75`, `commands/ledger.rs:10` | Blocking work on Tauri async workers: PTY writes (`write_all`), full transcript load + JSON parse under the DB lock (`session_open`), git diff/status in ledger draft. | `blocking(...)` wrapper (already in `commands/mod.rs`) for these. Transcript paging → open (needs UI). | **fixed** 63956fb |
| 16 | `agents/process.rs:43-48` | No max line length on agent stdout: a CLI printing without newlines grows memory without bound. | Cap a line (e.g. 64 MiB), drop + log beyond. | **fixed** 63956fb |
| 17 | `src-tauri/src/logging.rs:17` | `expect("could not initialize log files")`: an unwritable logs folder **crashes the app** before the startup-error UI exists. | Fall back to stderr logging, keep going. | **fixed** 63956fb |
| 18 | `git/mod.rs:80` | `run` trims stdout: `ls-files -z` output loses a leading space of the first path. | Trim only in callers that want one line. | **fixed** c77ffa9 |
| 19 | `git/diff.rs:76-82` | Untracked discard resolves by name only: `link/keep.txt` where `link` is a junction deletes outside the worktree (defence in depth; UI sends git-status paths). | Canonicalize the parent and require it inside the worktree (as `files.rs::resolve` does). | **fixed** c77ffa9 |
| 20 | `projects.rs:225,430-451` | Two clones to the same target: both pass the "free" check; the loser's failure `remove_dir_all`s the winner's folder. | `create_dir` (exclusive) before clone; clean up only what this call created. | **fixed** c77ffa9 |
| 21 | `lib.rs:194-216` | `remove_account`: send/wake between the sleep loop and the delete restarts an agent on the account being removed. | Mark the account as leaving first; launch refuses it. | **fixed** f0db761 |
| 22 | `lib.rs:241` | `switch_session_account` for a System-default session compares with the *current global* default, not the account the process was launched with → "already on B" no-op. | Compare with the bound launch account. | **fixed** f0db761 |
| 23 | `lib.rs:212-213`, `login.rs:294` | **User-visible errors name the reference app** (product rule: never). | Reword ("Agent Console couldn't…" / neutral). | **fixed** b94be35 (CEO) |

## P2 — cleanliness, small wins

| # | Where | Note | Status |
|---|---|---|---|
| 24 | `lib.rs:297` | `Core::app_info` duplicates the Tauri command; `proc::first_line_of` has no timeout. Delete. | **fixed** 5c2a1e6 |
| 25 | `db/mod.rs:52-56` | Migrations 5–6 are inline strings while 1–4 are files. Move to `0005_*.sql`/`0006_*.sql` (same text, same order). | **fixed** f0db761 |
| 26 | `db/mod.rs:25` | WAL with default `synchronous=FULL`: one fsync per transcript event. `synchronous=NORMAL` is the standard WAL setting (durable against crashes, may lose the last commit on power loss). | **fixed** f0db761 |
| 27 | `runtime_chat.rs:330` | `handles` map (`entry().or_default()`) never shrinks; remove on session delete. | **fixed** 63956fb |
| 28 | `pty.rs:186` | `open` holds the `entries` lock across the PTY spawn: every terminal's is_alive/write waits for a slow spawn. | **fixed** 9c4929c |
| 29 | `ledger/ticket.rs:42` | Ledger path is checked by components only; a junction in a user-configured path writes outside the project. User controls the path, so low risk. | **fixed** 9c4929c |
| 30 | `db/sessions.rs:159` | `session_open` returns the whole transcript; needs paging with the UI (newest first). | **fixed** 9c4929c (`session_transcript_page`; UI switches later) |
| 31 | `health.rs` | git/claude/codex version probes run sequentially (~1–2 s with node); run the three in parallel threads. | **fixed** f0db761 |

## Fix packages

- **R1 `rust/cli-resolve`** — #2, #5, #23, #24.
- **R2 `rust/lifecycle`** — #3, #4, #12, #13, #14, #27.
- **R3 `rust/git-safety`** — #1, #18, #19, #20.
- **R4 `rust/process-io`** — #6, #9, #10, #15, #16, #17.
- **R5 `rust/agent-io`** — #7, #8 (writer that never blocks stop; needs a careful design pass).
- Open items go to round 2+ in this order: #11, #21, #22, #26, #25, #28, #31, #29, #30.

## Security review follow-up (R8, rust/hardening)

| Finding | Fix | Status |
|---|---|---|
| A junction inside a worktree (linked path, or one the agent made) pointing into the main repo could be followed by `git worktree remove` and delete the main repo's files | Linked-path junctions are unlinked (not traversed) before removal; after Git removes a worktree, leftover links are unlinked with `remove_dir_all`, which never follows them. Measured on Git 2.54 for Windows: Git does not cross the junction (the main repo survived even without the fix) but left the worktree folder behind. Test `r8_delete_and_cleanup_preserve_linked_source` covers manual delete and cleanup, linked path and agent-made junction to the main repo root | **fixed** (this branch) |
| Branch-delete result parsed from localized git output | `LC_ALL=C`, `LANGUAGE=` for every git call; a failed `branch -d` after a successful worktree removal no longer fails the delete | **fixed** (this branch) |
| `base_ref` stored as text; HEAD-relative refs weaken the unpushed check | Base resolved to a commit at creation (`worktrees.base_commit`, migration 0010); relative refs (`HEAD`, `@`, `~`, `^`, `@{`) rejected in `ProjectWorkflow::validate` | **fixed** (this branch) |
| Usage file cache kept after opt-out | Rows of a provider are cleared when it is switched off, including an in-flight refresh | **fixed** (this branch) |
| Startup cleanup blocks `Core::open` | Scheduler signals ready before the startup run | **fixed** (this branch) |
| A ref starting with `-` is passed to git as a positional argument | Rejected wherever refs reach git positionally | **fixed** (this branch) |
