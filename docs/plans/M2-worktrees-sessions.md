# M2 — Worktrees & Sessions Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A user can create a session (git worktree + session row) from the reference-style "Create worktree" dialog. The session appears as a two-line card in the sidebar, can be renamed, pinned, moved between statuses and deleted from its right-click menu, and opens into a chat view with a working header.

**Architecture:** All logic lives in `crates/ac-core`.
- `names.rs` holds pure naming functions.
- `git/worktree.rs` wraps `git worktree` and `git branch`.
- `sessions/state.rs` is the pure state machine.
- `SessionService` (`sessions/mod.rs`) persists sessions, drives the state machine, emits `CoreEvent`s, and calls a `SessionRuntime`. M2 ships only `NoopRuntime`; M3 and M4 plug in real runtimes.
- `src-tauri` exposes thin commands.
- The UI talks to `Api` only. Every command gets a `FakeApi` implementation, so every UI task is built and tested on fake data.

**Tech Stack:** Rust (rusqlite, git CLI, ts-rs, tempfile), React 19 + TypeScript, zustand, Vitest + Testing Library.

**Spec:** `docs/product/SPEC.md` §3 (S-SB-1..10), §4 (S-CW-1..9), §6 S-CH-1 and S-CH-9. Also read `docs/architecture/ARCHITECTURE.md` §3, §4, §4.0, §4.1, §6 and `docs/product/AUDIT.md` (bug #7). Visual reference: `docs/design/mockup.html`.
- Dialog: `openModal`, `drawPickers`, `nsAdvanced`.
- Cards: `cards(`, `.ns.wc` CSS.
- Menus: `sMenu`, `wsMenu`, `editDetails`.
- Header: `drawHead`.

## Global Constraints

- `crates/ac-core` never depends on tauri. Commands only convert arguments and call `Core`.
- IPC types are defined once in Rust with `#[derive(TS)]`. `ui/src/bindings/` is regenerated with `cargo test -p ac-core --all-features export_bindings` and never edited by hand.
- UI code imports `@tauri-apps/api` only in `ui/src/ipc/tauri.ts`. Every new `Api` method gets a `FakeApi` implementation in the same task.
- Every user-visible string goes through `t()`, with the same key in `ui/src/i18n/vi.ts` and `ui/src/i18n/en.ts`.
- Tests never touch the user's repositories. They use `TestRepo::new()`, a temp dir with branches `main` and `develop`.
- No automatic commits.
- The only git writes in M2 are `git worktree add`, `git worktree remove` (without `--force`), `git branch -m`, and `git branch -d` (never `-D`).
- Worktree location: `<settings.worktree_root or <repo parent>/.worktrees>/<repo name>/<slug>`. On collision, append `-2`, `-3`, ….
- Branch naming: `BranchPrefix::GitUsername` → `<slugify(git user.name)>/<slug>`, or just `<slug>` when `user.name` is unset. `None` → `<slug>`. `Custom(p)` → `<p>/<slug>`.
- Creature names come from the mockup's pool, lowercase:
  `nautilus seahorse starfish coral narwhal jellyfish octopus manta dolphin manatee cuttlefish anemone urchin triton nudibranch coelacanth oarfish beluga dugong porpoise stingray hammerhead wobbegong axolotl otter lionfish clownfish pufferfish tuna mackerel`.
  When every free name is taken, use `<name>-2`, `<name>-3`, ….
- Status colours (S-GL-7) always come with a text label or tooltip.
- No browser dialogs (S-GL-5). Destructive actions confirm inside a menu or a `Modal`.
- Run `npm run check` before every commit. One commit per task: `feat(M2-Tnn): …`.

### Amendments this milestone makes to shared docs

Make these in the commit of the task that needs them, editing `docs/architecture/ARCHITECTURE.md` in that same commit.

1. **M2-T04:** `Session` gains `cwd: String`. It is the worktree path, or the project's `root_path` for `folder` projects, which have no worktree. Runtimes use it as the process working directory.
2. **M2-T04:** new methods on `SessionService`:
   - `mark_read(id)`;
   - `set_focused(id: Option<String>)`: while a session is focused, `append_event` keeps `seen_seq = last_seq`.
3. **M2-T05:** new commands `session_mark_read(id) -> ()` and `session_focus(id: Option<String>) -> ()`. `session_delete` returns `bool` (`true` when the branch was deleted).
4. **M2-T08:** `open_in_editor(path) -> ()` moves from M7 to M2. M7-T06 reuses it.

## Review Focus

Most likely first. Each item names the test that pins it.

1. **Smart-tab text that is both a branch name and a free name.** An existing branch must be checked out, not recreated. Test: `smart_existing_branch_checks_out` (M2-T06) and `create_with_existing_branch_checks_it_out` (M2-T04).
2. **Two sessions created in quick succession get distinct creatures, worktree paths and branches**, never a git "already exists" error. Tests: `unique_path_appends_suffix` (M2-T01) and `two_creates_get_distinct_paths` (M2-T04).
3. **Deleting a session whose worktree has uncommitted changes must not lose the work.** git refuses, the session stays, and the user sees the git message. Test: `delete_dirty_worktree_keeps_session` (M2-T04), plus UI flash `delete_error_is_flashed` (M2-T08).
4. **Vietnamese titles become ASCII slugs** ("Sửa lỗi đơn hàng" → `sua-loi-don-hang`). An all-emoji or empty title must fall back to the creature, never to an empty branch. Tests: `slugify_vietnamese` and `slugify_empty_falls_back` (M2-T01), `rename_from_unsluggable_message_keeps_branch` (M2-T04).
5. **Unread for the open session.** Events arriving while a session is focused must not mark it unread; after blur they must. Test: `focused_session_stays_read` (M2-T04).

---

### Task M2-T01: Creature names, slugs, branch names, unique worktree paths

**Files:**
- Create: `crates/ac-core/src/names.rs`
- Modify: `crates/ac-core/src/lib.rs` (add `pub mod names;`)
- Test: unit tests inside `names.rs` (`#[cfg(test)] mod tests`)

**Interfaces:**
- Consumes: `model::BranchPrefix` (M0-T03 / M1).
- Produces:
  - `pub const CREATURES: &[&str]` (30 names, order as in Global Constraints)
  - `pub fn pick_creature(taken: &HashSet<String>, rng_seed: u64) -> String`
  - `pub fn slugify(text: &str) -> String`
  - `pub fn first_words(text: &str, n: usize) -> String`
  - `pub fn branch_name(prefix: &BranchPrefix, git_user: Option<&str>, slug: &str) -> String`
  - `pub fn unique_worktree_path(root: &Path, repo_name: &str, slug: &str) -> PathBuf`

- [x] **Step 1: Write the failing tests**

```rust
#[test] fn slugify_vietnamese() {
    assert_eq!(slugify("Sửa lỗi Đơn hàng #42!"), "sua-loi-don-hang-42");
    assert_eq!(slugify("  a--b  "), "a-b");
}
#[test] fn slugify_caps_at_40() { assert!(slugify(&"x".repeat(100)).len() <= 40); assert!(!slugify(&"ab ".repeat(30)).ends_with('-')); }
#[test] fn slugify_empty_falls_back() { assert_eq!(slugify("🙂🙂"), ""); }
#[test] fn first_words_takes_n() { assert_eq!(first_words("fix   the total rounding bug now", 4), "fix the total rounding"); }
#[test] fn branch_name_prefixes() {
    assert_eq!(branch_name(&BranchPrefix::GitUsername, Some("Nguyễn Văn An"), "triton"), "nguyen-van-an/triton");
    assert_eq!(branch_name(&BranchPrefix::GitUsername, None, "triton"), "triton");
    assert_eq!(branch_name(&BranchPrefix::None, Some("x"), "triton"), "triton");
    assert_eq!(branch_name(&BranchPrefix::Custom("feature".into()), None, "triton"), "feature/triton");
}
#[test] fn pick_creature_avoids_taken_and_suffixes() {
    let taken: HashSet<String> = CREATURES.iter().map(|s| s.to_string()).collect();
    let n = pick_creature(&taken, 7);
    assert!(n.ends_with("-2") && CREATURES.contains(&&n[..n.len()-2]));
    let none = HashSet::new();
    assert_eq!(pick_creature(&none, 7), pick_creature(&none, 7)); // deterministic for a seed
}
#[test] fn unique_path_appends_suffix() {
    let d = tempfile::tempdir().unwrap();
    let p1 = unique_worktree_path(d.path(), "api", "triton");
    assert_eq!(p1, d.path().join("api").join("triton"));
    std::fs::create_dir_all(&p1).unwrap();
    assert_eq!(unique_worktree_path(d.path(), "api", "triton"), d.path().join("api").join("triton-2"));
}
```

- [x] **Step 2: Run them and confirm they fail**

Run: `cargo test -p ac-core --all-features names::`
Expected: compile error ``cannot find function `slugify` in this scope``.

- [x] **Step 3: Implement the six items in `names.rs`**
  - `slugify`:
    - NFD-free approach: map each char through a fixed table of Vietnamese letters (`à á ả ã ạ ă ằ … đ` and uppercase) to ASCII.
    - Then lowercase. Map any non-`[a-z0-9]` to `-`. Collapse runs of `-`. Trim `-` from both ends.
    - Truncate to 40 chars, then trim a trailing `-`.
    - Write the table as one `match` on char ranges grouped by base letter. No new dependency.
  - `pick_creature`: from the free names in `CREATURES`, pick index `rng_seed % free.len()`. If none are free, try suffix `-2`, `-3`, … with the same rule.
  - `unique_worktree_path`: `root/repo_name/slug`, then `slug-2`, `slug-3`, … until the path does not exist.

- [x] **Step 4: Run the tests and confirm they pass**

Run: `cargo test -p ac-core --all-features names::`
Expected: 7 passed.

- [x] **Step 5: `npm run check`, then commit**

```bash
git add crates/ac-core/src/names.rs crates/ac-core/src/lib.rs
git commit -m "feat(M2-T01): creature names, slugs, branch names, unique worktree paths"
```

---

### Task M2-T02: Worktree operations (add new/existing branch, remove, rename branch, list branches)

**Files:**
- Create: `crates/ac-core/src/git/worktree.rs`
- Modify: `crates/ac-core/src/git/mod.rs` (`pub mod worktree;`)
- Test: `crates/ac-core/tests/worktree.rs` (integration; `features = ["testing"]`)

**Interfaces:**
- Consumes: `run_git(cwd, args) -> Result<String, GitError>` and `TestRepo` (M1-T01).
- Produces:
  - `pub fn add_worktree(repo: &Path, path: &Path, branch: &str, base: &str, new_branch: bool) -> Result<(), GitError>`
    - `new_branch = true` → `git worktree add -b <branch> <path> <base>`.
    - `new_branch = false` → `git worktree add <path> <branch>` (`base` is ignored).
  - `pub fn remove_worktree(repo: &Path, path: &Path, force: bool) -> Result<(), GitError>` (`--force` only when `force`; M2 always passes `false`).
  - `pub fn rename_branch(worktree: &Path, old: &str, new: &str) -> Result<(), GitError>` (`git branch -m old new`).
  - `pub fn delete_branch(repo: &Path, branch: &str) -> Result<bool, GitError>` (`git branch -d`). Returns `Ok(false)` when git says "not fully merged", and `Err` for other failures.
  - `pub fn list_branches(repo: &Path) -> Result<Vec<String>, GitError>`
    - Command: `git for-each-ref --format=%(refname:short) refs/heads refs/remotes`.
    - Drop `*/HEAD`. Dedupe remote names whose local branch exists (`origin/x` when `x` exists).
    - The default branch comes first, then local branches alphabetically, then remote-only branches.

- [x] **Step 1: Write the failing tests**

```rust
#[test] fn add_new_branch_from_develop() {
    let r = TestRepo::new(); let wt = r.dir.path().join("wt1");
    add_worktree(&r.path, &wt, "me/triton", "develop", true).unwrap();
    assert!(wt.join("README.md").exists());
    assert_eq!(run_git(&wt, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap(), "me/triton");
}
#[test] fn add_existing_branch_checks_it_out() {
    let r = TestRepo::new(); r.branch("feat/x"); let wt = r.dir.path().join("wt2");
    add_worktree(&r.path, &wt, "feat/x", "ignored", false).unwrap();
    assert_eq!(run_git(&wt, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap(), "feat/x");
}
#[test] fn add_existing_name_as_new_branch_errors() {
    let r = TestRepo::new(); let wt = r.dir.path().join("wt3");
    let e = add_worktree(&r.path, &wt, "develop", "main", true).unwrap_err();
    assert!(e.to_string().contains("already exists"));
}
#[test] fn remove_dirty_without_force_fails_and_keeps_files() {
    let r = TestRepo::new(); let wt = r.dir.path().join("wt4");
    add_worktree(&r.path, &wt, "b4", "main", true).unwrap();
    std::fs::write(wt.join("README.md"), "changed").unwrap();
    assert!(remove_worktree(&r.path, &wt, false).is_err());
    assert!(wt.join("README.md").exists());
}
#[test] fn rename_and_delete_branch() {
    let r = TestRepo::new(); let wt = r.dir.path().join("wt5");
    add_worktree(&r.path, &wt, "triton", "main", true).unwrap();
    rename_branch(&wt, "triton", "fix-total").unwrap();
    assert!(list_branches(&r.path).unwrap().contains(&"fix-total".to_string()));
    std::fs::write(wt.join("new.txt"), "x").unwrap();
    run_git(&wt, &["add", "."]).unwrap(); run_git(&wt, &["commit", "-m", "x"]).unwrap();
    remove_worktree(&r.path, &wt, false).unwrap();
    assert_eq!(delete_branch(&r.path, "fix-total").unwrap(), false); // unmerged → kept
}
#[test] fn list_branches_default_first() {
    let r = TestRepo::new(); r.branch("alpha");
    let b = list_branches(&r.path).unwrap();
    assert_eq!(b[0], "main"); assert!(b.contains(&"develop".into()) && b.contains(&"alpha".into()));
}
```

- [x] **Step 2: Run them and confirm they fail**

Run: `cargo test -p ac-core --all-features --test worktree`
Expected: compile error ``unresolved import `ac_core::git::worktree` ``.

- [x] **Step 3: Implement the five functions in `git/worktree.rs` as specified in Interfaces.** `delete_branch` detects "not fully merged" by matching that substring in the error's stderr.

- [x] **Step 4: Run the tests and confirm they pass**

Run: `cargo test -p ac-core --all-features --test worktree`
Expected: 6 passed.

- [x] **Step 5: `npm run check`, then commit**

```bash
git add crates/ac-core/src/git crates/ac-core/tests/worktree.rs
git commit -m "feat(M2-T02): worktree add/remove, branch rename/delete/list"
```

---

### Task M2-T03: Session state machine

**Files:**
- Create: `crates/ac-core/src/sessions/state.rs`, `crates/ac-core/src/sessions/mod.rs` (only `pub mod state;` in this task), `crates/ac-core/src/agents/mod.rs` (only `pub mod event;`), `crates/ac-core/src/agents/event.rs`
- Modify: `crates/ac-core/src/lib.rs`, `crates/ac-core/src/model.rs` (add `SessionState`, `WorkStatus`, `AgentKind`, `SessionMode` if M0 did not already add them; all `#[derive(TS)]`, `rename_all = "snake_case"`)
- Test: unit tests in `state.rs`

**Interfaces:**
- Consumes: nothing new.
- Also produces: `agents/event.rs` with `AgentEvent` exactly as in ARCHITECTURE §5.1 (`#[derive(TS)]`, `#[serde(tag = "type", rename_all = "snake_case")]`) and `#[serde(tag = "type", rename_all = "snake_case")] pub enum PermissionDecision { Allow, Deny { reason: Option<String> } }`, so over IPC it is `{"type":"allow"}` or `{"type":"deny","reason":…}`. M4 adds adapters but never redefines these types.
- Produces:
  - `pub enum StateInput<'a> { Spawned, Agent(&'a AgentEvent), UserSent, UserStopped, Slept, Woke, ProcessExited { code: Option<i32>, terminal: bool }, MarkedDone }`
  - `pub fn next_state(current: SessionState, ev: &StateInput) -> SessionState`
  - Note: `ProcessExited` carries `terminal` (the session's mode) so the function stays pure.

- [x] **Step 1: Write the failing table test.** It contains one row per line of ARCHITECTURE §4.1, plus "unchanged" rows.

```rust
#[test] fn transition_table() {
    use SessionState::*;
    let started = AgentEvent::SessionStarted { agent_ref: "r".into(), model: None };
    let perm = AgentEvent::PermissionRequested { request_id: "1".into(), tool: "Bash".into(), input: serde_json::json!({}), reason: None, deadline: "t".into() };
    let resolved = AgentEvent::PermissionResolved { request_id: "1".into(), decision: PermissionDecision::Allow, auto: false };
    let done = AgentEvent::TurnCompleted { duration_ms: None, input_tokens: None, output_tokens: None, cost_usd: None };
    let err = AgentEvent::Error { message: "x".into() };
    let cases: Vec<(SessionState, StateInput, SessionState)> = vec![
        (Done, StateInput::Spawned, Starting),
        (Starting, StateInput::UserSent, Working), (WaitingInput, StateInput::UserSent, Working), (Done, StateInput::UserSent, Working),
        (Starting, StateInput::Agent(&started), WaitingInput),
        (Working, StateInput::Agent(&perm), NeedsPermission),
        (NeedsPermission, StateInput::Agent(&resolved), Working),
        (Working, StateInput::Agent(&done), WaitingInput), (NeedsPermission, StateInput::Agent(&done), WaitingInput),
        (Working, StateInput::UserStopped, WaitingInput), (NeedsPermission, StateInput::UserStopped, WaitingInput),
        (Working, StateInput::Agent(&err), Error), (Exited, StateInput::Agent(&err), Exited),
        (Error, StateInput::UserSent, Working),
        (Working, StateInput::Slept, Sleeping), (Sleeping, StateInput::Woke, Starting),
        (Working, StateInput::ProcessExited { code: Some(0), terminal: true }, Exited),
        (Working, StateInput::ProcessExited { code: Some(0), terminal: false }, Error),
        (Working, StateInput::ProcessExited { code: Some(1), terminal: true }, Error),
        (Sleeping, StateInput::ProcessExited { code: None, terminal: false }, Sleeping),
        (Working, StateInput::MarkedDone, Done),
        // unchanged
        (WaitingInput, StateInput::Agent(&done), WaitingInput), (Starting, StateInput::Woke, Starting), (Done, StateInput::UserStopped, Done),
    ];
    for (from, input, to) in cases { assert_eq!(next_state(from, &input), to, "from {from:?}"); }
}
```

- [x] **Step 2: Run it and confirm it fails**

Run: `cargo test -p ac-core --all-features sessions::state`
Expected: compile error ``cannot find function `next_state` ``.

- [x] **Step 3: Implement `next_state`** as one `match (current, ev)` in table order. The `Spawned`, `Slept` and `MarkedDone` arms come first (they apply from any state). The final arm `_ => current`.

- [x] **Step 4: Run the test and confirm it passes**

Run: `cargo test -p ac-core --all-features sessions::state`
Expected: 1 passed.

- [x] **Step 5: `npm run check`, then commit** with `feat(M2-T03): session state machine`.

---

### Task M2-T04: `SessionService` and `SessionRuntime` / `NoopRuntime`

> NOTE (M1-T04, 17/11): `Core::projects` is an `Arc<ProjectService>` and `ProjectService::clone(self: &Arc<Self>, …)` takes the name `clone` for that type. A bare `.clone()` on the `Arc` therefore means that method: write `Arc::clone(&projects)` when `Core::open` hands the service to `SessionService::new`. `Core` also has `hosts: Arc<HostService>` (`list()`, and `ensure_local()` runs in `Core::open`, so the `local` host row exists before any session is created).

**Files:**
- Create: `crates/ac-core/src/sessions/runtime.rs`, `crates/ac-core/src/db/sessions.rs` (typed queries)
- Modify:
  - `crates/ac-core/src/sessions/mod.rs`
  - `crates/ac-core/src/model.rs`: `Session` gains `cwd`; add `CreateSessionInput`, `SessionPatch`, `TranscriptItem`, `Worktree` per ARCHITECTURE §4.
  - `crates/ac-core/src/lib.rs`: `Core` gets `pub sessions: Arc<SessionService>`.
  - `crates/ac-core/src/events.rs`: add `SessionChanged(Session)`, `SessionRemoved { id: String }` and `TranscriptAppended { session_id: String, item: TranscriptItem }` (names `"session-changed"`, `"session-removed"`, `"transcript-appended"`).
  - `docs/architecture/ARCHITECTURE.md`: amendments 1 and 2.
- Test: `crates/ac-core/tests/sessions.rs`

**Interfaces:**
- Consumes:
  - `Db`, `EventSink`/`RecordingSink`, `CoreEvent` (M0)
  - `ProjectService::get(id) -> Result<Project>` (M1)
  - `SettingsService::get() -> Settings` (M0)
  - M2-T01 names, M2-T02 worktree fns, M2-T03 `next_state`
  - `git::user_name`
- Produces:
  - `pub trait SessionRuntime: Send + Sync { fn start(&self, s: &Session) -> Result<()>; fn stop(&self, session_id: &str) -> Result<()>; fn is_running(&self, session_id: &str) -> bool; }`
  - `pub struct NoopRuntime;` (implements it; `is_running` is always `false`)
  - `SessionService::new(db: Arc<Db>, sink: Arc<dyn EventSink>, runtime: Arc<dyn SessionRuntime>, settings: Arc<SettingsService>, projects: Arc<ProjectService>) -> Arc<SessionService>`
  - `create(&self, input: CreateSessionInput) -> Result<Session>`
  - `list(&self) -> Result<Vec<Session>>` (all sessions, worktree joined, `unread = last_seq > seen_seq`)
  - `get(&self, id) -> Result<Session>`
  - `update(&self, id, patch: SessionPatch) -> Result<Session>` (a title change sets `auto_named = false`)
  - `delete(&self, id, delete_branch: bool) -> Result<bool>` (returns whether the branch was deleted)
  - `open(&self, id) -> Result<Vec<TranscriptItem>>` (sets `seen_seq = last_seq` and focus = id)
  - `set_focused(&self, id: Option<String>)`
  - `mark_read(&self, id) -> Result<()>`
  - `mark_unread(&self, id) -> Result<()>` (sets `seen_seq = last_seq - 1`, or `-1` when `last_seq = 0`)
  - `append_event(&self, id, ev: AgentEvent) -> Result<TranscriptItem>`
    - Inserts a transcript row with `seq = last_seq + 1`; bumps `last_seq`.
    - If focused, sets `seen_seq` too.
    - Applies `next_state(Agent(&ev))` and updates `updated_at`.
    - Emits `TranscriptAppended`, then `SessionChanged`.
  - `set_state_input(&self, id, input: StateInput) -> Result<Session>` (emits `SessionChanged` only when the state changed)
  - `rename_from_first_message(&self, id, text: &str) -> Result<Option<(String, String)>>`
    - Only when `auto_named`.
    - New title = `first_words(text, 4)`. New slug = `slugify(title)`. If the slug is empty: keep the branch, still set the title.
    - Otherwise `rename_branch(cwd, old, old.replace(creature, slug))`, append `Notice { text: "Renamed branch {old} → {new}" }`, set `auto_named = false`.
    - Returns `(old, new)` branch names.

> DEVIATION (17/11/2026, user decision "Không tự đổi tên nhánh"): `rename_from_first_message(&self, id, text) -> Result<()>` renames the **title** only. It never runs `rename_branch`, never touches `worktrees.branch`, appends no "Renamed branch" Notice, and a first message with no words (an attachment alone) changes nothing, so the next message names the session. `worktree::rename_branch` stays as a git helper that nothing in the app calls. M4-T06 still calls it on every send; it is a no-op once `auto_named` is false.

`create` algorithm:
1. Resolve the project and repo: `input.repo_id`, else the first repo. Folder projects have no repo: no worktree, and `cwd = root_path`.
2. Host: `input.host_id`, else the local host.
3. `creature = pick_creature(taken = all creatures of the project's sessions, seed = now nanos)`.
4. Slug:
   - `input.branch` set → this is the branch;
   - else `input.name` set → `slugify(name)`, falling back to `creature` when empty;
   - else `creature`.
5. Base: `input.base_ref` or `default_branch(repo)`.
6. Branch:
   - If `input.branch` is in `list_branches`, check it out (`new_branch = false`).
   - Otherwise the branch is `input.branch` or `branch_name(project.config.branch_prefix, user_name(repo), slug)`.
7. Path: `unique_worktree_path(root, repo name, slug)`, where root = `settings.worktree_root` or `<repo parent>/.worktrees`. Create the parent dirs, then `add_worktree`.
8. Insert the session:
   - `title = input.name or creature`; `auto_named = input.name.is_none() && input.branch.is_none()`;
   - `state = Starting`, `work_status = InProgress`;
   - `note`, `parent_id`, `agent`, `mode`, `account_id` copied from the input.
9. Emit `SessionChanged`. Call `runtime.start(&session)`. If the runtime fails: `append_event(Error)`, but the session stays.
10. Return the session.

On a git error in step 7, nothing is inserted and the git error is returned. Its message reaches the dialog.

> DEVIATION (17/11/2026, user decision "Branch for this worktree", S-CW-10): step 4 names the folder after the **name** first (`slugify(name)`), then `input.branch`, then the creature, so a typed name keeps its own folder when the branch is an existing one (`feat/x` no longer nests the worktree under `feat/`). Step 6 is unchanged: an existing branch is checked out, a taken *new* branch is still refused with git's message and nothing is created; the Create dialog never sends one, it asks `SessionService::branch_plan(&input) -> Result<Option<BranchPlan>>` first (`BranchPlan { branch, exists, checked_out_at, free_name }`, `model.rs`; `None` for a folder project, or when there is neither a name with letters nor a branch). `worktree::checked_out_at(repo, branch)` reads `git worktree list --porcelain`.

`delete`:
1. `runtime.stop`.
2. `remove_worktree(force = false)`. On error, return it and keep the session.
3. If `delete_branch`, call `delete_branch`.
4. Delete the row and emit `SessionRemoved`.

- [x] **Step 1: Write the failing tests** (helper `fn core_with(r: &TestRepo) -> (Arc<SessionService>, Arc<RecordingSink>, Project)` builds an in-memory Db, adds the repo as a project, and uses `NoopRuntime`)

```rust
#[test] fn create_defaults_to_creature_branch_from_default() {
    let r = TestRepo::new(); let (svc, sink, p) = core_with(&r);
    let s = svc.create(CreateSessionInput { project_id: p.id.clone(), agent: AgentKind::Claude, mode: SessionMode::Chat, ..Default::default() }).unwrap();
    assert!(CREATURES.contains(&s.creature.as_str()) && s.title == s.creature && s.auto_named);
    let wt = s.worktree.clone().unwrap();
    assert_eq!(wt.branch, format!("test-user/{}", s.creature)); assert_eq!(wt.base_ref, "main");
    assert!(std::path::Path::new(&s.cwd).join("README.md").exists());
    assert_eq!(s.state, SessionState::Starting);
    assert!(matches!(sink.events().last(), Some(CoreEvent::SessionChanged(_))));
}
#[test] fn create_uses_every_input_field() {
    let r = TestRepo::new(); let (svc, _, p) = core_with(&r);
    let parent = svc.create(CreateSessionInput { project_id: p.id.clone(), ..Default::default() }).unwrap();
    let s = svc.create(CreateSessionInput { project_id: p.id.clone(), name: Some("Sửa tổng tiền".into()), base_ref: Some("develop".into()),
        agent: AgentKind::Codex, mode: SessionMode::Terminal, parent_id: Some(parent.id.clone()), note: Some("n1".into()), ..Default::default() }).unwrap();
    assert_eq!(s.title, "Sửa tổng tiền"); assert!(!s.auto_named);
    assert_eq!(s.worktree.as_ref().unwrap().branch, "test-user/sua-tong-tien");
    assert_eq!(s.worktree.as_ref().unwrap().base_ref, "develop");
    assert_eq!((s.agent, s.mode), (AgentKind::Codex, SessionMode::Terminal));
    assert_eq!(s.parent_id.as_deref(), Some(parent.id.as_str())); assert_eq!(s.note, "n1");
}
#[test] fn create_with_existing_branch_checks_it_out() {
    let r = TestRepo::new(); r.branch("feat/x"); let (svc, _, p) = core_with(&r);
    let s = svc.create(CreateSessionInput { project_id: p.id.clone(), branch: Some("feat/x".into()), ..Default::default() }).unwrap();
    assert_eq!(s.worktree.unwrap().branch, "feat/x");
}
#[test] fn two_creates_get_distinct_paths() {
    let r = TestRepo::new(); let (svc, _, p) = core_with(&r);
    // no name → creature names, which are unique among live sessions
    let a = svc.create(CreateSessionInput { project_id: p.id.clone(), ..Default::default() }).unwrap();
    let b = svc.create(CreateSessionInput { project_id: p.id.clone(), ..Default::default() }).unwrap();
    assert_ne!(a.cwd, b.cwd);
    assert_ne!(a.worktree.unwrap().branch, b.worktree.unwrap().branch);
    assert_eq!(svc.list().unwrap().len(), 2);
}
#[test] fn same_explicit_name_twice_fails_cleanly() {
    let r = TestRepo::new(); let (svc, _, p) = core_with(&r);
    svc.create(CreateSessionInput { project_id: p.id.clone(), name: Some("same".into()), ..Default::default() }).unwrap();
    let e = svc.create(CreateSessionInput { project_id: p.id.clone(), name: Some("same".into()), ..Default::default() }).unwrap_err();
    assert!(e.to_string().contains("already exists"));   // git refuses the branch; the user sees git's message
    assert_eq!(svc.list().unwrap().len(), 1);
}
#[test] fn git_error_inserts_nothing() {
    let r = TestRepo::new(); let (svc, _, p) = core_with(&r);
    let e = svc.create(CreateSessionInput { project_id: p.id.clone(), base_ref: Some("no-such-ref".into()), ..Default::default() });
    assert!(e.is_err()); assert!(svc.list().unwrap().is_empty());
}
#[test] fn delete_dirty_worktree_keeps_session() {
    let r = TestRepo::new(); let (svc, _, p) = core_with(&r);
    let s = svc.create(CreateSessionInput { project_id: p.id.clone(), ..Default::default() }).unwrap();
    std::fs::write(std::path::Path::new(&s.cwd).join("README.md"), "dirty").unwrap();
    assert!(svc.delete(&s.id, false).is_err()); assert_eq!(svc.list().unwrap().len(), 1);
}
#[test] fn delete_clean_removes_row_and_dir() {
    let r = TestRepo::new(); let (svc, sink, p) = core_with(&r);
    let s = svc.create(CreateSessionInput { project_id: p.id.clone(), ..Default::default() }).unwrap();
    assert_eq!(svc.delete(&s.id, true).unwrap(), true);   // branch has no extra commits → merged → deleted
    assert!(!std::path::Path::new(&s.cwd).exists()); assert!(svc.list().unwrap().is_empty());
    assert!(sink.events().iter().any(|e| matches!(e, CoreEvent::SessionRemoved { .. })));
}
#[test] fn append_event_bumps_seq_state_and_unread() {
    let r = TestRepo::new(); let (svc, _, p) = core_with(&r);
    let s = svc.create(CreateSessionInput { project_id: p.id.clone(), ..Default::default() }).unwrap();
    svc.set_state_input(&s.id, StateInput::UserSent).unwrap();
    let it = svc.append_event(&s.id, AgentEvent::TurnCompleted { duration_ms: None, input_tokens: None, output_tokens: None, cost_usd: None }).unwrap();
    assert_eq!(it.seq, 1);
    let g = svc.get(&s.id).unwrap(); assert_eq!(g.state, SessionState::WaitingInput); assert!(g.unread);
    assert_eq!(svc.open(&s.id).unwrap().len(), 1); assert!(!svc.get(&s.id).unwrap().unread);
}
#[test] fn focused_session_stays_read() {
    let r = TestRepo::new(); let (svc, _, p) = core_with(&r);
    let s = svc.create(CreateSessionInput { project_id: p.id.clone(), ..Default::default() }).unwrap();
    svc.open(&s.id).unwrap();
    svc.append_event(&s.id, AgentEvent::Notice { text: "x".into() }).unwrap();
    assert!(!svc.get(&s.id).unwrap().unread);
    svc.set_focused(None);
    svc.append_event(&s.id, AgentEvent::Notice { text: "y".into() }).unwrap();
    assert!(svc.get(&s.id).unwrap().unread);
    svc.mark_read(&s.id).unwrap(); assert!(!svc.get(&s.id).unwrap().unread);
    svc.mark_unread(&s.id).unwrap(); assert!(svc.get(&s.id).unwrap().unread);
}
#[test] fn update_title_clears_auto_named_and_patches() {
    let r = TestRepo::new(); let (svc, _, p) = core_with(&r);
    let s = svc.create(CreateSessionInput { project_id: p.id.clone(), ..Default::default() }).unwrap();
    let u = svc.update(&s.id, SessionPatch { title: Some("T".into()), note: Some("N".into()), pinned: Some(true), work_status: Some(WorkStatus::InReview) }).unwrap();
    assert_eq!((u.title.as_str(), u.note.as_str(), u.pinned, u.work_status, u.auto_named), ("T", "N", true, WorkStatus::InReview, false));
}
#[test] fn rename_from_first_message_renames_branch_once() {
    let r = TestRepo::new(); let (svc, _, p) = core_with(&r);
    let s = svc.create(CreateSessionInput { project_id: p.id.clone(), ..Default::default() }).unwrap();
    let (old, new) = svc.rename_from_first_message(&s.id, "Fix the total rounding bug please").unwrap().unwrap();
    assert_eq!(new, old.replace(&s.creature, "fix-the-total-rounding"));
    let g = svc.get(&s.id).unwrap(); assert_eq!(g.title, "Fix the total rounding"); assert!(!g.auto_named);
    assert_eq!(svc.rename_from_first_message(&s.id, "again").unwrap(), None);
}
#[test] fn rename_from_unsluggable_message_keeps_branch() {
    let r = TestRepo::new(); let (svc, _, p) = core_with(&r);
    let s = svc.create(CreateSessionInput { project_id: p.id.clone(), ..Default::default() }).unwrap();
    assert_eq!(svc.rename_from_first_message(&s.id, "🙂🙂").unwrap(), None);
    assert!(svc.get(&s.id).unwrap().worktree.unwrap().branch.ends_with(&s.creature));
}
```

- [x] **Step 2: Run them and confirm they fail**

Run: `cargo test -p ac-core --all-features --test sessions`
Expected: compile error ``cannot find type `SessionService` ``.

- [x] **Step 3: Implement**
  - The trait and `NoopRuntime` in `runtime.rs`.
  - Typed queries in `db/sessions.rs`.
  - `SessionService` in `sessions/mod.rs`, following the `create`/`delete` algorithms above.
  - Keep `focused: Mutex<Option<String>>` in the service.
  - Add `#[derive(Default)]` on `CreateSessionInput`, with `agent = Claude` and `mode = Chat` via a manual `Default` impl.
  - Wire `Core::open` to build `SessionService` with `Arc::new(NoopRuntime)`.
  - Apply ARCHITECTURE amendments 1 and 2.

- [x] **Step 4: Run the tests and confirm they pass**

Run: `cargo test -p ac-core --all-features --test sessions`
Expected: 12 passed.

- [x] **Step 5: `npm run check`, then commit**

```bash
git add crates/ac-core docs/architecture/ARCHITECTURE.md
git commit -m "feat(M2-T04): SessionService with NoopRuntime"
```

---

### Task M2-T05: Session IPC commands, FakeApi, `useSessions` store

> NOTE (M1-T05, 17/11): `FakeApi.projectRemove` drops only the project. When you add sessions to the seed, make it drop that project's sessions as well (the core's foreign keys do). `ProjectService::remove` deletes rows only; it does not stop the runtime of a running session, so M2/M3 must stop sessions of a project that is removed. `FakeApi` also has `hosts` in the seed (`local` named `DESKTOP-DEMO`, enabled; `wsl:Ubuntu`, disabled) and `ipc/errorText.ts` exports `errorText(e)` for showing a rejected call (Tauri rejects with a string, the fake with an `Error`).
> DEVIATION: `repo_branches` is the core method `ProjectService::repo_branches(repo_id)` (`projects.rs`, two cases in `tests/repo_branches.rs`) and the command calls it; the plan lists no core file, but the repo lookup and its "unknown repo" error belong in core and are tested there. Same reason for moving the `blocking` helper (git work off the async workers) from `commands/projects.rs` to `commands/mod.rs`, so `commands/sessions.rs` and later command files share it.
> DEVIATION: `EventPayload` gets `transcript-appended` here, not in T09: T09's file list has no `ipc/api.ts` and its test emits that event.
> DEVIATION: `useSessions` also has `loaded`, `reset()` (registered with the store registry) and `prune(projectIds)`. `wireStores` calls `prune` on `projects-changed`: the core deletes a removed project's sessions with it and emits no `session-removed`, so without it they would stay in the store and in `needsYouCount`. `App` loads sessions next to projects and hosts, and `FakeApi.projectRemove` drops the project's sessions the same way (no events).
> NOTE (M2-T05, 17/11): `FakeApi.failNext(method, message)` works for every method because all of them start with `this.log(...)`, which throws after logging; a method that does not log cannot be failed. `FakeApi.sessionCreate` follows the core (creature, `<repo parent>\.worktrees\<repo>\<slug>`, branch `demo/<slug>` for `git_username`, `a branch named … already exists` / `is already checked out` errors, folder projects have no worktree); `repoBranches` answers `[default, develop, feat/login, fix/rounding]` minus duplicates.

**Files:**
- Create:
  - `src-tauri/src/commands/sessions.rs`
  - `ui/src/state/sessions.ts`
  - `ui/src/state/wire.ts`: `export function wireStores(api: Api): () => void` subscribes every store to its events (`subscribeSessions(api)` here; the projects `projects-changed` listener moves in from `App`). `App` calls it once in an effect and calls the returned unsubscribe on unmount. **Every later milestone adds its listeners here**, never in `App`.
  - `ui/src/test/factories.ts`: `mkSession(partial)`, `mkWorktree(partial)`
  - `ui/src/state/sessions.test.ts`
  - `ui/src/ipc/fake.sessions.test.ts`
- Modify:
  - `src-tauri/src/main.rs` (register the commands)
  - `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts`
  - `ui/src/ipc/seed.ts`: sessions in every `SessionState`, spread over projects `a`/`b`/`c`. Include one pinned session, one parent with two children, one unread, and one with a note. These ids are fixed; later tests use them:

    | id | project | state | notes |
    |---|---|---|---|
    | `s-a1` | a | waiting_input | pinned, parent of `s-a2` and `s-a3`, chat, claude |
    | `s-a3` | a | done | child of `s-a1` |
    | `s-run` | a | working | chat, claude |
    | `s-wait` | b | waiting_input | unread, note "check totals" |
    | `s-perm` | b | needs_permission | chat, claude; its transcript ends with `permission_requested` `request_id: "req-1"`, tool `Bash`, input `{"command":"git push"}` |
    | `s-sleep` | c | sleeping | terminal mode, codex |

    `s-a2` is in a state not listed above (e.g. `error`); add one session each for the remaining states.
  - `docs/architecture/ARCHITECTURE.md` §6.1 (amendment 3)
- Test: the two `.test.ts` files above

**Interfaces:**
- Consumes: `SessionService` (M2-T04); `ProjectService` (`repo_branches` uses `repos` from it).
- Produces:
  - Tauri commands:
    - `sessions_list`, `session_create(input)`, `session_update(id, patch)`
    - `session_delete(id, delete_branch) -> bool`
    - `session_open(id) -> Vec<TranscriptItem>`, `session_mark_read(id)`, `session_mark_unread(id)`, `session_focus(id: Option<String>)`
    - `repo_branches(repo_id) -> Vec<String>`
  - `Api` methods:
    - `sessionsList(): Promise<Session[]>`
    - `sessionCreate(input: CreateSessionInput): Promise<Session>`
    - `sessionUpdate(id: string, patch: SessionPatch): Promise<Session>`
    - `sessionDelete(id: string, deleteBranch: boolean): Promise<boolean>`
    - `sessionOpen(id: string): Promise<TranscriptItem[]>`
    - `sessionMarkRead(id: string): Promise<void>`, `sessionMarkUnread(id: string): Promise<void>`
    - `sessionFocus(id: string | null): Promise<void>`
    - `repoBranches(repoId: string): Promise<string[]>`
  - `FakeApi` (this task adds them):
    - `failNext(method: keyof Api, message: string)`: the next call to that method rejects with `message`.
    - `fakeApi.sessions: Session[]`, mutable for tests (a getter over `seed.sessions`).
  - `ui/src/state/sessions.ts`:
    - `useSessions` with state `{ byId: Record<string, Session>; load(api: Api): Promise<void>; upsert(s: Session): void; remove(id: string): void }`.
    - `subscribeSessions(api: Api): () => void` listens to `session-changed` and `session-removed`.
    - Pure selectors, exported for tests:
      - `needsYouCount(list: Session[]): number` (`statusVisual` is `'attention'` or `'fail'`).
      - `visibleSessions(list: Session[], prefs: SidebarPrefs, hostFilter: string | null): Session[]`.
        - Filter: hide `Done` unless `prefs.show_done`; when `hostFilter` is set, keep only `host_id === hostFilter`.
        - Sort: pinned first. Then by `prefs.sort_by`:
          - `activity` → rank `attention 0, fail 1, Working 2, WaitingInput 3, Starting 4, Sleeping 5, Exited 6, Done 7`, ties by `updated_at` desc;
          - `recent` → `created_at` desc;
          - `name` → `title.localeCompare(…, 'vi')`.
  - `ui/src/features/sidebar/status.ts` `statusVisual(s: Session): 'work'|'attention'|'fail'|'done'|'idle'`:
    - `Working` → work;
    - `NeedsPermission`, or `WaitingInput && unread` → attention;
    - `Error` → fail;
    - `Done` → done;
    - everything else → idle.

- [x] **Step 1: Write the failing tests**

```ts
// ui/src/state/sessions.test.ts
import { needsYouCount, visibleSessions } from './sessions';
import { statusVisual } from '../features/sidebar/status';
import { mkSession } from '../test/factories'; // create: mkSession(partial) -> Session with sane defaults
const prefs = { group_by: 'project', sort_by: 'activity', layout: 'detailed', show_done: false, collapsed: false } as const;
test('statusVisual maps states', () => {
  expect(statusVisual(mkSession({ state: 'working' }))).toBe('work');
  expect(statusVisual(mkSession({ state: 'needs_permission' }))).toBe('attention');
  expect(statusVisual(mkSession({ state: 'waiting_input', unread: true }))).toBe('attention');
  expect(statusVisual(mkSession({ state: 'waiting_input', unread: false }))).toBe('idle');
  expect(statusVisual(mkSession({ state: 'error' }))).toBe('fail');
  expect(statusVisual(mkSession({ state: 'done' }))).toBe('done');
});
test('needsYouCount counts attention and fail', () => {
  expect(needsYouCount([mkSession({ state: 'error' }), mkSession({ state: 'needs_permission' }), mkSession({ state: 'working' })])).toBe(2);
});
test('visibleSessions hides done, filters host, pins first, activity order', () => {
  const a = mkSession({ id: 'a', state: 'working' }), b = mkSession({ id: 'b', state: 'needs_permission' }),
        c = mkSession({ id: 'c', state: 'sleeping', pinned: true }), d = mkSession({ id: 'd', state: 'done' }),
        e = mkSession({ id: 'e', state: 'error', host_id: 'wsl-1' });
  expect(visibleSessions([a, b, c, d, e], prefs, null).map(s => s.id)).toEqual(['c', 'b', 'e', 'a']);
  expect(visibleSessions([a, b, c, d, e], { ...prefs, show_done: true }, 'wsl-1').map(s => s.id)).toEqual(['e']);
  expect(visibleSessions([mkSession({ id: 'x', title: 'Ă' }), mkSession({ id: 'y', title: 'A' })], { ...prefs, sort_by: 'name' }, null).map(s => s.id)).toEqual(['y', 'x']);
});
test('store applies session-changed and session-removed', async () => {
  const api = new FakeApi(defaultSeed()); const { useSessions, subscribeSessions } = await import('./sessions');
  await useSessions.getState().load(api); const off = subscribeSessions(api);
  const first = Object.values(useSessions.getState().byId)[0];
  api.emit('session-changed', { ...first, title: 'renamed' });
  expect(useSessions.getState().byId[first.id].title).toBe('renamed');
  api.emit('session-removed', { id: first.id }); expect(useSessions.getState().byId[first.id]).toBeUndefined(); off();
});
```

```ts
// ui/src/ipc/fake.sessions.test.ts
test('FakeApi create → list → delete round trip and failNext', async () => {
  const api = new FakeApi(defaultSeed()); const before = (await api.sessionsList()).length;
  const s = await api.sessionCreate({ project_id: 'a', agent: 'claude', mode: 'chat' } as CreateSessionInput);
  expect((await api.sessionsList()).length).toBe(before + 1); expect(s.state).toBe('starting');
  api.failNext('sessionCreate', 'branch already exists');
  await expect(api.sessionCreate({ project_id: 'a' } as CreateSessionInput)).rejects.toThrow('branch already exists');
  expect(await api.sessionDelete(s.id, true)).toBe(true);
});
```

- [x] **Step 2: Run them and confirm they fail**

Run: `npm --prefix ui test -- src/state/sessions.test.ts src/ipc/fake.sessions.test.ts`
Expected: `Failed to resolve import "./sessions"`.

- [x] **Step 3: Implement**
  - The commands (each one line into `state.core.sessions`).
  - Regenerate the bindings.
  - The `Api` and `TauriApi` methods.
  - `FakeApi`: `sessionCreate` makes a `Session` with a creature from a short local list, `state: 'starting'`, and emits `session-changed`.
  - The store, selectors and `wireStores`.
  - `ui/src/test/factories.ts` `mkSession`, `mkWorktree`.

- [x] **Step 4: Run the tests and confirm they pass**

Run: `npm --prefix ui test -- src/state/sessions.test.ts src/ipc/fake.sessions.test.ts`
Expected: 5 passed.

- [x] **Step 5: `npm run check`, then commit**

```bash
git add src-tauri ui/src docs/architecture/ARCHITECTURE.md
git commit -m "feat(M2-T05): session commands, FakeApi sessions, useSessions store"
```

---

### Task M2-T06: Create worktree dialog (1:1 with the reference app; every field takes effect)

> DEVIATION: a `useSettings` store (`ui/src/state/settings.ts`, `settings: Settings | null`, filled by `App` and kept by `settings-changed` in `wireStores`) is added: the dialog reads `default_agent` and `default_mode` from it, and T07 (sidebar options) and T09 (agent pill) read the rest. The plan names only `Api.settingsGet`/`settingsSet`; writes still go through `Api.settingsSet`. ARCHITECTURE.md §9 lists it.

> DEVIATION: the failure box sits above the Create button inside the footer (the reference app §1.2), not under it; the footer is outside the scrolling body, so the message is always in view. Ctrl+Enter is caught by a `keydown` handler on a wrapper around the portal (React bubbles the portal's keys to it), not by `useHotkey`, so it cannot fire for a dialog stacked above this one ("Add project"). Ctrl+N is a chord, so it also works while typing (`allowInInput`).

> NOTE (M2-T06, 17/11): the dialog stays open under "Add project" (the + or the last Project option) and follows `useUi.createDialog.projectId` when `projectsAdded` reopens it with the new project, so what was typed survives. `openDialog` in `CreateWorktreeDialog.test.tsx` renders the dialog alone (with `<App />` the sidebar's "Tạo worktree mới cho …" buttons also match `/Tạo/`) and calls `cleanup()` first: a tree left mounted would open too, since the stores are shared.

**Files:**
- Create:
  - `ui/src/features/create/CreateWorktreeDialog.tsx`
  - `ui/src/features/create/smart.ts`
  - `ui/src/features/create/create.css`
  - `ui/src/features/create/CreateWorktreeDialog.test.tsx`
  - `ui/src/features/create/smart.test.ts`
- Modify:
  - `ui/src/app/App.tsx`: mount the dialog; register hotkey `Ctrl+N` → `openCreate({ projectId: current project })`. It must not fire with an overlay open, via the M0-T08 guard.
  - `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts`
- Test: the two test files above

**Interfaces:**
- Consumes:
  - `Api.projectsList`, `Api.hostsList`, `Api.repoBranches`, `Api.sessionCreate`, `Api.settingsGet`, `Api.settingsSet`
  - `useProjects`, `useSessions`, `useUi`, `Modal`, `useHotkey`
  - `useUi.createDialog`, `openCreate`, `closeCreate` (M0-T06); the add-project opener `useUi.getState().openDialog({ kind: 'addProject', returnTo: 'createWorktree' })` (M1-T08 reopens the create dialog with the new project).
- Produces:
  - `export function CreateWorktreeDialog(): JSX.Element | null` (reads `useUi.createDialog`)
  - `export function resolveSmart(text: string, branches: string[], ticketPattern: string | null): { name?: string; branch?: string }`
    - Exact branch match → `{ branch: text }`.
    - Else ticket match → `{ name: <first match> }`.
    - Else non-empty → `{ name: text }`.
    - Else `{}`.
  - `export function defaultBase(branches: string[], defaultBranch: string): string` (`develop` if present, else `defaultBranch`)

Dialog layout and copy follow DESIGN.md "New session dialog" and `docs/reference/reference-ui-spec.md` §1. The fields:

1. Project select, with a small "+ Add project" and a last option "+ Add a new project…".
2. Run on (enabled hosts only).
3. Repo select (group projects only).
4. "Create from [Optional]": Branch-from chip select, tabs Smart · Branch · Name, one input + `<datalist>` of branches.
5. "Agent [Optional]": Claude Code · Codex · Blank Terminal, a "Set as default" checkbox, a gear that opens Settings › Agents via `useUi.openSettings('agents')`, and a Messages | Terminal segment (hidden for Blank Terminal).
6. Advanced toggle: Branch name (`feature/my-branch`), Parent worktree (sessions of the selected project), Note.
7. Footer: one button "Create Ctrl ↵".

Build `CreateSessionInput` from the form:
- Branch tab → `branch = text`.
- Name tab → `name = text`.
- Smart → `resolveSmart`.
- Advanced Branch name, when non-empty, overrides `branch`.
- `base_ref` = the chip value.
- Blank Terminal forces `mode = 'terminal'`.

On success: close, `useUi.openSession(session.id)` (M2-T09 provides `openSession`; until then set `currentSessionId` and `view = 'chat'`), then `settingsSet` for `default_agent` (when "Set as default" is ticked) and `default_mode`.

On failure: an inline error under the footer (`role="alert"`); the dialog stays open.

- [x] **Step 1: Write the failing tests**

```ts
// smart.test.ts
test('smart_existing_branch_checks_out', () => expect(resolveSmart('feat/x', ['main', 'feat/x'], null)).toEqual({ branch: 'feat/x' }));
test('smart ticket', () => expect(resolveSmart('fix STT-69 total', ['main'], 'STT-\\d+')).toEqual({ name: 'STT-69' }));
test('smart free text', () => expect(resolveSmart('Sửa tổng', ['main'], null)).toEqual({ name: 'Sửa tổng' }));
test('smart empty', () => expect(resolveSmart('  ', ['main'], null)).toEqual({}));
test('defaultBase prefers develop', () => { expect(defaultBase(['main', 'develop'], 'main')).toBe('develop'); expect(defaultBase(['main'], 'main')).toBe('main'); });
```

```tsx
// CreateWorktreeDialog.test.tsx — helper: openDialog(api) renders <App/> or the dialog with useUi.openCreate({projectId:'a'})
const lastCreate = (api: FakeApi) => api.calls.filter(c => c.name === 'sessionCreate').at(-1)!.args[0] as CreateSessionInput;
test('empty form creates with defaults (all optional)', async () => {
  const { api, user } = await openDialog();
  await user.click(screen.getByRole('button', { name: /Tạo|Create/ }));
  expect(lastCreate(api)).toMatchObject({ project_id: 'a', agent: 'claude', mode: 'chat', base_ref: 'develop' });
  expect(lastCreate(api).name).toBeUndefined();
});
// AUDIT bug #7 — one test per field: the value reaches CreateSessionInput
test('field: Branch from → base_ref', async () => { const { api, user } = await openDialog(); await user.selectOptions(screen.getByLabelText(/Từ nhánh|Branch from/), 'main'); await submit(user); expect(lastCreate(api).base_ref).toBe('main'); });
test('field: Name tab → name', async () => { const { api, user } = await openDialog(); await user.click(screen.getByRole('tab', { name: /Tên|Name/ })); await user.type(nameInput(), 'Sửa tổng'); await submit(user); expect(lastCreate(api).name).toBe('Sửa tổng'); });
test('field: Branch tab → branch', async () => { const { api, user } = await openDialog(); await user.click(screen.getByRole('tab', { name: /Nhánh|Branch/ })); await user.type(nameInput(), 'feat/x'); await submit(user); expect(lastCreate(api).branch).toBe('feat/x'); });
test('field: Agent → agent', async () => { const { api, user } = await openDialog(); await user.selectOptions(screen.getByLabelText('Agent'), 'codex'); await submit(user); expect(lastCreate(api).agent).toBe('codex'); });
test('field: Mode → mode', async () => { const { api, user } = await openDialog(); await user.click(screen.getByRole('radio', { name: 'Terminal' })); await submit(user); expect(lastCreate(api).mode).toBe('terminal'); });
test('field: Blank Terminal forces terminal and hides mode', async () => { const { api, user } = await openDialog(); await user.selectOptions(screen.getByLabelText('Agent'), 'blank'); expect(screen.queryByRole('radio', { name: 'Terminal' })).toBeNull(); await submit(user); expect(lastCreate(api)).toMatchObject({ agent: 'blank', mode: 'terminal' }); });
test('field: Run on → host_id', async () => { const { api, user } = await openDialog(); await user.selectOptions(screen.getByLabelText(/Chạy trên|Run on/), 'local'); await submit(user); expect(lastCreate(api).host_id).toBe('local'); });
test('field: Parent → parent_id', async () => { const { api, user } = await openDialog(); await openAdvanced(user); await user.selectOptions(screen.getByLabelText(/Worktree cha|Parent worktree/), 's-a1'); await submit(user); expect(lastCreate(api).parent_id).toBe('s-a1'); });
test('field: Note → note', async () => { const { api, user } = await openDialog(); await openAdvanced(user); await user.type(screen.getByLabelText(/Ghi chú|Note/), 'xem lại'); await submit(user); expect(lastCreate(api).note).toBe('xem lại'); });
test('field: Advanced branch name overrides', async () => { const { api, user } = await openDialog(); await openAdvanced(user); await user.type(screen.getByLabelText(/Tên nhánh|Branch name/), 'feature/my'); await submit(user); expect(lastCreate(api).branch).toBe('feature/my'); });
test('Set as default persists default_agent and mode', async () => { const { api, user } = await openDialog(); await user.selectOptions(screen.getByLabelText('Agent'), 'codex'); await user.click(screen.getByLabelText(/Đặt làm mặc định|Set as default/)); await submit(user);
  expect(api.calls.some(c => c.name === 'settingsSet' && (c.args[0] as any).default_agent === 'codex')).toBe(true); });
test('keys: Enter in name focuses Agent, Enter on Agent creates, Ctrl+Enter creates, Esc closes', async () => {
  const { api, user } = await openDialog(); await user.type(nameInput(), 'x{Enter}');
  expect(screen.getByLabelText('Agent')).toHaveFocus(); await user.keyboard('{Enter}');
  expect(api.calls.filter(c => c.name === 'sessionCreate')).toHaveLength(1);
  const r2 = await openDialog(); await r2.user.keyboard('{Control>}{Enter}{/Control}'); expect(r2.api.calls.some(c => c.name === 'sessionCreate')).toBe(true);
  const r3 = await openDialog(); await r3.user.keyboard('{Escape}'); expect(screen.queryByRole('dialog')).toBeNull();
});
test('git error shows inline and keeps the dialog open', async () => {
  const { api, user } = await openDialog(); api.failNext('sessionCreate', 'fatal: a branch named x already exists'); await submit(user);
  expect(screen.getByRole('alert')).toHaveTextContent('already exists'); expect(screen.getByRole('dialog')).toBeInTheDocument();
});
test('Ctrl+N does not open while another overlay is open', async () => {
  const { user } = renderWithApi(<App />); useOverlayStore.getState().openOverlay('palette'); await user.keyboard('{Control>}n{/Control}');
  expect(screen.queryByRole('dialog', { name: /Tạo worktree|Create worktree/ })).toBeNull();
});
```

- [x] **Step 2: Run them and confirm they fail**

Run: `npm --prefix ui test -- src/features/create`
Expected: `Failed to resolve import "./smart"`.

- [x] **Step 3: Implement**
  - `smart.ts`, then the dialog. Load branches with `repoBranches` whenever the project or repo changes. "Agent" is the label of the agent `<select>`; the Mode segment is a `radiogroup`.
  - Port the CSS from the mockup's `.modal.orc` rules into `create.css` using tokens.
  - i18n keys go under `create.*`.

- [x] **Step 4: Run the tests and confirm they pass**

Run: `npm --prefix ui test -- src/features/create`
Expected: 19 passed.

- [x] **Step 5: `npm run check`, then commit**

```bash
git add ui/src
git commit -m "feat(M2-T06): Create worktree dialog with every field wired"
```

---

### Task M2-T07: Two-line session cards, Workspaces header, options menu

> NOTE (M2-T05, 17/11): the seed sessions are in `ipc/seed.ts`: `s-a1`, `s-a2`, `s-a3`, `s-run` (project a), `s-wait`, `s-perm` (b), `s-sleep`, `s-start`, `s-exit` (c). `s-a1` is the pinned one; the sketch below that calls `s-a3` pinned is wrong (`s-a3` is `done`, so hidden unless `show_done`). `s-wait` has ticket `UAT-95` and note "check totals". `App` loads `useSessions` too, so a test that renders `<Sidebar />` alone must load it (`await act(() => useSessions.getState().load(api))`), like projects and hosts.

> DEVIATION: `SessionCard` takes an optional `childCount` (how many sessions are nested under it in the list it is drawn in) for the "N con" chip; the plan's props have no way to know it. `cardTree` follows grandchildren and shows a parent cycle instead of dropping them (a session never disappears).
> DEVIATION: the card itself turns right click, the Menu key and Shift+F10 into `onContextMenu(id, x, y)` (the plan puts that in T08), because the prop would otherwise be dead here. `Sidebar` passes a no-op marked `// M2-T08 opens the session menu here`; T08 only adds the menu. Show finished is a `menuitemradio` with a check (the `Menu` has no checkbox role), as the plan words it.
> NOTE (M2-T07, 17/11): the options menu saves through `saveSidebarPrefs(api, patch)` in `state/settings.ts`: it reads `settings.sidebar` fresh (so the rail's `collapsed` flag survives) and puts the result in `useSettings`, so a `<Sidebar />` rendered without `wireStores` still updates. Group by Status and None list only the sessions of projects that are in the sidebar (a hidden project's sessions stay out) and bucket by `work_status`; the visibility rule is the session's `state` (`done` is hidden unless Show finished), so a session moved to Done by hand still shows, in the Done group. The Split view badge counts every session; `aria-describedby` carries the count, `aria-label` stays "Xem song song". `--badge` (#ff3b30, the DESIGN token) is new in `tokens.css`.

> NOTE (M1-T07, 17/11): `App` loads `useProjects` and `useHosts`; `Sidebar` does not. Tests here that render `<Sidebar />` alone have to load them first (`await act(() => useProjects.getState().load(api))` and the same for `useHosts`) or render `<App />`. `ProjectRow` already takes `needsYou?: number` (renders nothing at 0) and `HostsSection` draws no count yet: add the `.hc` count there. Rows start collapsed (`useUi.openProjects` is empty).

**Files:**
- Create:
  - `ui/src/features/sidebar/SessionCard.tsx`, `ui/src/features/sidebar/WorkspacesHeader.tsx`
  - `ui/src/features/sidebar/cards.css`
  - `ui/src/features/sidebar/SessionCard.test.tsx`, `ui/src/features/sidebar/Sidebar.sessions.test.tsx`
- Modify:
  - `ui/src/features/sidebar/Sidebar.tsx` (from M1-T07): render the header and sessions under each project, or the status groups, or a flat list, per `settings.sidebar.group_by`. The Split view badge uses `needsYouCount`.
  - `ui/src/ui/Icon.tsx`: add `pin`, `sliders`, `folder` if missing.
  - `ProjectRow` and `HostsSection` (from M1-T07): the project's needs-you badge = `needsYouCount` of its sessions; each host's count = its sessions that are not `done`; the project ⋯ menu's Show/Hide finished (`useUi.showDoneProjects`) shows that project's `done` sessions even when `settings.sidebar.show_done` is off. Tests in `Sidebar.sessions.test.tsx`: `project_badge_counts_needs_you`, `host_count_excludes_done`, `per_project_show_finished`.
  - The i18n files.
- Test: the two test files above

**Interfaces:**
- Consumes:
  - `useSessions`, `visibleSessions`, `needsYouCount`, `statusVisual` (M2-T05)
  - `useProjects`, `useUi.hostFilter`, `Api.settingsSet`, `Menu` (M0-T08)
  - The sidebar prefs from `settings.sidebar`
- Produces:
  - `export function SessionCard(props: { session: Session; child?: boolean; showProject?: boolean; layout: 'detailed'|'compact'; onOpen(id: string): void; onContextMenu(id: string, x: number, y: number): void })`
    - Root: `<button class="ns wc {layout} {unread} {child}" data-session-id>`.
    - Status icon: `<span class="wst {visual}" aria-hidden>`.
    - Line 1: optional visually-hidden "Chưa đọc:/Unread:", the title, and a pin icon when pinned.
    - Line 2 (detailed only): branch (monospace, ellipsis), ticket chip, note icon with `title=note`, "N con/children".
    - `title` attribute = `"<title> · <state label>"` (S-GL-7).
  - `export function WorkspacesHeader(props: { hostName?: string })` with three buttons:
    - options: aria-label "Tuỳ chọn workspace / Workspace options"
    - add project: opens M1's add-project flow
    - new: `openCreate()`
  - `export function cardTree(list: Session[]): { session: Session; child: boolean }[]`: each parent followed by its children that are also in the list. Orphans (parent not in the list) render as top level.

Options menu (S-SB-4) items, each a radio `MenuItem` with `checked`; selecting one calls `settingsSet({ sidebar: { ...prefs, <key>: value } })`:
- Group by: Project / Status / None
- Sort by: Agent activity / Recent / Name
- Card layout: Detailed / Compact
- Show finished: toggle

Group by Status renders headers Todo / In progress / In review / Done with counts, keyed by `work_status`.

- [x] **Step 1: Write the failing tests**

```tsx
test('detailed card shows title, branch, chips, tooltip label', () => {
  renderWithApi(<SessionCard session={mkSession({ title: 'UAT-95', note: 'n', ticket: 'UAT-95', worktree: mkWorktree({ branch: 'fix/total' }) })} layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />);
  const b = screen.getByRole('button', { name: /UAT-95/ });
  expect(b).toHaveTextContent('fix/total'); expect(b).toHaveAttribute('title', expect.stringMatching(/UAT-95 · /));
  expect(within(b).getByTitle('n')).toBeInTheDocument();
});
test('unread card is bold and announces Unread', () => {
  renderWithApi(<SessionCard session={mkSession({ unread: true })} layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />);
  const b = screen.getByRole('button'); expect(b.className).toMatch(/unread/); expect(b).toHaveTextContent(/Chưa đọc:|Unread:/);
});
test('compact hides line 2', () => {
  renderWithApi(<SessionCard session={mkSession({ worktree: mkWorktree({ branch: 'fix/total' }) })} layout="compact" onOpen={vi.fn()} onContextMenu={vi.fn()} />);
  expect(screen.getByRole('button')).not.toHaveTextContent('fix/total');
});
test('working status renders spinner class with a text label', () => {
  renderWithApi(<SessionCard session={mkSession({ state: 'working', title: 'T' })} layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />);
  expect(document.querySelector('.wst.work')).not.toBeNull(); expect(screen.getByRole('button')).toHaveAttribute('title', expect.stringMatching(/Đang làm|Working/));
});
test('cardTree nests children after parents and keeps orphans', () => {
  const p = mkSession({ id: 'p' }), c = mkSession({ id: 'c', parent_id: 'p' }), o = mkSession({ id: 'o', parent_id: 'gone' });
  expect(cardTree([c, p, o]).map(x => [x.session.id, x.child])).toEqual([['p', false], ['c', true], ['o', false]]);
});
// Sidebar.sessions.test.tsx — cards render only under expanded projects, so every test expands them first:
// const expandAll = () => act(() => useUi.setState({ openProjects: new Set(['a', 'b', 'c']) }));  (call it right after renderWithApi)
test('pinned sessions come first under a project', async () => { /* seed: project a with pinned 's-a3' */ renderWithApi(<Sidebar />);
  const cards = await screen.findAllByRole('button', { name: /./ }).then(bs => bs.filter(b => b.dataset.sessionId));
  expect(cards[0].dataset.sessionId).toBe('s-a3'); });
test('options menu: group by status shows status headers with counts and persists', async () => {
  const { api, user } = renderWithApi(<Sidebar />); await user.click(screen.getByRole('button', { name: /Tuỳ chọn workspace|Workspace options/ }));
  await user.click(screen.getByRole('menuitemradio', { name: /Trạng thái|Status/ }));
  expect(api.calls.some(c => c.name === 'settingsSet' && (c.args[0] as any).sidebar.group_by === 'status')).toBe(true);
  expect(await screen.findByText(/Đang làm|In progress/)).toBeInTheDocument();
});
test('Split view badge equals needsYouCount', async () => { renderWithApi(<Sidebar />);
  expect(await screen.findByTestId('splitview-badge')).toHaveTextContent(String(needsYouCount(defaultSeed().sessions))); });
test('host filter narrows cards and labels header', async () => { renderWithApi(<Sidebar />); useUi.setState({ hostFilter: 'local' });
  expect(await screen.findByText(/trên DESKTOP-DEMO/)).toBeInTheDocument(); });
test('clicking a card opens it', async () => { const { user } = renderWithApi(<Sidebar />); const card = (await screen.findAllByRole('button')).find(b => b.dataset.sessionId)!;
  await user.click(card); expect(useUi.getState().currentSessionId).toBe(card.dataset.sessionId); });
```

- [x] **Step 2: Run them and confirm they fail**

Run: `npm --prefix ui test -- src/features/sidebar`
Expected: `Failed to resolve import "./SessionCard"`.

- [x] **Step 3: Implement**
  - The components and `cardTree`.
  - Port the CSS for `.wst`, `.ns.wc`, `.w1`, `.w2`, `.wck`, `.wsh`, `.wgh` from the mockup's "redesign 16/11" block into `cards.css`. Wrap the spinner animation in `prefers-reduced-motion`.

- [x] **Step 4: Run the tests and confirm they pass**

Run: `npm --prefix ui test -- src/features/sidebar`
Expected: all tests pass, including M1's.

- [x] **Step 5: `npm run check`, then commit** with `feat(M2-T07): two-line session cards, Workspaces header, options menu`.

---

### Task M2-T08: Session right-click menu, Edit details, two-step delete

> DEVIATION: `EditDetails` is a `Modal` (the reference app's own "Edit Details…" is a dialog), not the mockup's inline popover form: a focus trap and Esc for free. It sends only the fields that changed, because a new title ends the automatic rename from the first message and a note alone must not do that; an empty name keeps the old one.

> DEVIATION: `SessionMenu` opens `EditDetails` and `DeleteSessionDialog` itself (the interface has no callbacks for them): the menu closes, the dialog takes over, and the owner's `onClose` runs only when the dialog closes. A session without a worktree (a folder project) gets "Remove session" wording and no branch box, and no Copy branch name item, since there is no branch; the plan's delete test (a worktree-less session with a branch box) therefore uses a session with a worktree, and a second test covers the folder case.

> NOTE (M2-T08, 17/11): `wireStores` empties `useUi.currentSessionId` when the open session is deleted (`session-removed`), so the chat view (T09) shows its empty state. `ac-core::open::open_in_editor` runs `code.cmd <path>` and returns without waiting; any other spawn error reads "could not start VS Code: …". The clipboard is user-event's stub in tests: spy with `vi.spyOn(navigator.clipboard, "writeText")` after `renderWithApi` (assigning `navigator.clipboard` before it is overwritten by `userEvent.setup()`).

**Files:**
- Create:
  - `ui/src/features/sidebar/SessionMenu.tsx`, `ui/src/features/sidebar/EditDetails.tsx`, `ui/src/features/sidebar/DeleteSessionDialog.tsx`
  - `ui/src/features/sidebar/SessionMenu.test.tsx`
  - `crates/ac-core/src/open.rs`: `pub fn open_in_editor(path: &Path) -> Result<()>` = `open_with("code.cmd", path)`. Private `fn open_with(program: &str, path: &Path) -> Result<()>` runs `proc::cmd(program).arg(path).spawn()`; on Windows `code` is a `.cmd` shim, which `Command` does not find without the extension. `io::ErrorKind::NotFound` → `CoreError::Process("VS Code (code) not found on PATH")`. Unit test `open_in_editor_reports_missing_code` calls `open_with("definitely-missing-xyz.cmd", ...)`.
  - `src-tauri/src/commands/system.rs`: `open_in_editor(path)` → `ac_core::open::open_in_editor`.
- Modify:
  - `SessionCard.tsx`: `onContextMenu` on right-click, the ContextMenu key, and Shift+F10.
  - `Sidebar.tsx`
  - `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts`: add `openInEditor(path: string): Promise<void>`.
  - `docs/architecture/ARCHITECTURE.md` §6.1 (amendment 4)
  - The i18n files
- Test: `SessionMenu.test.tsx`

**Interfaces:**
- Consumes:
  - `Menu`, `MenuItem`, `Modal`, `flash` (M0-T08)
  - `Api.sessionMarkRead/sessionMarkUnread/sessionUpdate/sessionDelete/openInEditor`
  - `useUi.openCreate({ projectId, parentId })` (M2-T06)
- Produces:
  - `export function SessionMenu(props: { session: Session; x: number; y: number; onClose(): void })`
  - `export function EditDetails(props: { session: Session; onClose(): void })`
  - `export function DeleteSessionDialog(props: { session: Session; onClose(): void })`

Menu items, in this order (S-SB-7):
1. head: the title
2. Mark read / Mark unread (label depends on `session.unread`)
3. Edit details…
4. Pin / Unpin
5. sep, head "Move to status", then 4 radio items for `work_status`
6. sep
7. Open in VS Code
8. Copy path (`session.cwd`)
9. Copy branch name
10. New child worktree…
11. sep
12. Delete… (danger)

Sleep / Wake are added to this menu by M4 (`session_sleep`/`session_wake` do not exist yet). Leave a comment `// M4 adds Sleep/Wake here`.

Copy uses `navigator.clipboard.writeText`, then `flash("Đã sao chép: …")`.

Delete opens `DeleteSessionDialog`:
- text: "Delete worktree <cwd>?"
- checkbox: "Also delete branch <branch> (only if merged)"
- buttons: Cancel, red "Delete".

On success: `flash` "Deleted" plus, when it returned `false` with the checkbox ticked, "Branch kept: not fully merged". On error: `flash(error)` and the dialog stays.

- [x] **Step 1: Write the failing tests**

```tsx
const open = async (s = mkSession({ id: 's1', title: 'T', cwd: 'C:\\wt\\t', worktree: mkWorktree({ branch: 'me/t' }) })) => {
  const r = renderWithApi(<SessionMenu session={s} x={10} y={10} onClose={vi.fn()} />); return { ...r, s }; };
test('items in order', async () => { await open();
  expect(screen.getAllByRole(/menuitem|menuitemradio/).map(i => i.textContent)).toEqual(expect.arrayContaining([expect.stringMatching(/Đánh dấu chưa đọc|Mark unread/), expect.stringMatching(/Sửa chi tiết|Edit details/), expect.stringMatching(/Ghim|Pin/), expect.stringMatching(/Xoá|Delete/)])); });
test('mark read/unread calls the right api', async () => { const { api, user } = await open(); await user.click(screen.getByRole('menuitem', { name: /chưa đọc|unread/i })); expect(api.calls.at(-1)!.name).toBe('sessionMarkUnread'); });
test('pin toggles via sessionUpdate', async () => { const { api, user } = await open(); await user.click(screen.getByRole('menuitem', { name: /Ghim|Pin/ })); expect(api.calls.at(-1)).toMatchObject({ name: 'sessionUpdate', args: ['s1', { pinned: true }] }); });
test('move to status', async () => { const { api, user } = await open(); await user.click(screen.getByRole('menuitemradio', { name: /Đang review|In review/ })); expect(api.calls.at(-1)).toMatchObject({ name: 'sessionUpdate', args: ['s1', { work_status: 'in_review' }] }); });
test('copy path writes clipboard', async () => { const w = vi.fn().mockResolvedValue(undefined); Object.assign(navigator, { clipboard: { writeText: w } });
  const { user } = await open(); await user.click(screen.getByRole('menuitem', { name: /Sao chép đường dẫn|Copy path/ })); expect(w).toHaveBeenCalledWith('C:\\wt\\t'); });
test('open in VS Code', async () => { const { api, user } = await open(); await user.click(screen.getByRole('menuitem', { name: /VS Code/ })); expect(api.calls.at(-1)).toMatchObject({ name: 'openInEditor', args: ['C:\\wt\\t'] }); });
test('new child opens create dialog with parent', async () => { const { user } = await open(); await user.click(screen.getByRole('menuitem', { name: /Worktree con|child worktree/i }));
  expect(useUi.getState().createDialog).toMatchObject({ open: true, parentId: 's1' }); });
test('edit details saves title and note', async () => { const { api, user } = renderWithApi(<EditDetails session={mkSession({ id: 's1', title: 'T' })} onClose={vi.fn()} />);
  await user.clear(screen.getByLabelText(/Tên hiển thị|Display name/)); await user.type(screen.getByLabelText(/Tên hiển thị|Display name/), 'Mới');
  await user.type(screen.getByLabelText(/Ghi chú|Notes/), 'gc'); await user.click(screen.getByRole('button', { name: /Lưu|Save/ }));
  expect(api.calls.at(-1)).toMatchObject({ name: 'sessionUpdate', args: ['s1', { title: 'Mới', note: 'gc' }] }); });
test('delete is two-step with branch checkbox', async () => { const s = mkSession({ id: 's1', cwd: 'C:\\wt\\t' });
  const { api, user } = renderWithApi(<DeleteSessionDialog session={s} onClose={vi.fn()} />);
  expect(screen.getByText(/C:\\wt\\t/)).toBeInTheDocument(); await user.click(screen.getByRole('checkbox'));
  await user.click(screen.getByRole('button', { name: /^(Xoá|Delete)$/ })); expect(api.calls.at(-1)).toMatchObject({ name: 'sessionDelete', args: ['s1', true] }); });
test('delete_error_is_flashed', async () => { const { api, user } = renderWithApi(<><DeleteSessionDialog session={mkSession({ id: 's1' })} onClose={vi.fn()} /><Flash /></>);
  api.failNext('sessionDelete', 'contains modified or untracked files'); await user.click(screen.getByRole('button', { name: /^(Xoá|Delete)$/ }));
  expect(await screen.findByRole('status')).toHaveTextContent('modified or untracked'); expect(screen.getByRole('dialog')).toBeInTheDocument(); });
test('Shift+F10 on a card opens the menu', async () => { const { user } = renderWithApi(<Sidebar />); const card = (await screen.findAllByRole('button')).find(b => b.dataset.sessionId)!;
  card.focus(); await user.keyboard('{Shift>}{F10}{/Shift}'); expect(screen.getByRole('menu')).toBeInTheDocument(); });
```

- [x] **Step 2: Run them and confirm they fail**

Run: `npm --prefix ui test -- src/features/sidebar/SessionMenu.test.tsx`
Expected: `Failed to resolve import "./SessionMenu"`.

- [x] **Step 3: Implement** the three components, `open_in_editor` with its `Api`/`FakeApi` methods, and the card's keyboard and context-menu wiring.

- [x] **Step 4: Run the tests and confirm they pass**

Run: `npm --prefix ui test -- src/features/sidebar`
Expected: all tests pass.

- [x] **Step 5: `npm run check`, then commit** with `feat(M2-T08): session context menu, edit details, two-step delete, open in editor`.

---

### Task M2-T09: Chat view skeleton: header, tabs, opening a session

> DEVIATION: `openSession` also picks the tab and expands the session's project when the session reaches `useSessions` after the call (a `useSessions.subscribe` that removes itself): the plan's first test calls it right after `renderWithApi(<App />)`, before `App` has loaded the sessions, and the start-up restore of M9-T04 will do the same. Expanding the project (DESIGN "Opening a session expands its project") lives here now, so the Create dialog no longer does it. `setView` and `openSettings` tell the core the chat is off screen only when a session is open, and `setView("chat")` focuses it again.

> DEVIATION: `subscribeTranscript` is defined in `state/transcript.ts` and called from `wireStores` (the plan says `wire.ts` adds it, which it does); `append` ignores a `seq` the session already has, because an event can reach the UI after the `sessionOpen` call that already returned its item. `ChatView` itself shows the `main.empty` message when there is no session, so `App` renders `<ChatView />` for the whole chat view. The agent labels are `agent.claude|codex|blank`, shared with the Create dialog (it had its own).

> NOTE (M2-T09, 17/11): the slots are `<div class="chat-body" data-testid="chat-body">` (with a `<p class="chat-empty">` to replace), `<div class="chat-slot" data-testid="terminal-slot">` and `<div class="chat-slot" data-testid="changes-slot">`, each a flex column with `min-height: 0` and rendered only while its tab is selected (`useUi.chatTab`). `ChatView` reads the session from `useSessions`: a test that renders it alone loads the store first (`await useSessions.getState().load(api)`), unlike the sketches in M4, which assume it is there.
> DEVIATION (17/11/2026, user decision): the tab strip and `useUi.chatTab` of this task are gone. The header has no tabs; `ChatView` shows what the session was created as, `data-testid="chat-body"` for a chat session or `"terminal-slot"` for a terminal one, and a diff viewer (`useUi.viewer`, `DiffPage`) in their place when a file is picked in the Details pane. `"changes-slot"` no longer exists: Changes is the Details pane's tab (S-DT-2). See ARCHITECTURE §9.

**Files:**
- Create:
  - `ui/src/features/chat/ChatView.tsx`, `ui/src/features/chat/ChatHeader.tsx`, `ui/src/features/chat/chat.css`
  - `ui/src/state/transcript.ts`
  - `ui/src/features/chat/ChatView.test.tsx`
- Modify:
  - `ui/src/state/ui.ts`: add `chatTab: 'chat'|'terminal'|'changes'` and `setChatTab`; extend the existing `openSession(id)` and `setView(view)` (M0-T06) as below.
  - `ui/src/state/wire.ts`: add `subscribeTranscript(api)`.
  - `ui/src/app/App.tsx`: render `ChatView` when `view === 'chat'`.
  - The i18n files
- Test: `ChatView.test.tsx`

**Interfaces:**
- Consumes: `Api.sessionOpen`, `Api.sessionFocus`, `useSessions`, `useProjects`, `settings.default_agent`.
- Produces (M3, M4 and M6 build on these):
  - `useUi.openSession(id)`:
    - sets `currentSessionId` and `view = 'chat'`;
    - sets `chatTab = session.mode === 'terminal' ? 'terminal' : 'chat'`;
    - calls `useTranscript.getState().fetch(currentApi(), id)`.
  - `useUi.setView(v)`: when leaving `'chat'`, calls `currentApi().sessionFocus(null)`.
  - `ui/src/state/transcript.ts`:
    - `useTranscript` with `{ bySession: Record<string, TranscriptItem[]>; load(id: string, items: TranscriptItem[]): void; fetch(api: Api, id: string): Promise<void> /* load(id, await api.sessionOpen(id)) */; append(id: string, item: TranscriptItem): void; reset(): void }`. M4-T08 **modifies** this store (adds drafts); it does not redefine it;
    - `subscribeTranscript(api): () => void` handles `transcript-appended`.
  - `export function ChatView(props: { sessionId?: string }): JSX.Element` (defaults to `useUi.currentSessionId`; M7's split view passes an id) with three tab panels:
    - `chat`: `<div data-testid="chat-body">`, which M4 fills; until then an empty state "Chưa có tin nhắn / No messages yet".
    - `terminal`: `<div data-testid="terminal-slot">`, which M3-T04 fills.
    - `changes`: `<div data-testid="changes-slot">`, which M6-T03 fills.
  - `export function ChatHeader(props: { session: Session })`:
    - avatar, title, state chip (text label + colour per `statusVisual`);
    - branch pill with `title="<cwd> · from <base_ref>"`;
    - agent pill when `session.agent !== settings.default_agent`;
    - `role="tablist"` with Chat / Terminal / Changes;
    - Details toggle (sets `useUi.detailsOpen`).
    - Stop and Sleep buttons come in M4.

- [x] **Step 1: Write the failing tests**

```tsx
test('opening a session loads transcript, marks read, picks tab by mode', async () => {
  const api = new FakeApi(defaultSeed()); const term = api.sessions.find(s => s.mode === 'terminal')!;
  renderWithApi(<App />, api); await act(() => useUi.getState().openSession(term.id));
  expect(api.calls.some(c => c.name === 'sessionOpen' && c.args[0] === term.id)).toBe(true);
  expect(useUi.getState().chatTab).toBe('terminal');
  expect(screen.getByRole('tab', { name: 'Terminal' })).toHaveAttribute('aria-selected', 'true');
});
test('header shows title, state label, branch tooltip with base', async () => {
  const s = mkSession({ title: 'UAT-95', state: 'needs_permission', cwd: 'C:\\wt\\u', worktree: mkWorktree({ branch: 'fix/total', base_ref: 'develop' }) });
  renderWithApi(<ChatHeader session={s} />);
  expect(screen.getByRole('heading', { name: 'UAT-95' })).toBeInTheDocument();
  expect(screen.getByText(/Cần quyền|Needs permission/)).toBeInTheDocument();
  expect(screen.getByText('fix/total').closest('[title]')).toHaveAttribute('title', expect.stringContaining('develop'));
});
test('agent pill only when not default', () => {
  renderWithApi(<ChatHeader session={mkSession({ agent: 'codex' })} />); expect(screen.getByText('Codex')).toBeInTheDocument(); });
test('leaving chat blurs focus', async () => { const api = new FakeApi(defaultSeed()); renderWithApi(<App />, api);
  await act(() => useUi.getState().openSession(api.sessions[0].id)); act(() => useUi.getState().setView('grid'));
  expect(api.calls.at(-1)).toMatchObject({ name: 'sessionFocus', args: [null] }); });
test('transcript-appended appends to the store', async () => { const api = new FakeApi(defaultSeed()); const off = subscribeTranscript(api);
  api.emit('transcript-appended', { session_id: 'x', item: { seq: 1, at: 't', event: { type: 'notice', text: 'hi' } } });
  expect(useTranscript.getState().bySession.x).toHaveLength(1); off(); });
```

- [x] **Step 2: Run them and confirm they fail**

Run: `npm --prefix ui test -- src/features/chat`
Expected: `Failed to resolve import "./ChatView"`.

- [x] **Step 3: Implement** the store, `openSession`/`setView`, `ChatView` and `ChatHeader`, porting the header styles from the mockup's `.ch`/`.brpill` rules.

- [x] **Step 4: Run the tests and confirm they pass**

Run: `npm --prefix ui test -- src/features/chat`
Expected: 5 passed.

- [x] **Step 5: `npm run check`, then commit** with `feat(M2-T09): chat view skeleton, header, tabs, open session`.

---

## Milestone done when

- `npm run check` is green.
- In `npm run tauri dev` against a real repo:
  - create a session with an empty form, and it appears with a creature name;
  - rename, pin and move it to "In review" from the right-click menu;
  - delete it, and its worktree folder is gone;
  - try to delete a dirty one: the folder is kept and the git message is shown.
- Tick M2-T01..T09 in `docs/plans/ROADMAP.md`.
