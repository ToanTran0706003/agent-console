# M32 — Worktree safety before 0.3.0

> **Status:** written on 09/12/2026 from the CEO's decision of that day. It follows a backend audit of Termplex's
> worktrees and Git on `main` 91a3a92e and a read of the reference app's worktree code.
>
> **Release:** every task blocks 0.3.0. Each one stops a way to lose work that a user will meet.
>
> **Mock gate:** none. The two new parts of the delete dialog, the list of local-only files (T03) and the list of
> uncommitted changes (T05), follow the reference app's delete dialog, cited in their tasks, with M28's dialog look.

**Source:** the CEO's decision of 09/12/2026 on the worktree audit.

## Goal

After this plan, nothing Termplex does to a worktree loses work without telling the user first:

1. **A remote-only branch is never detached.** Picking `origin/x` in Create makes a local branch `x` that tracks
   `origin/x`, in a folder named after `x`. Commits made there are on a branch and survive delete. A delete never drops
   commits that are on no branch.
2. **Discard drops only what is not staged.** It gives a changed file back its staged version, from the index. It
   never deletes a file that is in the index, and whatever it removes goes to the Recycle Bin.
3. **Delete shows the local-only files.** Files Git ignores that exist only in this worktree (an edited `.env`, a
   local database) are listed in the delete dialog. Delete waits until the user ticks "Delete these files too", and the
   core refuses a delete that would lose them without that tick.
4. **A broken worktree can be deleted.** When the repo was moved or renamed, or the worktree's Git link is gone, Delete
   removes the session and leaves the folder on disk.
5. **A refused delete says why.** When the worktree has uncommitted changes, the dialog and the error name the files.

## The CEO decided (09/12/2026)

1. Three release blockers come from the worktree audit: the detached checkout of a remote-only branch, Discard
   deleting a staged-then-edited file, and delete silently removing ignored local files. Each blocks 0.3.0.
2. Two cheap majors go in the same milestone: a broken worktree that cannot be deleted, and the delete error that
   does not list the files. Only the listing: no "Discard all", no "Stage all", no forced delete.
3. Every other finding of the audit waits until after 0.3.0 ("Not in this milestone" below).
4. Delete needs an explicit tick for local-only files. The reference app only shows them and then deletes them with
   force; Termplex asks more here, on purpose.
5. An unedited linked copy (bytes equal to the main checkout's) is not listed. Deleting it loses nothing, and a tick on
   every delete would teach users to tick without reading (T03 rule 4).
6. T03 uses cleanup's 15 rebuildable folders, so cleanup and delete agree. Widening the list (the reference app's
   longer list and disposable files) comes after 0.3.0.
7. Bulk delete refuses each session that has local-only files and says "Delete this session on its own". One review
   dialog per session comes after 0.3.0.

## What the code is today (read on `main` 91a3a92e, 09/12/2026)

**Create on an existing branch.**
- `list_branches` returns local branches and every remote-tracking branch that has no local branch of the same name,
  so `origin/feature` is offered when there is no local `feature` (`crates/ac-core/src/git/worktree.rs:530-590`, the
  remote filter at `:563-573`). `repo_branches` passes that list to the window (`crates/ac-core/src/projects.rs:175`).
- The Smart tab takes an exact match of that list as a branch (`ui/src/features/create/smart.ts:8`). The Branch tab
  and Advanced send the typed text as the branch. S-CW-10 then defaults to "Existing branch" when the user named it
  (`ui/src/features/create/CreateWorktreeDialog.tsx:278-290`).
- The core decides "existing" with `list_branches(repo)?.contains(branch)` (`crates/ac-core/src/sessions/mod.rs:797-800`;
  the remote host path at `:770`) and then runs `git worktree add <path> <branch>` (`git/worktree.rs:247-261`). For
  `origin/feature` Git checks out the remote-tracking ref as a **detached HEAD**.
- The folder is named after the name, else after the branch as typed, else after the creature
  (`sessions/mod.rs:742-749`), so it lands in `.worktrees/<project>/origin/feature`.
- On delete the status is clean, `git worktree remove` runs (`sessions/mod.rs:1682`), and the commits made on the
  detached HEAD are no longer reachable. `git branch -d origin/feature` then fails with "not found", the delete reports
  `false` (`sessions/mod.rs:1683-1692`), and the window says "Branch kept: not fully merged" (`ui/src/i18n/en.ts:182`,
  `ui/src/features/sidebar/DeleteSessionDialog.tsx:44`) for a branch that does not exist.
- `branch_plan` (S-CW-10) offers `origin/feature-2` as the free new name (`sessions/mod.rs:1007-1049`).
- Tests: the existing-branch test uses a local branch only (`crates/ac-core/tests/worktree.rs:43-55`,
  `crates/ac-core/tests/sessions.rs:659-682`). Nothing creates from a remote-only branch.

**Discard.**
- A path in the index runs `git restore --worktree --source=HEAD -- <path>` (`crates/ac-core/src/git/diff.rs:150-155`;
  "in the index" is `ls-files --error-unmatch`, `diff.rs:20-27`). Git removes a path that is in the index but not in
  the source, so a file staged as new and then edited (status `AM`) is deleted from disk, not sent to the Recycle Bin,
  and its unstaged edits are lost. That contradicts the function's own comment, "never a permanent delete"
  (`diff.rs:136`).
- A partly staged file (`MM`) gets HEAD's content in the worktree while the index keeps the staged version. Its row
  then shows the reverse of the staged change. `crates/ac-core/tests/git_changes.rs:107-127` asserts that today.
- An untracked path goes to the Recycle Bin through `recycle` (`SHFileOperationW` with `FOF_ALLOWUNDO`,
  `diff.rs:193-249`), a link is only unlinked (`diff.rs:170-185`), and a trash failure keeps the file
  (`diff.rs` test `a_trash_failure_keeps_the_file`). Testing builds delete instead of recycling (`diff.rs:194-200`).
- Discard is offered on Changes and Untracked rows with a two-click confirm (`ui/src/features/changes/FileList.tsx:52-62`).

**Manual delete and ignored files.**
- The dirty check is `status(path)?.files.is_empty()` (`sessions/mod.rs:1676-1680`), from
  `git status --porcelain=v2 --branch -z --untracked-files=all` (`crates/ac-core/src/git/status.rs:74-91`). Ignored
  files are not in it.
- `git worktree remove` treats ignored files as clean and deletes them, and any leftover goes with `remove_dir_all`
  (`git/worktree.rs:318-330`).
- A linked **file** is a copy (`crates/ac-core/src/sessions/hooks/worktree.rs:201-203`), so an edited `.env` in a
  worktree exists only there. A linked **folder** is a junction (`hooks/worktree.rs:199-200`), unlinked before removal
  (`hooks/worktree.rs:283-332`, `git/worktree.rs:401`).
- The dialog shows only the path: "Delete the session “{title}” and its worktree {path}?"
  (`DeleteSessionDialog.tsx:54-62`, `ui/src/i18n/settings/look13.en.ts:7`). Its comment says "nothing is lost" when Git
  refuses (`DeleteSessionDialog.tsx:23-27`). The bulk dialog (`DeleteSessionDialog.tsx:85-142`) and the session menu
  with confirmations off (`ui/src/features/sidebar/SessionMenu.tsx:149-153`) call the same `sessionDelete`.

**How cleanup and remote delete protect ignored files today** (to reuse).
- Cleanup with "Any local files" (the default, `crates/ac-core/src/settings_blocks/cleanup.rs:6-12`) runs
  `IGNORED_STATUS` = `git status --ignored=matching --porcelain -z --untracked-files=normal`
  (`crates/ac-core/src/cleanup.rs:191-197`) and keeps the worktree for any `!!` entry outside the 15
  `REGENERABLE_DIRS` (`cleanup.rs:170-186`, `is_regenerable` at `:204-209`, `keeps_worktree` at `:352-362`, used at
  `:534-544`). A regenerable folder is also walked for a repository inside (`cleanup.rs:309-345`). Links are never
  walked (`is_link`, `cleanup.rs:268-279`). Cleanup removes through `delete_checked`, which re-checks under the same
  locks (`cleanup.rs:761-767`, `sessions/mod.rs:1615-1622`).
- Remote delete refuses when `git status --porcelain --untracked-files=all --ignored=matching` is not empty
  (`git/worktree.rs:13-26`).

**A broken worktree.** When the worktree folder exists, `status(path)?` runs and its error ends the delete
(`sessions/mod.rs:1676`). It fails when the repo folder was moved or renamed, when the worktree's admin entry under
`.git/worktrees` was pruned, and when the worktree's `.git` file was removed ("fatal: not a git repository"). The only
way out is removing the whole project. Only a folder that is gone is handled: its registration alone is removed
(`git/worktree.rs:293-312`, test `delete_succeeds_when_the_worktree_folder_is_gone` at `tests/sessions.rs:1538-1558`).

