# M6 — Changes (git status / diff / stage / commit) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The Changes tab of a session shows the worktree's git status, per-file diffs, lets the user stage / unstage / discard, and commit staged work. It never pushes.

**Architecture:** Pure parsers (`parse_porcelain_v2`, `commit_command_text`, `parseUnifiedDiff`) carry the logic and are unit-tested on literal strings. Thin functions in `ac-core/src/git/` run the `git` CLI through `run_git` (M1-T01) inside the session's worktree. Thin Tauri commands resolve `session_id → worktree path` through `SessionService` and call them. The UI talks only to `Api`, with a FakeApi implementation for browser development and tests.

**Tech Stack:** Rust (ac-core, `git` CLI, `tempfile` for tests), Tauri 2 commands, React 19 + TypeScript, Vitest + Testing Library.

**Spec:** `docs/product/SPEC.md` §8 (S-CG-1..4) · `docs/architecture/ARCHITECTURE.md` §3, §4 (`GitFileStatus`, `GitStatus`), §6.1 (`git_*` commands), §8 rules 1–2 · visual: `docs/design/mockup.html`, function `changes(` and class `.chg`.

## Global Constraints

- `crates/ac-core` has no tauri dependency. Commands in `src-tauri/src/commands/git.rs` only resolve the worktree and call core.
- All git work goes through `run_git(cwd, args)` from M1-T01. Never shell-concatenate paths: always pass paths as separate args after `--`.
- Writes to the user's repository happen **only** on an explicit user action: stage, unstage, discard, commit (ARCHITECTURE §8.1). No push, no PR, no automatic commit.
- `GitFileStatus`/`GitStatus` are defined once in `model.rs` with `#[derive(TS)]`. Export `i64` fields as `number` with `#[ts(type = "number")]`, following the M0 convention. `char` exports as `string`. Never hand-write these TS types.
- UI code imports `Api` only through `useApi()`. Every new Api method gets a FakeApi implementation in the same task.
- Every visible string goes through `t()`, with keys in both `vi.ts` and `en.ts`.
- No new dependency (ARCHITECTURE §1). The diff view is our own component.
- Tests build their own repos with `TestRepo` (M1-T01). Never touch a real repository.
- Windows: paths are `PathBuf`. Git output can contain `\r\n`, so strip a trailing `\r` from every line you parse.

## Consumed from earlier milestones

| Name | From | Used for |
|---|---|---|
| `run_git(cwd: &Path, args: &[&str]) -> Result<String, GitError>`, `run_git_stdin(cwd, args, stdin)`, `GitError` (incl. `Invalid(String)`) | M1-T01 `git/mod.rs` | every git call |
| `TestRepo::new()`, `.path`, `.commit_file(rel, content)`, `.branch(name)` | M1-T01 `testing.rs` | tests |
| `SessionService::get(id) -> Result<Session>` (Session has `worktree: Option<Worktree>`) | M2-T04 | resolve the worktree |
| `Api`, `FakeApi`, `renderWithApi`, `useApi`, `t`, `useT`, `flash`, `Icon` | M0-T05..T08 | UI |
| Chat header tabs with `tab === 'changes'` slot, `useUi.currentSessionId` | M2-T09 | mount point |
| `transcript-appended` event payload `{ session_id, item: TranscriptItem }` | M2-T04 (event), M2-T09 (UI listener) | auto-refresh on `FileChanged` |

These names are final; if the code differs, stop and write a `> BLOCKED:` line (AGENTS.md rule 5).

## Review Focus

1. **Paths with spaces, Vietnamese letters, or renames** (`docs/ghi chú.md`, `a.txt → b.txt`). They must appear exactly once, with the right `renamed_from`. Without `-z` git quotes such paths and the parse breaks. Tests: M6-T01 `parses_rename_and_unicode_paths` and `status_on_real_repo_with_spaces`.
2. **Diff of an untracked file.** `git diff --no-index` exits with code 1 when the files differ, and that must not count as an error. Test: M6-T02 `diff_untracked_file_shows_all_lines_added`.
3. **Discard outside the worktree.** A path such as `../other/file` or an absolute path must be refused before any delete or restore. Test: M6-T02 `discard_rejects_paths_outside_worktree`.
4. **Partially staged file.** It shows in Staged and in Changes. Clicking it in Staged shows the staged diff; clicking it in Changes shows the unstaged diff. Tests: M6-T01 `partially_staged_file_has_both_columns` and M6-T03 `partially_staged_file_listed_in_both_groups_with_matching_diff`.
5. **Commit message with quotes, `$`, backticks or several lines.** The copied command must be a PowerShell command that reproduces the message exactly, and the real commit must store it unchanged. Tests: M6-T02 `commit_command_text_escapes_for_powershell` and `commit_keeps_multiline_message`.
6. **CRLF, binary files and huge diffs.** These must not break the viewer. Tests: M6-T03 `parse_unified_diff_handles_crlf_binary_and_no_newline` and `diff_view_truncates_after_3000_lines`.

