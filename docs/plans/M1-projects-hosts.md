# M1 — Projects & Hosts Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Users can add projects (browse folder, group several repos, clone, create new), manage them from the sidebar (colour, hide, remove), and see the hosts list with a working host filter.

**Architecture:** `ac-core` gains a `git` module (CLI wrapper + `TestRepo` test helper), `ProjectService` and `HostService`, all persisted in the M0 schema and announced with `CoreEvent::ProjectsChanged`. Tauri commands are thin. The UI adds a `useProjects` store, sidebar project rows with the ⋯ menu, a hosts section and the Add-project dialog, all developed against `FakeApi`.

**Tech Stack:** as M0, plus the `git` CLI (2.40+) and `wsl.exe` (optional).

**Spec:** `docs/product/SPEC.md` S-SB-2, S-SB-5 (project grouping rows), S-SB-8, S-SB-9, S-AP-1..5; `docs/architecture/ARCHITECTURE.md` §3, §4, §6.1 (M1 rows), §8; `docs/design/DESIGN.md` "Add a project", "Navigation".

## Global Constraints

- All M0 Global Constraints apply (snake_case IPC fields, `t()` everywhere, `proc::cmd` for every process, no `@tauri-apps/*` outside `ipc/tauri.ts`).
- Git is only ever run through `git::run_git` with env `GIT_TERMINAL_PROMPT=0` (never hangs on credentials).
- Removing a project deletes DB rows only; folders on disk are never touched (ARCHITECTURE §8.2).
- Project colours, in order: `PROJECT_COLORS = ["#b45309", "#2563eb", "#4d7c5f", "#7c3aed", "#be185d", "#475569"]`; a new project takes `PROJECT_COLORS[project_count % 6]`.
- Project names are unique (case-insensitive). Duplicate → `CoreError::Conflict(format!("A project named \"{name}\" already exists"))`; the UI shows it under the field.
- Host `local` always exists: `id = "local"`, `kind = Local`, `name` = env `COMPUTERNAME` (fallback `"localhost"`), `enabled = true`. WSL hosts: `id = "wsl:<distro>"`, `enabled = false` (v1 does not run on them).
- Scanning looks at the folder itself and its **direct** children only; children named `node_modules` or starting with `.` are skipped.
- New i18n keys go into both `vi.ts` and `en.ts` in the same task.

## Review Focus

1. **Folder path with spaces or Vietnamese characters** (`C:\Dự án\app one`) → scan, add and clone work and the name shows correctly. Test: `scan_handles_unicode_and_spaces` (M1-T02).
2. **Clone URL forms** (`https://host/org/repo.git`, `https://host/org/repo/`, `git@host:org/repo.git`, local path) → destination folder name is `repo`. Test: `repo_name_from_url_forms` (M1-T04).
3. **Clone into a destination that already has a `repo` folder** → clear error, nothing overwritten. Test: `clone_refuses_existing_destination` (M1-T04).
4. **Removing a project that has sessions** → its sessions disappear from every list (cascade). Test: `remove_project_removes_its_sessions_from_lists` (M1-T05).
5. **`wsl.exe` missing or printing UTF-16 with BOM/NULs** → detection returns an empty list or clean names, never an error toast. Test: `parse_wsl_list_utf16` and `detect_without_wsl_is_empty` (M1-T06).

---

### Task M1-T01: git module + `TestRepo`

**Files:**
- Create: `crates/ac-core/src/git/mod.rs`, `crates/ac-core/src/testing.rs`
- Modify: `crates/ac-core/src/lib.rs`, `crates/ac-core/Cargo.toml` (`[features] testing = ["dep:tempfile"]`, make `tempfile` an optional normal dependency too, and `[dev-dependencies] ac-core = { path = ".", features = ["testing"] }`)
- Test: `crates/ac-core/tests/git_basics.rs`

**Interfaces:**
- Consumes: `proc::cmd` (M0-T04).
- Produces:
  - `#[derive(Debug, thiserror::Error)] pub enum GitError { #[error("git is not installed or not on PATH")] Missing, #[error("{stderr}")] Failed { args: String, stderr: String }, #[error("{0}")] Invalid(String) }` (`Invalid` = input refused before git runs, e.g. an empty commit message); `impl From<GitError> for CoreError` → `CoreError::Git(msg)`.
  - `pub fn run_git(cwd: &Path, args: &[&str]) -> Result<String, GitError>` — stdout trimmed (trailing newline removed); non-zero exit → `Failed` with trimmed stderr. Built on `proc::cmd("git")` (M0-T04).
  - `pub fn run_git_stdin(cwd: &Path, args: &[&str], stdin: &str) -> Result<String, GitError>` — same, but writes `stdin` (UTF-8) to the child's stdin and closes it (used by M6-T02 `git commit -F -`). Unit test `run_git_stdin_passes_input` (`git hash-object --stdin` of `"hi\n"` returns `45b983be36b73c0788dc9cbcb76cbb80fc7bb057`).
  - `pub fn git_version() -> Option<String>` (e.g. `"2.54.0.windows.1"`), `pub fn is_repo(path: &Path) -> bool` (`path.join(".git").exists()`), `pub fn default_branch(repo: &Path) -> Result<String, GitError>` (1. `symbolic-ref --short refs/remotes/origin/HEAD` minus `origin/`; 2. `main` if `show-ref --verify --quiet refs/heads/main` succeeds; 3. `master` likewise; 4. `rev-parse --abbrev-ref HEAD`), `pub fn user_name(repo: &Path) -> Option<String>` (`config user.name`, `None` when empty/unset).
  - `testing.rs` (`#[cfg(any(test, feature = "testing"))]`): `pub struct TestRepo { pub dir: TempDir, pub path: PathBuf }`; `TestRepo::new() -> TestRepo` (temp dir; the repo lives in `path = dir.path().join("repo")` so sibling folders such as `.worktrees` stay inside the temp dir; `git init -b main`, local `user.name = "Test User"`, `user.email = "test@example.com"`, `commit.gpgsign = false`, README.md committed as "init", then `git branch develop`); `commit_file(&self, rel: &str, content: &str)` (writes, `add`, `commit -m "edit <rel>"`); `branch(&self, name: &str)`; `current_branch(&self) -> String`. `pub fn temp_dir() -> TempDir`.


- [x] **Step 1: Write the failing tests** `crates/ac-core/tests/git_basics.rs`:

```rust
use ac_core::{git, testing::TestRepo};

#[test]
fn run_git_ok_and_error() {
    let r = TestRepo::new();
    assert_eq!(git::run_git(&r.path, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap(), "main");
    let err = git::run_git(&r.path, &["checkout", "no-such-branch"]).unwrap_err();
    assert!(err.to_string().contains("no-such-branch"), "{err}");
}

#[test]
fn repo_detection_and_defaults() {
    let r = TestRepo::new();
    assert!(git::is_repo(&r.path));
    assert!(!git::is_repo(r.path.parent().unwrap()));
    assert_eq!(git::default_branch(&r.path).unwrap(), "main");
    assert_eq!(git::user_name(&r.path).as_deref(), Some("Test User"));
    assert!(git::git_version().unwrap().starts_with('2'));
}

#[test]
fn default_branch_prefers_origin_head() {
    let upstream = TestRepo::new();
    upstream.branch("trunk");
    git::run_git(&upstream.path, &["symbolic-ref", "HEAD", "refs/heads/trunk"]).unwrap();
    let dir = ac_core::testing::temp_dir();
    let dest = dir.path().join("clone");
    git::run_git(dir.path(), &["clone", upstream.path.to_str().unwrap(), dest.to_str().unwrap()]).unwrap();
    assert_eq!(git::default_branch(&dest).unwrap(), "trunk");
}
```