**A dirty worktree.** The refusal is `WorktreeDirty` with the text "git: Worktree has modified or untracked files"
(`sessions/mod.rs:1676-1680`), shown as "The worktree has uncommitted changes" (`ui/src/i18n/settings/st08.en.ts:146`).
No file is named.

**The reference app** (a read-only clone, read as data only).
- **Remote-only branch.** A local branch that is missing must be made from a remote-tracking ref ("Reuse branch requires
  a remote-tracking ref when the local branch is missing"); a new branch is made with `--no-track -b` and then
  `branch --set-upstream-to` the same-name remote branch (reference: `src/main/git/worktrees/creation/worktree-add.ts:243-270`,
  `:157-187`). An existing local branch is checked out as it is; otherwise the remote branch must be the base
  (reference: `src/main/runtime/workspaces/creation/runtime-local-worktree-create-explicit-reuse.ts:41-67`, the local check
  in `src/main/runtime/workspaces/creation/runtime-worktree-create-git.ts:44-100`). It never detaches.
- **Discard.** A path in the index is `git restore --worktree` from the index; an intent-to-add path loses its index
  entry and is then cleaned like an untracked one (reference: `src/main/git/source-control/mutations/discard-changes.ts:38-69`,
  `src/main/git/source-control/mutations/intent-to-add-discard.ts`). Untracked paths are deleted for good with
  `git clean -ffdx` (`discard-changes.ts:76-84`); Termplex's Recycle Bin is safer and stays.
- **Local-only files.** Ignored files that `git worktree remove` would delete, minus rebuild output, symlinks and files
  with a byte-identical copy in the main checkout; `.env` files first; at most 5,000 listed and 200 returned; a file
  over 4 MiB is not compared (reference: `src/main/git/worktrees/removal/worktree-at-risk-local-files.ts:16-31`,
  `:154-177`, `:208-241`, `:252-262`). The rebuild folders and disposable files are one list
  (reference: `src/main/git/worktrees/removal/regenerable-local-paths.ts:1-66`). The dialog says "{count} local-only
  files" (reference: `src/renderer/src/components/sidebar/workspace-actions/deletion/DeleteWorktreeLocalFilesHint.tsx:11-20`)
  and then deletes with force by default (reference:
  `src/renderer/src/components/sidebar/workspace-actions/deletion/DeleteWorktreeDialog.tsx:95`).
- **Broken worktree.** A moved worktree and a gone one are told apart, and a gone one loses only its own admin entry
  (reference: `src/main/ipc/worktrees/removal/registered-local-worktree-preflight.ts:66-80`,
  `src/main/git/worktrees/removal/missing-worktree-registration-removal.ts:105-214`).
- **Uncommitted changes.** The dialog shows "N uncommitted" and the files (reference:
  `src/renderer/src/components/sidebar/workspace-actions/deletion/DeleteWorktreeChangesSummary.tsx:130-140`,
  `DeleteWorktreeChangesFileList.tsx` in the same folder).

## Global constraints

- **AGENTS.md.** Every task follows it:
  - Test first: write the RED test, run it, and see it fail for the stated reason.
  - The core has no tauri, and `src-tauri` commands only convert arguments and call the core.
  - IPC types are defined once in Rust with `#[derive(TS)]`. `ui/src/bindings/` is generated (`export_bindings`) and
    never edited.
  - No `@tauri-apps/api` outside `ui/src/ipc/tauri.ts`. Every new or changed command gets its FakeApi in the same task.
- **Repositories.** Tests make their own repos in temp folders (`ac_core::testing::TestRepo`, `TempDir`) and their own
  remotes there (`git remote add origin <a folder in the same TempDir>`, then `git update-ref refs/remotes/origin/…`).
  Nothing touches a user's repository, and no test needs the network.
- **The Recycle Bin.** Tests never fill the real Recycle Bin: testing builds of `recycle` delete instead
  (`git/diff.rs:194-200`), and the discard rules are tested through `discard_with` with an injected trash.
- **Never delete what Git cannot see without saying so.** Every path that removes a worktree folder (manual delete,
  bulk delete, the menu with confirmations off, cleanup) either has the user's tick for the local-only files or is
  cleanup applying its own "Keep worktrees with" rule. A reviewer who finds another path stops the merge.
- **Paths.** `PathBuf`, never string-joined paths. Git's `/` paths are split and collected into a `PathBuf`, as
  `cleanup.rs` does. Folders are compared after `canonicalize`, case-insensitively on Windows.
- **Strings.**
  - Every string goes through `t()` in vi and en. Each task adds its own fragment `ui/src/i18n/settings/m32t0<n>.{en,vi}.ts`,
    which `ui/src/i18n/index.ts:8-9` picks up by itself. A counted text has a base key and a `.one` key in both
    languages (the pattern of `ui/src/i18n/settings/db01.en.ts:2-3`).
  - Words follow `docs/design/GLOSSARY.md`: tệp, nhánh, worktree, repo, commit, xoá. "Recycle Bin" is "Thùng rác".
    The app's name is `{app}`.
- **Error codes.** Each new `ErrorCode` gets `error.code.<snake>` in the task's fragment, an entry in `TITLES`
  (`ui/src/ipc/errorText.ts`) and a row in `ui/src/ipc/errorText.test.ts`.
- **Look and screens.** The dialog parts use M28's dialog look and tokens only. Each UI task is checked on fake data
  (`npm --prefix ui run dev`) at **1536×816 CSS px, DPR 1.25**, light and dark. The screenshots go in the PR.
- **Shared files.** `SPEC.md`, `TRACEABILITY.md`, `ROADMAP.md`, `ARCHITECTURE.md` and this plan are shared with M30 and
  M31. When a task changes a SPEC requirement, the new wording (Appendix A) lands in the same commit, with a test that
  cites the id, and `node scripts/traceability.mjs --check` passes. Merge `main` in before review.
- **No new dependency.** No new dependency is needed: nothing here goes beyond what `docs/architecture/ARCHITECTURE.md`
  §1 lists.
- **Names.** The reference app is never named in code, strings, docs or commits.

## Review focus

- **Create (T01).** No path, local or remote host, runs `git worktree add <path> <remote-tracking ref>`. The folder is
  never nested under a remote's name.
- **Discard (T02).** No path in the index is deleted. Every byte Discard removes from the worktree goes to the Recycle
  Bin first; a trash failure changes nothing.
- **Delete (T03).** Every caller of `delete_inner` is listed with its rule (Refuse, Shown, Cleanup). No window path
  sends a list the user did not see.
- **Broken (T04).** The broken path deletes nothing on disk and runs no `git worktree remove`, no prune, no archive
  script. "Broken" comes from Git's own answer, never from a guess.

## Order

| Task | Lane | Size | Depends | Release |
|---|---|---|---|---|
| T01 A remote-only branch becomes a local branch that tracks it | R+U | M | — | 0.3.0 |
| T02 Discard restores from the index; what it removes goes to the Recycle Bin | R | S | — | 0.3.0 |
| T03 Delete lists the local-only files and waits for a tick | R+U | M | T01 | 0.3.0 |
| T04 A broken worktree can be deleted; its folder stays | R+U | S | T03 | 0.3.0 |
| T05 A dirty worktree's delete names the files | R+U | S | T04 | 0.3.0 |

The tasks run in this order, one PR each. T01, T03, T04 and T05 change `delete_inner`, `model.rs` and the delete
dialog, so each waits for the one before it. T02 shares no code file with any other task of M32 or M30 (only SPEC and
TRACEABILITY, for another requirement) and may run at any time, in parallel.

**M30.** No M32 task changes a function that an M30 task changes, so no M32 task waits for an M30 task. Several share
a file with M30, always in another function or as added lines; each task's "Touches M30 files" line names them. Merge
`main` in before review.

---

## Tasks — release 0.3.0

### Task M32-T01 (R+U): A remote-only branch becomes a local branch that tracks it

**Why this task exists:** CEO decision 1. Picking `origin/x` in Create gives a detached HEAD in `.worktrees/<project>/origin/x`,
and the agent's commits there are dropped on delete. See "Create on an existing branch" above.

**Size:** M. **Risk:** a create on the wrong commit; a local branch that is not the user's. **Depends:** —.

**Files:**
- Core: `crates/ac-core/src/git/worktree.rs`, `crates/ac-core/src/sessions/mod.rs` (`create_inner`, `branch_plan`,
  `delete_inner`), `crates/ac-core/src/model.rs` (`BranchPlan`), `crates/ac-core/src/error.rs`.
- Tests: `crates/ac-core/tests/worktree.rs`, `crates/ac-core/tests/sessions.rs`, and the unit tests of
  `git/worktree.rs`.
- UI: generated `ui/src/bindings/`, `ui/src/features/create/CreateWorktreeDialog.tsx` and
  `CreateWorktreeDialog.branch.test.tsx`, `ui/src/ipc/fake.ts` (`sessionBranchPlan` and the create path),
  `ui/src/ipc/fake.sessions.test.ts`, `ui/src/ipc/errorText.ts`, `ui/src/ipc/errorText.test.ts`, and
  `ui/src/i18n/settings/m32t01.{en,vi}.ts`.
- Docs: SPEC (S-CW-10, and the first sentence added to S-SB-7), ARCHITECTURE (the `session_branch_plan` row at `:381`,
  rule 2 at `:489`). Also this plan and ROADMAP.

**Touches M30 files:** `git/worktree.rs` (M30-T02 makes `unlink_junctions` `pub(crate)`), `sessions/mod.rs` (M30-T03c
removes `set_account`, M30-T04a changes `bind_launch_account`), `model.rs` (M30-T04b adds `Settings.accounts`),
`error.rs`, `ui/src/ipc/fake.ts`, `ui/src/ipc/errorText.ts` and `errorText.test.ts` (added codes and methods in
M30-T01a…T05b). Different functions and added lines only: no order needed.

**Interfaces.**

```rust
// git/worktree.rs
/// What a branch name given to Create stands for (S-CW-10). Decided from refs, never from `repo_branches`' list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickedBranch {
    /// `refs/heads/<asked>` exists: `git worktree add <path> <asked>`, as today.
    Local,
    /// `<remote>/<name>` exists only as `refs/remotes/<remote>/<name>`, and `refs/heads/<name>` does not exist:
    /// `git worktree add --track -b <name> <path> refs/remotes/<remote>/<name>`. `commit` is the remote branch's.
    Track { local: String, remote_ref: String, commit: String },
    /// As Track, but `refs/heads/<name>` already exists at the remote branch's commit: `git worktree add <path> <name>`.
    LocalAtRemote { local: String },
    /// None of these: `git worktree add -b <asked> <path> <base>`, as today.
    New,
}

/// `<remote>` is the longest name `git remote` lists such that `asked` starts with `<remote>/`; `<name>` is the rest,
/// never empty and never `HEAD`. `refs/heads/<asked>` wins over a remote reading (a local branch literally named
/// `origin/x` stays Local). Refused with `GitError::BranchRefused { code: ErrorCode::LocalBranchDiffers, .. }` when
/// `refs/heads/<name>` exists at another commit than the remote branch.
pub fn pick_branch(repo: &Path, asked: &str) -> Result<PickedBranch, GitError>;
pub(crate) fn pick_branch_with_runner(runner: &super::Runner, repo: &Path, asked: &str)
    -> Result<PickedBranch, GitError>;

/// `git worktree add --track -b <local> <path> <remote_ref>`: a local branch that tracks the remote one, never a
/// detached HEAD. "a branch named '<local>' already exists" maps to BranchExists, as in `add_worktree`.
pub fn add_tracking_worktree(repo: &Path, path: &Path, local: &str, remote_ref: &str) -> Result<(), GitError>;

/// `git rev-parse --verify --quiet refs/heads/<branch>`: exit 1 is `false`, not an error.
pub fn local_branch_exists(repo: &Path, branch: &str) -> Result<bool, GitError>;

// Runner::add_worktree_with gets `track: bool` after `new_branch`. With it the arguments are
// `worktree add --track -b <branch> <path> <base>`, `base` being `refs/remotes/<remote>/<name>`.

// error.rs
ErrorCode::LocalBranchDiffers          // detail: "local branch <name> is not at <remote>/<name>"
ErrorCode::WorktreeCommitsOnNoBranch   // detail: "<n> commits on no branch"

// model.rs: BranchPlan gets one field
/// For a remote-only branch (`origin/x`): the local branch Create works on (`x`). None for a local or a new branch.
pub local_branch: Option<String>,
```

**Rules.**
- **Local create** (`sessions/mod.rs:797-813`). With `input.branch`, `pick_branch` replaces `list_branches(..)?.contains(..)`:
  - Local: `add_worktree(repo, path, branch, commit, false)`, as today.
  - Track: `add_tracking_worktree(repo, path, local, remote_ref)`. `LocalUndo.new_branch` is `Some((local, commit))`, so
    a failed insert removes the new local branch only while it is still at that commit (`delete_branch_if_at`).
  - LocalAtRemote: `add_worktree(repo, path, local, commit, false)`.
  - New: as today.
  - `Worktree.branch` is the local name for Track and LocalAtRemote. `base_ref` and `base_commit` stay the project's
    base, as for Local today.
- **The folder** (`sessions/mod.rs:742-749`): the name, else the pick's local name (Track, LocalAtRemote), else the
  branch as given, else the creature. The slug is computed today before the local and remote paths split, so the pick
  moves up to run before it (with the project's runner for a remote host). A local name with `/` keeps its nested
  folder, as a local branch does today (`create_with_a_name_and_a_branch_puts_the_worktree_in_the_names_folder`,
  `tests/sessions.rs:936-963`).
- **Remote host create** (`sessions/mod.rs:762-790`): `pick_branch_with_runner` replaces `branches.contains(&branch)`.
  Track calls `add_worktree_with(repo, slug, local, remote_ref, true, true)`; LocalAtRemote checks out `local`.
  `Worktree.branch` is the local name. The folder stays `ac-wt-<id>`.
- **`branch_plan`** (`sessions/mod.rs:1007-1049`) picks first:
  - Track and LocalAtRemote: `branch` as asked, `exists: true`, `local_branch: Some(local)`, `checked_out_at` of the
    local branch, and `free_name` the first of `<local>-2`, `<local>-3`… with neither `refs/heads/<n>` nor any
    `refs/remotes/*/<n>`.
  - Local and New: as today, `local_branch: None`.
  - `LocalBranchDiffers` comes back as the error. The dialog then gives no advice and Create shows the message inline,
    as for any create error.
- **Delete** (`delete_inner`, local path, after the dirty check). When the status says `# branch.head (detached)`,
  `git rev-list --count HEAD --not --branches --remotes --tags` runs in the worktree. More than 0 refuses with
  `WorktreeCommitsOnNoBranch`: this also covers sessions made before this task and an agent that ran
  `git switch --detach`. Cleanup reaches the same check through `delete_checked`; it already keeps such a worktree as
  unpushed.
- **The kept-branch message.** When `delete_branch` is asked and `local_branch_exists` is false, `delete_inner` skips
  `git branch -d` and reports `true`: no local branch is left to keep. `delete_branch` itself is unchanged
  (`tests/worktree.rs:139` still expects an error for a missing branch).
- **The window.** `smart.ts` is unchanged: the core reads the name, so the Smart tab, the Branch tab, Advanced and the
  IPC are all covered. Under "Existing branch", when `taken.local_branch` is set, the help text is
  `m32t01.tracks` instead of `create.branchExistingHelp`.

**Strings** (`m32t01.{en,vi}.ts`):
- `m32t01.tracks`: "Works on the local branch {local}, which tracks {branch}." / "Làm việc trên nhánh cục bộ {local},
  nhánh này theo dõi {branch}."
- `error.code.local_branch_differs`: "A local branch with this name already exists at another commit than the remote
  branch" / "Đã có nhánh cục bộ cùng tên nhưng ở commit khác với nhánh trên remote".
- `error.code.worktree_commits_on_no_branch`: "The worktree has commits that are on no branch. Create a branch for them
  in a terminal (git switch -c <name>) before you delete it" / "Worktree có commit không thuộc nhánh nào. Hãy tạo nhánh
  cho chúng trong terminal (git switch -c <tên>) trước khi xoá".

- [x] **Failing tests:**
  - `pick_branch_tells_local_remote_and_new_apart` (`crates/ac-core/tests/worktree.rs`, cites S-CW-10).
    - Setup: a TestRepo with `git remote add origin <TempDir>/remote.git`, `refs/remotes/origin/feature` and
      `refs/remotes/origin/feat/deep` at `main`'s commit (`git update-ref`), and a local branch `only-local`.
    - Expected: `only-local` → `Local`; `origin/feature` → `Track { local: "feature", remote_ref:
      "refs/remotes/origin/feature", commit: <main> }`; `origin/feat/deep` → `Track` with `local: "feat/deep"`;
      `brand-new` → `New`. After `git branch feature main`: `origin/feature` → `LocalAtRemote { local: "feature" }`.
      After a commit on `feature`: the code is `LocalBranchDiffers`.
    - RED: there is no `pick_branch`.
  - `create_on_a_remote_only_branch_makes_a_local_branch_that_tracks_it` (`tests/sessions.rs`, cites S-CW-10).
    - Setup: the same remote fixture; `create` with `branch: Some("origin/feature")`.
    - Expected: `worktree.branch == "feature"`; `git rev-parse --abbrev-ref HEAD` in the worktree is `feature`, not
      `HEAD`; `git rev-parse --abbrev-ref feature@{upstream}` is `origin/feature`; the folder's name is `feature` and its
      parent's name is `repo` (no `origin` folder).
    - RED: today HEAD is detached and the folder is `…/origin/feature`.
  - `commits_on_a_remote_pick_survive_delete` (`tests/sessions.rs`, cites S-CW-10). After the create above, a commit in
    the worktree, then `delete(id, true)`. Expected: `Ok(false)` (not merged into its upstream), and
    `git rev-parse feature` in the repo is that commit. RED: today the commit is on no branch after the delete.
  - `branch_plan_of_a_remote_only_branch_names_its_local_branch` (`tests/sessions.rs`, cites S-CW-10). Expected:
    `exists: true`, `local_branch: Some("feature")`, `checked_out_at: None`, `free_name: "feature-2"`. RED: there is no
    field, and the free name is `origin/feature-2`.
  - `delete_refuses_commits_that_are_on_no_branch` (`tests/sessions.rs`, cites S-SB-7). In a new session's worktree:
    `git switch --detach`, then a commit. Expected: `delete(id, false)` answers `WorktreeCommitsOnNoBranch`, and the
    folder and the session are still there. After `git switch -c keep-it`, the delete succeeds. RED: today the delete
    succeeds and the commit is lost.
  - `a_branch_that_is_not_local_is_never_reported_as_kept` (`tests/sessions.rs`, cites S-SB-7).
    - Setup: a session whose `worktrees.branch` row is set to `origin/feature` with `core.db` (a row written before this
      task), its worktree at `git switch --detach origin/feature`, nothing committed.
    - Expected: `delete(id, true)` is `Ok(true)`.
    - RED: today `git branch -d origin/feature` fails and the result is `false`.
  - `remote_add_tracks_a_remote_only_branch` (`git/worktree.rs` unit, with the capture helpers of
    `remote_worktree_under_work_root_only`, `git/worktree.rs:858-904`). `add_worktree_with("/srv//repos/./project/",
    "session-17", "feature", "refs/remotes/origin/feature", true, true, ..)`. Expected: one call whose arguments are
    the add script followed by `worktree add --track -b feature /srv/work/session-17 refs/remotes/origin/feature`.
    RED: there is no `track` parameter. `remote_worktree_under_work_root_only` passes `track: false` and keeps its
    expectations.
  - UI: `a remote-only branch says it works on a local branch that tracks it` (`CreateWorktreeDialog.branch.test.tsx`,
    cites S-CW-10). The fake's branches hold `origin/feature` and no `feature`. Expected: the Existing option reads
    "Works on the local branch feature, which tracks origin/feature.", and Create sends `branch: "origin/feature"`.
    RED: no such text.
  - Fake: `create: a remote-only branch works on a local branch of the same name` (`ui/src/ipc/fake.sessions.test.ts`).
    The fake mirrors the rule: a fake branch `origin/<name>` with no `<name>` gives the plan `local_branch: <name>`, and
    the create makes `worktree.branch = <name>`.
- [x] **Step:** see each test fail for its reason, then implement. Run `export_bindings`.
- [x] **Step:** in the same commit, the SPEC wording (Appendix A: S-CW-10, S-SB-7 part 1) and the ARCHITECTURE row and
  rule. Run `node scripts/traceability.mjs --check`.
- [x] **Step:** screenshot of the Create dialog with `origin/feature` picked, light and dark, at 1536×816.
- [x] **Verify:**
  - `cargo test -p ac-core --all-features --test worktree`, `cargo test -p ac-core --all-features --test sessions`, and
    `cargo test -p ac-core --all-features remote_add_tracks_a_remote_only_branch`.
  - `export_bindings`, `npm --prefix ui test -- src/features/create/CreateWorktreeDialog.branch.test.tsx
    src/ipc/fake.sessions.test.ts src/ipc/errorText.test.ts`, and `npm --prefix ui run typecheck`.
  - The full check in CI.

### Task M32-T02 (R): Discard restores from the index; what it removes goes to the Recycle Bin

**Why this task exists:** CEO decision 1. Discard on a Changes row restores from HEAD (`git/diff.rs:150-155`): a file
staged as new and then edited is deleted from disk, not sent to the Recycle Bin, and a partly staged file shows the
reverse of its staged change afterwards.

**Size:** S. **Risk:** a discard that now refuses where it used to work (a path the Recycle Bin cannot take).
**Depends:** —. May run in parallel with every other task.

**Files:**
- Core: `crates/ac-core/src/git/diff.rs` (`discard`, `discard_with`, a private `is_intent_to_add`).
- Tests: the unit tests of `git/diff.rs`, and `crates/ac-core/tests/git_changes.rs`.
- Docs: SPEC (S-CG-1, Appendix A), and `docs/product/TRACEABILITY.md` (regenerated). Also this plan and ROADMAP.

**Touches M30 files:** none (SPEC and TRACEABILITY are shared documents; S-CG-1 is not an M30 requirement).

**Interfaces.** The signatures do not change.

```rust
// git/diff.rs
/// S-CG-1: drops only what is not staged. A path in the index gets its staged version back (`git restore --worktree`,
/// never from HEAD), so a file in the index is never deleted. An intent-to-add path (`git add -N`) leaves the index.
/// Whatever the worktree held at the path goes to the Recycle Bin first (a link is only unlinked). An untracked path
/// goes to the Recycle Bin, as before.
pub fn discard(worktree: &Path, paths: &[String]) -> Result<(), GitError>;           // still discard_with(.., &recycle)
pub(crate) fn discard_with(worktree: &Path, paths: &[String], trash: &dyn Fn(&Path) -> std::io::Result<()>)
    -> Result<(), GitError>;
/// The path's entry in `git status --porcelain=v2 -z --untracked-files=no -- <path>` has XY `.A`: an intent-to-add entry.
fn is_intent_to_add(worktree: &Path, path: &str) -> Result<bool, GitError>;
```

**Rules**, per path, after every path passed `ensure_inside` (as today, all before any change):
1. **The parent check** of the untracked branch (`diff.rs:162-168`: the parent, canonical, is inside the canonical
   worktree) now runs for every path.
2. **Not in the index:** as today (a link is unlinked, anything else goes to the trash).
3. **Intent-to-add:** what the worktree holds goes to the trash (a link is unlinked), then
   `git rm --cached --quiet -- <path>` removes the entry.
4. **In the index:**
   - What the worktree holds at the path goes first: a link is unlinked, a file or a folder goes to the trash, and a
     missing path (status ` D`) has nothing to move.
   - Then `git restore --worktree -- <path>`, with no `--source`, so from the index.
   - A trash failure stops before Git runs: the file and the index are unchanged, and the error names the path and says
     why, as `<path>: <reason>`. The reason is the existing message, for example "the path is too long for the Recycle
     Bin (260 characters); nothing was deleted" (`diff.rs:266-270`). Today that text leaves the path out
     (`GitError::Failed` shows only its text, `git/mod.rs:229-230`), so the `failed` closure of `discard_with`
     (`diff.rs:157-160`) puts the path in front, for untracked paths too.
   - A restore failure after the trash returns Git's error, which then adds "the worktree copy is in the Recycle Bin".
- Never `--source=HEAD`, never `--staged`. The index changes only in rule 3.
- `discard` keeps using the existing `recycle` helper (`diff.rs:193`). No new Recycle Bin code.

- [x] **Failing tests** (unit tests in `git/diff.rs`, on `crate::testing::TestRepo`; a "moving trash" records
  `(path, bytes)` and then deletes the path, the way the Recycle Bin moves it away; all cite S-CG-1):
  - `discard_of_a_staged_new_file_keeps_the_staged_version` (AM). `new.ts` written "v1", `git add`, then written "v2".
    Expected: `new.ts` reads "v1", the trash got `("new.ts", "v2")`, and the status of `new.ts` is `A.`. RED: today the
    file is gone from disk and the trash got nothing.
  - `discard_of_a_partly_staged_file_keeps_the_staged_part` (MM). Committed "head", staged "index", then written
    "worktree". Expected: the file reads "index", `diff_file(.., false)` is empty, `diff_file(.., true)` still has
    `+index`, and the trash got "worktree". RED: today the file reads "head" and the unstaged diff is `-index`.
  - `discard_of_a_modified_file_sends_the_edit_to_the_recycle_bin` (M). Expected: the file reads "head" and the trash
    got "edit". RED: today the trash got nothing.
  - `discard_of_a_deleted_file_brings_it_back` (` D`). Expected: the file reads "head" and the trash got nothing. Not RED;
    it keeps rule 4's missing path from calling the trash.
  - `discard_of_an_intent_to_add_file_recycles_it_and_drops_the_entry`. `git add -N`. Expected: the file is gone, the
    trash got its bytes, and `git ls-files -- <path>` is empty. RED: today `restore --source=HEAD` deletes it without
    the trash.
  - `a_trash_failure_on_a_tracked_file_changes_nothing`. The trash fails with "the Recycle Bin refused". Expected: an
    error whose text starts with `a.txt: ` and holds "the Recycle Bin refused", the file still reads "edit", and
    `git diff --cached` is unchanged. RED: today tracked paths never call the trash, so the call succeeds.
  - Updated: `discard_sends_untracked_paths_to_the_trash_and_restores_tracked_ones` (`diff.rs:311`) now expects the trash
    to get `[a.txt, junk.txt, dir]`. RED: `a.txt` is missing today.
  - Updated: `crates/ac-core/tests/git_changes.rs:107-127` becomes
    `discard_removes_untracked_directory_and_restores_the_index_not_head`: `a.txt` reads "index", and the staged diff
    still has `+index`. RED: today it reads "head".
- [x] **Step:** see each fail for its reason, then implement. In the same commit, the S-CG-1 wording (Appendix A).
- [x] **Verify:** `cargo test -p ac-core --all-features discard`, `cargo test -p ac-core --all-features --test git_changes`,
  `node scripts/traceability.mjs --check`, and the full check in CI.

> Done: two details beyond the rules above, each with a test that cites S-CG-1. Rule 1 checks the nearest folder that
> exists, so a deleted file whose folder is gone too still comes back (`discard_of_a_file_in_a_deleted_folder_brings_it_back`).
> When that nearest one is a file, Discard refuses and changes nothing, since Git would delete that file to make room for
> the folder (`discard_refuses_when_a_file_stands_where_the_folder_was`). The restore failure after the trash has its own
> test (`a_restore_failure_after_the_trash_says_the_copy_is_in_the_recycle_bin`).
> CEO review: Discard on a submodule entry (a gitlink at the path or under it) refuses before any change, since its whole
> checkout would go to the Recycle Bin (`discard_refuses_a_submodule_and_changes_nothing`).

### Task M32-T03 (R+U): Delete lists the local-only files and waits for a tick

**Why this task exists:** CEO decision 1. Manual delete removes git-ignored files that exist only in the worktree (an
edited `.env`, `.env.local`, a local database) without a word. Cleanup and remote delete already protect them. See
"Manual delete and ignored files" above.

**Size:** M. **Risk:** a delete path that skips the check; a list so noisy that users tick without reading.
**Depends:** T01.

**Files:**
- Core: the new `crates/ac-core/src/git/local_files.rs`, `crates/ac-core/src/git/mod.rs` (the module line),
  `crates/ac-core/src/cleanup.rs` (moves four items out, no behaviour change), `crates/ac-core/src/sessions/mod.rs`
  (`delete_inner`, `delete`, `delete_checked`, and the new `delete_preview`, `delete_with_local_files`),
  `crates/ac-core/src/model.rs` (`LocalOnlyFiles`, `DeletePreview`), `crates/ac-core/src/error.rs`.
- Tests: the unit tests of `git/local_files.rs`, and `crates/ac-core/tests/sessions.rs` (new tests, and
  `g2_linked_paths_and_archive_before_remove` at `:2015`).
- Tauri: `src-tauri/src/commands/sessions.rs` (`session_delete`, the new `session_delete_preview`) and
  `src-tauri/src/main.rs`.
- UI: generated `ui/src/bindings/`, `ui/src/ipc/{api,fake,tauri}.ts`, `ui/src/ipc/fake.sessions.test.ts`,
  `ui/src/ipc/errorText.ts`, `ui/src/ipc/errorText.test.ts`, `ui/src/features/sidebar/DeleteSessionDialog.tsx`, the new
  `ui/src/features/sidebar/DeleteSessionDialog.localfiles.test.tsx`, `ui/src/features/sidebar/SessionMenu.tsx`,
  `ui/src/features/sidebar/SessionMenu.general.test.tsx`, `ui/src/features/sidebar/sidebar.css` (one class), and
  `ui/src/i18n/settings/m32t03.{en,vi}.ts`.
- Docs: SPEC (S-SB-7 part 2), ARCHITECTURE (the `session_delete` rows at `:398` and `:534`, a new
  `session_delete_preview` row, rule 2 at `:489`). Also this plan and ROADMAP.

**Touches M30 files:** `sessions/mod.rs`, `model.rs`, `error.rs` (as in T01), `src-tauri/src/commands/sessions.rs`
(M30-T04c adds `session_restart_on_choice`), `src-tauri/src/main.rs` (M30-T01a, T03c, T04b, T04c, T05a, T05b change
registrations), `ui/src/ipc/{api,fake,tauri}.ts` (other methods in M30-T01a…T05b), `errorText.ts`,
`errorText.test.ts`. Different functions and added lines only: no order needed.

**Interfaces.**

```rust
// git/local_files.rs (moved from cleanup.rs unchanged, then used by both)
pub(crate) const REGENERABLE_DIRS: [&str; 15];        // cleanup.rs:170-186
pub(crate) const IGNORED_STATUS: [&str; 5];           // cleanup.rs:191-197
pub(crate) fn is_regenerable(path: &str) -> bool;     // cleanup.rs:204-209
pub(crate) fn is_link(meta: &std::fs::Metadata) -> bool; // cleanup.rs:268-279

/// The limits of one look. Production uses LIMITS; a test passes small ones.
pub(crate) struct Limits { pub entries: usize, pub listed: usize, pub file_bytes: u64, pub total_bytes: u64 }
pub(crate) const LIMITS: Limits = Limits { entries: 5_000, listed: 50, file_bytes: 4 << 20, total_bytes: 64 << 20 };

/// The local-only files of `worktree`, compared with the main checkout `main`. See Rules.
pub fn local_only_files(worktree: &Path, main: &Path) -> Result<LocalOnlyFiles, GitError>;
pub(crate) fn local_only_files_with(worktree: &Path, main: &Path, limits: &Limits) -> Result<LocalOnlyFiles, GitError>;

// model.rs
/// Files Git ignores that deleting the worktree would lose (S-SB-7).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LocalOnlyFiles {
    /// Relative to the worktree, `/`-separated; a folder ends in `/`. Names that start with `.env` first, then fewer
    /// `/`, then byte order. At most 50.
    pub paths: Vec<String>,
    /// How many were found (more than `paths.len()` when the list was cut).
    pub total: u32,
    /// False when Git listed more than 5,000 ignored entries and the rest was not looked at.
    pub complete: bool,
}
/// What the delete dialog shows before the user confirms. T04 and T05 add fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DeletePreview { pub local_files: LocalOnlyFiles }

// sessions/mod.rs
impl SessionService {
    /// Empty for a folder project, a worktree another session uses, a remote worktree (its delete refuses any ignored
    /// entry by itself, git/worktree.rs:13-26) and a worktree folder that is gone.
    pub fn delete_preview(&self, id: &str) -> Result<DeletePreview>;
    /// Unchanged signature. Refuses with WorktreeHasLocalFiles when the worktree has local-only files.
    pub fn delete(&self, id: &str, delete_branch: bool) -> Result<bool>;
    /// The user saw `shown` and ticked "Delete these files too". The list is read again after the agent stops, and the
    /// delete goes on only when it is empty or equal to `shown`; otherwise WorktreeHasLocalFiles.
    pub fn delete_with_local_files(&self, id: &str, delete_branch: bool, shown: &LocalOnlyFiles) -> Result<bool>;
}
// delete_inner gets a private `LocalFilesRule<'a> { Refuse, Shown(&'a LocalOnlyFiles), Cleanup }`:
// delete → Refuse, delete_with_local_files → Shown, delete_checked (cleanup) → Cleanup.

// error.rs: detail "worktree has local-only files that are not in git"
ErrorCode::WorktreeHasLocalFiles

// src-tauri: session_delete(id, delete_branch, local_files: Option<LocalOnlyFiles>) -> bool
//            session_delete_preview(id) -> DeletePreview   (both through `blocking`, as session_branch_plan)
```