---

### Task M6-T01: Parse `git status --porcelain=v2` and the `git_status` command

> NOTE (17/11): done: core part (Codex), then the `git_status` command, `Api.gitStatus` and the FakeApi (implementer B, `m6/ui`).
> NOTE (M6-T01, 17/11): `Seed.gitStatusBySession` (`ui/src/ipc/seed.ts`) is what `FakeApi.gitStatus` answers from. The seed has one entry, `s-run` (branch `demo/toi-uu-truy-van`, ahead 2, one staged `src/queries/orders.sql`, one modified `src/queries/report.sql`, one untracked `docs/ghi chú truy vấn.md`). Any other session with a worktree gets a clean status on its own branch, kept in the same map so M6-T02's stage/unstage/discard/commit stick; a session without a worktree rejects with `This session has no worktree`, an unknown id with `not found: session <id>`. The private helper is `FakeApi.statusOf(sessionId)`.
> DEVIATION: `worktree_path` regression tests live in `crates/ac-core/tests/git_status.rs`, because this worker may only add `worktree_path` in `sessions/mod.rs`. Core checks pass except the existing sandbox-only git clone failures (`sh.exe` CreateFileMapping, Win32 error 5); see worker report.

**Files:**
- Create: `crates/ac-core/src/git/status.rs`
- Modify: `crates/ac-core/src/git/mod.rs` (add `pub mod status;`)
- Modify: `crates/ac-core/src/model.rs` (`GitFileStatus` and `GitStatus` exactly as in ARCHITECTURE §4, plus TS export)
- Modify: `crates/ac-core/src/sessions/mod.rs` (add `SessionService::worktree_path`)
- Create: `src-tauri/src/commands/git.rs`; Modify: `src-tauri/src/commands/mod.rs`, `src-tauri/src/main.rs` (register `git_status`)
- Modify: `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts`, `ui/src/ipc/seed.ts`
- Test: `crates/ac-core/src/git/status.rs` (`#[cfg(test)] mod tests`), `crates/ac-core/tests/git_status.rs`, `ui/src/ipc/fake.git.test.ts`

**Interfaces:**
- Consumes: `run_git`, `TestRepo`, `SessionService::get`.
- Produces:
  - `pub fn parse_porcelain_v2(z_output: &str) -> GitStatus`
  - `pub fn status(worktree: &Path) -> Result<GitStatus, GitError>` (runs `git status --porcelain=v2 --branch -z --untracked-files=all`)
  - `impl SessionService { pub fn worktree_path(&self, id: &str) -> Result<PathBuf> }`. Returns `CoreError::Invalid("This session has no worktree")` when `worktree` is `None`.
  - Tauri `git_status(session_id: String) -> Result<GitStatus, String>`
  - TS `Api.gitStatus(sessionId: string): Promise<GitStatus>`
  - `FakeApi` keeps `gitStatusBySession: Record<string, GitStatus>`, seeded in `seed.ts` with one session that has 1 staged, 1 modified and 1 untracked file.

**Field rules for each file:**
- `index` / `worktree` are the two XY characters; `.` means unchanged.
- Untracked files have `index = '?'` and `worktree = '?'`.
- Unmerged (`u` lines) keep their XY (for example `U`, `U`).
- `branch` is `branch.head`. A detached HEAD reads `(detached)`.
- `ahead` / `behind` come from `# branch.ab +A -B`; both are 0 when that header is missing.

- [x] **Step 1: Write the failing parser tests**

