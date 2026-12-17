# AGENTS.md — instructions for coding agents (Codex, Claude, others)

Read this whole file before the first command.

## What this repo is

Termplex: a Windows desktop app (Tauri 2: Rust backend + React/TypeScript UI) that runs and supervises many Claude Code / Codex sessions, each in its own git worktree.

- Product spec: `docs/product/SPEC.md` (requirement ids `S-…`)
- Architecture and binding names/types/IPC: `docs/architecture/ARCHITECTURE.md`
- CLI protocols + recorded fixtures: `docs/architecture/PROTOCOLS.md`, `fixtures/protocol/`
- Visual reference: `docs/design/identity/` (identity B "Terminal", approved 26/11/2026); rules in `docs/design/DESIGN.md`,
  values in `docs/design/DESIGN_SYSTEM.md`, words in `docs/design/GLOSSARY.md`
- Work plan: `docs/plans/ROADMAP.md`, then one plan file per milestone `docs/plans/M<n>-*.md`

## How to take a task

1. Pick the first unchecked task in the lowest unfinished milestone in `docs/plans/ROADMAP.md`, unless the user names one. Tasks inside a milestone are ordered; do not skip ahead. Tasks in different milestones marked "parallel-safe" in ROADMAP may run at the same time on different branches.
2. Open its plan file and read: the milestone header (Goal, Global Constraints, Review Focus), the task, and the **Interfaces** block of every task it consumes.
3. Work on a branch named `m<n>/t<nn>-<slug>` (example `m2/t05-session-create`) created from `main`.
4. Follow the steps in order. **Test first**: write the failing test, run it, and see it fail for the stated reason before writing code. A test that passes before the code exists is wrong — fix the test.
5. Use exactly the names, signatures, file paths and strings the plan gives. If the plan is wrong or impossible, stop and write the problem in the task (a `> BLOCKED:` line under it) instead of inventing a different design.
6. Run the task's verification commands plus the milestone's full checks (below). Everything must pass.
7. Tick the task's checkboxes in the plan file and in ROADMAP.md, then commit (one commit per task, message `feat(M2-T05): <what>` or `fix(…)`/`test(…)`/`docs(…)`). Do not push unless the user asks.

## Commands

| What | Command |
|---|---|
| Install UI deps | `npm --prefix ui ci` |
| Rust tests (core) | `cargo test -p ac-core --all-features` |
| Rust tests (terminal host) | `cargo test -p termplex-host --all-features` |
| One Rust test | `cargo test -p ac-core --all-features <test_name>` |
| Rust lint | `cargo clippy --workspace --all-targets -- -D warnings` |
| Rust format check | `cargo fmt --all -- --check` |
| Regenerate TS bindings | `cargo test -p ac-core --all-features export_bindings` (writes `ui/src/bindings/`) |
| UI tests | `npm --prefix ui test` (Vitest, run mode) |
| One UI test file | `npm --prefix ui test -- src/features/composer/Composer.test.tsx` |
| UI type check | `npm --prefix ui run typecheck` |
| UI in a browser on fake data | `npm --prefix ui run dev` → http://localhost:1420 |
| Desktop app (dev) | `npm run tauri dev` (from repo root) |
| Full check before every commit | `npm run check` (= fmt check + clippy + cargo test --all-features + typecheck + vitest) |
| Live agent tests (real CLIs, costs tokens) | `$env:AC_LIVE='1'; cargo test -p ac-core --all-features --test live_agents -- --ignored --nocapture` (models: `AC_LIVE_CLAUDE_MODEL`, default `haiku`; `AC_LIVE_CODEX_MODEL`, default `gpt-6-luna`) |

## Rules

- `crates/ac-core` must not depend on tauri. Commands in `src-tauri` only convert arguments and call core.
- Types that cross IPC are defined once in Rust (`model.rs`, `agents/event.rs`) with `#[derive(TS)]`; never hand-write them in TS. `ui/src/bindings/` is generated — never edit it.
- UI code never imports `@tauri-apps/api` outside `ui/src/ipc/tauri.ts`. Everything goes through `Api`; every new command gets a FakeApi implementation in the same task.
- Every user-visible string goes through `t()` with keys in both `ui/src/i18n/vi.ts` and `ui/src/i18n/en.ts`.
- No new dependency unless ARCHITECTURE.md §1 lists it. If you need one, stop and ask.
- Never run destructive git commands on the user's repositories from tests: tests create their own repos in temp folders (`tempfile::TempDir`).
- Tests drop the Core before its temp folder; never `mem::forget` a value that owns a TempDir.
- Tests that need the real `claude`/`codex` CLI run only when `AC_LIVE=1`; they are `#[ignore]`d otherwise.
- Keep changes inside the files the task lists. Touching another file needs a reason in the commit message.
- Windows is the target. Use `std::path::PathBuf`, never string-join paths; spawn processes with `CREATE_NO_WINDOW`.