```ts
// api.ts
sessionDelete(id: string, deleteBranch: boolean, localFiles?: LocalOnlyFiles): Promise<boolean>;
sessionDeletePreview(id: string): Promise<DeletePreview>;
// fake.ts, for tests: the preview a session answers (default: empty)
setDeletePreview(sessionId: string, preview: DeletePreview): void;
```

**Rules.**
- **`local_only_files`:**
  1. `IGNORED_STATUS` runs in the worktree. Its `!! ` entries are read up to `entries`; one more makes `complete` false.
  2. An entry that `is_regenerable` (it is, or lies inside, one of the 15 folders cleanup treats as rebuildable:
     `node_modules`, `target`, `dist`, `build`, `out`, `.next`, `.nuxt`, `.turbo`, `.cache`, `.venv`, `venv`,
     `__pycache__`, `.pytest_cache`, `.gradle`, `coverage`) is skipped. Unlike cleanup, it is not walked for a
     repository inside: the user is present, and a big `node_modules` would otherwise be listed every time.
  3. An entry that is a link (`is_link` on `symlink_metadata`: a junction of a linked folder, any junction or symlink)
     is skipped. Removal only unlinks it.
  4. A file entry is skipped when `main` has a regular file (not a link) at the same relative path with the same length
     and the same bytes. Only files up to `file_bytes` are compared, and at most `total_bytes` in one look; a file past
     either limit counts. A folder entry (`data/`) is one row and is never compared. So a linked file, which is a copy,
     is listed once it differs from the main checkout's file, like any other ignored file.
  5. Ordered as `LocalOnlyFiles` says; `paths` keeps the first `listed`.
  - The result depends only on the files, never on time, so the same files give an equal value twice (the delete
    compares them).