```rust
#[test]
fn parses_branch_headers_and_ordinary_entries() {
    let out = "# branch.oid abc\0# branch.head feature/x\0# branch.upstream origin/feature/x\0# branch.ab +2 -1\0\
1 M. N... 100644 100644 100644 h1 h2 src/a.rs\0\
1 .M N... 100644 100644 100644 h1 h2 src/b.rs\0\
? new.txt\0! target/x\0";
    let s = parse_porcelain_v2(out);
    assert_eq!(s.branch, "feature/x");
    assert_eq!(s.upstream.as_deref(), Some("origin/feature/x"));
    assert_eq!((s.ahead, s.behind), (2, 1));
    assert_eq!(s.files.len(), 3); // ignored "!" entry skipped
    assert_eq!((s.files[0].path.as_str(), s.files[0].index, s.files[0].worktree), ("src/a.rs", 'M', '.'));
    assert_eq!((s.files[1].index, s.files[1].worktree), ('.', 'M'));
    assert_eq!((s.files[2].path.as_str(), s.files[2].index), ("new.txt", '?'));
}

#[test]
fn parses_rename_and_unicode_paths() {
    let out = "# branch.head main\0\
2 R. N... 100644 100644 100644 h1 h2 R100 docs/ghi chú.md\0docs/old name.md\0\
1 .M N... 100644 100644 100644 h1 h2 thư mục/tệp.txt\0";
    let s = parse_porcelain_v2(out);
    assert_eq!(s.files.len(), 2);
    assert_eq!(s.files[0].path, "docs/ghi chú.md");
    assert_eq!(s.files[0].renamed_from.as_deref(), Some("docs/old name.md"));
    assert_eq!(s.files[0].index, 'R');
    assert_eq!(s.files[1].path, "thư mục/tệp.txt");
}

#[test]
fn parses_unmerged_and_detached() {
    let out = "# branch.head (detached)\0u UU N... 100644 100644 100644 100644 h1 h2 h3 conflict.txt\0";
    let s = parse_porcelain_v2(out);
    assert_eq!(s.branch, "(detached)");
    assert_eq!((s.files[0].index, s.files[0].worktree), ('U', 'U'));
    assert_eq!((s.ahead, s.behind), (0, 0));
}

#[test]
fn partially_staged_file_has_both_columns() {
    let s = parse_porcelain_v2("# branch.head main\x001 MM N... 100644 100644 100644 h1 h2 a.txt\0");
    assert_eq!((s.files[0].index, s.files[0].worktree), ('M', 'M'));
}
```

- [x] **Step 2: Run them and confirm they fail**

Run: `cargo test -p ac-core --all-features git::status`
Expected: compile error `cannot find function parse_porcelain_v2`.

- [x] **Step 3: Implement `parse_porcelain_v2` and `status` in `git/status.rs`**

Approach:
- Split on `\0`, walking the records with an index.
- A record starting with `2 ` consumes the *next* record as `renamed_from`.
- Fields are space-separated, and the path is everything after the fixed field count: 8 fields before the path for `1`, 9 for `2`, 10 for `u`. Use `splitn(n + 1, ' ')`; never `split_whitespace`, which breaks paths that contain spaces.
- Strip a trailing `\r` from each record.

- [x] **Step 4: Run the parser tests and confirm they pass**

Run: `cargo test -p ac-core --all-features git::status`
Expected: 4 passed.

- [x] **Step 5: Write the failing integration test against a real temp repo** (`crates/ac-core/tests/git_status.rs`)

```rust
#[test]
fn status_on_real_repo_with_spaces() {
    let r = TestRepo::new();
    r.commit_file("tracked file.txt", "one\n");
    std::fs::write(r.path.join("tracked file.txt"), "two\n").unwrap();
    std::fs::write(r.path.join("mới tạo.txt"), "x\n").unwrap();
    run_git(&r.path, &["add", "--", "tracked file.txt"]).unwrap();
    std::fs::write(r.path.join("tracked file.txt"), "three\n").unwrap();
    let s = ac_core::git::status::status(&r.path).unwrap();
    assert_eq!(s.branch, "main");
    let tracked = s.files.iter().find(|f| f.path == "tracked file.txt").unwrap();
    assert_eq!((tracked.index, tracked.worktree), ('M', 'M'));
    assert!(s.files.iter().any(|f| f.path == "mới tạo.txt" && f.index == '?'));
}
```

- [x] **Step 6: Run it and confirm it fails, then passes**

Run: `cargo test -p ac-core --all-features --test git_status`
Expected before Step 3 is wired: FAIL (unresolved `git::status`). After: PASS.

- [x] **Step 7: Add `worktree_path`, the `git_status` command, the Api method and the FakeApi implementation**

- [x] Core: `SessionService::worktree_path`, missing-worktree and valid-worktree regression tests, generated `GitFileStatus` / `GitStatus` bindings.

- Test `ui/src/ipc/fake.git.test.ts`: `new FakeApi(defaultSeed()).gitStatus(seededId)` resolves with 3 files, and one of them has `index === '?'`.
- Rust unit test in `sessions/mod.rs`: `worktree_path_errors_without_worktree`. A session inserted with `worktree_id = NULL` returns `Err` whose message contains `"no worktree"`.

- [x] **Step 8: Run all checks**

Run: `npm run check`
Expected: every step passes.

- [x] **Step 9: Commit**

```bash
git add crates/ac-core/src/git crates/ac-core/src/model.rs crates/ac-core/src/sessions/mod.rs crates/ac-core/tests/git_status.rs src-tauri/src ui/src/ipc ui/src/bindings
git commit -m "feat(M6-T01): parse git status porcelain v2 and expose git_status"
```

---

### Task M6-T02: Diff, stage, unstage, discard, commit