- [x] **Step 2: Run and see it fail.** `cargo test -p ac-core --all-features --test git_basics` → FAIL: `unresolved import ac_core::git`.
- [x] **Step 3: Implement** `git/mod.rs` and `testing.rs` per Interfaces.
- [x] **Step 4: Run.** → 3 passed.
- [x] **Step 5:** `npm run check` → pass.
- [x] **Step 6: Commit.** `git add crates && git commit -m "feat(M1-T01): git module and TestRepo helper"`

---

### Task M1-T02: Folder scan (Repo / MultiRepo / NoGit)

**Files:**
- Create: `crates/ac-core/src/projects.rs`
- Modify: `crates/ac-core/src/model.rs`, `crates/ac-core/src/lib.rs`
- Test: `crates/ac-core/tests/project_scan.rs`

**Interfaces:**
- Consumes: `git::is_repo`, `git::default_branch`, `TestRepo`, `testing::temp_dir`.
- Produces (model.rs, ts-rs exported):
  - `enum ScanKind { Repo, MultiRepo, NoGit }`
  - `struct ScannedRepo { name: String, path: String, default_branch: String }`
  - `struct ScanResult { kind: ScanKind, path: String, name: String, repos: Vec<ScannedRepo> }` (`name` = folder name)
  - `pub fn scan_folder(path: &Path) -> Result<ScanResult>` in `projects.rs` (free function; `ProjectService::scan_folder` delegates to it in T03). Rules: folder is a repo → `Repo` with itself; else direct children that are repos (sorted by name, skipping `node_modules` and dot-folders): ≥2 → `MultiRepo`; exactly 1 → `Repo` with that child; 0 → `NoGit` with empty `repos`. Path missing or not a directory → `CoreError::Invalid("Folder does not exist: …")`.


- [x] **Step 1: Write the failing tests** `crates/ac-core/tests/project_scan.rs`:

```rust
use ac_core::{model::ScanKind, projects::scan_folder, testing::{temp_dir, TestRepo}};

#[test]
fn scan_single_repo() {
    let r = TestRepo::new();
    let s = scan_folder(&r.path).unwrap();
    assert_eq!(s.kind, ScanKind::Repo);
    assert_eq!(s.repos.len(), 1);
    assert_eq!(s.repos[0].default_branch, "main");
}

#[test]
fn scan_multi_repo_parent() {
    let root = temp_dir();
    for n in ["api", "web"] {
        let r = TestRepo::new();
        std::fs::rename(&r.path, root.path().join(n)).unwrap();
        std::mem::forget(r); // the TempDir now points at a moved folder; root owns the content
    }
    std::fs::create_dir(root.path().join("node_modules")).unwrap();
    let s = scan_folder(root.path()).unwrap();
    assert_eq!(s.kind, ScanKind::MultiRepo);
    assert_eq!(s.repos.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["api", "web"]);
}

#[test]
fn scan_no_git_and_missing() {
    let root = temp_dir();
    assert_eq!(scan_folder(root.path()).unwrap().kind, ScanKind::NoGit);
    assert!(scan_folder(&root.path().join("nope")).is_err());
}

#[test]
fn scan_handles_unicode_and_spaces() {
    let root = temp_dir();
    let r = TestRepo::new();
    let target = root.path().join("Dự án").join("app one");
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::rename(&r.path, &target).unwrap();
    std::mem::forget(r);
    let s = scan_folder(&target).unwrap();
    assert_eq!(s.kind, ScanKind::Repo);
    assert_eq!(s.name, "app one");
}
```

(Both temp dirs come from `tempfile` under `%TEMP%`, so `rename` stays on one volume; no extra helper is needed.)

- [x] **Step 2: Run and see it fail.** `cargo test -p ac-core --all-features --test project_scan` → FAIL: `unresolved import ac_core::projects`.
- [x] **Step 3: Implement** the types and `scan_folder`.
- [x] **Step 4: Run.** → 4 passed. Regenerate bindings (`cargo test -p ac-core --all-features` writes them).
- [ ] **Step 5:** `npm run check` → pass.
- [ ] **Step 6: Commit.** `git add crates ui/src/bindings && git commit -m "feat(M1-T02): folder scan"`

---

### Task M1-T03: Add project (repo / group / separate / folder), list, colours + IPC + store

> NOTE (16/11): `enum BranchPrefix` already exists in `model.rs` (added early by M2-T01, same shape and default). Do not add it again.

**Files:**
- Modify: `crates/ac-core/src/projects.rs`, `crates/ac-core/src/model.rs`, `crates/ac-core/src/events.rs` (add `ProjectsChanged`), `crates/ac-core/src/lib.rs` (`Core.projects`)
- Create: `src-tauri/src/commands/projects.rs`; Modify: `src-tauri/src/main.rs`
- Modify: `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts`, `ui/src/ipc/seed.ts`
- Create: `ui/src/state/projects.ts`, `ui/src/state/projects.test.ts`
- Test: `crates/ac-core/tests/project_add.rs`

**Interfaces:**
- Consumes: `scan_folder`, `Db`, `EventSink`, `new_id`, `now_rfc3339`.
- Produces:
  - model.rs: `enum ProjectKind { Repo, Group, Folder }`; `struct Repo { id, project_id, name, path, default_branch }`; `enum BranchPrefix { None, GitUsername, Custom(String) }` (default `GitUsername`); `struct ProjectConfig { branch_prefix: BranchPrefix, ticket_pattern: Option<String> }` with `#[serde(default)]` on the struct (M8 adds `ledger`); `struct Project { id, name, root_path, kind: ProjectKind, color, hidden: bool, sort: i64, repos: Vec<Repo>, config: ProjectConfig }`; `enum AddMode { Repo, Group, Separate, Folder }`; `struct AddProjectInput { path: String, mode: AddMode }`; `pub const PROJECT_COLORS: [&str; 6]`.
  - `pub struct ProjectService { db: Arc<Db>, sink: Arc<dyn EventSink> }`: `new(db, sink)`, `list(&self) -> Result<Vec<Project>>` (ordered by `sort`, then `created_at`), `get(&self, id: &str) -> Result<Project>`, `scan_folder(&self, path: &Path) -> Result<ScanResult>`, `add(&self, input: AddProjectInput) -> Result<Vec<Project>>` (returns the created projects; emits `ProjectsChanged(list())` once). Mode rules: `Repo` → scan must give `Repo`, one project kind `Repo` named after the repo folder; `Group` → scan must give `MultiRepo`, one project kind `Group` named after the parent folder, one `repos` row per child; `Separate` → one `Repo` project per child; `Folder` → one project kind `Folder` with no repos. Mismatch (e.g. `Repo` on a `NoGit` folder) → `CoreError::Invalid`. Duplicate project name → `Conflict("A project named \"<name>\" already exists")`; a repo path already used by any project → `Conflict("Repository already added: <path>")`; in both cases nothing is inserted (single transaction).
  - `CoreEvent::ProjectsChanged(Vec<Project>)`, name `"projects-changed"`.
  - Commands: `projects_list`, `project_scan_folder(path)`, `project_add(input)`.
  - Api: `projectsList(): Promise<Project[]>`, `projectScanFolder(path: string): Promise<ScanResult>`, `projectAdd(input: AddProjectInput): Promise<Project[]>`; `EventPayload["projects-changed"]: Project[]`. FakeApi keeps `projects` in the seed; `seed.ts` gains `projects` with fixed ids that every later test uses — `a` = Project A (group of `api`+`mobile` repos, colour 0), `b` = Project B (repo, colour 1), `c` = Project C (repo, colour 2, `hidden: false`). Seed project table:

    | id | name | kind | repos (id: name) | colour |
    |---|---|---|---|---|
    | `a` | Project A | group | `a-api`: api, `a-mobile`: mobile | 0 |
    | `b` | Project B | repo | `b-main`: project-b | 1 |
    | `c` | Project C | repo | `c-main`: project-c | 2 |

  The seed also gains `scans: Record<string, ScanResult>` (what `projectScanFolder` returns per path; unknown path → reject `"Folder does not exist: <path>"`). Fake `projectAdd` enforces the duplicate-name rule with the same message.
  - `ui/src/state/projects.ts`: `useProjects = create<{ projects: Project[]; loaded: boolean; load(api: Api): Promise<void>; setAll(p: Project[]): void; reset(): void }>()`; `App` calls `load` on start and subscribes `api.on("projects-changed", setAll)`.