- **`delete_inner`**, local path, inside `stop_then`, after the dirty check and T01's check, before `before_remove`:
  - Refuse: a non-empty fresh list refuses.
  - Shown: a non-empty fresh list that is not equal to `shown` refuses.
  - Cleanup: no check here. Cleanup's own "Keep worktrees with" rule already decided, re-checked in its closure
    (`cleanup.rs:761-767`).
  - The refusal is `WorktreeHasLocalFiles`. Nothing has been touched at that point.
- **The delete dialog** (single, `DeleteSessionDialog`), when the worktree goes (not `stays`):
  - On open it asks `sessionDeletePreview`. While it waits: `m32t03.checking`, and Delete is disabled.
  - A non-empty list: under the description, `m32t03.title` with the count, then the paths in one bordered, scrolling
    block in the mono font (new class `.session-delete-files` in `sidebar.css`, tokens only, at most 160 px high), then
    `m32t03.more` when `total` > shown, or `m32t03.moreUnknown` when not `complete`, then the box `m32t03.confirm`.
    Delete is disabled until the box is ticked.
  - Delete with a list sends `sessionDelete(id, wantBranch, preview.local_files)`; without one, no third argument.
  - On `worktree_has_local_files`: the preview is asked again, the box is unticked, and `m32t03.changed` shows above
    the list. No flash.
  - A failed preview: `m32t03.checkFailed` with the error's title, and Delete is enabled (the core still checks).