> NOTE (17/11): done: core part (Codex), then the five commands, `Api` / `TauriApi` / `FakeApi` methods and `commitCommandText` (implementer B, `m6/ui`).
> DEVIATION: the FakeApi's `gitCommit` is not "clears every file whose index letter is not `.`": that would drop untracked files (their index letter is `?`) and the unstaged half of a partly staged file, which git keeps. It removes the files that are fully staged, sets the index letter of the partly staged ones to `.`, keeps untracked files, throws `Commit message is empty` / `nothing to commit` like the core, and adds 1 to `ahead` when the branch has an upstream. `gitDiscard` likewise keeps the staged half of a partly staged file (worktree letter `.`).
> NOTE (M6-T02, 17/11): the FakeApi mirrors the core's path guard on stage / unstage / discard (`Path must stay inside the worktree` for `..`, absolute and drive paths; `fatal: pathspec 'x' did not match any files` for a path that is not in the status), validating every path before changing any. `gitStage` of an untracked file makes it `A` (index) and `gitUnstage` of an added file makes it untracked again. `gitDiff` returns a fixed 3-line hunk (`@@ -1,3 +1,4 @@`; the staged side's text has "(staged)" in it), all additions for an untracked file, and `""` for the other side of a file. The Tauri argument keys are `sessionId`, `path`, `staged`, `paths`, `message`. The Rust command file is `src-tauri/src/commands/git.rs`: stage, unstage, discard and commit share `change()`, which runs the change and answers with the fresh status.
> DEVIATION: The Rust tests live in `crates/ac-core/tests/git_changes.rs` (including the pure quoting assertions). `discard_rejects_paths_outside_worktree` creates its outside file at `r.dir.path().join("keep-me.txt")`, the actual target of `../keep-me.txt` from `r.path`; the snippet below uses the parent of `r.dir` instead. Core verification passes except the three existing sandbox-only clone failures (`sh.exe` CreateFileMapping, Win32 error 5) in `git_basics` and `project_clone_create`; CEO must rerun those outside the sandbox. No Tauri/UI implementation, ROADMAP edit or commit is included in this core-only handoff.

**Files:**
- Create: `crates/ac-core/src/git/diff.rs`
- Modify: `crates/ac-core/src/git/mod.rs` (`pub mod diff;`)
- Modify: `src-tauri/src/commands/git.rs`, `src-tauri/src/main.rs` (register `git_diff`, `git_stage`, `git_unstage`, `git_discard`, `git_commit`)
- Modify: `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts`
- Test: `crates/ac-core/tests/git_changes.rs`, unit tests in `diff.rs`, `ui/src/ipc/fake.git.test.ts`

**Interfaces:**
- Consumes: `run_git`, `status()`, `SessionService::worktree_path` (M6-T01).
- Produces (all in `git/diff.rs`; every `paths` entry is relative to the worktree):
  - `pub fn diff_file(worktree: &Path, path: &str, staged: bool) -> Result<String, GitError>`. Staged → `git diff --cached -- <path>`. Tracked and unstaged → `git diff -- <path>`. Untracked → `git diff --no-index -- NUL <path>` on Windows (`/dev/null` elsewhere, using `cfg!(windows)`), where exit code 1 counts as success. Use a `run_git_allow_codes(cwd, args, &[0, 1])` helper added to `git/mod.rs` in this task.
  - `pub fn stage(worktree: &Path, paths: &[String]) -> Result<(), GitError>` → `git add -- <paths…>`
  - `pub fn unstage(worktree: &Path, paths: &[String]) -> Result<(), GitError>` → `git restore --staged -- <paths…>`
  - `pub fn discard(worktree: &Path, paths: &[String]) -> Result<(), GitError>`. Tracked → `git restore --worktree --source=HEAD -- <path>`. Untracked (`git ls-files --error-unmatch` fails) → `std::fs::remove_file`, or `remove_dir_all` for a directory. Every path is first checked by `ensure_inside(worktree, path) -> Result<PathBuf, GitError>`.
  - `pub fn commit(worktree: &Path, message: &str) -> Result<(), GitError>`. Refuse a message that is empty after trim (`GitError::Invalid("Commit message is empty")`). Pass the message on stdin with `run_git_stdin(worktree, &["commit", "-F", "-"], message)`, so newlines and quotes survive.
  - `pub fn commit_command_text(message: &str) -> String`. A PowerShell single-quoted literal: `git commit -m '<message with every ' doubled>'`. Newlines are kept as-is.
  - `pub fn ensure_inside(worktree: &Path, rel: &str) -> Result<PathBuf, GitError>`. Rejects absolute paths, any `..` component, and anything whose joined path does not start with the worktree.
  - Tauri: `git_diff(session_id, path, staged) -> String`. `git_stage`, `git_unstage` and `git_discard` take `(session_id, paths)`, and `git_commit(session_id, message)`. Each mutation returns the fresh `GitStatus`.
  - TS: `gitDiff(sessionId, path, staged): Promise<string>`, `gitStage(sessionId, paths): Promise<GitStatus>`, `gitUnstage`, `gitDiscard`, `gitCommit(sessionId, message): Promise<GitStatus>`, plus a pure TS mirror `commitCommandText(message: string): string` in `ui/src/features/changes/commitCommand.ts`. It is used by the Copy button; the same cases are tested on both sides.