- [x] **Step 1: Write the failing Rust tests** `crates/ac-core/tests/project_add.rs`:

```rust
use ac_core::{events::RecordingSink, model::*, testing::{temp_dir, TestRepo}, Core};

fn core() -> (tempfile::TempDir, Core, std::sync::Arc<RecordingSink>) {
    let d = temp_dir(); let sink = RecordingSink::new();
    let c = Core::open(d.path(), sink.clone()).unwrap(); (d, c, sink)
}

#[test]
fn add_repo_assigns_colour_and_emits() {
    let (_d, core, sink) = core();
    let r = TestRepo::new();
    let added = core.projects.add(AddProjectInput { path: r.path.to_string_lossy().into(), mode: AddMode::Repo }).unwrap();
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].kind, ProjectKind::Repo);
    assert_eq!(added[0].color, PROJECT_COLORS[0]);
    assert_eq!(added[0].repos[0].default_branch, "main");
    assert_eq!(added[0].config.branch_prefix, BranchPrefix::GitUsername);
    assert!(sink.events().iter().any(|e| e.name() == "projects-changed"));
}

#[test]
fn add_group_and_separate() {
    let (_d, core, _) = core();
    let root = temp_dir();
    for n in ["api", "web"] { let r = TestRepo::new(); std::fs::rename(&r.path, root.path().join(n)).unwrap(); std::mem::forget(r); }
    let p = root.path().to_string_lossy().to_string();
    let g = core.projects.add(AddProjectInput { path: p.clone(), mode: AddMode::Group }).unwrap();
    assert_eq!(g[0].kind, ProjectKind::Group);
    assert_eq!(g[0].repos.len(), 2);
    let err = core.projects.add(AddProjectInput { path: p, mode: AddMode::Separate }).unwrap_err();
    assert!(err.to_string().contains("already"), "repo paths are unique: {err}");
    assert_eq!(core.projects.list().unwrap().len(), 1, "failed add inserts nothing");
}

#[test]
fn duplicate_name_is_refused() {
    let (_d, core, _) = core();
    let a = TestRepo::new();
    core.projects.add(AddProjectInput { path: a.path.to_string_lossy().into(), mode: AddMode::Repo }).unwrap();
    let other = temp_dir();
    let same_name = other.path().join(a.path.file_name().unwrap());
    std::fs::create_dir(&same_name).unwrap();
    let err = core.projects.add(AddProjectInput { path: same_name.to_string_lossy().into(), mode: AddMode::Folder }).unwrap_err();
    assert!(err.to_string().starts_with("A project named"), "{err}");
}

#[test]
fn folder_mode_has_no_repos_and_mismatch_is_invalid() {
    let (_d, core, _) = core();
    let f = temp_dir();
    assert!(core.projects.add(AddProjectInput { path: f.path().to_string_lossy().into(), mode: AddMode::Repo }).is_err());
    let p = core.projects.add(AddProjectInput { path: f.path().to_string_lossy().into(), mode: AddMode::Folder }).unwrap();
    assert_eq!(p[0].kind, ProjectKind::Folder);
    assert!(p[0].repos.is_empty());
}
```

- [x] **Step 2: Run and see it fail.** `cargo test -p ac-core --all-features --test project_add` → FAIL: `no field projects on type Core`.
- [x] **Step 3: Implement** core types, `ProjectService`, event variant, `Core.projects`; then commands.
- [x] **Step 4: Run.** → 4 passed.
- [x] **Step 5: Write the failing UI test** `ui/src/state/projects.test.ts`:

```ts
import { expect, test } from "vitest";
import { FakeApi } from "../ipc/fake";
import { useProjects } from "./projects";

test("load fills the store and projects-changed replaces it", async () => {
  const api = new FakeApi();
  await useProjects.getState().load(api);
  expect(useProjects.getState().projects.map(p => p.name)).toEqual(["Project A", "Project B", "Project C"]);
  const off = api.on("projects-changed", useProjects.getState().setAll);
  api.emit("projects-changed", []);
  expect(useProjects.getState().projects).toEqual([]);
  off();
});
```

- [x] **Step 6: Run** `npm --prefix ui test -- src/state/projects.test.ts` → FAIL (`./projects` missing), then implement Api/Fake/seed/store and run → pass.
- [x] **Step 7:** `npm run check` → pass.
- [x] **Step 8: Commit.** `git add -A crates src-tauri ui/src && git commit -m "feat(M1-T03): add projects, list and projects store"`

> DEVIATION: `ui/src/features/sidebar/colors.ts` (the UI mirror of `PROJECT_COLORS`, which T07 lists as a consumed name) is created here, because `seed.ts` and `FakeApi.projectAdd` already need the palette. T07 imports it and does not create it.
> Extras beyond the plan: `ProjectService::new` returns the bare service and `Core` wraps it in `Arc` (same as `SettingsService`). `list` orders by `sort`, then `created_at`, then `rowid`; a new project's `sort` is `max(sort) + 1` (`created_at` has one-second precision, so projects added by one `Separate` call would tie). The repo-path conflict is checked before the name conflict (adding one folder twice says "Repository already added: …", not "A project named …") and paths are compared ignoring case and a trailing slash on Windows. Mode/scan mismatches say `Not a single Git repository: <path>` / `Not a folder with several Git repositories: <path>`. `project_scan_folder` and `project_add` run in `spawn_blocking` (they start git). `App` shows the start-up error panel when `projectsList` rejects. `FakeApi` mirrors the mode, duplicate-name (ignoring case) and all-or-nothing rules but not the repo-path rule. Extra tests: Rust `duplicate_name_ignores_case_and_adding_a_repo_twice_names_the_repo` and `separate_makes_one_project_per_repo_and_colours_follow_the_count`; `ui/src/ipc/fake.projects.test.ts` (5 tests pinning the seed ids/kinds/colours M2 relies on and the fake's scan/add rules).

---

### Task M1-T04: Clone from URL, create new project

**Files:**
- Modify: `crates/ac-core/src/projects.rs`, `src-tauri/src/commands/projects.rs`, `ui/src/ipc/{api,tauri,fake}.ts`
- Test: `crates/ac-core/tests/project_clone_create.rs`

