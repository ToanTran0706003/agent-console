# M25 — Session history (browse and resume CLI conversations) Implementation Plan

> **Status: approved by the CEO under the user's 21:50 direction** (01/12/2026, "also the other things like the
> reference"; CEO review 02/12/2026 00:45). The user can stop it in the morning summary. This is item R1 of the "work
> like the reference, in Rust, faster" proposal. The questions of Appendix A are decided.

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Source:** the user, 01/12/2026 21:50: "make it like the reference, but ours is Rust and faster", and "also the other
things like the reference, not only what I listed". The CEO approved R1 as the first item (BOARD 21:58).

**What the reference does** (from its user docs, not its code):
- A panel lists the past sessions that each agent CLI left on disk: Claude Code under its config folder, Codex under
  its sessions folder.
- The scope is Workspace, Project or All. The panel searches title, folder, branch, model and preview text, sorts by
  updated or created, groups by project, folder or agent, and hides empty sessions.
- A session's details show its folder, branch, model, message count, the full first prompt (with Copy), and the last
  turns.
- **Resume** opens a terminal in the session's folder and runs the CLI's resume command. Other actions copy the resume
  command, the session id or the log path, and open or reveal the log. A refresh rescans.

**Goal:**
- **See every conversation** the user had with Claude Code or Codex on this computer, including those started outside
  Termplex, in one list: searchable, sorted, grouped, with the first prompt.
- **Resume one in two clicks** as a normal Termplex session (Chat or Terminal) in the conversation's own folder and
  account. The CLI's own resume carries the conversation; Termplex never copies or rewrites it.
- **Faster than a rescan:** the list opens from SQLite. Only new bytes of the CLI files are read, and only on a
  background thread.

**Speed budgets** (new; checked by the T06 probe on this machine, release build):

| Statistic | Budget |
|---|---:|
| `history_list` with 5 000 indexed sessions, first page, p95 | 100 ms |
| Incremental rescan after one new session file (5 000 files known) | 1 s |
| Full first scan of 5 000 fixture files (about 1 GB) | runs in the background; the window gets at most 4 progress snapshots a second |
| Window work per progress snapshot | one store update; no list re-render until the scan ends or the user refreshes |

**Done criteria:**
- Every task's tests failed first for the stated reason, then passed. `npm run check` is green, and
  `node scripts/traceability.mjs --check` passes with the new `S-HI-*` requirements covered.
- The T06 probe meets every budget above, and its numbers are written in `docs/reviews/PERF.md` "M25 session history".
- A live test (`AC_LIVE=1`) resumes a real Claude and a real Codex conversation that Termplex did not start. The
  resumed agent answers a question about an earlier turn of that conversation correctly.

## Design

```
 CLI files (read only)                 ac-core (Rust)                                     window
 <claude dir>/projects/**/*.jsonl ┐                                           history_list(query) ──► panel (virtual list)
 <codex home>/sessions/**/*.jsonl ├─► history::Scanner ─► SQLite: history_files ─► history_detail(id) ─► details pane
   (default folders + managed      │   (background thread;        history_sessions   history_resume(input) ─► Session (normal)
    accounts' login folders)      ┘    reads new bytes only)      history_fts (FTS5)
                                        └─► CoreEvent::HistoryScan (≤ 4/s) ─► bridge (coalesced) ─► scan bar
```

- **Roots.** For each provider there is the system default folder (Claude `%USERPROFILE%\.claude`, Codex
  `%USERPROFILE%\.codex`, or the folder the environment names), plus every managed account's login folder
  (S-AC, `config_dir`). Each indexed session keeps the root it came from. The root decides the account a resume uses,
  because a conversation cannot be resumed under another login folder (PROTOCOLS "No resume across login folders").