- [x] **Step 1: Write the failing tests** (`crates/ac-core/tests/git_changes.rs` and unit tests)

```rust
#[test] fn commit_command_text_escapes_for_powershell() {
    assert_eq!(commit_command_text("fix: it's $HOME `x`"), "git commit -m 'fix: it''s $HOME `x`'");
    assert_eq!(commit_command_text("a\n\nb"), "git commit -m 'a\n\nb'");
}
#[test] fn ensure_inside_rejects_escape() {
    let r = TestRepo::new();
    assert!(ensure_inside(&r.path, "../x.txt").is_err());
    assert!(ensure_inside(&r.path, "C:\\Windows\\win.ini").is_err());
    assert!(ensure_inside(&r.path, "sub/../../x").is_err());
    assert!(ensure_inside(&r.path, "sub/ok.txt").is_ok());
}
#[test] fn diff_untracked_file_shows_all_lines_added() {
    let r = TestRepo::new();
    std::fs::write(r.path.join("n.txt"), "a\nb\n").unwrap();
    let d = diff_file(&r.path, "n.txt", false).unwrap();
    assert!(d.contains("+a") && d.contains("+b"), "{d}");
}
#[test] fn stage_unstage_roundtrip_and_staged_diff() {
    let r = TestRepo::new(); r.commit_file("a.txt", "1\n");
    std::fs::write(r.path.join("a.txt"), "2\n").unwrap();
    stage(&r.path, &["a.txt".into()]).unwrap();
    assert!(diff_file(&r.path, "a.txt", true).unwrap().contains("+2"));
    assert_eq!(diff_file(&r.path, "a.txt", false).unwrap(), "");
    unstage(&r.path, &["a.txt".into()]).unwrap();
    let s = status(&r.path).unwrap();
    assert_eq!(s.files[0].index, '.');
}
#[test] fn discard_restores_tracked_and_deletes_untracked() {
    let r = TestRepo::new(); r.commit_file("a.txt", "1\n");
    std::fs::write(r.path.join("a.txt"), "changed\n").unwrap();
    std::fs::write(r.path.join("junk.txt"), "x").unwrap();
    discard(&r.path, &["a.txt".into(), "junk.txt".into()]).unwrap();
    assert_eq!(std::fs::read_to_string(r.path.join("a.txt")).unwrap().replace("\r\n", "\n"), "1\n");
    assert!(!r.path.join("junk.txt").exists());
}
#[test] fn discard_rejects_paths_outside_worktree() {
    let r = TestRepo::new();
    let outside = r.dir.path().parent().unwrap().join("keep-me.txt");
    std::fs::write(&outside, "x").unwrap();
    assert!(discard(&r.path, &["../keep-me.txt".into()]).is_err());
    assert!(outside.exists());
    std::fs::remove_file(outside).unwrap();
}
#[test] fn commit_keeps_multiline_message() {
    let r = TestRepo::new();
    std::fs::write(r.path.join("b.txt"), "x").unwrap();
    stage(&r.path, &["b.txt".into()]).unwrap();
    commit(&r.path, "feat: \"quoted\" it's\n\nbody $line").unwrap();
    let msg = run_git(&r.path, &["log", "-1", "--format=%B"]).unwrap();
    assert_eq!(msg.trim_end(), "feat: \"quoted\" it's\n\nbody $line");
}
#[test] fn commit_refuses_empty_message() {
    let r = TestRepo::new();
    assert!(commit(&r.path, "   \n").is_err());
}
```

`TestRepo.path` must be a sub-folder of `TestRepo.dir` so that `../keep-me.txt` really lies outside it. If M1-T01 made them equal, create the outside file in `std::env::temp_dir()` with a unique name instead.

UI (`ui/src/features/changes/commitCommand.test.ts`): the same two assertions as `commit_command_text_escapes_for_powershell`, against `commitCommandText`.

- [x] **Step 2: Run them and confirm they fail**

Run: `cargo test -p ac-core --all-features --test git_changes` and `npm --prefix ui test -- src/features/changes/commitCommand.test.ts`
Expected: compile error, unresolved `ac_core::git::diff`; Vitest fails because `Cannot find module './commitCommand'`.

- [x] Core: ran `cargo test -p ac-core --all-features --offline --test git_changes` before implementation and confirmed the unresolved `ac_core::git::diff` error.

- [x] **Step 3: Implement the functions, commands and Api methods listed in Interfaces**