- **Bulk delete** (`BulkDeleteSessionDialog`): unchanged code. A session with local-only files fails with
  `worktree_has_local_files`, and the existing failure flash names its title.
- **The session menu with confirmations off** (`SessionMenu.tsx:149-153`): on `worktree_has_local_files` it opens the
  delete dialog (`setDialog("delete")`) instead of flashing.
- **The fake:** `sessionDelete` refuses with `[worktree_has_local_files] …` when the session's preview has
  `local_files.total > 0` and `localFiles` is not deep-equal to it.

**Strings** (`m32t03.{en,vi}.ts`):
- `m32t03.checking`: "Checking for local-only files…" / "Đang kiểm tra tệp chỉ có trong worktree…"
- `m32t03.title` / `.one`: "{count} local-only files are not in Git. Deleting the worktree deletes them too:" /
  "{count} local-only file is not in Git. Deleting the worktree deletes it too:"; vi (both keys): "{count} tệp chỉ có
  trong worktree này, không nằm trong Git. Xoá worktree sẽ xoá luôn các tệp này:"
- `m32t03.more`: "and {count} more" / "và {count} tệp khác"
- `m32t03.moreUnknown`: "and maybe more: only the first {count} were checked" / "và có thể còn nữa: mới kiểm {count}
  mục đầu tiên"