- **Read only, and only these files.** The scanner opens `*.jsonl` files under `projects\` (Claude) and `sessions\`
  (Codex) and nothing else. Credential files sit in the same roots, and it never opens them. It never writes, moves or
  deletes anything there. A test proves the scanner reads no file outside those two patterns.
- **Incremental.** `history_files` keeps the path, size, modified time and the byte offset read so far. A rescan skips
  unchanged files and reads a grown file from its offset. A shrunk or replaced file is read again from the start.
- **Formats come from fixtures.** T01 records both formats in `fixtures/history/` and in PROTOCOLS.md. A line the
  parser does not know is counted and skipped. A file with no line it can read is listed as "cannot read" with its
  path; it is never hidden silently.
- **Resume is an ordinary session.** `history_resume` creates a Termplex session that already carries the
  conversation's `agent_ref` (and its `session_conversations` row) for the agent and account of the root. The existing
  wake path then starts the agent with its resume (Claude `--resume <id>` in both modes, Codex Chat
  `thread/resume`; Codex Terminal per T01). No new launch code is needed beyond what T01 proves.
- **Where the session runs.** A CLI conversation belongs to its folder; Claude, at least, finds a conversation only
  from the folder it started in (to prove in T01). So a resumed session runs in that folder:
  - **(a)** The folder is the worktree of a Termplex session. Resume goes into that session; if its agent is running,
    the user is asked first.
  - **(b)** The folder is a folder project, or lies inside one. The new session belongs to that project.
  - **(c)** Any other folder, a git checkout included. This needs a session on an **existing folder** that Termplex did
    not create and will never remove: the same need as R12 "adopt external worktrees". Question Q1 decides it; the
    proposal is a new optional `CreateSessionInput.existing_path` (Interfaces, T04).

## Global Constraints

- `crates/ac-core` does not depend on tauri. The commands only convert arguments.
- Every IPC type is defined once in Rust with `#[derive(TS)]`, and the bindings are regenerated. Every new Api call has
  a FakeApi implementation in the same task.
- No new dependency. JSON lines are parsed with `serde_json`; search uses SQLite FTS5, already used by
  `session_index`.
- Never open, read or print a credential file. Fixtures carry no home path, no email, no token and no real prompt
  text: T01 scrubs them, and the review checks them.
- The scan runs on its own thread and never holds the database connection for more than one batch of 500 rows
  (S-RS-9 style: other work runs between batches). Window work per event is one store update.
- Windows paths go through `PathBuf`, never string joins. The Claude folder-name rule is a function with tests, not a
  string replace scattered in the code.
- Every user-visible string goes through `t()`, with keys in `vi.ts` and `en.ts`. The reference app is never named in
  the app or the repo.

## Review Focus

- **Privacy:**
  - the roots and the two file patterns; nothing is written; the fixtures are scrubbed; no credential file is read
    (test `scanner_reads_only_session_files`);
  - T01's spike uses the CLIs' default login through the CLI only, and opens only the two files its own conversations
    wrote;
  - the rows of deleted files are dropped, and no export path carries the history tables.
- **Correctness of resume:** the right account, the right folder, and a running agent never replaced silently.
- **No-freeze:** the scan's database holds, the event rate, and a panel that does not re-render per snapshot.

## Requirements (added to SPEC in T00 as a new section "Session history")