- [x] Core: all seven public functions in `git/diff.rs`, `pub mod diff`, and `run_git_allow_codes` are implemented with the specified signatures.

FakeApi keeps the seeded status per session in memory:
- `gitStage` moves the worktree letter into the index letter.
- `gitUnstage` does the reverse.
- `gitDiscard` removes the file.
- `gitCommit` clears every file whose index letter is not `.` and returns the new status.
- `gitDiff` returns a fixed small unified diff.

- [x] **Step 4: Run them and confirm they pass**

Run: `cargo test -p ac-core --all-features --test git_changes` and `npm --prefix ui test -- src/features/changes`
Expected: 8 Rust tests pass, 1 UI test passes.

- [x] Core: all 8 required Rust tests and 4 additional regressions pass (Unicode/space/leading-dash paths, HEAD versus index on discard, untracked directories, Git failures, and validation before mutation).

- [x] **Step 5: Run all checks**

Run: `npm run check`
Expected: every step passes.

- [x] Core: `cargo check -p agent-console --offline`, `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings`, and `cargo fmt --all -- --check` pass. `cargo test -p ac-core --all-features --offline --no-fail-fast` completes with only the three sandbox clone failures noted above; all M6 tests pass.

- [x] **Step 6: Commit**

```bash
git add crates/ac-core/src/git crates/ac-core/tests/git_changes.rs src-tauri/src ui/src/ipc ui/src/features/changes/commitCommand.ts ui/src/features/changes/commitCommand.test.ts
git commit -m "feat(M6-T02): diff, stage, unstage, discard and commit in a worktree"
```

---

### Task M6-T03: Changes tab UI

> NOTE (M2-T09, 17/11): `ChatView` renders `<div class="chat-slot" data-testid="changes-slot" />` only while the Changes tab is selected: put `<ChangesView sessionId />` inside it. `useUi.chatTab` is `'chat' | 'terminal' | 'changes'`.
> DEVIATION (17/11/2026, user decision): the Changes view is no longer a chat tab. `ChangesView` is the **Changes tab of the Details pane** (`DetailsPane`, S-DT-2), listing files and holding the commit box in the pane's 340 px column; a picked file's diff opens in the main area as `DiffPage` (S-DT-3, `useUi.viewer`). The status, its errors and the 1 s `file_changed` refresh live in `useChanges` (`ui/src/state/changes.ts`) so the tab's count, the list and the diff share them. The tests of the diff half moved from `ChangesView.test.tsx` to `DiffPage.test.tsx` (same S-CG-2 ids), the rest of this task is unchanged.
> NOTE (M6-T03, 17/11): done (implementer B, `m6/ui`). `ChatView` mounts `<ChangesView key={session.id} sessionId={session.id} />` in the slot (the key resets the selection when another session is opened). Behaviour beyond the plan's list: every `gitStatus` / git command answer goes through one counter (`latest`), so a slow refresh that was overtaken by a click is dropped; the diff is read again after each new status (the file may have changed under it) and the pick follows a file to the list it moved to (`reconcile`); Commit also runs on Ctrl+Enter in the box; "Copy git command" is disabled while the message is blank; the status letter carries a tooltip and an accessible name (`changes.status.M|A|D|R|C|T|U|q`); a path is drawn as a dimmed folder plus the file name (the name never gets cut before the folder); a failed git command shows in a `role="alert"` bar under the header, a failed commit under the box, a failed diff in the diff pane; `parseUnifiedDiff` goes back to `meta` at a second `diff --git`. Layout: list 360 px beside the diff; 290 px when the main area is under 760 px wide (the Details pane is open); stacked under 520 px (container queries on `.changes`).
> DEVIATION: `ui/src/ui/Icon.tsx` (not in the file list) gains `refresh` (the header button) and `undo` (Discard), paths copied from the mockup's `ICONS`, as M1 did for `image` and `download`.
> DEVIATION: the mockup's `changes(` is the older accordion (a "Prepared commit" card, rows that open their diff in place, "Open in VS Code" per row). The plan's list-left, diff-right layout is built instead; the mockup supplies the look: `.chg` status badges (M amber, A green; D red, R blue, U orange added), mono paths, the `--ok-soft` / `--bad-soft` line backgrounds, pill buttons. Checked in light and dark on the dev server (FakeApi) with headless Edge at 1280 × 800, with the Details pane open (668 px of main), and at 960 × 640 (stacked).

**Files:**
- Create: `ui/src/features/changes/ChangesView.tsx`, `FileList.tsx`, `DiffView.tsx`, `CommitBox.tsx`, `diff.ts`, `changes.css`
- Modify: the chat view's tab body from M2-T09, so that `tab === 'changes'` renders `<ChangesView sessionId={…} />`
- Modify: `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts` (keys under `changes.*`)
- Test: `ui/src/features/changes/diff.test.ts`, `ui/src/features/changes/ChangesView.test.tsx`