- `m32t03.confirm`: "Delete these files too" / "Xoá luôn các tệp này"
- `m32t03.changed`: "The local-only files changed. Check the list again." / "Danh sách tệp chỉ có trong worktree đã
  thay đổi. Hãy xem lại."
- `m32t03.checkFailed`: "Couldn't check for local-only files: {error}" / "Không kiểm tra được tệp chỉ có trong
  worktree: {error}"
- `error.code.worktree_has_local_files`: "The worktree has local-only files. Delete this session on its own to review
  them" / "Worktree có tệp không nằm trong Git. Hãy xoá riêng phiên này để xem các tệp đó"

- [x] **Failing tests:**
  - `delete_lists_local_only_files_and_refuses_without_the_tick` (`tests/sessions.rs`, cites S-SB-7).
    - Setup: the repo commits `.gitignore` = `.env*`, `*.db`, `node_modules/`, `target/`; the main checkout's `.env` is
      "A"; the project's `linked_paths` is `[".env"]` (`g2_workflow`). After create: the worktree's `.env` is written
      "B", and `local.db`, `node_modules/x/index.js` and `target/debug/a` are written.
    - Expected: `delete_preview(id).local_files == LocalOnlyFiles { paths: [".env", "local.db"], total: 2, complete:
      true }`; `delete(id, false)` answers `WorktreeHasLocalFiles`; the session, `.env` and `local.db` are still there.
    - RED: there is no `delete_preview`, and today the delete removes both files.
  - `a_confirmed_delete_removes_them_and_a_changed_list_is_refused` (`tests/sessions.rs`, cites S-SB-7). From the
    setup above: `shown` = the preview; `other.db` is written; `delete_with_local_files(id, false, &shown)` answers
    `WorktreeHasLocalFiles` and nothing is removed; with a fresh preview it succeeds and the folder is gone. RED: there
    is no `delete_with_local_files`.
  - `an_unedited_linked_copy_and_rebuild_output_are_not_listed` (`tests/sessions.rs`, cites S-SB-7). `.env` left as
    "A", with `node_modules/` and `target/` present. Expected: an empty list, and `delete(id, false)` succeeds. RED: does
    not compile (no `delete_preview`); afterwards it guards against over-listing.
  - `a_linked_folder_is_never_listed` (`tests/sessions.rs`, `#[cfg(windows)]`, cites S-SB-7). An ignored linked folder
    `shared` (a junction). Expected: an empty list. RED: as above.
  - `cleanup_keeping_only_uncommitted_still_removes_ignored_files` (`tests/sessions.rs`, cites S-SE-13). With
    `keep_when: uncommitted`, a worktree holding an edited ignored `.env` is removed by `cleanup::run`. Not RED; it
    proves cleanup takes the Cleanup rule.
  - Unit tests in `git/local_files.rs` (with small `Limits`): `env_files_come_first_and_the_list_is_cut` (60 ignored
    files and `config/.env.production` → that path first, `paths.len() == listed`, `total == 61`);
    `a_file_past_the_compare_limit_is_listed` (an identical file bigger than `file_bytes`);
    `entries_past_the_limit_make_the_list_incomplete`. RED: there is no module.
  - Updated: `g2_linked_paths_and_archive_before_remove` (`tests/sessions.rs:2015`). Its first delete goes through
    `delete_with_local_files` with the preview, because its `.env` copy ("original") differs from the main checkout's
    ("new"). Its second delete stays `delete`, since that copy equals the main one. The flip is this task's purpose.
  - UI (`DeleteSessionDialog.localfiles.test.tsx`, cites S-SB-7):
    - `lists_local_only_files_and_waits_for_the_tick`. The fake preview holds `.env` and `local.db`. Expected: both
      paths show, Delete is disabled, and after ticking "Delete these files too" Delete calls `sessionDelete(id, false,
      <that list>)` (fake log). RED: no list; Delete is enabled at once.
    - `a_changed_list_reloads_unticks_and_does_not_flash`.
    - `bulk_delete_keeps_a_session_with_local_files_and_says_why`.
  - UI: `delete_without_confirmation_opens_the_dialog_for_local_only_files` (`SessionMenu.general.test.tsx`). RED:
    today it flashes.
  - Fake: `delete: local-only files are refused until the same list is confirmed` (`ui/src/ipc/fake.sessions.test.ts`).