**Interfaces:**
- Consumes: `run_git`, `ProjectService::add`.
- Produces:
  - `pub fn repo_name_from_url(url: &str) -> Option<String>` (pure): trims whitespace and trailing `/`, takes the text after the last `/` or `:` or `\`, strips a trailing `.git`; `None` when the result is empty.
  - `ProjectService::clone(&self, url: &str, dest_dir: &Path) -> Result<Project>` — target = `dest_dir/<repo name>`; target exists → `Conflict("Folder already exists: <target>")` (nothing run); runs `git clone -- <url> <target>` with `cwd = dest_dir`; then `add(Repo)`; git failure → `CoreError::Git(stderr)` and the partially created target folder is removed only if this call created it.
  - `ProjectService::create(&self, name: &str, parent_dir: &Path) -> Result<Project>` — name trimmed; empty or containing any of `<>:"/\|?*` or ending with `.`/space → `Invalid("Invalid project name")`; target exists → `Conflict`; creates the folder, `git init -b main`, `git commit --allow-empty -m "Initial commit"`; git identity missing → `CoreError::Git` with git's message ("Please tell me who you are…") kept intact; then `add(Repo)`.
  - Commands `project_clone(url, dest_dir)`, `project_create(name, parent_dir)`; Api `projectClone(url: string, destDir: string): Promise<Project>`, `projectCreate(name: string, parentDir: string): Promise<Project>`; FakeApi: clone fails with `"fatal: repository not found"` when the URL contains `missing`, otherwise adds a Repo project named by the URL; create applies the same name validation.

- [x] **Step 1: Write the failing tests** `crates/ac-core/tests/project_clone_create.rs`:

```rust
use ac_core::{events::NullSink, projects::repo_name_from_url, testing::{temp_dir, TestRepo}, Core};
use std::sync::Arc;

#[test]
fn repo_name_from_url_forms() {
    assert_eq!(repo_name_from_url("https://github.com/org/repo.git").as_deref(), Some("repo"));
    assert_eq!(repo_name_from_url("https://github.com/org/repo/").as_deref(), Some("repo"));
    assert_eq!(repo_name_from_url("git@github.com:org/repo.git").as_deref(), Some("repo"));
    assert_eq!(repo_name_from_url("C:\\code\\repo").as_deref(), Some("repo"));
    assert_eq!(repo_name_from_url("  "), None);
}

#[test]
fn clone_local_repo() {
    let d = temp_dir(); let core = Core::open(d.path(), Arc::new(NullSink)).unwrap();
    let up = TestRepo::new();
    let dest = temp_dir();
    let p = core.projects.clone(up.path.to_str().unwrap(), dest.path()).unwrap();
    let name = up.path.file_name().unwrap().to_string_lossy().to_string();
    assert_eq!(p.name, name);
    assert!(dest.path().join(&name).join(".git").exists());
}

#[test]
fn clone_refuses_existing_destination() {
    let d = temp_dir(); let core = Core::open(d.path(), Arc::new(NullSink)).unwrap();
    let up = TestRepo::new();
    let dest = temp_dir();
    let name = up.path.file_name().unwrap();
    std::fs::create_dir(dest.path().join(name)).unwrap();
    std::fs::write(dest.path().join(name).join("keep.txt"), "mine").unwrap();
    let err = core.projects.clone(up.path.to_str().unwrap(), dest.path()).unwrap_err();
    assert!(err.to_string().contains("already exists"), "{err}");
    assert_eq!(std::fs::read_to_string(dest.path().join(name).join("keep.txt")).unwrap(), "mine");
}

#[test]
fn clone_failure_leaves_no_folder() {
    let d = temp_dir(); let core = Core::open(d.path(), Arc::new(NullSink)).unwrap();
    let dest = temp_dir();
    assert!(core.projects.clone("C:\\definitely\\missing-repo", dest.path()).is_err());
    assert!(!dest.path().join("missing-repo").exists());
}

#[test]
fn create_new_project() {
    std::env::set_var("GIT_AUTHOR_NAME", "Test User"); std::env::set_var("GIT_AUTHOR_EMAIL", "test@example.com");
    std::env::set_var("GIT_COMMITTER_NAME", "Test User"); std::env::set_var("GIT_COMMITTER_EMAIL", "test@example.com");
    let d = temp_dir(); let core = Core::open(d.path(), Arc::new(NullSink)).unwrap();
    let parent = temp_dir();
    let p = core.projects.create("my-project", parent.path()).unwrap();
    assert_eq!(p.repos[0].default_branch, "main");
    assert!(core.projects.create("bad/name", parent.path()).is_err());
    assert!(core.projects.create("my-project", parent.path()).is_err());
}
```

- [x] **Step 2: Run and see it fail.** `cargo test -p ac-core --all-features --test project_clone_create` → FAIL: `cannot find function repo_name_from_url`.
- [x] **Step 3: Implement** per Interfaces, then commands and Api/Fake.
- [x] **Step 4: Run.** → 5 passed.
- [x] **Step 5:** `npm run check` → pass.
- [x] **Step 6: Commit.** `git add -A crates src-tauri ui/src && git commit -m "feat(M1-T04): clone and create projects"`

> DEVIATION: `ProjectService::clone` takes `self: &Arc<Self>`, not `&self`. `Core::projects` is an `Arc<ProjectService>` and the plan's test calls `core.projects.clone(url, dest)`; with `&self` that resolves to `Arc::clone` (RED: `E0061 this method takes 0 arguments but 2 arguments were supplied`), because Rust takes the first step of the receiver's deref chain that has a method of that name and `Arc<T>: Clone` comes before the deref to `ProjectService`. Consequence for M2+: a bare `.clone()` on an `Arc<ProjectService>` now means this method, so pass the service on as `Arc::clone(&projects)` (for example when `Core::open` builds `SessionService` in M2-T04).
> Extras beyond the plan: `repo_name_from_url` also trims a trailing `\`. `clone` and `create` refuse before running git when the project name is taken (ignoring case), the parent folder is missing (`Folder does not exist: …`) or the target exists (`Folder already exists: <target>`); an unusable URL says `Invalid Git URL`. A folder this call made is removed again when git fails or when adding the project fails (a clone that fails leaves nothing, and a retry is not blocked by a leftover). `create` also refuses control characters, and its first commit runs with `-c commit.gpgsign=false` so a signing key configured for real work cannot block it. Extra tests: Rust `repo_name_from_url_edges`, `create_refuses_bad_names_and_taken_names_without_touching_disk`, `clone_refuses_a_taken_project_name_before_cloning`; two more cases in `ui/src/ipc/fake.projects.test.ts` (clone adds / fails on "missing" / refuses a taken name; create trims and validates).

---

### Task M1-T05: Update / hide / remove project

**Files:**
- Modify: `crates/ac-core/src/projects.rs`, `crates/ac-core/src/model.rs`, `src-tauri/src/commands/projects.rs`, `ui/src/ipc/{api,tauri,fake}.ts`
- Test: `crates/ac-core/tests/project_update_remove.rs`

**Interfaces:**
- Consumes: `ProjectService`.
- Produces:
  - model.rs: `struct ProjectPatch { name: Option<String>, color: Option<String>, hidden: Option<bool>, sort: Option<i64>, config: Option<ProjectConfig> }` (`Default`).
  - `ProjectService::update(&self, id: &str, patch: ProjectPatch) -> Result<Project>` (rename keeps the uniqueness rule; colour must be one of `PROJECT_COLORS` else `Invalid`; emits `ProjectsChanged`), `ProjectService::remove(&self, id: &str) -> Result<()>` (deletes the row; FK cascade removes repos, worktrees, sessions, transcript, queue; never touches disk; emits `ProjectsChanged`; unknown id → `NotFound`).
  - Commands `project_update(id, patch)`, `project_remove(id)`; Api `projectUpdate(id: string, patch: ProjectPatch): Promise<Project>`, `projectRemove(id: string): Promise<void>`; FakeApi mirrors both and emits `projects-changed`.

- [x] **Step 1: Write the failing tests** `crates/ac-core/tests/project_update_remove.rs`:

```rust
use ac_core::{events::RecordingSink, model::*, testing::{temp_dir, TestRepo}, Core};