**Interfaces:**
- Consumes: `gitStatus`, `gitDiff`, `gitStage`, `gitUnstage`, `gitDiscard`, `gitCommit`, `commitCommandText` (M6-T01/T02); `api.on('transcript-appended', …)` (M2-T04); `flash()`, `Icon`, `t()`.
- Produces:
  - `export type DiffLine = { kind: 'meta' | 'hunk' | 'add' | 'del' | 'ctx' | 'note'; text: string; oldNo?: number; newNo?: number }`
  - `export function parseUnifiedDiff(text: string): DiffLine[]`
  - `export function groupFiles(s: GitStatus): { staged: GitFileStatus[]; changes: GitFileStatus[]; untracked: GitFileStatus[] }`. Staged = `index ∉ {'.','?'}`. Changes = `worktree ∉ {'.','?'}`. Untracked = `index === '?'`.
  - `export function ChangesView(props: { sessionId: string }): JSX.Element`
  - `export const DIFF_RENDER_LIMIT = 3000`

**Behaviour**
- **Load:** fetch status on mount, on the refresh button, and 1 s after the last `transcript-appended` event whose `item.event.type === 'file_changed'` and whose `session_id` matches (debounced; the timer is cleared on unmount).
- **Header:** `⎇ branch`, then `↑ahead ↓behind` (hidden when both are 0), then the refresh button with aria-label `t('changes.refresh')`.
- **Groups:** shown in the order Staged → Changes → Untracked, each with a count. An empty group is hidden. When all groups are empty, show `t('changes.clean')` (vi: "Không có thay đổi", en: "No changes").
- **Row:** status letter (the index letter for Staged, the worktree letter for the others), the path in monospace (with `old → new` for renames), and buttons:
  - Stage (Changes / Untracked) or Unstage (Staged).
  - Discard (Changes / Untracked only). Two-step: the first click changes the label to `t('changes.discardConfirm')` (vi: "Bấm lần nữa để bỏ", en: "Click again to discard"), and the second click calls `gitDiscard`. The button resets after 3 s.
  - All buttons are real `<button>`s with aria-labels that include the path.
- **Diff:** clicking a row selects it and loads `gitDiff(sessionId, path, group === 'staged')`. Lines are coloured by kind with old/new line-number gutters. After `DIFF_RENDER_LIMIT` lines, render a note `t('changes.diffTruncated', { n })` and a "Show all" button.
- **Commit box:**
  - A textarea with placeholder `t('changes.commitPlaceholder')`.
  - "Commit" is disabled when there is no staged file or the trimmed message is empty. On success it clears the message and calls `flash(t('changes.committed'))`. On error it shows the message inline under the box (`role="alert"`) and keeps the text.
  - "Copy git command" writes `commitCommandText(message)` to `navigator.clipboard` and then calls `flash(t('changes.copied'))`.
- Errors from any git call show inline in the view; they never use `alert`.

- [x] **Step 1: Write the failing pure tests** (`diff.test.ts`)

```ts
test('parse_unified_diff_numbers_lines', () => {
  const d = parseUnifiedDiff('diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,2 +1,2 @@\n a\n-b\n+c\n');
  expect(d.map(l => l.kind)).toEqual(['meta','meta','meta','hunk','ctx','del','add']);
  expect(d[4]).toMatchObject({ oldNo: 1, newNo: 1, text: 'a' });
  expect(d[5]).toMatchObject({ oldNo: 2, text: 'b' });
  expect(d[6]).toMatchObject({ newNo: 2, text: 'c' });
});
test('parse_unified_diff_handles_crlf_binary_and_no_newline', () => {
  const d = parseUnifiedDiff('@@ -1 +1 @@\r\n-a\r\n+b\r\n\\ No newline at end of file\r\nBinary files a/i.png and b/i.png differ\n');
  expect(d[1]).toMatchObject({ kind: 'del', text: 'a' });       // no trailing \r
  expect(d[3].kind).toBe('note');
  expect(d[4].kind).toBe('note');
});
test('group_files_puts_partially_staged_in_both', () => {
  const g = groupFiles({ branch: 'main', upstream: null, ahead: 0, behind: 0, files: [
    { path: 'a', index: 'M', worktree: 'M', renamed_from: null },
    { path: 'n', index: '?', worktree: '?', renamed_from: null } ] });
  expect(g.staged.map(f => f.path)).toEqual(['a']);
  expect(g.changes.map(f => f.path)).toEqual(['a']);
  expect(g.untracked.map(f => f.path)).toEqual(['n']);
});
```

- [x] **Step 2: Run them and confirm they fail**