- [x] **Step:** see each fail for its reason, then implement. Move the four items out of `cleanup.rs` first and run the
  cleanup tests unchanged (41 in `cleanup.rs` and `ui/src/features/settings/panes/cleanup/cleanup.test.tsx`). Run
  `export_bindings`.
- [x] **Step:** in the same commit, the SPEC wording (Appendix A: S-SB-7 part 2) and the ARCHITECTURE rows and rule.
  Run `node scripts/traceability.mjs --check`.
- [x] **Step:** screenshots of the dialog with 2 files and with 60 files, light and dark, at 1536×816.
- [x] **Verify:**
  - `cargo test -p ac-core --all-features local_files`, `cargo test -p ac-core --all-features --test sessions`, and
    `cargo test -p ac-core --all-features cleanup`.
  - `export_bindings`, `npm --prefix ui test -- src/features/sidebar src/ipc/fake.sessions.test.ts
    src/ipc/errorText.test.ts`, and `npm --prefix ui run typecheck`.
  - The full check in CI.

### Task M32-T04 (R+U): A broken worktree can be deleted; its folder stays

**Why this task exists:** CEO decision 2. When the repo was moved or renamed, the worktree's admin entry was pruned, or
its `.git` file was removed, `git status` fails and the session cannot be deleted. The only way out is removing the
whole project. See "A broken worktree" above.

**Size:** S. **Risk:** a healthy worktree taken for a broken one (its session would go, its folder stays).
**Depends:** T03.

**Files:**
- Core: `crates/ac-core/src/git/worktree.rs` (`is_broken`), `crates/ac-core/src/sessions/mod.rs` (`delete_inner`,
  `delete_preview`), `crates/ac-core/src/model.rs` (`DeletePreview.broken`).
- Tests: the unit tests of `git/worktree.rs`, and `crates/ac-core/tests/sessions.rs`.
- UI: generated `ui/src/bindings/`, `ui/src/ipc/fake.ts`, `ui/src/features/sidebar/DeleteSessionDialog.tsx`, the new
  `ui/src/features/sidebar/DeleteSessionDialog.broken.test.tsx`, and `ui/src/i18n/settings/m32t04.{en,vi}.ts`.
- Docs: SPEC (S-SB-7 part 3), ARCHITECTURE (the `session_delete_preview` row, rule 2). Also this plan and ROADMAP.

**Touches M30 files:** `git/worktree.rs` (M30-T02, another function), `sessions/mod.rs`, `model.rs`,
`ui/src/ipc/fake.ts`. Different functions only: no order needed.

**Interfaces.**

```rust
// git/worktree.rs
/// Whether Git can no longer treat `worktree` as a worktree of `repo` (S-SB-7). True when:
///  - `repo` does not exist (moved or renamed);
///  - or `worktree` exists and: its `.git` does not exist; or `git rev-parse --path-format=absolute --show-toplevel
///    --git-common-dir`, run in it, exits non-zero (the `.git` file points at an admin entry that is gone, or cannot be
///    read); or it answers another top level than `worktree`, or another common folder than the same command answers
///    in `repo` (Git found an enclosing repository, or the folder belongs to another one).
/// False when `worktree` is gone and `repo` exists: today's registration path handles that. Folders are compared after
/// `canonicalize`, case-insensitively on Windows. A git that cannot be started is an error, never "broken".
pub fn is_broken(repo: &Path, worktree: &Path) -> Result<bool, GitError>;