- **S-HI-1** The History panel lists the conversations that Claude Code and Codex stored on this computer, under the
  default folders and every managed account's login folder, Termplex's own included. Each row shows the title (the
  first prompt's first line), the agent, the folder, the branch, the model, the message count and the time it was last
  updated.
- **S-HI-2** Scope: this session's folder, this project, or all; All the first time, then the last one used. The panel
  opens from the palette ("History") and from a sidebar button next to search. Search matches title, folder, branch,
  model and the text of the first and last turns. Sort by updated or created. Group by project, folder or agent. Empty
  conversations are hidden unless the user shows them.
- **S-HI-3** Details: the folder (copy), branch, model, account, message count, created and updated times, the full
  first prompt (copy), and the last 3 turns as text.
- **S-HI-4** Actions: Resume, Copy resume command, Copy session id, Copy log path, Reveal log in Explorer.
- **S-HI-5** Resume opens a Termplex session in the conversation's own folder and account, by rules (a), (b) and (c)
  of the plan. It opens as Chat, or as Terminal from the button's menu, and the agent continues the same conversation.
  A Codex conversation resumes as Terminal only if T01 proves `codex resume <id>`. A conversation from a
  login folder that is no longer an account says so and offers only Copy resume command.
- **S-HI-6** Termplex reads the CLIs' session files and never changes them. A file it cannot read is listed as such,
  with its path.
- **S-HI-7** The list opens from the index. Refresh reads only what changed. The first scan runs in the background
  with a progress bar, and the app stays usable.

## Tasks

| Task | Lane | Size | Depends |
|---|---|---|---|
| T00 | L | S | CEO OK of this text (02/12/2026 00:45) |
| T01 | R | S | T00 |
| T02 | R | M | T01 |
| T03 | R | S | T02 |
| T04 | R | M | T03, Q1 |
| T05 | U | M | T03 (list and details), T04 (resume button) |
| T06 | R+U | S | T05 |

### Task M25-T00 (L): Docs

**Files:** `docs/plans/M25-session-history.md` (this file, status changed to approved), `docs/product/SPEC.md` (new section
"Session history" with S-HI-1…7), `docs/plans/ROADMAP.md` (the M25 row and the task list),
`docs/product/TRACEABILITY.md` (regenerated; S-HI-* listed as accepted gaps until their tests exist).

- [x] Write the SPEC section S-HI-1…7 as above (Q1–Q4 are decided), add the M25 row and task list to ROADMAP, then
  regenerate TRACEABILITY with S-HI-* as accepted gaps until their tests exist; `--check` passes.

### Task M25-T01 (R): Spike: on-disk formats and resume rules, recorded

**Files:** `fixtures/history/claude-session.jsonl`, `fixtures/history/codex-rollout.jsonl`,
`fixtures/history/README.md` (how they were made and scrubbed), `docs/architecture/PROTOCOLS.md` (new section "Session
files on disk"), `crates/ac-core/tests/live_agents.rs` (two `#[ignore]` live tests).

Each answer is recorded with the CLI version it was seen on.

- [x] **Which login, and what is opened** (CEO P1). The spike runs the CLIs with their **default login, through the
  CLI only**, as the existing live tests do. A new account folder would need the user to sign in, and no credential
  file is copied or opened to get around that. It opens **only the two files its own conversations wrote**:
  - Claude: by exact path, from the folder-name rule applied to the spike's own temp folder and the session id the CLI
    returned;
  - Codex: it lists the file **names** of that day's `sessions` folder and opens only the file whose name carries the
    thread id the app server returned.

  It never lists other project folders and never opens a credential file. The two test conversations stay in the CLI's
  own history, as every live test's do.
- [ ] In a temp git repo, run one short Claude conversation and one Codex conversation, two turns each. Copy the two
  files, scrub them (paths become `C:\work\demo`, ids stay, prompt text becomes "first prompt" / "second prompt"), and
  save them as fixtures.
- [ ] Record: the file layout and names; the folder-name rule Claude uses for `projects\<name>`; for every field the
  parser will read, its JSON path (session id, folder, branch, model, timestamps, user and assistant text, message
  kind); which lines are not messages (summaries, metadata, tool results).
- [ ] Prove, live:
  - (1) whether `claude --resume <id>` from **another** folder finds the conversation;
  - (2) whether `codex resume <id>` in a terminal continues a conversation that the app server started, and the reverse;
  - (3) that a resumed agent answers a question about the earlier turn.
  The answers fix rule (c) and the Codex Terminal launch.

> BLOCKED (02/12/2026, W4; CEO 02:05): the Codex half of T01. The `codex` CLI is not installed on the team machine (not on
> PATH, not in npm -g; only `claude` 2.1.333 is), and installing it needs the user to sign in, which P1 does not allow
> the spike to get around. So the Codex conversation, `fixtures/history/codex-rollout.jsonl`, its PROTOCOLS fields and
> question (2) wait until the user installs and signs in to Codex. `live_codex_rollout_file_and_resume_both_ways` is
> written and ignored like the other live tests; its `codex exec` arguments are unchecked until then. The Claude half
> runs now.

> CLAUDE HALF DONE (02/12/2026 03:59-04:04, W4; claude 2.1.333, model haiku; P1 kept: default login, the CLI only, the
> test opened only its own conversation's file by exact path). `live_claude_session_file_and_resume_folder` was RED for
> the stated reason (the fixture did not exist), then GREEN after the fixture; PROTOCOLS "Session files on disk" records
> the layout, the folder-name rule, the fields and the resume answers; `fixtures/history/claude-session.jsonl` and its
> README. Two answers differ from what this plan believed:
> - (1) Claude **does** find a conversation from another folder: same session id, the turns are appended to the file under
>   the starting folder's name, each line's `cwd` says where its turn ran. So for Claude rule (c) is a choice of folder,
>   not a constraint, and the conversation's folder is the `cwd` of its first message line. The CEO decides whether
>   rule (c) and Q1 change.
> - The file holds the whole API request, the instruction files, account and organisation ids and hook command lines
>   besides the conversation. The scanner must read only the fields PROTOCOLS lists, and S-HI-6's test that the scanner
>   opens no other file does not cover what it keeps from a file it may open: T02's parser test should also prove that
>   nothing outside those fields reaches the index.
>
> (3) is proved for Claude (the resumed agent answered the earlier turn's code word, from both folders). The boxes below
> stay open until the Codex half runs.
>
> DECIDED (CEO, review r1, 02/12/2026 04:13): **rule (c) and Q1 do not change.** A resumed agent works in the folder it
> runs in, so a conversation about one folder continued in another would act on files it never saw. By default a
> conversation still resumes in its own folder, by rules (a), (b) and (c), and Q1 (`existing_path`) stays. The finding
> settles two other points:
> - **The folder of a conversation is the `cwd` of its first `user` line.** The folder name under `projects` is lossy
>   (every character that is not a letter or digit became `-`), so it is only a check, never a source.
> - **New case (d): the folder no longer exists** (a removed worktree, for example). The details say so and Resume is
>   off; Copy resume command and Copy session id stay. Resuming in another folder is a later candidate, not M25.
>
> Codex follows the same rules until its half runs. T04 gains `resume_with_a_gone_folder_offers_only_the_command`, and
> T02 gains `index_keeps_nothing_outside_the_read_fields`; the S-HI-5 line of the SPEC changes with T04, not here.

### Task M25-T02 (R): Index

**Files:** `crates/ac-core/src/history/mod.rs`, `history/claude.rs`, `history/codex.rs`, `history/scan.rs` (new),
`crates/ac-core/src/db/migrations/00NN_history.sql` (next free number), `crates/ac-core/src/lib.rs` (module and Core
methods), `crates/ac-core/src/model.rs` (types), `crates/ac-core/src/events.rs` (one variant).

**Interfaces:**

```rust
// model.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)] #[ts(export)]
pub enum HistoryScope { Folder, Project, All }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)] #[ts(export)]
pub enum HistorySort { Updated, Created }
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)] #[ts(export)]
pub struct HistoryQuery {
    pub scope: Option<HistoryScope>,    // None = All
    pub folder: Option<String>,         // for Folder scope
    pub project_id: Option<String>,     // for Project scope
    pub text: String,                   // "" = no search
    pub sort: Option<HistorySort>,      // None = Updated
    pub show_empty: bool,
    pub before: Option<String>,         // paging cursor from the previous page
    pub limit: u32,                     // capped at 200
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)] #[ts(export)]
pub struct HistoryRow {
    pub id: String,                     // "<agent>:<cli session id>:<root id>"
    pub agent: AgentKind,
    pub cli_session_id: String,
    pub title: String,
    pub folder: String,
    pub branch: Option<String>,
    pub model: Option<String>,
    pub account_id: Option<String>,     // None = system default folder
    pub messages: u32,
    pub created_at: String,
    pub updated_at: String,
    pub readable: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)] #[ts(export)]
pub struct HistoryPage { pub rows: Vec<HistoryRow>, pub next: Option<String> }
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)] #[ts(export)]
pub struct HistoryDetail {
    pub row: HistoryRow,
    pub first_prompt: String,
    pub last_turns: Vec<HistoryTurn>,   // at most 3
    pub log_path: String,
    pub resume_command: String,         // e.g. `claude --resume <id>`, run in `folder`
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)] #[ts(export)]
pub struct HistoryTurn { pub role: String, pub text: String, pub at: String }
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)] #[ts(export)]
pub struct HistoryScanStatus { pub running: bool, pub files_done: u32, pub files_total: u32, pub sessions: u32, pub unreadable: u32 }

// events.rs
CoreEvent::HistoryScan(HistoryScanStatus)   // at most 4 a second while a scan runs, and one at its end

// lib.rs (Core)
pub fn history_list(&self, query: &HistoryQuery) -> Result<HistoryPage>;
pub fn history_detail(&self, id: &str) -> Result<HistoryDetail>;
pub fn history_rescan(&self) -> Result<()>;            // starts a background scan; returns at once
pub fn history_scan_status(&self) -> HistoryScanStatus;
```

- [ ] RED, with T01's fixtures and the folder-name rule:
  - `claude_fixture_parses_to_one_row`;
  - `codex_fixture_parses_to_one_row`;
    > BLOCKED (W4, 02/12/2026): no `fixtures/history/codex-rollout.jsonl` yet (the M25-T01 BLOCKED line: the Codex
    > CLI is not installed). Until it lands the scan registers Codex roots and opens none of their files, and this
    > test is not written. The Claude half of T02 goes on without it.
  - `unknown_lines_are_counted_not_fatal`;
  - `file_with_no_readable_line_is_listed_unreadable`;
  - `scanner_reads_only_session_files` (a root with `.credentials.json`, `settings.json` and `auth.json` beside the
    session folders; a recording file opener shows that only the two patterns were opened);
  - `rescan_reads_only_new_bytes` (offset recorded; an appended line is read; an unchanged file is not opened);
  - `shrunk_file_is_read_again`;
  - `rows_of_deleted_files_are_dropped` (CEO N1: the index copies prompt text, so a file that is gone takes its row
    and its FTS text with it on the next rescan);
  - `diagnostics_export_never_contains_history_text` (CEO N1). Today `diagnostics::export` (S-SE-15) writes an
    allowlist of settings, versions and build information and never the database, so the test pins that. The
    pre-migration backup (`db::backup`) is a local copy of the whole database in the app's own folder, as for every
    table; it is not an export. No other path writes the database out;
  - `scan_holds_the_connection_one_batch_at_a_time` (the `db_steps` count form);
  - `scan_events_are_at_most_four_a_second`;
  - `index_keeps_nothing_outside_the_read_fields` (CEO, T01 review r1): a test file puts a marker text in every field
    outside the PROTOCOLS "Session files on disk" table (the attachments, the api-request lines, the hook command, the
    session-owner ids and `entrypoint`); after the scan, no table of the index holds a marker.
- [ ] GREEN: implement. Migration tables are `history_roots(id, provider, path, account_id)`,
  `history_files(path PRIMARY KEY, root_id, size, mtime, offset, unreadable)`,
  `history_sessions(id PRIMARY KEY, root_id, agent, cli_session_id, folder, branch, model, title, first_prompt, last_text,
  messages, created_at, updated_at, path)`, and `history_fts` (FTS5 over title, folder, branch, model, first_prompt,
  last_text). There are indexes for the sort keys.
- [ ] The scan starts once after launch, 30 s after the window shows (Q4), and again on `history_rescan`.
- [ ] Its thread runs at below-normal priority (`SetThreadPriority`, `THREAD_PRIORITY_BELOW_NORMAL`; windows-sys
  `Win32_System_Threading` is already enabled) and yields (`std::thread::yield_now`) between files (CEO N2). Test
  `scan_thread_runs_below_normal` reads the thread's priority back.

### Task M25-T03 (R): Commands and FakeApi

**Files:** `src-tauri/src/commands/history.rs` (new), `src-tauri/src/commands/mod.rs`, `src-tauri/src/main.rs` (handler
list), `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts`, `ui/src/bindings/` (regenerated).

**Interfaces:** commands `history_list(query)`, `history_detail(id)`, `history_rescan()`, `history_scan_status()`. All of
them run through `blocking`. Api methods `historyList(query: HistoryQuery): Promise<HistoryPage>`,
`historyDetail(id: string): Promise<HistoryDetail>`, `historyRescan(): Promise<void>`,
`historyScanStatus(): Promise<HistoryScanStatus>`. The event `HistoryScan` reaches the window through the existing
bridge with per-kind coalescing: only the latest snapshot is kept.

- [ ] RED: `fake.history.test.ts` (the FakeApi holds 300 fake rows over 3 folders; paging, search, sort and scope work
  as the core does); a Rust test that each command forwards its arguments.
- [ ] GREEN, then `export_bindings`.

### Task M25-T04 (R): Resume

**Files:** `crates/ac-core/src/history/resume.rs` (new), `crates/ac-core/src/sessions/mod.rs` (create on an existing
folder, if Q1 = proposal), `crates/ac-core/src/model.rs`, the command and Api files of T03.

**Interfaces:**

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)] #[ts(export)]
pub struct HistoryResumeInput { pub id: String, pub mode: SessionMode, pub replace_running: bool }
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)] #[ts(export)]
pub enum HistoryResumeTarget { Existing { session_id: String, running: bool }, NewInProject { project_id: String }, NewInFolder { folder: String } }
pub fn history_resume_target(&self, id: &str) -> Result<HistoryResumeTarget>;   // what Resume will do, for the button text
pub fn history_resume(&self, input: &HistoryResumeInput) -> Result<Session>;
// if Q1 = proposal: CreateSessionInput gains `#[serde(default)] #[ts(optional)] pub existing_path: Option<String>`;
// such a session has no branch of its own, and delete and cleanup never remove its folder.
```

- [ ] RED:
  - `resume_uses_the_root_account` (a fixture under a managed account's folder → that account);
  - `resume_from_a_gone_account_is_refused_with_the_command`;
  - `resume_into_the_session_that_owns_the_folder`;
  - `running_agent_is_not_replaced_without_consent`;
  - `resume_in_a_folder_project`;
  - `resume_in_an_existing_folder_never_removes_it` (delete and cleanup leave the folder and its files);
  - `resumed_session_carries_the_agent_ref` (the wake argv has `--resume <id>`; Codex Chat sends `thread/resume`);
  - `resume_with_a_gone_folder_offers_only_the_command` (case (d), CEO T01 review r1: the conversation's folder no
    longer exists, so Resume is off and the two Copy actions stay).
- [ ] GREEN; `history_resume_target`, then `history_resume`; the Api and FakeApi, and the bindings.
- [ ] Live (`AC_LIVE=1`): `live_resume_claude_conversation_started_outside`, `live_resume_codex_conversation_started_outside`.

### Task M25-T05 (U): History panel

**Files:** `ui/src/features/history/` (new: `HistoryPanel.tsx`, `HistoryList.tsx`, `HistoryDetails.tsx`,
`historyStore.ts` and tests), the sidebar or command entry (Q2: where it opens), `ui/src/i18n/vi.ts`, `en.ts`.

- [ ] RED: tests for scope, search (debounced 200 ms, one `historyList` per pause), sort, group, the empty toggle,
  paging on scroll, details, every action (copy, reveal, resume with its target text), the unreadable row, the scan bar,
  and **no re-render of the list on a `HistoryScan` snapshot** (render count).
- [ ] GREEN, following DESIGN.md: identity B, `t()` everywhere, keyboard reachable, and a virtual list over 5 000 rows.
- [ ] Review shots: empty, scanning, 5 000 rows, details, a resume whose agent is running, and an unreadable row, in vi
  and en, light and dark.

### Task M25-T06 (R+U): Speed probe and closing

**Files:** `crates/ac-core/tests/perf_budget.rs` (one ignored test `perf_history_list_and_rescan`),
`docs/reviews/PERF.md` ("M25 session history"), `docs/plans/ROADMAP.md` (ticks).

- [ ] The probe generates 5 000 fixture-shaped files in a temp root, then times the full scan, `history_list` p95 over
  200 queries (mixed scope, text and sort), one incremental rescan after a new file, and the connection holds. Each
  budget above passes in release, and the numbers go into PERF.md.
- [ ] The window during a first scan (CEO N2): a short soak-style run of the release app with 5 000 fixture files in
  its roots measures frame times while the scan runs, against the same app with no scan. The frame median must not
  move by more than the run-to-run spread, and the result goes into PERF.md.

## Appendix A: questions (decided by the CEO, 02/12/2026 00:45: every proposal accepted)

1. **Q1. Resume in a folder that no session owns** (a git checkout or an outside worktree): [allow a session on an
   existing folder, `existing_path`, which Termplex never removes. The same mechanism serves R12 "adopt external
   worktrees". The alternative, offering only "Copy resume command" there, is safe but weak.] **Decided: yes.** Delete
   and cleanup never call git or any remove on that folder (`resume_in_an_existing_folder_never_removes_it`).
2. **Q2. The default scope, and where the panel opens:** [scope All the first time, then the last one used; the panel
   opens from the palette (a "History" command) and from a sidebar button next to search].
3. **Q3. Resume as Chat or Terminal:** [Chat, the app's default, with Terminal in the button's menu; a Codex Terminal
   resume only if T01 proves `codex resume <id>`].
4. **Q4. When the first scan runs:** [30 s after the window shows, on a background thread, once per launch; then only on
   Refresh or when the panel opens and the last scan is over 10 minutes old].