#[test]
fn update_hide_colour_rename() {
    let d = temp_dir(); let core = Core::open(d.path(), RecordingSink::new()).unwrap();
    let r = TestRepo::new();
    let p = core.projects.add(AddProjectInput { path: r.path.to_string_lossy().into(), mode: AddMode::Repo }).unwrap().remove(0);
    let p2 = core.projects.update(&p.id, ProjectPatch { hidden: Some(true), color: Some(PROJECT_COLORS[3].into()), name: Some("Renamed".into()), ..Default::default() }).unwrap();
    assert!(p2.hidden);
    assert_eq!(p2.color, PROJECT_COLORS[3]);
    assert_eq!(p2.name, "Renamed");
    assert!(core.projects.update(&p.id, ProjectPatch { color: Some("#000000".into()), ..Default::default() }).is_err());
}

#[test]
fn remove_project_removes_its_sessions_from_lists() {
    let d = temp_dir(); let core = Core::open(d.path(), RecordingSink::new()).unwrap();
    let r = TestRepo::new();
    let p = core.projects.add(AddProjectInput { path: r.path.to_string_lossy().into(), mode: AddMode::Repo }).unwrap().remove(0);
    core.db.conn().execute("INSERT OR IGNORE INTO hosts(id, kind, name) VALUES ('local','local','x')", []).unwrap();
    core.db.conn().execute(
        "INSERT INTO sessions(id, project_id, host_id, title, creature, agent, mode, state, created_at, updated_at) \
         VALUES ('s1', ?1, 'local', 't', 'triton', 'claude', 'chat', 'waiting_input', 'x', 'x')", [&p.id]).unwrap();
    core.projects.remove(&p.id).unwrap();
    let n: i64 = core.db.conn().query_row("SELECT count(*) FROM sessions", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0);
    assert!(r.path.join(".git").exists(), "disk untouched");
    assert!(core.projects.remove("nope").is_err());
}
```

(The `INSERT OR IGNORE INTO hosts` line is needed because the `local` host row is created by M1-T06, which runs later; it stays harmless afterwards.)

- [x] **Step 2: Run and see it fail.** `cargo test -p ac-core --all-features --test project_update_remove` → FAIL: `cannot find struct ProjectPatch`.
- [x] **Step 3: Implement.**
- [x] **Step 4: Run.** → 2 passed.
- [x] **Step 5:** `npm run check` → pass.
- [x] **Step 6: Commit.** `git add -A crates src-tauri ui/src && git commit -m "feat(M1-T05): update, hide and remove projects"`

> Extras beyond the plan: `update` is all or nothing (one transaction): the name is trimmed, must not be empty (`Project name is required`) and must not equal another project's name ignoring case (the project's own name in other letters is fine); a colour outside the palette is `Unknown project colour: <c>`; `config` and `sort` are patchable too. `ProjectPatch` is built like `SettingsPatch` (`#[serde(default)]`, absent keys skipped, `#[ts(optional)]` on every field), so `{ color }` type-checks in TS. Extra tests: Rust `rename_checks_names_and_a_failed_patch_changes_nothing`, `config_and_sort_persist_and_every_change_announces_the_list`; two more in `ui/src/ipc/fake.projects.test.ts`.
> NOTE for M2/M3: `ProjectService::remove` deletes rows only; it does not stop the runtime of a session that is running when its project goes (the foreign keys drop the rows under it). `FakeApi.projectRemove` drops only the project: when M2-T05 seeds sessions it must also drop that project's sessions, as the cascade does in the core.

---

### Task M1-T06: Hosts — this computer + WSL detection

**Files:**
- Create: `crates/ac-core/src/hosts.rs`, `crates/ac-core/tests/fixtures/wsl-list.bin`
- Modify: `crates/ac-core/src/model.rs`, `crates/ac-core/src/lib.rs` (`Core.hosts`; `Core::open` calls `hosts.ensure_local()`)
- Create: `src-tauri/src/commands/hosts.rs`; Modify: `src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake,seed}.ts`
- Test: `crates/ac-core/tests/hosts.rs`

**Interfaces:**
- Consumes: `Db`, `proc::cmd`.
- Produces:
  - model.rs: `enum HostKind { Local, Wsl }`, `struct Host { id, kind: HostKind, name, distro: Option<String>, enabled: bool }`.
  - `pub fn parse_wsl_list(bytes: &[u8]) -> Vec<String>` (pure): if the byte length is even and every odd byte of the first 8 is 0, decode as UTF-16LE (`u16::from_le_bytes` pairs, `String::from_utf16_lossy`), else UTF-8 lossy; strip a leading BOM (`\u{feff}`), remove `\0`, split on `\n`, trim each (also `\r`), drop empties, dedupe keeping order.
  - `pub struct HostService { db: Arc<Db> }`: `ensure_local(&self) -> Result<()>`, `list(&self) -> Result<Vec<Host>>` (local first, then by name), `detect(&self) -> Result<Vec<Host>>` — runs `wsl.exe -l -q` via `proc::cmd`; spawn error or non-zero exit → treated as no distros (Ok); inserts unseen distros as `Host { id: "wsl:<distro>", kind: Wsl, name: distro, distro: Some(distro), enabled: false }`; returns `list()`. `pub fn detect_with(&self, output: Option<Vec<u8>>) -> Result<Vec<Host>>` is the testable core of `detect` (None = wsl unavailable).
  - Commands `hosts_list`, `hosts_detect`; Api `hostsList(): Promise<Host[]>`, `hostsDetect(): Promise<Host[]>`; seed `hosts`: local "Máy này" (`name: "DESKTOP-DEMO"`), `wsl:Ubuntu` disabled.

- [x] **Step 1: Create the byte fixture.** `wsl-list.bin` = UTF-16LE bytes of `"\u{feff}Ubuntu\r\nUbuntu-22.04\r\n\r\n"`; generate it once with `python -c "open('crates/ac-core/tests/fixtures/wsl-list.bin','wb').write('\ufeffUbuntu\r\nUbuntu-22.04\r\n\r\n'.encode('utf-16-le'))"`.
- [x] **Step 2: Write the failing tests** `crates/ac-core/tests/hosts.rs`:

```rust
use ac_core::{events::NullSink, hosts::parse_wsl_list, model::HostKind, testing::temp_dir, Core};
use std::sync::Arc;

#[test]
fn parse_wsl_list_utf16() {
    let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/wsl-list.bin")).unwrap();
    assert_eq!(parse_wsl_list(&bytes), vec!["Ubuntu", "Ubuntu-22.04"]);
    assert_eq!(parse_wsl_list(b"Debian\nDebian\n"), vec!["Debian"]);
    assert!(parse_wsl_list(b"").is_empty());
}

#[test]
fn local_host_always_exists() {
    let d = temp_dir(); let core = Core::open(d.path(), Arc::new(NullSink)).unwrap();
    let hosts = core.hosts.list().unwrap();
    assert_eq!(hosts[0].id, "local");
    assert_eq!(hosts[0].kind, HostKind::Local);
    assert!(hosts[0].enabled);
}

#[test]
fn detect_adds_disabled_wsl_hosts_once() {
    let d = temp_dir(); let core = Core::open(d.path(), Arc::new(NullSink)).unwrap();
    let out = "Ubuntu\n".encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    core.hosts.detect_with(Some(out.clone())).unwrap();
    let hosts = core.hosts.detect_with(Some(out)).unwrap();
    let wsl: Vec<_> = hosts.iter().filter(|h| h.kind == HostKind::Wsl).collect();
    assert_eq!(wsl.len(), 1);
    assert_eq!(wsl[0].id, "wsl:Ubuntu");
    assert!(!wsl[0].enabled);
}

#[test]
fn detect_without_wsl_is_empty() {
    let d = temp_dir(); let core = Core::open(d.path(), Arc::new(NullSink)).unwrap();
    assert_eq!(core.hosts.detect_with(None).unwrap().len(), 1);
}
```