// model.rs: DeletePreview gets
/// Git can no longer read the worktree: Delete removes the session and leaves the folder on disk.
pub broken: bool,
```

**Rules.**
- `delete_inner`, local path, first: when `is_broken` is true, nothing on disk is touched. There is no dirty check, no
  local-files check, no `before_remove` (no archive script, no unlink), no `git worktree remove`, no prune and no
  `git branch -d`. The session's rows go as usual, and the result is `false`.
  - A stale admin entry stays until Git prunes it. Termplex does not prune: a repository-wide prune can drop other
    sessions' entries (`git/worktree.rs:300`).
- `delete_preview` answers `broken: true` with an empty list for such a worktree. A healthy one answers as in T03.
- **The dialog**, when `broken`: the description is `m32t04.brokenText` with the path; there is no branch box and no
  list; Delete is enabled. After the delete, the flash is `m32t04.folderKept` with the path.
- **The fake:** `setDeletePreview` takes `broken`; `sessionDelete` of such a session removes it and answers `false`.

**Strings** (`m32t04.{en,vi}.ts`):
- `m32t04.brokenText`: "Git can no longer read this worktree: the repo was moved or renamed, or the worktree was
  removed from Git. Delete removes the session from {app} and leaves the folder {path} on disk." / "Git không còn đọc
  được worktree này: repo đã bị chuyển chỗ hoặc đổi tên, hoặc worktree đã bị gỡ khỏi Git. Xoá sẽ gỡ phiên khỏi {app}
  và giữ nguyên thư mục {path} trên đĩa."
- `m32t04.folderKept`: "Session deleted. The folder stays at {path}." / "Đã xoá phiên. Thư mục vẫn ở {path}."

- [x] **Failing tests** (`tests/sessions.rs`, each cites S-SB-7; each writes `notes.txt` into the worktree first):
  - `delete_keeps_the_folder_of_a_worktree_whose_repo_was_moved`. The repo folder is renamed to `repo-moved`.
    Expected: `delete_preview(id).broken`; `delete(id, true)` is `Ok(false)`; `get(id)` is an error; the worktree folder
    and `notes.txt` are still there. RED: today `git status` fails ("not a git repository") and the session stays.
  - `delete_keeps_the_folder_when_the_admin_entry_is_gone`. The folder named by the worktree's `.git` file
    (`gitdir: …`) is removed. Expected and RED: as above.
  - `delete_keeps_the_folder_when_its_git_file_is_gone`. `<worktree>/.git` is removed. Expected and RED: as above.
  - `is_broken_only_for_what_git_cannot_read` (`git/worktree.rs` unit). A healthy worktree → false; its folder gone with
    the repo there → false; a worktree under `<repo>/.wt/x` whose `.git` was removed → true (Git finds the enclosing
    repo, whose top level differs). RED: there is no `is_broken`.
  - Kept green: `delete_succeeds_when_the_worktree_folder_is_gone` (`tests/sessions.rs:1539`).
  - UI: `a_broken_worktree_says_its_folder_stays_and_has_no_branch_box` (`DeleteSessionDialog.broken.test.tsx`). RED:
    no such text.
- [x] **Step:** see each fail for its reason, then implement. Run `export_bindings`. In the same commit, the SPEC
  wording (Appendix A: S-SB-7 part 3) and the ARCHITECTURE row and rule.
- [x] **Step:** screenshot of the dialog for a broken worktree, light and dark, at 1536×816.
- [x] **Verify:** `cargo test -p ac-core --all-features --test sessions`, `cargo test -p ac-core --all-features
  is_broken`, `npm --prefix ui test -- src/features/sidebar`, typecheck, `node scripts/traceability.mjs --check`, and
  the full check in CI.

### Task M32-T05 (R+U): A dirty worktree's delete names the files

**Why this task exists:** CEO decision 2, the listing part only. A delete refused for uncommitted changes says "The
worktree has uncommitted changes" and names nothing.

**Size:** S. **Risk:** none beyond a long list (it is cut). **Depends:** T04.

**Files:**
- Core: `crates/ac-core/src/sessions/mod.rs` (`delete_inner`'s refusal, `delete_preview`), `crates/ac-core/src/model.rs`
  (`DeletePreview`).
- Tests: `crates/ac-core/tests/sessions.rs`.
- UI: generated `ui/src/bindings/`, `ui/src/ipc/fake.ts`, `ui/src/features/sidebar/DeleteSessionDialog.tsx`, the new
  `ui/src/features/sidebar/DeleteSessionDialog.dirty.test.tsx`, and `ui/src/i18n/settings/m32t05.{en,vi}.ts`.
- Docs: SPEC (S-SB-7 part 4), ARCHITECTURE (the `session_delete_preview` row). Also this plan and ROADMAP.

**Touches M30 files:** `sessions/mod.rs`, `model.rs`, `ui/src/ipc/fake.ts`. Different functions only: no order needed.

**Interfaces.**

```rust
// model.rs: DeletePreview gets
/// The worktree's uncommitted changes (every `git status` row: staged, changed, untracked): the first 20 paths.
pub uncommitted: Vec<String>,
pub uncommitted_total: u32,
```

**Rules.**
- `delete_preview` fills both from the same `status` the delete uses (`git/status.rs:74-91`), in Git's order. A broken
  worktree, a shared one, a remote one and a folder that is gone answer none.
- The `WorktreeDirty` refusal's detail names the first 5 paths:
  `git: Worktree has modified or untracked files: a.ts, b.ts, c.ts, d.ts, e.ts (+21)`. The code does not change. The
  bulk dialog and the menu path show it in their flash.
- **The dialog:** when `uncommitted_total` > 0, `m32t05.uncommitted` with the count, then the paths in the
  `.session-delete-files` block, then `m32t03.more` when more. Delete stays enabled, since the agent may commit in the
  meantime and Git decides. On `worktree_dirty` the dialog asks the preview again and shows the current list instead of
  flashing.
- **No new action.** There is no Discard all, no Stage all and no forced delete.

**Strings** (`m32t05.{en,vi}.ts`):
- `m32t05.uncommitted` / `.one`: "{count} uncommitted changes. Commit or discard them in Changes before you delete the
  worktree:" / "{count} uncommitted change. Commit or discard it in Changes before you delete the worktree:"; vi (both
  keys): "Còn {count} thay đổi chưa commit. Hãy commit hoặc bỏ chúng trong Thay đổi trước khi xoá worktree:"

- [x] **Failing tests:**
  - `delete_preview_and_the_dirty_refusal_name_the_files` (`tests/sessions.rs`, cites S-SB-7). 25 untracked files
    `f00.txt`…`f24.txt` and an edited tracked file. Expected: `uncommitted.len() == 20`, `uncommitted_total == 26`;
    `delete(id, false)` answers `WorktreeDirty` and its text holds `f00.txt` and `(+21)`. RED: there are no fields, and
    the text is "git: Worktree has modified or untracked files".
  - UI: `lists_uncommitted_changes_and_a_refusal_reloads_them_without_a_flash` (`DeleteSessionDialog.dirty.test.tsx`,
    cites S-SB-7). RED: no list.
  - Kept green: `delete_dirty_worktree_keeps_session` (`tests/sessions.rs:986`).
- [x] **Step:** see each fail for its reason, then implement. Run `export_bindings`. In the same commit, the SPEC
  wording (Appendix A: S-SB-7 part 4).
- [x] **Step:** screenshot of the dialog with 26 uncommitted changes, light and dark, at 1536×816.
- [x] **Verify:** `cargo test -p ac-core --all-features --test sessions`, `npm --prefix ui test -- src/features/sidebar`,
  typecheck, `node scripts/traceability.mjs --check`, and the full check in CI.

---

## Not in this milestone (after 0.3.0)

- Widening the rebuildable list that cleanup and delete share: the reference app's longer list (`vendor`, `.yarn`,
  `Pods`, `.dart_tool`, `.terraform`…) and disposable files (`*.log`, `Thumbs.db`, `desktop.ini`, `.eslintcache`). It
  changes what cleanup removes too (CEO decision 6).
- One review dialog per session for a bulk delete of sessions with local-only files (CEO decision 7).

- A WSL or other remote worktree that holds any ignored entry (`node_modules/` after `npm install`) can never be
  deleted; it needs the same rebuildable-folder rule on the host and a message that names what blocks it.
- A file that another program holds open during delete: retries, naming the file, and no half-removed folder.
- A populated submodule makes delete fail with Git's raw text; "Discard all" or a reviewed forced delete for a dirty
  worktree.
- New worktrees start from the local base branch without a fetch; offline should be an explicit error. A remote-only
  branch is checked out at the remote-tracking ref as last fetched.
- A waited setup script that fails leaves a session that never starts; setup and archive scripts run hidden, and an
  archive failure is ignored.
- App Git and agent Git collide on `index.lock` (no `GIT_OPTIONAL_LOCKS=0`, no wait); no timeout on local Git, no
  `GCM_INTERACTIVE=never`; no `core.longpaths`.
- No "folder missing" state for a worktree deleted or moved by hand; a project opened from a `\\wsl.localhost\…` path
  runs Windows Git; removing a project leaves its worktrees on disk; no diff size cap; the real Recycle Bin call never
  runs under a test; the merged rule misses squash merges.
- A repository hidden inside a rebuildable folder: cleanup keeps the worktree, manual delete does not look (T03 rule 2).
- The detached-commits check of T01 for remote (WSL, SSH, Docker) worktrees.

## Risks

- **Discard now needs the Recycle Bin for tracked files.** A path of 260 characters or more, or a name ending in a dot
  or a space, cannot go there, so Discard refuses where it used to work, as it already does for untracked paths. The
  refusal says the path is too long for the Recycle Bin and keeps the file: the existing message already does that
  ("the path is too long for the Recycle Bin (260 characters); nothing was deleted", `git/diff.rs:266-270`), and T02
  puts the path in front of it, since today's text does not name the path (T02 rule 4).
- **A list that changes under the user.** An agent that writes ignored files while the dialog is open makes the delete
  refuse once; the dialog then shows the new list (T03).
- **The extra look before a delete.** One `git status --ignored=matching` and comparisons of at most 64 MiB. A worktree
  with more than 5,000 ignored entries outside rebuild folders shows "and maybe more".
- **`--path-format=absolute`** needs Git 2.31 or later (T04). Git for Windows has had it since March 2021.
- **A stale admin entry after a broken delete** keeps its branch "checked out" for Git until `git worktree prune`; a
  later Create on that branch is refused with Git's message (T04).

## Appendix A — Spec wording (lands with the task named)

**S-CW-10** (T01), one bullet added after "Existing branch":
- "A **remote-only branch** (`origin/x`: a remote-tracking branch with no local `x`) is never checked out as a detached
  HEAD. Existing branch makes the local branch `x` that tracks `origin/x` (`git worktree add --track -b x <path>
  refs/remotes/origin/x`), and the worktree folder is named after `x`; the group says "Works on the local branch x,
  which tracks origin/x." When a local `x` already exists at the same commit, it is checked out instead; at another
  commit, Create is refused ("A local branch with this name already exists at another commit than the remote branch").
  New branch takes the first of `x-2`, `x-3`… that exists neither locally nor on a remote."

**S-SB-7**, sentences appended:
1. (T01) "A delete is refused while the worktree's HEAD is detached with commits that are on no branch ("The worktree
   has commits that are on no branch…"). A branch that does not exist locally is never reported as kept."
2. (T03) "Before a worktree is deleted, the dialog lists its **local-only files**: files Git ignores that are not
   rebuild output (the folders cleanup treats as rebuildable, S-SE-13), not a link, and not byte-identical to the main
   checkout's file at the same path; a linked file, which is a copy, counts like any other. Names that start with
   `.env` come first; at most 50 are shown, with the total. Delete stays disabled until "Delete these files too" is
   ticked. The core refuses a delete that would lose local-only files unless the call carries the list the user saw and
   that list is unchanged once the agent has stopped. Bulk delete and a delete without confirmation (S-SE-10) are
   refused for such a worktree; the latter opens this dialog. Cleanup keeps its own rule (S-SE-13)."
3. (T04) "A worktree Git can no longer read (the repo moved or renamed, its admin entry or its `.git` file gone) is
   not touched: Delete removes the session, leaves the folder on disk and says where."
4. (T05) "A worktree with uncommitted changes lists them in the dialog (the first 20, with the total), and the refusal
   names the first files."

**S-CG-1** (T02), appended: "Discard drops only what is not staged: a path in the index gets its staged version back
(`git restore --worktree`, never from HEAD), so a file in the index is never deleted, and an intent-to-add entry
(`git add -N`) leaves the index. Whatever the worktree held at that path goes to the Recycle Bin first; a link is only
unlinked. When the Recycle Bin cannot take the path, nothing changes."

**ARCHITECTURE.**
- The `session_branch_plan` row at `:381` (T01): `Option<BranchPlan { branch, exists, checked_out_at: Option<String>,
  free_name, local_branch: Option<String> }>`.
- The `session_delete` row at `:398` and the list at `:534` (T03): `id, delete_branch: bool, local_files:
  Option<LocalOnlyFiles>` → `bool`. A new row `session_delete_preview` | `id` | `DeletePreview { local_files, broken,
  uncommitted, uncommitted_total }` (T03 adds it with `local_files`, T04 `broken`, T05 the other two) | M32.
- Rule 2 at `:489` (T01, T03, T04): "Removing a project or session from the app never deletes folders, except
  `session_delete`, which runs `git worktree remove` only after the user saw what Git would not keep (local-only files,
  S-SB-7), never for a worktree Git can no longer read (its folder stays), and `git branch -d` only when `delete_branch`
  is true and the branch is fully merged; otherwise it keeps the branch and says so. A branch that does not exist
  locally is not reported as kept."