Run: `npm --prefix ui test -- src/features/changes/diff.test.ts`
Expected: FAIL, `Cannot find module './diff'`.

- [x] **Step 3: Implement `parseUnifiedDiff` and `groupFiles` in `diff.ts`**

- The hunk header regex is `/^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/`.
- Lines before the first hunk are `meta`.
- Lines starting with `\` and lines starting with `Binary files` are `note`.
- Strip one trailing `\r` from every line. Drop the empty last element produced by a final `\n`.

- [x] **Step 4: Run them and confirm they pass**

Run: `npm --prefix ui test -- src/features/changes/diff.test.ts`
Expected: 3 passed.

- [x] **Step 5: Write the failing component tests** (`ChangesView.test.tsx`, using `renderWithApi` with a FakeApi seeded with a partially staged `a.txt`, a modified `b.txt` and an untracked `n.txt`)

```tsx
test('partially_staged_file_listed_in_both_groups_with_matching_diff', async () => {
  const { api } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  const staged = await screen.findByRole('group', { name: /staged|đã stage/i });
  await userEvent.click(within(staged).getByText('a.txt'));
  expect(api.calls.at(-1)).toEqual({ name: 'gitDiff', args: [SID, 'a.txt', true] });
  const changes = screen.getByRole('group', { name: /^(changes|thay đổi)/i });
  await userEvent.click(within(changes).getByText('a.txt'));
  expect(api.calls.at(-1)).toEqual({ name: 'gitDiff', args: [SID, 'a.txt', false] });
});
test('discard_needs_two_clicks', async () => {
  const { api } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  const btn = await screen.findByRole('button', { name: /discard b\.txt|bỏ b\.txt/i });
  await userEvent.click(btn);
  expect(api.calls.some(c => c.name === 'gitDiscard')).toBe(false);
  await userEvent.click(btn);
  expect(api.calls.find(c => c.name === 'gitDiscard')?.args).toEqual([SID, ['b.txt']]);
});
test('commit_disabled_until_staged_and_message', async () => { /* clear staged via unstage → Commit disabled; with staged + empty text → disabled; type "msg" → enabled; click → gitCommit called with (SID, 'msg') and the textarea is empty */ });
test('copy_command_uses_powershell_quoting', async () => { /* type "it's"; click Copy; expect navigator.clipboard.writeText called with "git commit -m 'it''s'" (mock clipboard with vi.fn) */ });
test('refreshes_one_second_after_file_changed_event', async () => {
  vi.useFakeTimers();
  const { api } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  const before = api.calls.filter(c => c.name === 'gitStatus').length;
  api.emit('transcript-appended', { session_id: SID, item: { seq: 9, at: '', event: { type: 'file_changed', id: 'x', path: 'a.txt', kind: 'modify', diff: null } } });
  api.emit('transcript-appended', { session_id: 'other', item: { seq: 1, at: '', event: { type: 'file_changed', id: 'y', path: 'z', kind: 'add', diff: null } } });
  vi.advanceTimersByTime(999); expect(api.calls.filter(c => c.name === 'gitStatus').length).toBe(before);
  vi.advanceTimersByTime(1);   expect(api.calls.filter(c => c.name === 'gitStatus').length).toBe(before + 1);
});
test('diff_view_truncates_after_3000_lines', async () => { /* gitDiff returns '@@ -1,4000 +1,4000 @@\n' + 4000 '+x' lines → 3000 rows rendered + "Show all" button; click → 4000 rows */ });
test('shows_clean_state', async () => { /* empty status → text t('changes.clean') */ });
```

Each group is a `<section role="group" aria-label={t('changes.group.staged')}>` (and likewise for the other two), so the role queries above work.

- [x] **Step 6: Run them and confirm they fail**

Run: `npm --prefix ui test -- src/features/changes/ChangesView.test.tsx`
Expected: FAIL, `Cannot find module './ChangesView'`.

- [x] **Step 7: Implement `ChangesView`, `FileList`, `DiffView`, `CommitBox` and `changes.css`; mount the view in the chat tab body; add the i18n keys to both dictionaries**

Visual reference:
- The mockup's `changes(` markup: a file list on the left and a diff on the right.
- 12.5px monospace diff with green/red line backgrounds taken from the `--ok-soft` and `--bad-soft` tokens.
- The commit box is pinned at the bottom of the file list.

- [x] **Step 8: Run them and confirm they pass**

Run: `npm --prefix ui test -- src/features/changes`
Expected: every test passes.

- [x] **Step 9: Run all checks**

Run: `npm run check`
Expected: every step passes. The i18n key-parity test from M0-T06 stays green.

- [x] **Step 10: Commit**

```bash
git add ui/src/features/changes ui/src/i18n ui/src/features/chat
git commit -m "feat(M6-T03): Changes tab with file groups, diff viewer and commit box"
```