- [x] **Step 3: Run and see it fail.** `cargo test -p ac-core --all-features --test hosts` → FAIL: `unresolved import ac_core::hosts`.
- [x] **Step 4: Implement.**
- [x] **Step 5: Run.** → 4 passed.
- [x] **Step 6:** `npm run check` → pass.
- [x] **Step 7: Commit.** `git add -A crates src-tauri ui/src && git commit -m "feat(M1-T06): hosts with wsl detection"`

> DEVIATION: `parse_wsl_list` also takes the UTF-16LE BOM (`FF FE`) as proof of UTF-16LE. The plan's rule alone ("every odd byte of the first 8 is 0") is false for the plan's own fixture, whose first two bytes are the BOM, so byte 1 is `FE` (RED with only the plan's rule: `parse_wsl_list_utf16` left `["��Ubuntu", "Ubuntu-22.04"]`, right `["Ubuntu", "Ubuntu-22.04"]`). Real `wsl.exe -l -q` prints no BOM (measured 17/11/2026 on this machine: `55 00 62 00 75 00 6e 00 …`, exit 0), so real output meets the odd-byte rule and the BOM branch covers the fixture and other writers.
> Extras beyond the plan: `ensure_local` is an upsert, so a renamed computer refreshes the name of `local` and keeps it enabled. `list` orders `kind != 'local'`, then name ignoring case, then id. `detect` uses `INSERT OR IGNORE`, so a distro the user switched on stays on. Every name `wsl.exe -l -q` prints becomes a host (nothing is filtered, e.g. `docker-desktop`). `hosts_detect` runs in `spawn_blocking`. Extra tests: Rust `parse_wsl_list_handles_what_wsl_exe_really_prints`, `detect_keeps_what_the_user_enabled_and_lists_this_computer_first`; `ui/src/ipc/fake.hosts.test.ts` (pins the seed hosts T07's tests use). `App` does not load hosts yet: `useHosts` and that call arrive in T07.

---

### Task M1-T07: Sidebar — project rows, project ⋯ menu, hidden link, hosts section

**Files:**
- Create: `ui/src/features/sidebar/ProjectRow.tsx`, `ui/src/features/sidebar/ProjectMenu.tsx`, `ui/src/features/sidebar/HostsSection.tsx`, `ui/src/state/hosts.ts`, `ui/src/features/sidebar/Sidebar.test.tsx`
- Modify: `ui/src/features/sidebar/Sidebar.tsx`, `ui/src/features/sidebar/sidebar.css`, `ui/src/state/ui.ts` (add `openProjects: Set<string>`, `toggleProject(id)`, `showDoneProjects: Set<string>`, `toggleShowDone(id)`), `ui/src/i18n/{vi,en}.ts`

**Interfaces:**
- Consumes: `useProjects`, `useUi`, `Menu`/`MenuItem` (incl. `kind: "custom"`), `Icon`, `Api.projectUpdate`, `Api.projectRemove`, `Api.hostsList`, `PROJECT_COLORS` (mirror as `export const PROJECT_COLORS` in `ui/src/features/sidebar/colors.ts`, same 6 values — UI only offers these).
- Produces:
  - `useHosts = create<{ hosts: Host[]; load(api): Promise<void>; reset(): void }>()`.
  - `ProjectRow({ project })`: button with monogram (`aria-hidden="true"`; first letter uppercase on the project colour, white text, 22 px, radius 5), name, needs-you count badge (sessions arrive in M2: renders nothing when 0), chevron; `aria-expanded`; click toggles `openProjects`. Right of it: ⋯ button (`aria-haspopup="menu"`, shown on row hover or focus) and + button (`aria-label` = `t("sidebar.newWorktreeFor", { name })`, calls `useUi.openCreate({ projectId })` — the dialog itself arrives in M2-T06). Expanded content in M1: a placeholder line `t("sidebar.noSessions")` ("Chưa có phiên").
  - `ProjectMenu` items, in order: Project settings (`openSettings("projects")`), custom swatch row (6 round buttons, `aria-label` "Màu 1".."Màu 6", current one `aria-pressed`, click → `projectUpdate(id, { color })`), sep, Show/Hide finished sessions (toggles `showDoneProjects`), Hide from sidebar (`projectUpdate(id, { hidden: true })`), sep, Remove project (`danger`, `confirmLabel` = `t("project.removeConfirm")` = "Bấm lần nữa để gỡ (thư mục vẫn giữ nguyên)" / "Click again to remove (folder stays on disk)", calls `projectRemove`).
  - Hidden projects are not listed; when any exist, a link button `t("sidebar.hiddenProjects", { n })` un-hides all (`projectUpdate(id, { hidden: false })` each).
  - `HostsSection`: header `t("sidebar.hosts")`; one button per **enabled** host (icon `monitor` for local, `terminal` for WSL; label local = `t("host.local")` "Máy này" with the machine name in `title`; open-session count — 0 until M2; green dot); `aria-pressed` when it is `useUi.hostFilter`; click toggles the filter; then "Thêm máy chủ" (`t("sidebar.addHost")`) → `openSettings("hosts")`. When a filter is set, the Workspaces header shows `t("sidebar.onHost", { name: host.name })` "trên {name}" (the machine/distro name, e.g. "trên DESKTOP-DEMO").
  - The Workspaces header itself (with its three buttons) is built in M2-T07; in M1 the sidebar shows the label plus an "Add project" button (folder icon, `t("sidebar.addProject")`) that opens `openDialog({ kind: "addProject" })`.

- [x] **Step 1: Write the failing tests** `ui/src/features/sidebar/Sidebar.test.tsx`:

```tsx
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import App from "../../app/App";
import { renderWithApi } from "../../test/render";

test("project rows and colour change", async () => {
  const { api } = renderWithApi(<App />);
  const row = await screen.findByRole("button", { name: /^Project B/ });
  expect(row).toHaveAttribute("aria-expanded", "false");
  await userEvent.click(row);
  expect(row).toHaveAttribute("aria-expanded", "true");
  await userEvent.click(screen.getByRole("button", { name: "Tuỳ chọn cho Project B" }));
  const menu = screen.getByRole("menu");
  await userEvent.click(within(menu).getByRole("button", { name: "Màu 4" }));
  expect(api.calls).toContainEqual({ name: "projectUpdate", args: [expect.any(String), { color: "#7c3aed" }] });
});

test("hide then show hidden projects", async () => {
  renderWithApi(<App />);
  await userEvent.click(await screen.findByRole("button", { name: "Tuỳ chọn cho Project C" }));
  await userEvent.click(screen.getByRole("menuitem", { name: "Ẩn khỏi thanh bên" }));
  expect(await screen.findByRole("button", { name: "Hiện 1 dự án đã ẩn" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /^Project C/ })).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Hiện 1 dự án đã ẩn" }));
  expect(await screen.findByRole("button", { name: /^Project C/ })).toBeInTheDocument();
});

test("remove needs two clicks", async () => {
  const { api } = renderWithApi(<App />);
  await userEvent.click(await screen.findByRole("button", { name: "Tuỳ chọn cho Project A" }));
  await userEvent.click(screen.getByRole("menuitem", { name: "Gỡ dự án" }));
  expect(api.calls.some(c => c.name === "projectRemove")).toBe(false);
  await userEvent.click(screen.getByRole("menuitem", { name: /Bấm lần nữa để gỡ/ }));
  expect(api.calls.some(c => c.name === "projectRemove")).toBe(true);
});

test("host filter toggles and labels the header", async () => {
  renderWithApi(<App />);
  const local = await screen.findByRole("button", { name: /Máy này/ });
  await userEvent.click(local);
  expect(local).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByText(/trên DESKTOP-DEMO/)).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /Ubuntu/ })).not.toBeInTheDocument();
});
```

(i18n: `sidebar.projectOptions` = "Tuỳ chọn cho {name}" / "Options for {name}", `project.settings` = "Cài đặt dự án", `project.color` = "Màu {n}", `project.showDone`/`project.hideDone` = "Hiện phiên đã xong"/"Ẩn phiên đã xong", `project.hide` = "Ẩn khỏi thanh bên" / "Hide from sidebar", `project.remove` = "Gỡ dự án" / "Remove project", `project.removeConfirm`, `sidebar.newWorktreeFor` = "Tạo worktree mới cho {name}", `sidebar.noSessions`, `sidebar.addProject` = "Thêm dự án", `sidebar.addHost` = "Thêm máy chủ", `sidebar.onHost`, `host.local`.)

- [x] **Step 2: Run and see it fail.** `npm --prefix ui test -- src/features/sidebar` → FAIL: unable to find role button name /Project B/.
- [x] **Step 3: Implement** per Interfaces; CSS from the mockup's `.nprow`, `.np`, `.mono`, `.npmore`, `.npadd`, `.nhid`, `.nh` rules (`grep -n "^\.nprow\|^\.mono\|^\.npmore\|^\.npadd\|^\.nhid" docs/design/mockup.html`).
- [x] **Step 4: Run.** → 4 passed.
- [x] **Step 5: Visual check** in `npm --prefix ui run dev` against the mockup sidebar, light and dark; keyboard: Tab reaches ⋯ and +, menu opens with Enter, Esc returns focus to ⋯.
- [x] **Step 6:** `npm run check` → pass.
- [x] **Step 7: Commit.** `git add ui/src && git commit -m "feat(M1-T07): sidebar projects, project menu and hosts"`

> DEVIATION: the project monogram is 30 px with a 10 px radius, not 22 px / 5 px. The plan quotes the older `.mono` rule (mockup line 863); the mockup's final CSS layer overrides it (`.mono{width:30px;height:30px;border-radius:10px;…}`, line 978) and the rendered mockup shows the larger one.
> DEVIATION: the project ⋯ menu has one separator, after "Show/Hide finished sessions" (before "Hide from sidebar" and "Remove project"), as in DESIGN.md "Navigation" and the mockup's `pMenu`; the plan puts one after the swatch row and one before "Remove project".
> Extras beyond the plan: `.nv .i` (22 px) is now `.nv .i.s20`: the M0 rule also stretched the 14 px chevron. `Icon.tsx` gains `image` (the colour row's icon, path from the mockup's `ICONS`). `ui/src/ipc/errorText.ts` is the one `errorText` (moved out of `App.tsx`; the menu and, in T08, the dialog use it to show a rejected call). `ProjectRow` takes `needsYou?: number` (default 0, nothing shown) so M2 only has to pass the count. A failed ⋯ menu action is flashed with its message. The hidden-projects link has a singular form (`sidebar.hiddenProject`: "Show 1 hidden project"). New i18n keys beyond the plan's list: `sidebar.hiddenProject`, `sidebar.needsYou`, `host.running` (tooltip of a host row), `project.iconColor`. `App` loads `useHosts` next to `useProjects`. The host open-session count is not drawn yet (no sessions to count): M2-T07 adds it.
> Extra tests in `Sidebar.test.tsx` (6): real tab order row, ⋯, + and Enter / Esc on the menu; + opens Create worktree for its project, Add host and Project settings open Settings; the Workspaces-header Add project button; show/hide finished flips and the current colour is the pressed swatch; a failed menu action is flashed and the hidden link reads 1 or n in English; the row badge and the monogram.
> Visual check (Vite dev server and headless Edge over the DevTools protocol, light and dark): default sidebar, a hovered open row (⋯ and + show), the ⋯ menu, a host filter on, and the collapsed rail; computed styles of 16 element pairs (nav item, hosts label, host row/label/dot, add host, Workspaces header and button, project row/monogram/name/chevron/+/⋯, sessions container) equal to `mockup.html` in both themes, except what the surrounding layout decides (the mockup's rail is a shrinking flex column; its buttons keep the browser's default padding). In real Edge: Tab goes row, ⋯, +; Shift+Tab goes back; Enter on ⋯ opens the menu on its first item; Esc closes it and puts focus back on ⋯. Not matched on purpose: menu items are 32 px (M0's `Menu`, shared) where the mockup's `.pmi` is 36 px. The Edge profile folder was deleted afterwards.

---

### Task M1-T08: Add project dialog

**Files:**
- Create: `ui/src/features/projects/AddProjectDialog.tsx`, `ui/src/features/projects/addProject.css`, `ui/src/features/projects/AddProjectDialog.test.tsx`
- Modify: `ui/src/app/App.tsx` (render the dialog when `useUi.dialog?.kind === "addProject"`), `ui/src/i18n/{vi,en}.ts`

**Interfaces:**
- Consumes: `Modal`, `Api.pickFolder`, `projectScanFolder`, `projectAdd`, `projectClone`, `projectCreate`, `useUi`.
- Produces:
  - `export function AddProjectDialog(props: { onDone: (projects: Project[]) => void; onClose: () => void }): JSX.Element`. App wires `onDone`: closes, opens the first new project (`openProjects`), and if `returnTo === "createWorktree"` calls `useUi.openCreate({ projectId: projects[0].id })` (used by M2-T06).
  - Internal step state: `"start" | "group" | "nogit" | "clone" | "create"`.
  - **start**: title `t("addProject.title")` "Thêm dự án"; three option buttons with icon, title and one-line description: Browse folder ("Duyệt thư mục" — "Dự án trên máy, repo Git, hoặc thư mục chứa nhiều repo"), Clone from URL ("Clone từ URL"), Create new project ("Tạo dự án mới").
  - Browse → `pickFolder()`; `null` → stay; else `projectScanFolder(path)`: `Repo` → `projectAdd({ path: scan.repos[0].path, mode: "repo" })` (the folder itself or its only child repo) → `onDone`; `MultiRepo` → step **group**: text "Tìm thấy {n} repo trong {name}. Gộp thành một nhóm?" listing repo names; buttons "Có, nhập thành nhóm" (`group`), "Không, nhập riêng từng repo" (`separate`), "Mở như thư mục" (`folder`); `NoGit` → step **nogit**: "Thư mục này chưa có Git." + "Mở như thư mục" (`folder`) + "Chọn thư mục khác".
  - **clone**: inputs Git URL (placeholder `https://github.com/org/repo.git`, required) and Destination (read-only text + "Chọn thư mục" button → `pickFolder`); "Clone" disabled until both set; while running shows `t("addProject.cloning")` "Đang clone…" and disables inputs.
  - **create**: Name (placeholder `my-project`) + Location (read-only + "Đổi"); "Tạo dự án".
  - Every step except start has a Back button. Any rejected call shows its message in an inline `role="alert"` under the fields; the dialog stays open.

- [x] **Step 1: Write the failing tests** `AddProjectDialog.test.tsx`:

```tsx
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { AddProjectDialog } from "./AddProjectDialog";

test("browse a multi-repo folder and import as group", async () => {
  const api = new FakeApi();
  api.nextFolder = "C:\\code\\suite";
  api.seed.scans["C:\\code\\suite"] = { kind: "multi_repo", path: "C:\\code\\suite", name: "suite",
    repos: [{ name: "api", path: "C:\\code\\suite\\api", default_branch: "main" }, { name: "web", path: "C:\\code\\suite\\web", default_branch: "main" }] };
  const onDone = vi.fn();
  renderWithApi(<AddProjectDialog onDone={onDone} onClose={() => {}} />, api);
  await userEvent.click(screen.getByRole("button", { name: /Duyệt thư mục/ }));
  expect(await screen.findByText(/Tìm thấy 2 repo trong suite/)).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Có, nhập thành nhóm" }));
  expect(api.calls).toContainEqual({ name: "projectAdd", args: [{ path: "C:\\code\\suite", mode: "group" }] });
  expect(onDone).toHaveBeenCalled();
});

test("duplicate name error shows inline and keeps the dialog", async () => {
  const api = new FakeApi();
  api.nextFolder = "C:\\elsewhere\\Project B";
  api.seed.scans["C:\\elsewhere\\Project B"] = { kind: "no_git", path: "C:\\elsewhere\\Project B", name: "Project B", repos: [] };
  renderWithApi(<AddProjectDialog onDone={() => {}} onClose={() => {}} />, api);
  await userEvent.click(screen.getByRole("button", { name: /Duyệt thư mục/ }));
  await userEvent.click(await screen.findByRole("button", { name: "Mở như thư mục" }));
  expect(await screen.findByRole("alert")).toHaveTextContent('A project named "Project B" already exists');
  expect(screen.getByRole("dialog")).toBeInTheDocument();
});

test("clone needs url and destination, shows git errors", async () => {
  const api = new FakeApi();
  api.nextFolder = "C:\\code";
  renderWithApi(<AddProjectDialog onDone={() => {}} onClose={() => {}} />, api);
  await userEvent.click(screen.getByRole("button", { name: /Clone từ URL/ }));
  const go = screen.getByRole("button", { name: "Clone" });
  expect(go).toBeDisabled();
  await userEvent.type(screen.getByLabelText("Git URL"), "https://host/org/missing.git");
  await userEvent.click(screen.getByRole("button", { name: "Chọn thư mục" }));
  expect(go).toBeEnabled();
  await userEvent.click(go);
  expect(await screen.findByRole("alert")).toHaveTextContent("repository not found");
});

test("create validates the name", async () => {
  const api = new FakeApi();
  api.nextFolder = "C:\\code";
  renderWithApi(<AddProjectDialog onDone={() => {}} onClose={() => {}} />, api);
  await userEvent.click(screen.getByRole("button", { name: /Tạo dự án mới/ }));
  await userEvent.type(screen.getByLabelText("Tên"), "bad/name");
  await userEvent.click(screen.getByRole("button", { name: "Đổi" }));
  await userEvent.click(screen.getByRole("button", { name: "Tạo dự án" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Invalid project name");
});
```

(FakeApi exposes its mutable seed as the public `seed` field.)

- [x] **Step 2: Run and see it fail.** `npm --prefix ui test -- src/features/projects` → FAIL: `Failed to resolve import "./AddProjectDialog"`.
- [x] **Step 3: Implement** per Interfaces; layout and copy follow DESIGN.md "Add a project" and the mockup's `openAddProj` (`grep -n "function apDraw" docs/design/mockup.html`).
- [x] **Step 4: Run.** → 4 passed.
- [x] **Step 5: Manual check in the desktop app** (`npm run tauri dev`): add a real repo folder, a folder with two repos (group), clone a public repo, create `scratch-project` under a temp folder; restart the app and see them persisted.
- [x] **Step 6:** `npm run check` → pass.
- [x] **Step 7: Commit.** `git add ui/src && git commit -m "feat(M1-T08): add project dialog"`

> DEVIATION: M0's `Modal` gains two optional props, `headerStart` and `closeLabel` (`ui/src/ui/Modal.tsx`, `modal.css`, one test in `Modal.test.tsx`). The mockup's dialog header has a Back link before the title and a round ✕ after it, which a string `title` cannot express; nothing else uses them yet.
> DEVIATION: the group and no-Git steps keep the title "Thêm dự án" instead of the mockup's "Gộp các repo này thành nhóm?" / "Thư mục chưa có Git": the plan's one sentence ("Tìm thấy {n} repo trong {name}. Gộp thành một nhóm?" / "Thư mục này chưa có Git.") already asks the question, a second title would say it twice.
> Extras beyond the plan: the Clone / Create button sits inside the `<form>` (not in the `Modal` footer) so Enter in a field submits, and the error alert sits between the fields and that button as in the mockup; Create is disabled until a name and a location are set, like Clone. The picker, Back and option buttons are disabled while a call runs. A call that ends after the dialog closed does not call `onDone`. The folder fields are read-only inputs (the text can be selected); a multi-line git message keeps its line breaks (`white-space: pre-wrap`). `App` opens the first new project with `useUi.setState` (no new store action). `Icon.tsx` gains `download` (the Clone option, path from the mockup's `ICONS`). Extra i18n keys: `addProject.startSub`, `.cloneDesc`, `.browseDesc`, `.createDesc`, `.noFolder` and the rest of `addProject.*`. Extra tests: 9 in `AddProjectDialog.test.tsx` (single repo by its own path and a cancelled picker; group answered No; no-Git folder and "another folder"; a failing scan; clone and create arguments, Enter submits, inputs disabled while cloning; Esc / ✕ and a late result; the two App wirings, including `returnTo: "createWorktree"`), 1 in `Modal.test.tsx`.
> Step 5 (desktop app), done with the debug build `target/debug/agent-console.exe` (real core, real SQLite) against the Vite dev server, WebView2 driven over the DevTools protocol; the OS folder picker cannot be driven, so the page answered `api.pickFolder` and everything after it was real (TauriApi, Rust, git). Results: `hosts_list` = `local` named `ADMIN`; `hosts_detect` added `wsl:Ubuntu` and `wsl:Ubuntu-22.04`, disabled; scan of `Dự án\app one` (Vietnamese and a space) = a repo named "app one", added with that name; a folder with two repos asked the group question and became one Group project of 2 repos; a plain folder opened as a Folder project; adding that folder again showed `A project named "notes" already exists` inline and the dialog stayed; cloning a path that is not a repository showed git's message inline and left no folder; cloning a local repo added `upstream`; creating `scratch-project` ran `git init -b main` plus "Initial commit" (branch `main`); colour, hide, "Hiện 1 dự án đã ẩn", un-hide and remove worked; a rename to a taken name and an unknown colour were refused; removing a project left its folder on disk; after the app was killed and started again the projects were still listed. The test app data (`%APPDATA%` and `%LOCALAPPDATA%` `com.agentconsole.app`), the fixture folders and the Edge profiles were deleted.
> Visual check (Vite dev server and headless Edge, light and dark) of the start, group, no-Git, clone (empty and with an error) and create steps against the mockup's `openAddProj` states; computed styles of 18 element pairs equal except: M0's `Modal` border and shadow, the 1 px narrower content box that border causes, the longer Vietnamese button texts, and the spacing under the title (the dialog body already pads 12 px, so the subtitle has no top margin of its own).
