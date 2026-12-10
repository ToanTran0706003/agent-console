# M30 — Accounts work like the reference app

> **Status:** written on 09/12/2026 from the owner's decisions of that day. They follow an audit of Termplex's accounts
> on `main` ecf0ab0c (four proof tests against the fake agent) and a read of the reference app's account code.
>
> **Release:** every task blocks 0.3.0. The owner decided on 09/12/2026 that 0.3.0 is not released until accounts are
> proven, so M22-T03, T04 and T05 run after M30, on a build that has it. T07b also waits for the owner's spare test
> accounts (he has none yet).
>
> **Mock gate:** none. The two new surfaces, the "Switched to <account>" dialog (T04b) and the Codex restart chip (T04c),
> follow the reference app's code, cited in their tasks, with M28's dialog and chip look.

**Source:** the owner's decisions of 09/12/2026 on the accounts audit.

## Goal

After this plan, accounts in Termplex behave as they do in the reference app, and nothing Termplex does can log anyone
out:

1. **Sign-in is safe.** Termplex signs in only inside a folder it made. Neither the environment Termplex was started with
   nor the launch settings can send a sign-in to another folder. "Sign in again" goes through a temporary folder and
   replaces the login only after the CLI says it is the same person. Nothing logs out and nothing revokes a token.
2. **History is shared.** Every Claude account, the System default login included, sees the same conversations. The same
   holds for every Codex account. Logins stay private to each account.
3. **One choice per provider.** The account picked in the status bar or in Settings › Accounts is the one every process
   uses. That covers chat and terminal sessions, `claude` or `codex` typed in a terminal tab, team workers, the "+" menu,
   and the helpers (title, first prompt, commit message, ticket ledger).
4. **Switching keeps the conversation.** An idle session goes on with the new account and its history, and its
   transcript says "Now on <account>". A running Claude terminal asks Keep or Restart. A running Codex terminal keeps its
   account and shows a chip that offers a restart.
5. **No wrong account.** A launch is refused with a clear message when its account is signed out, or when an API key in
   the environment would override it. It never runs on another login instead.
6. **Proven.** In CI, a fake-CLI matrix covers every spawn path, and a tripwire proves that tests never write the real
   `~/.claude` or `~/.codex`. A live run with the real CLIs on disposable folders checks sign-in, switch and resume.

## The owner decided (09/12/2026)

1. **0.3.0 waits for accounts.** 0.3.0 is not released until accounts are proven. M30 blocks 0.3.0, and M22-T03, T04
   and T05 come after it.
2. **Never log out or damage an existing login.**
   - No logout and no token revoke.
   - No sign-in into a folder Termplex did not create. The launch environment's `CLAUDE_CONFIG_DIR` or `CODEX_HOME`
     never redirects a sign-in.
   - Imported accounts sign in again through a temporary folder and never write into the other app's folder.
   - The two paths that sign in to a folder the caller names go: `login_open(null)` and
     `account_add(<primary folder>)`. The two test-guard gaps close.
   - Any such path is a release blocker, so this is the first task.
3. **History is shared across all accounts of a provider, the primary login included.**
   - Each account's history folders are junctions into `~/.claude` and `~/.codex`, and `history.jsonl` is a hard link.
   - Login files stay private.
   - Remove never follows a link.
   - Existing account folders are merged into the shared store without overwriting anything.
4. **One account choice per provider drives every process.**
   - That is every process in Goal 3. For terminals, a `claude` / `codex` wrapper for PowerShell, cmd and Git Bash
     reads the current choice at each run.
   - A table-driven fake-CLI test covers every spawn path.
   - The per-session account switch goes from the UI, the IPC and the core. Old databases keep working.
5. **Switching:**
   - Idle sessions follow the new choice at their next launch. They resume the conversation, and "Now on <account>"
     goes in the transcript.
   - Running Claude terminal sessions get "Switched to <account>" with Keep / Restart, where a restart resumes in
     place. A setting chooses Ask / Restart / Keep (default Ask).
   - A chat in the middle of a turn finishes it on the old account.
   - Running Codex terminals keep their account, with a chip and a banner that offer a restart.
   - The ARCHITECTURE, PROTOCOLS and SPEC sentences that say sessions are pinned are corrected.
6. **Guards:**
   - An account is checked as signed in before a launch ("Sign in to this account again").
   - A launch is refused rather than run on another account.
   - The sign-in link is shown, with a paste-code fallback.
   - An inherited `ANTHROPIC_API_KEY` gets a warning and is kept out of managed-account launches.
   - Duplicate Codex accounts are handled.
7. **Remote (WSL, SSH, Docker).** For 0.3.0 only the release text changes: remote sessions use the host's own login, and
   they are experimental. Accounts inside WSL are a later task (0.3.1).
8. **Proof:**
   - T07a: a fake-CLI matrix in CI, and a tripwire test.
   - T07b: a live run with the real CLIs on disposable folders, once the owner has spare test accounts. The owner's own
     login is System default and is only read. Its files are stamped before and after (size and modification time,
     never contents).

## What the code is today (read on `main` ecf0ab0c, 09/12/2026)

**The account model.**
- An account row has a provider, a label (the e-mail), a `config_dir`, `is_default`, and the import's source marker
  (`crates/ac-core/src/accounts.rs:120-182`).
  - System default is not a row: it means no row has `is_default`.
  - A launch on System default sets no variable (`config_env`, `accounts.rs:372-382`).
- `default_for` reads the selected row at each launch (`accounts.rs:321-343`). `select` and `set_default` only flip
  `is_default` (`accounts.rs:236-252`, `accounts.rs:302-319`).
- Each launch writes the account it used into `sessions.account_id`. When that account changed, it clears `agent_ref`
  (`bind_launch_account`, `crates/ac-core/src/sessions/mod.rs:1420-1431`).
  - So a session that wakes on another account silently starts a new conversation.
  - Audit proof 1: change the choice and wake a sleeping chat. It starts with no `--resume` and no notice.

**Sign-in.**
- `account_login` signs in hidden (`crates/ac-core/src/login.rs:558-685`).
  - A new account gets a new folder under `<data_dir>/accounts`.
  - "Sign in again" uses the account's own folder. For an imported account that is the other app's folder
    (`login.rs:589-615`).
- The sign-in command sets the account variable first and the launch settings' environment after it, so a
  `CLAUDE_CONFIG_DIR` or `CODEX_HOME` in the launch settings wins (`hidden_login_command`, `login.rs:34-61`). The test
  helper `assert_sign_in_env` asserts that it wins (`login.rs:286-352`).
- `login_open` opens a sign-in PTY on any folder, or on the CLI's default folder for `null`
  (`src-tauri/src/commands/auth.rs:97-119`, `LoginService::open` at `login.rs:719`). No UI calls it, but the command is
  registered (`src-tauri/src/main.rs:115-118`).
- `account_add` registers any existing folder, `~/.claude` included (`src-tauri/src/commands/accounts.rs:22-35`).
  "Sign in again" would then sign in there.
- `codex login` signs out the login already in its folder before it signs in, so an in-place Codex re-auth is not safe.
  The reference app re-authenticates Codex through a temporary folder for that reason.
- The Claude sign-in's stdin is null (`crate::proc::cmd`, `crates/ac-core/src/proc.rs:410-419`), so its "Paste code here
  if prompted" fallback cannot be used. Only the Codex link is shown (`parse_login_url`, `login.rs:98-110`).
- `auth_status` runs the status check on any folder the window names (`src-tauri/src/commands/auth.rs:73-93`). Claude
  creates a folder that does not exist (`docs/architecture/PROTOCOLS.md:316`).

**Test guards.** In testing builds `proc::find_cli` refuses a CLI found on PATH (`proc.rs:514-531`). Two paths skip it,
so a test that forgets `claude_path` can start the real CLI on the real login:
- a terminal session's start, which resolves its CLI with `resolve_program`
  (`crates/ac-core/src/sessions/terminal.rs:4056`, through `pty_program` at `terminal.rs:4279-4292`);
- the status check (`crates/ac-core/src/auth.rs:152`).

**Spawn paths and their environment.**
- **Chat.** `start_locked_with` takes the selection (`crates/ac-core/src/sessions/runtime_chat/mod.rs:1688-1691`). The
  adapters put the account variable first and the launch settings after it (`crates/ac-core/src/agents/claude.rs:787-792`,
  `crates/ac-core/src/agents/codex.rs:1007-1012`), so a `CLAUDE_CONFIG_DIR` in the launch settings overrides a managed
  account.
- **Terminal sessions.** `start_locked` takes the selection (`terminal.rs:4022-4029`), and `pty_spec` adds the account
  variable (`terminal_env`, `terminal.rs:1336-1341`).
  - A Codex terminal never resumes (`terminal_command`, `terminal.rs:1296-1323`).
  - A local Claude terminal resumes only when `agent_ref` is set, and nothing sets it for a local session.
- **Plain shells get no account.** Typing `claude` in one uses whatever login the shell inherited. These are:
  - the chat session's shell (`open_shell`, `terminal.rs:3403-3419`, `env: vec![]`);
  - a terminal tab (`terminal.rs:3566-3577`, `env: vec![]`);
  - a Blank terminal session (`terminal_env` gives nothing for Blank).
- **Helpers.**
  - The first prompt helper opens its own `AccountService` and uses the session's account or the selection
    (`crates/ac-core/src/sessions/hooks/first_prompt.rs:42-59`, `first_prompt.rs:208`).
  - The commit message helper does the same (`crates/ac-core/src/commit_message.rs:250-257`).
  - The ledger uses the Claude selection (`crates/ac-core/src/ledger/service.rs:381`). Its draft puts the launch settings
    after the account variable (`crates/ac-core/src/ledger/draft.rs:526-533`).
- **Usage has no probe process.** Rate limits come from a running agent and are recorded under the account it launched
  with (`runtime_chat/mod.rs:2342-2356`). The status check (`auth::check`, `auth.rs:146-177`) is the only probe.

**The per-session switch.** `Core::switch_session_account` ends a chat and pins the session to the new account
(`crates/ac-core/src/lib.rs:599-637`).
- It also changes the provider's selection (`lib.rs:627`), so every other session moves too (audit proof 2).
- The next wake of a pinned session goes back to the selection (audit proofs 3-4).
- Only the IPC `session_set_account` reaches it (`src-tauri/src/commands/auth.rs:141-149`). No UI calls
  `Api.sessionSetAccount` (`ui/src/ipc/api.ts:403`).

**History.** Each managed account folder keeps its own `projects` and `sessions`, so a conversation cannot be resumed on
another account (PROTOCOLS §5 "No resume across login folders", `docs/architecture/PROTOCOLS.md:336`).
- The Claude Remove text already says "Chat history shared with System default stays" (`ui/src/i18n/en.ts:46`), which is
  not true today.
- The Codex Remove text says history is deleted (`ui/src/i18n/en.ts:55`).

**Remove.** `remove_account` ends the agents on the account (`lib.rs:565-595`). It then deletes the account's folder when
that folder sits directly under `<data_dir>/accounts` (`forget_folder`, `accounts.rs:348-369`). Imported folders are
never deleted.

**Remote.** A remote session's sign-in is the host CLI's own status (`crates/ac-core/src/hosts/preflight.rs:144-152`).
Accounts do not reach WSL, SSH or Docker.

**Links Termplex can already make.**
- Junctions: `mklink /J` through `cmd.exe /D /C` and the process helper
  (`crates/ac-core/src/sessions/hooks/worktree.rs:214-233`).
- `unlink_junctions` removes them before a delete, without walking into them (`crates/ac-core/src/git/worktree.rs:401`).
- Junctions need no administrator rights and no Developer Mode (S-HD-3, `docs/product/SPEC.md:543-548`). The source
  guard `no_symbolic_links` allows them (`crates/ac-core/tests/source_guards.rs:235`).

**The reference app** (a read-only clone, read as data only).
- **History.**
  - Each account folder's history folders are merged into the default home and replaced by links (reference:
    `src/main/claude-accounts/profiles/setup/claude-profile-history.ts:15-26`). The folders are `projects`,
    `session-env`, `file-history`, `shell-snapshots`, `todos`, `paste-cache`, `tasks`, `plans` and `transcripts`.
    `sessions` is left out because it is each folder's registry of live processes.
  - While its entries move, a folder waits under a `…-merge` name, and conflicts stay there (reference:
    `src/main/filesystem/merged-directory-link.ts:18`).
  - `history.jsonl` is merged and linked (reference:
    `src/main/claude-accounts/profiles/setup/claude-profile-prompt-history.ts:147-238`).
  - Codex links `sessions`, `archived_sessions` and `rollout-migrations` (reference:
    `src/main/codex/history/shared-store/codex-account-history-fastpath.ts:26`). It writes `sqlite_home` only into the
    account's own `config.toml` (reference: `src/main/codex/history/shared-store/codex-account-sqlite-home-config.ts:27-50`).
- **Shells.** A `claude` shell function reads the selection pointer at each run (reference:
  `src/shared/shell/launch/agents/claude-shell-function.ts:10-40`). A `CLAUDE_CONFIG_DIR` that the user set in the pane
  wins, and an empty pointer restores the user's own folder.
- **Switch.**
  - Idle chats on another account stop, and they resume on the new account at their next turn. A chat in the middle of
    a turn keeps its agent (reference:
    `src/main/native-chat/agent-session-wire/host/structured-agent-session-account-switch.ts:8-33`).
  - Running Claude terminals get "Switched to {account}" with "Keep as is", "Restart" and "Don't ask again (restart
    automatically)" (reference:
    `src/renderer/src/components/provider-accounts/account-switch/AccountSwitchPromptDialog.tsx:74-143`).
  - The setting is `ask | restart | keep`, and absent means ask (reference:
    `src/shared/agent-accounts/claude/claude-account-switch-settings.ts:1-6`).
  - A team member's terminal, or a pane that is not running Claude, is left alone (reference:
    `src/main/runtime/session-lifecycle/projection/claude-running-pane-account-move.ts:107-186`).
  - Codex terminals show "Codex is still signed in as {account}" and "Restart this session to use {account}. It stays on
    the previous account until you do.", with "Keep old account" and "Restart" (reference:
    `src/renderer/src/components/terminal-pane/account-restart/CodexRestartChip.tsx:133-153`).
- **Sign-in.**
  - Codex re-auth goes through a temporary folder and is committed only for the same identity (reference:
    `src/main/codex-accounts/account-management/codex-account-registration.ts:102-196`).
  - Claude shows its sign-in link and takes a pasted code (reference:
    `src/shared/agent-accounts/claude/claude-sign-in-link.ts:7-13`,
    `src/main/claude-accounts/sign-in/claude-pasted-code-login.ts:44-120`).
  - Selecting a signed-out account is refused (reference:
    `src/main/claude-accounts/selection/claude-account-selection.ts:221-265`).
  - Four variables override a Claude login: `ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`, `CLAUDE_CODE_OAUTH_TOKEN` and
    `AWS_BEARER_TOKEN_BEDROCK` (reference: `src/main/claude-accounts/runtime-auth/environment.ts:8-13`).
- **Tests.**
  - An lstat-only tripwire on the primary Codex home fails the run on any change to auth, config or sessions
    (reference: `config/scripts/runtime-verification/codex-account/codex-primary-home-tripwire.mjs:27-165`).
  - End-to-end tests run with a home folder of their own (reference:
    `tests/e2e/desktop/electron-fixtures/electron-home-isolation.ts:5-122`).

## Global constraints

- **AGENTS.md.** Every task follows it:
  - Test first: write the RED test, run it, and see it fail for the stated reason.
  - The core has no tauri, and `src-tauri` commands only convert arguments and call the core.
  - IPC types are defined once in Rust with `#[derive(TS)]`. `ui/src/bindings/` is generated (`export_bindings`) and
    never edited.
  - No `@tauri-apps/api` outside `ui/src/ipc/tauri.ts`. Every new command gets a FakeApi in the same task, and every
    removed command leaves FakeApi and TauriApi in the same task.
- **Logins (owner rule, release blocker).**
  - No code path logs out, revokes a token, or signs in, writes a login file or deletes anything in a folder Termplex
    did not make.
  - Login files are never read: `.credentials.json`, the account part of `.claude.json`, and `auth.json`. Termplex
    moves them by rename (T01b), checks that they exist by metadata only (T05a), and asks the CLI who is signed in
    (`auth::check`).
  - A reviewer who finds a path that breaks this stops the merge.
- **Tests never touch the real System default folders.**
  - A testing build has no primary folder unless the test names one (`set_primary_for_test`, T01a).
  - From T07a, the CI run also fails if `.claude`, `.claude.json` or `.codex` appears in its home folder.
  - Tests that need the real CLIs run only with `AC_LIVE=1` and are `#[ignore]`d.
- **Links.**
  - Folders are linked with junctions only: `mklink /J` through `crate::proc::cmd` (`CREATE_NO_WINDOW`), which needs no
    administrator rights and no Developer Mode (S-HD-3). `history.jsonl` is linked with a hard link
    (`std::fs::hard_link`).
  - No symbolic links (`no_symbolic_links`).
  - Every delete unlinks first and never follows a link.
- **Paths.** Use `PathBuf`, never string-joined paths. On Windows, folders are compared case-insensitively after
  `canonicalize`.
- **Strings.**
  - Every string goes through `t()` in vi and en. Each task adds its own fragment `ui/src/i18n/settings/m30<task>.{en,vi}.ts`
    (for example `m30t04b.en.ts`), which `ui/src/i18n/index.ts:8-9` picks up by itself.
  - Words follow `docs/design/GLOSSARY.md`.
  - A transcript notice is a key with one parameter, `notice.<key>|<param>`, shown with `{handle}`
    (`ui/src/features/chat/group.ts:558-565`).
- **Error codes.** Each new `ErrorCode` gets `error.code.<snake>` in vi and en and a row in `ui/src/ipc/errorText.test.ts`.
- **No migration.** `sessions.account_id` stays, and from T03c it means "the account of the last launch". No new
  dependency: the `sqlite_home` line (T02) is written as text, without a TOML crate.
- **Look and screens.**
  - Dialogs and chips use M28's look and tokens only.
  - Each UI task is checked on fake data (`npm --prefix ui run dev`) at **1536×816 CSS px, DPR 1.25**, light and dark.
    The screenshots go in the PR.
- **Shared files.**
  - These files are shared: `SPEC.md`, `TRACEABILITY.md`, `ROADMAP.md`, `ARCHITECTURE.md`, `PROTOCOLS.md` and this plan.
    Merge `main` in before review.
  - When a task changes a SPEC requirement, the new wording (Appendix A) lands in the same commit, with a test that
    cites the id, and `node scripts/traceability.mjs --check` passes.
- **Names.** The reference app is never named in code, strings, docs or commits.

## Review focus

- **Folders Termplex did not make (T01a, T01b, T02).** No path signs in, writes a login file, or deletes anything in
  one. Read every `create_dir_all`, `rename`, `remove_*` and spawn in the diff with that question.
- **Removal (T02).** It unlinks first and never follows a link. The primary history survives the removal of every
  account.
- **Spawn paths (T03a, T03b, T07a).** Every spawn path is in the matrix. The source guard fails on a new one that is
  not.
- **Switching (T04a).** It never drops a conversation silently: the session resumes, or the transcript says why not.
- **Guards (T05a).** No launch falls back to another login: a refusal names the account and offers Sign in again.

## Order

| Task | Lane | Size | Depends | Release |
|---|---|---|---|---|
| T01a Sign-in only into a folder Termplex made | R+U | M | — | 0.3.0 |
| T01b "Sign in again" through a temporary folder | R+U | M | T01a | 0.3.0 |
| T02 Shared history | R+U | M | T01b | 0.3.0 |
| T03a One account environment for every agent and helper | R | M | T02 | 0.3.0 |
| T03b Plain terminals follow the choice: environment and wrapper | R | M | T03a | 0.3.0 |
| T03c No per-session account | R+U | S | T03b | 0.3.0 |
| T04a A switch keeps the conversation | R | M | T03c | 0.3.0 |
| T04b Running Claude terminals: "Switched to <account>" | R+U | M | T04a | 0.3.0 |
| T04c Running Codex terminals: chip, banner, restart | R+U | M | T04b | 0.3.0 |
| T05a Launch guards and the API key | R+U | M | T04c | 0.3.0 |
| T05b Sign-in help and duplicate Codex accounts | R+U | M | T05a | 0.3.0 |
| T06 Release text | D | S | T05b | 0.3.0 |
| T07a Fake-CLI matrix and tripwire in CI | R | M | T05b | 0.3.0 |
| T07b Live run on disposable folders | L | M + owner time | T06, T07a; the owner's spare test accounts | 0.3.0 |

The tasks run in this order, one PR each. Most of them share `accounts.rs`, `lib.rs`, `ui/src/ipc/{api,fake,tauri}.ts`
or the matrix test, so each depends on the one before it. T06 and T07a share no file and may run side by side.

---

## Tasks — release 0.3.0

### Task M30-T01a (R+U): Sign-in only into a folder Termplex made

**Why this task exists:** owner decision 2. Today four paths can sign in over an existing login, and two test guards can
start the real CLI. Both are described in "What the code is today": the launch environment wins, `login_open`,
`account_add`, and an imported account's own folder.

**Size:** M. **Risk:** data loss (a login), public API (IPC removed). **Depends:** —.

**Files:**
- Core: `crates/ac-core/src/{accounts.rs,login.rs,auth.rs,error.rs,events.rs,lib.rs}`.
- `crates/ac-core/src/sessions/terminal.rs` (only `pty_program` and the resolver that `start_locked` passes).
- The import module `crates/ac-core/src/*_import.rs` (only the skip).
- Tests: `crates/ac-core/tests/{login.rs,source_guards.rs}`, `crates/ac-core/tests/*_import.rs`, and the new
  `crates/ac-core/tests/cli_from_path.rs`.
- Tauri: `src-tauri/src/commands/{accounts.rs,auth.rs}`, `src-tauri/src/main.rs`, and `src-tauri/src/bridge.rs` (the
  `LoginEnded` arm at `bridge.rs:109`).
- UI: generated `ui/src/bindings/`, `ui/src/ipc/{api,fake,tauri}.ts`, `ui/src/ipc/fake.accounts.test.ts`,
  `ui/src/ipc/errorText.test.ts`, and `ui/src/i18n/settings/m30t01a.{en,vi}.ts`.
- Docs: `docs/product/SPEC.md` (S-AC-1, S-AC-7, the first change to S-AC-13, new S-AC-14) and
  `docs/architecture/ARCHITECTURE.md` (§11 at `:593`, and the IPC rows at `:389-394`). Also this plan and ROADMAP.

**Interfaces.**

```rust
// accounts.rs
impl AccountService {
    /// System default's own login folder: CLAUDE_CONFIG_DIR / CODEX_HOME of Termplex's own environment when set, else
    /// %USERPROFILE%\.claude / %USERPROFILE%\.codex (HOME when USERPROFILE is unset). A testing build answers only what
    /// `set_primary_for_test` gave, and is an error otherwise, so no test can reach the real folders.
    pub fn primary_dir(&self, provider: Provider) -> Result<PathBuf>;
    #[cfg(any(test, feature = "testing"))]
    pub fn set_primary_for_test(&self, provider: Provider, dir: PathBuf);
    /// Ok only for a folder Termplex made. All of these must hold:
    ///  - it is a direct child of `root`, named `claude-…` or `codex-…` (letters, digits and `-`);
    ///  - it is spelled without `.` or `..`, and is inside `root` once canonical;
    ///  - it is neither inside nor holding either provider's primary folder (Claude's also covers %USERPROFILE%\.claude.json).
    /// Else AccountFolderNotOwned.
    pub(crate) fn ensure_owned(&self, dir: &Path, root: &Path) -> Result<()>;
    /// What production adds with: `ensure_owned` first, then the row.
    pub(crate) fn add_owned(&self, provider: Provider, label: &str, dir: &Path, root: &Path) -> Result<Account>;
    #[cfg(any(test, feature = "testing"))]
    pub fn add(&self, provider: Provider, label: &str, config_dir: Option<&str>) -> Result<Account>; // tests only, unchanged
}

// error.rs: "Termplex signs in only inside a folder it made."; UI key error.code.account_folder_not_owned
ErrorCode::AccountFolderNotOwned

// login.rs: the launch settings without CLAUDE_CONFIG_DIR / CODEX_HOME, then the account's variable, then NO_CWD_SEARCH.
fn sign_in_env(settings: &Settings, provider: Provider, dir: &Path) -> Vec<(String, String)>;

// lib.rs: the status check the window asks for. `config_dir` must be None (System default) or a listed account's
// folder, else NotFound. The src-tauri command `auth_status` calls this instead of `auth::check`.
pub fn auth_status(&self, provider: Provider, config_dir: Option<&str>) -> Result<AuthStatus>;
```

**Removed, with their tests, FakeApi and TauriApi methods.**
- Core: `LoginService::open` (`login.rs:719`), `open_command` (`:737`), `write`, `resize` and `close` (`:789-798`),
  `pty_login_spec` (`:63-96`), and `CoreEvent::LoginEnded` (`crates/ac-core/src/events.rs:57`, name at `:91`).
- Commands: `login_open`, `login_write`, `login_resize` and `login_close` (`src-tauri/src/commands/auth.rs:97-139`), and
  `account_add` (`src-tauri/src/commands/accounts.rs:22-35`). Their registrations go too (`src-tauri/src/main.rs:105`,
  `:115-118`).
- UI: `Api.accountAdd` (`ui/src/ipc/api.ts:372`), `Api.loginOpen`, `loginWrite`, `loginResize` and `loginClose`
  (`api.ts:393-398`), and `"login-ended"` in the events map (`api.ts:116`).

**Rules.**
- `account_login` chooses the folder, then calls `ensure_owned` before anything is created or started. A new account's
  folder is still made by Termplex under `<data_dir>/accounts`.
- "Sign in again" is refused with `AccountFolderNotOwned` on an account whose folder fails `ensure_owned`: an imported
  account, or an older row on a folder Termplex did not make. T01b then gives that account the temporary-folder path.
- `primary_dir` reads Termplex's own environment at each call. The launch settings' environment never names a primary
  folder: it is dropped from the sign-in here, and refused for managed launches in T03a.
- `auth::check` and `pty_program` resolve a bare name with `find_cli`'s testing rule: refused unless `AC_LIVE=1` or
  `AC_ALLOW_PATH_CLI=1`.
- The import skips a profile whose folder is a primary folder, is inside one, or holds one. Such a profile would be
  System default under another name. It is counted as skipped, not as an error.

- [x] **Failing tests:**
  - `a_launch_env_login_folder_never_redirects_a_sign_in` (`login.rs` unit).
    - Setup: the launch settings set `CLAUDE_CONFIG_DIR` and `CODEX_HOME` to `user-dir`.
    - Expected: the sign-in environment names the account folder, with no other value for either variable.
    - RED: today `user-dir` wins. `assert_sign_in_env` (`login.rs:286-352`) asserts that, and flips with this task.
  - `sign_in_again_refuses_a_folder_termplex_did_not_make` (`crates/ac-core/tests/login.rs`, cites S-AC-14).
    - Setup: an account row (testing `add`) on a temp folder outside `<data_dir>/accounts`.
    - Expected: `account_login(Some(id))` answers `AccountFolderNotOwned` and starts nothing: the fake CLI's args log
      stays empty, and the folder's file list and modification times do not change.
    - RED: today the sign-in runs there.
  - `the_primary_folder_is_never_owned` (`accounts.rs` unit, cites S-AC-14).
    - Setup: a primary folder from `set_primary_for_test`.
    - Expected: `ensure_owned` refuses the primary folder, a folder inside it, a folder that holds it, a `..` spelling, a
      grandchild of the root, and a junction under the root that points at the primary folder.
    - RED: there is no `ensure_owned`.
  - `primary_dir_is_an_error_in_tests_without_an_override` (`accounts.rs` unit). RED: there is no `primary_dir`.
  - `an_imported_account_is_not_signed_in_inside_the_other_apps_folder` (`crates/ac-core/tests/login.rs`). RED: today
    the sign-in runs there (`crates/ac-core/src/login.rs:606-615`).
  - `import_skips_a_profile_on_a_primary_folder` (`crates/ac-core/tests/*_import.rs`). RED: today it is imported.
  - `auth_status_refuses_a_folder_that_is_not_an_account` (`lib.rs` unit). RED: there is no `Core::auth_status`, and
    today the command runs the CLI on any folder.
  - `a_terminal_start_never_takes_the_cli_from_path_in_tests` and `the_status_check_never_takes_the_cli_from_path_in_tests`
    (new `crates/ac-core/tests/cli_from_path.rs`).
    - Setup: the child-process pattern of `crates/ac-core/tests/claude_process.rs:222-250`, without
      `AC_ALLOW_PATH_CLI`. A `claude.cmd` on the child's PATH writes a marker file.
    - Expected: a Claude terminal start without `claude_path`, and `auth::check(Claude, …, None)`, leave no marker.
    - RED: today `terminal.rs:4056` and `auth.rs:152` start it.
  - `no_command_signs_in_a_folder_the_caller_names` (`crates/ac-core/tests/source_guards.rs`, cites S-AC-14).
    - Expected: no `login_open`, no `account_add` command and no `LoginService::open` remains in `src-tauri/src` or
      `crates/ac-core/src`.
    - RED: they exist.
  - Fake: `fake_has_no_sign_in_pty_and_no_free_folder_add` (`ui/src/ipc/fake.accounts.test.ts`). Expected: `loginOpen`
    and `accountAdd` are not on the FakeApi. RED: they are.
- [x] **Step:** see each test fail for its reason, then implement. Run `export_bindings`. Remove the commands, the event
  and the Api methods. `accountLogin` is the only sign-in left.
- [x] **Step:** in the same commit, put the SPEC wording (Appendix A: S-AC-1, S-AC-7, S-AC-13 part 1, S-AC-14) and the
  ARCHITECTURE §11 and IPC rows. Run `node scripts/traceability.mjs --check`.
- [x] **Verify:**
  - Each named test with `cargo test -p ac-core --all-features <name>`, plus
    `cargo test -p ac-core --all-features --test cli_from_path`.
  - `export_bindings`, `npm --prefix ui test -- src/ipc/fake.accounts.test.ts`, and `npm --prefix ui run typecheck`.
  - The full check in CI.

### Task M30-T01b (R+U): "Sign in again" through a temporary folder

**Why this task exists:** owner decision 2. `codex login` signs out the login already in its folder, and an imported
account's folder belongs to the other app. A re-auth must leave the working login alone until the CLI says the new login
is the same person.

**Size:** M. **Risk:** a login lost on a failed or mismatched re-auth. **Depends:** T01a.

**Files:**
- Core: `crates/ac-core/src/{login.rs,accounts.rs,error.rs}`, and the import module (only the exclusion on adoption).
- Tests: `crates/ac-core/tests/login.rs`.
- UI: `ui/src/state/accounts.ts` (the mismatch message), `ui/src/state/accounts.test.tsx`, `ui/src/ipc/fake.ts`,
  `ui/src/ipc/errorText.test.ts`, and `ui/src/i18n/settings/m30t01b.{en,vi}.ts`.
- Docs: SPEC (S-AC-4, and the second change to S-AC-13), this plan and ROADMAP.

**Interfaces.**

```rust
// error.rs: "You signed in as {email}. Sign in again as {account}."; the two e-mails are the error's detail
ErrorCode::ReauthOtherAccount

// login.rs: the folder a re-auth signs in to, made by Termplex: <data_dir>/accounts/<provider>-<new id>
fn staging_dir(root: &Path, provider: Provider) -> PathBuf;

// accounts.rs: the account's own login file, found by name and never opened.
pub(crate) fn login_file(provider: Provider) -> &'static str;   // Claude ".credentials.json", Codex "auth.json"
```

**Rules.**
- Every "Sign in again" signs in inside a new staging folder made by `staging_dir`. It never signs in inside the
  account's own folder.
- After the CLI ends, `auth::check` on the staging folder must report the account's identity: the same e-mail
  (case-insensitive) and the same organization or workspace.
- **Same identity, account on a folder Termplex made.**
  1. The account's login file is renamed aside (`<file>.termplex-old`).
  2. The staging folder's login file is renamed into the account folder.
  3. `auth::check` on the account folder must say logged in, as the same person. Then the old file is deleted.
     Otherwise both renames are undone.
  4. The staging folder is deleted, and the identity and time are updated.
  - No login file is read.
- **Same identity, imported account.** The staging folder becomes the account's folder. The row's `config_dir` moves to
  it, the source marker is cleared, and the import's exclusion is saved, so a later sync does not import that profile
  again. The other app's folder is not touched.
- **Another identity, a failure, or a cancel.** The staging folder is deleted, and the account's folder and row stay as
  they were. Another identity answers `ReauthOtherAccount`.
- For Claude, `.credentials.json` is assumed to be where the login lives on Windows. T07b proves it. If it is wrong, the
  fallback is in-place re-auth, and only for Claude folders that Termplex made, as the reference app does
  (Open question 4).

- [x] **Failing tests** (`crates/ac-core/tests/login.rs`, with the fake `.cmd` CLI pattern of `crates/ac-core/tests/login.rs:340-380` writing a
  fake login file into the folder it was given):
  - `reauth_signs_in_a_staging_folder_and_moves_only_the_login_file`, cites S-AC-4. The account folder's other files keep
    their bytes and times. RED: today it signs in in place.
  - `reauth_as_another_person_is_refused_and_keeps_the_working_login`, cites S-AC-4. Expected: `ReauthOtherAccount`, the
    staging folder gone, and the account's login file unchanged (size and modification time). RED: today the identity is
    overwritten.
  - `a_cancelled_reauth_leaves_no_staging_folder`.
  - `an_imported_account_moves_to_a_termplex_folder_on_reauth`, cites S-AC-13. Expected: the other app's folder keeps
    its file list and times; the row's `config_dir` passes `ensure_owned`; the next sync does not import it again.
    RED: refused since T01a.
  - UI: `a_reauth_as_another_person_says_who_signed_in` (`ui/src/state/accounts.test.tsx`).
  - Also (same file): `a_failed_reauth_keeps_the_working_login`, and
    `a_login_that_does_not_work_in_the_account_folder_is_put_back` (the move is undone when `auth::check` on the
    account's folder does not say the same person). The T01a test
    `an_imported_account_is_not_signed_in_inside_the_other_apps_folder` is replaced by
    `an_imported_account_moves_to_a_termplex_folder_on_reauth`, which keeps its check on the other app's folder.
- [x] **Verify:** the named tests, `npm --prefix ui test -- src/state/accounts.test.tsx`, and typecheck. The full check
  in CI.

### Task M30-T02 (R+U): Shared history

**Why this task exists:** owner decision 3. Without one history store, a switch cannot resume (PROTOCOLS
`:336`). T04a needs this task.

**Size:** M. **Risk:** data loss in the user's real history folders, a link that a delete follows. **Depends:** T01b.

**Files:**
- Core: the new `crates/ac-core/src/account_history.rs`, `crates/ac-core/src/{accounts.rs,lib.rs}`, and
  `crates/ac-core/src/git/worktree.rs` (`unlink_junctions` becomes `pub(crate)`).
- `crates/ac-core/src/sessions/hooks/worktree.rs` (`directory_junction` becomes `pub(crate)`).
- `crates/ac-core/src/usage_analytics.rs` (one regression test).
- Tests: the new `crates/ac-core/tests/account_history.rs`.
- UI: `ui/src/i18n/en.ts` and `ui/src/i18n/vi.ts` (the Codex Remove text, `accounts.codex.removeBody`), and
  `ui/src/i18n/i18n.test.ts` if it pins that text.
- Docs: SPEC (new S-AC-15, and S-AC-9), and ARCHITECTURE (§11 at `:597`, and `:1125`). Also this plan and ROADMAP.

**Interfaces.**

```rust
// account_history.rs
pub const CLAUDE_HISTORY_DIRS: [&str; 9] = ["projects", "session-env", "file-history", "shell-snapshots", "todos",
    "paste-cache", "tasks", "plans", "transcripts"];
pub const CODEX_HISTORY_DIRS: [&str; 3] = ["sessions", "archived_sessions", "rollout-migrations"];
pub const CLAUDE_HISTORY_FILE: &str = "history.jsonl";
pub const MERGE_SUFFIX: &str = ".termplex-merge";

pub struct ShareReport {
    pub linked: Vec<String>,
    pub kept_private: Vec<(String, String)>,  // (name, why): another drive, a link failed
    pub conflicts: u32,                        // entries left in <name>.termplex-merge
}

/// Links an account folder's history into `store` (the provider's primary folder), merging what it holds first.
/// Refuses a folder `ensure_owned` refuses. Creates a missing history folder in the store (an empty folder only).
pub fn share(provider: Provider, account_dir: &Path, store: &Path) -> Result<ShareReport>;
/// Every history folder of the account is a junction to the store's (and for Claude the file is one hard-linked file).
pub fn is_shared(provider: Provider, account_dir: &Path, store: &Path) -> bool;
/// Removes every junction under the account folder without walking into one (`git::worktree::unlink_junctions`).
pub fn unlink_shared(account_dir: &Path) -> Result<()>;

// lib.rs: every account folder Termplex made, both providers. Called by Core::open (a failure is logged, never fatal),
// after a sign-in adds an account, and after T01b moves an imported account. Imported folders are never shared.
pub fn share_account_history(&self) -> Result<()>;
```

**Rules.**
- **Merge, per history folder.**
  1. The account's real folder `<name>` is renamed to `<name>.termplex-merge`.
  2. Each entry moves into the store's `<name>` by rename. Folders present on both sides are merged entry by entry. A
     file present on both sides stays in the `.termplex-merge` folder and counts as a conflict.
  3. A junction `<name>` → the store's `<name>` is made, and an empty `.termplex-merge` folder is removed.
  - Nothing in the store is ever overwritten or deleted.
  - When a rename fails because the store is on another drive, the folder is renamed back. It stays private and is
    reported.
- **`history.jsonl` (Claude).** The account's lines are appended to the store's file once, and the account's file is
  replaced by a hard link to it. On another drive, the file stays private.
  - The CLI may rewrite the file and split the link. The launch check (`is_shared`, used by T04a) then finds the split,
    and `share` joins the two files again.
- **Codex.** The account's own `config.toml` gets one marked line, `sqlite_home = "<store>"`, as the first line. It is
  written as a TOML basic string with `\` and `"` escaped, and the file is replaced atomically (temp file and rename).
  The store's `config.toml` is never written. Never linked: `log`, `tmp`, `.tmp`, `.sandbox`, `secrets`, and the
  app-server and ipc folders.
- **Never shared.** Login files, `settings.json`, `.claude.json`, `config.toml` (apart from the one line) and every
  other file. A Claude account's `sessions` folder is not linked either: it is the registry of live processes.
- **Remove.** `forget_folder` calls `unlink_shared` first, then deletes the folder. A hard-linked `history.jsonl` loses
  only its name. When the unlink fails, nothing is deleted and the account stays, with the existing "Couldn't delete"
  message (`lib.rs:588-591`).
- An imported account's folder is never linked, and neither is a folder that fails `ensure_owned`.

- [x] **Failing tests** (`crates/ac-core/tests/account_history.rs`; the store is a temp folder given by
  `set_primary_for_test`):
  - `sharing_links_every_history_folder_and_keeps_logins_private`, cites S-AC-15. After `share`, each history folder is
    a junction (by its reparse tag), and the login file and `settings.json` are still regular files inside the account
    folder. RED: there is no `account_history`.
  - `merging_never_overwrites_the_store`. The same file name on both sides keeps the store's bytes, and the account's
    copy waits in `projects.termplex-merge`.
  - `removing_an_account_leaves_the_shared_history_intact`, cites S-AC-9 and S-AC-15. Store files written through the
    account's junction are still in the store after `Core::remove_account`, and the account folder is gone.
  - `a_failed_unlink_deletes_nothing`. A junction held open makes the unlink fail. RED: there is no unlink step.
  - `codex_sqlite_home_is_written_only_in_the_account_config`. The store's `config.toml` keeps its bytes.
  - `an_imported_account_folder_is_never_linked`.
  - `core_open_shares_existing_account_folders_and_survives_a_failure`. A store that cannot be written leaves Core::open
    working.
  - Regression: `shared_history_is_counted_once` (`crates/ac-core/src/usage_analytics.rs`). The canonical-path dedup at
    `usage_analytics.rs:285-333` already covers it, so this test is not RED. It exists to keep it so.
- [x] **Step:** see each fail for its reason, then implement. Update the Codex Remove text in vi and en: the account's
  sign-in and settings are deleted, and the shared history stays.
  - Done as written, with two notes. The junction is made right after the account's folder is set aside and before its
    entries move, so a link that cannot be made puts the folder back whole; the end state is the one of steps 1-3. A
    store on another drive is found before anything is renamed (volume serial numbers), so nothing has to be renamed
    back. Moves into the store use `MoveFileExW` without the replace flag, which fails when the name is taken.
  - A Codex account's `sqlite_home` line is written only when all three of its history folders are shared.
  - `Core::account_login` (sign-in, then `share_account_history`) is what the `account_login` command calls.
- [x] **Verify:** `cargo test -p ac-core --all-features --test account_history`, the usage test, and typecheck and
  vitest for the string. The full check in CI.

### Task M30-T03a (R): One account environment for every agent and helper

**Why this task exists:** owner decision 4. There are three faults today:
- each spawn path builds the account variable its own way;
- two paths let the launch settings override a managed account (`agents/claude.rs:787-792`, `ledger/draft.rs:526-533`);
- the helpers read `sessions.account_id`, which is not the choice.

**Size:** M. **Risk:** a launch on the wrong login. **Depends:** T02.

**Files:**
- Core: `crates/ac-core/src/{accounts.rs,error.rs,commit_message.rs,usage.rs}`, `crates/ac-core/src/agents/{mod.rs,claude.rs,codex.rs}`,
  `crates/ac-core/src/sessions/runtime_chat/mod.rs`, `crates/ac-core/src/sessions/terminal.rs` (`pty_spec`),
  `crates/ac-core/src/sessions/hooks/{spawn.rs,first_prompt.rs}`, `crates/ac-core/src/ledger/{draft.rs,service.rs}`, and
  `crates/ac-core/src/team/mod.rs` (`codex_user_dir`).
- `crates/ac-core/src/bin/fake_agent.rs`: a JSON environment log.
- Tests: the new `crates/ac-core/tests/account_matrix.rs`, and `crates/ac-core/tests/source_guards.rs`.
- UI: `ui/src/ipc/errorText.test.ts`, and `ui/src/i18n/settings/m30t03a.{en,vi}.ts`.
- Docs: SPEC (S-AC-2), and ARCHITECTURE (rule 3 at `:490`). Also this plan and ROADMAP.

**Interfaces.**

```rust
// accounts.rs
impl AccountService {
    /// The provider's choice: the selected account, or None for System default. Every launch reads it here.
    pub fn current(&self, provider: Provider) -> Result<Option<Account>>;
}
/// The one environment of an agent or helper process. The order is:
///  1. the launch settings of `agent` (`hooks::spawn::launch_env`);
///  2. then the account's CLAUDE_CONFIG_DIR / CODEX_HOME, last, so nothing after it changes the folder.
/// A managed account is refused with AccountEnvOverride when the launch settings set that same variable; on System
/// default they apply (they are the user's own default).
pub(crate) fn agent_env(settings: &Settings, agent: AgentKind, account: Option<&Account>) -> Result<Vec<(String, String)>>;

// error.rs: "Settings › Agents sets {variable}, which would start this on another login. Remove it there, or select
// System default."
ErrorCode::AccountEnvOverride

// agents/mod.rs: SpawnOptions.extra_env becomes `env`, built by agent_env; the adapters stop calling account_env.
pub struct SpawnOptions { /* … */ pub env: Vec<(String, String)>, /* … */ }
```

- **Fake agent.** With `AC_FAKE_ENV_JSON=<file>`, it writes `{"claude": <CLAUDE_CONFIG_DIR or null>, "codex": <CODEX_HOME
  or null>, "auth_vars": [<names of the four Claude auth variables that are set>]}`. It writes names only, never values.
  `AC_FAKE_ENV_LOG` stays as it is.
- **Callers.**
  - `start_locked_with` (`runtime_chat/mod.rs:1690`), terminal `start_locked` (`terminal.rs:4022-4029`),
    `first_prompt.rs:42-59`, `commit_message.rs:250-257`, `ledger/service.rs:381` and `team/mod.rs:2035-2061` call
    `current`.
  - `first_prompt` uses the core's `AccountService` instead of a new one.
  - No helper reads `sessions.account_id`.
  - `usage::account_for_usage` has no caller and goes.
- **The matrix.** `crates/ac-core/tests/account_matrix.rs` is one table.
  - Rows: chat Claude, chat Codex, chat restart, chat wake, terminal Claude, terminal Codex, a "+" launch in an existing
    worktree, a team worker, the first prompt, the commit message, the ledger draft.
  - Columns: System default, managed A, managed B.
  - Each cell starts the fake CLI, reads `AC_FAKE_ENV_JSON`, and checks that the folder is the column's (System default:
    no variable, or the launch settings' own).
  - T03b, T04a and T07a add rows.
- **The source guard** `every_cli_spawn_is_in_the_account_matrix` lists the files that call `find_cli`, `pty_program` or
  `LineProcess::spawn` for `claude` or `codex`. It fails when that list differs from the matrix's own list of paths.

- [x] **Failing tests:**
  - `account_matrix_every_agent_and_helper_uses_the_choice` (`crates/ac-core/tests/account_matrix.rs`), cites S-AC-2.
    RED: the first prompt and the commit message use `sessions.account_id`, and the ledger draft lets the launch settings
    win.
  - `a_launch_setting_never_overrides_a_managed_account` (`accounts.rs` unit). RED: there is no `agent_env`, and today
    the launch settings win.
  - `the_choice_is_read_at_each_launch_not_from_the_session_row`. Uses audit proof 3's setup: the session row on B,
    choice A. Expected: the next start is on A. Not RED, since today it already starts on A; this test keeps it so after
    T03c.
  - `every_cli_spawn_is_in_the_account_matrix` (`crates/ac-core/tests/source_guards.rs`). RED: there is no matrix list.
- [x] **Verify:** `cargo test -p ac-core --all-features --test account_matrix`, the named tests, and the full check in
  CI.
  - Done as written, with these notes. The matrix also has a pass where the launch settings name a login folder while
    account A is selected: every row that starts a CLI of its own is refused there, and no fake agent starts (today the
    chat, the terminal and the ledger draft ran on the launch settings' folder).
  - A refused launch is refused before it is recorded, so the session's `account_id` and conversation stay as they were.
  - `SpawnOptions.account` goes with `extra_env`: `env` is the only place an adapter gets a login folder from. The chat
    test seam (`set_test_program`) stands in for the launch settings only; `accounts::with_account` still puts the
    account's folder last.
  - `SessionService` gets the core's `AccountService` (`set_accounts`, called by `Core::open`) for the first prompt.
  - `g1_branch_recipe_prefers_session_account_and_falls_back_to_default` pinned the old rule; it is now
    `g1_branch_recipe_runs_on_the_choice_not_the_session_account`.
  - The error's title `error.code.account_env_override` is in `ui/src/i18n/settings/st08.{en,vi}.ts`, which must list
    every error code; no `m30t03a` fragment was needed.

### Task M30-T03b (R): Plain terminals follow the choice: environment and wrapper

**Why this task exists:** owner decision 4. Typing `claude` in a terminal tab, a Blank terminal session or the chat
session's shell uses whatever login the shell inherited. The CEO checked `terminal.rs:3403-3419` and
`terminal.rs:3566-3577`. The status bar can say account B while the tab runs on System default.

**Size:** M. **Risk:** a shell started on the wrong login. Quoting in batch files. **Depends:** T03a.

**Files:**
- Core: the new `crates/ac-core/src/shell_wrappers.rs`, `crates/ac-core/src/{accounts.rs,lib.rs}`,
  `crates/ac-core/src/sessions/terminal.rs` (`open_shell`, the tab spawn, `pty_spec` for Blank), and
  `crates/ac-core/src/sessions/hooks/spawn.rs` (`tab_command_spec`).
- Tauri: `src-tauri/src/commands/accounts.rs` (`account_select` calls `Core::select_account`).
- Tests: `crates/ac-core/tests/account_matrix.rs` and the new `crates/ac-core/tests/shell_wrappers.rs`.
- Docs: SPEC (one sentence added to S-AC-2), and ARCHITECTURE (rule 3). Also this plan and ROADMAP.

**Interfaces.**

```rust
// lib.rs: the one way the selection changes (status bar, palette, Settings, Codex add, import adoption). It updates the
// rows and then writes the pointer files. T04a adds the effects of a switch; T05a adds the signed-in check.
pub fn select_account(&self, provider: Provider, id: Option<&str>) -> Result<Vec<Account>>;

// shell_wrappers.rs
/// <data_dir>/shell: the pointer files `current-claude` and `current-codex`, and `bin/` with the wrappers.
pub fn shell_root(data_dir: &Path) -> PathBuf;
/// Writes `current-<provider>`: the selected folder's name (`claude-…` / `codex-…`, ASCII), or empty for System
/// default. Temp file, then rename.
pub fn publish_pointer(root: &Path, provider: Provider, account: Option<&Account>) -> Result<()>;
/// Writes bin/claude.cmd, bin/codex.cmd (cmd and PowerShell) and bin/claude, bin/codex (sh, for Git Bash), all ASCII.
/// Every path they use comes from the environment, so a non-ASCII user folder is no problem for cmd.
pub fn install(root: &Path) -> Result<()>;
/// The environment of a shell: PATH with bin/ first, TERMPLEX_SHELL, TERMPLEX_ACCOUNTS, TERMPLEX_CLAUDE_EXE /
/// TERMPLEX_CODEX_EXE (the CLI the settings or PATH give, never the wrapper), TERMPLEX_CLAUDE_SYSTEM /
/// TERMPLEX_CODEX_SYSTEM (Termplex's own CLAUDE_CONFIG_DIR / CODEX_HOME, maybe empty), and for each provider the folder
/// of the current choice as CLAUDE_CONFIG_DIR / CODEX_HOME plus the same value in TERMPLEX_CLAUDE_INJECTED /
/// TERMPLEX_CODEX_INJECTED.
pub(crate) fn shell_env(settings: &Settings, accounts: &AccountService, root: &Path) -> Result<Vec<(String, String)>>;
```

**Rules for the wrapper**, the same for cmd and sh:
1. If `CLAUDE_CONFIG_DIR` still equals `TERMPLEX_CLAUDE_INJECTED`, the user did not change it in this shell, so the
   wrapper reads the pointer at each run:
   - a name → `%TERMPLEX_ACCOUNTS%\<name>`;
   - empty → `TERMPLEX_CLAUDE_SYSTEM`, or unset when that is empty;
   - a name with a character other than a letter, a digit or `-` → refused, with exit code 1 and one line saying why.
2. A `CLAUDE_CONFIG_DIR` that the user set in the shell wins, as in the reference app.
3. Then it runs `TERMPLEX_CLAUDE_EXE` with every argument and returns its exit code. With no CLI found, it prints the
   "not installed" line and exits with 9009.

Codex is the same with `CODEX_HOME`.

**Other rules.**
- PowerShell finds `claude.cmd` in `bin/` first because `bin/` is first on PATH.
- The pointer files are written by `select_account`, by every other path that changes `is_default` (Codex add, import
  adoption, remove), and by `Core::open`.
- A WSL tab gets no wrapper. Accounts in WSL are Later (0.3.1).
- `open_shell`, the local tab spawn and a Blank terminal session's `pty_spec` take `shell_env` instead of `env: vec![]`.

- [x] **Failing tests:**
  - `account_matrix_a_terminal_tab_and_the_chat_shell_follow_the_choice` (`account_matrix.rs`, cites S-AC-2).
    - Setup: a tab (cmd) and the chat shell. Each runs `claude` through the wrapper with the fake CLI as
      `TERMPLEX_CLAUDE_EXE` and `AC_FAKE_ENV_JSON` from the Blank launch settings.
    - Steps: run once on A, switch to B with `select_account`, run again in the same shell.
    - Expected: A, then B.
    - RED: the shell has no account, and there is no wrapper.
  - `wrapper_reads_the_pointer_at_each_run`, `wrapper_keeps_a_folder_the_user_set`, `wrapper_restores_system_default`
    and `wrapper_refuses_a_bad_pointer` (`crates/ac-core/tests/shell_wrappers.rs`, running `claude.cmd` through
    `cmd.exe /D /C`). RED: there is no `shell_wrappers`.
  - `wrapper_sh_reads_the_pointer_at_each_run`, run with Git Bash's `bash.exe` when it is installed. Otherwise the test
    prints that it was skipped. RED: as above.
  - `a_blank_terminal_session_gets_the_shell_env`. RED: `terminal_env` gives nothing for Blank.
- [x] **Verify:** `cargo test -p ac-core --all-features --test shell_wrappers`, the matrix, and the full check in CI.
  - Done as written, with these notes. An account on a folder that is not under `<data_dir>/accounts` (an imported
    account, an older row) cannot be named by a pointer, so its pointer is `:outside` and the wrapper refuses with "Sign
    in to it again in Termplex" (S-AC-13 then moves it). A missing pointer file is refused too.
  - The sh wrapper ends with 127 when no CLI was found: an exit code above 255 does not reach a POSIX shell.
  - A batch-file CLI (an npm shim) runs without `call`, so its arguments are not expanded twice, and its end closes the
    wrapper's `setlocal`, which keeps the shell's own variables. `TERMPLEX_*_EXE` never names a Termplex `bin` folder.
  - PATH is `bin/` followed by the PATH the PTY would have had (portable-pty's own, from the registry), so a tool installed
    since Termplex started is still found.
  - `AccountService` writes the pointers after every change of `is_default` (select, set default, an add, adoption, a
    removal) and `sync_orca_accounts` after an import (`orca_import.rs`, one line). `select` and `set_default` fail when a
    pointer cannot be written; the others log it. `proc::resolve_in` became `pub(crate)` to look past wrapper folders.
  - There is no Blank launch setting, so the matrix test types `AC_FAKE_ENV_JSON` into each shell. Each shell must find
    Termplex's wrapper first before `claude` is typed (cmd: `where`; the chat shell is PowerShell: `Get-Command`), so no
    other CLI can start. The matrix's account folders moved under `<data>/accounts`, where a pointer can name them.
  - `account_select` keeps its Claude sign-in check in the command until T05a moves it into `select_account`.

### Task M30-T03c (R+U): No per-session account

**Why this task exists:** owner decision 4. `switch_session_account` changes the global choice, and its pin is undone at
the next wake (audit proofs 2-4). With one choice per provider it has no meaning left.

**Size:** S. **Risk:** an old database. **Depends:** T03b.

**Files:**
- Core: `crates/ac-core/src/lib.rs`, `crates/ac-core/src/sessions/mod.rs`, and `crates/ac-core/src/agent_switch/facts.rs`.
- Tests: `crates/ac-core/tests/account_switch.rs` (deleted), `crates/ac-core/tests/accounts_review.rs` (the switch
  thread at `:319`), and `crates/ac-core/tests/source_control_g1.rs` (`:543` seeds through `bind_launch_account`).
- Tauri: `src-tauri/src/commands/auth.rs` and `src-tauri/src/main.rs`.
- UI: `ui/src/ipc/{api,fake,tauri}.ts`, `ui/src/ipc/fake.accounts.test.ts`, and `ui/src/i18n/{en,vi}.ts`.
  - `accounts.pick.helpSession` (`en.ts:588`, unused) goes.
  - `notice.account_switched` (`en.ts:597`) stays, because old transcripts still hold it, and a key with no text would
    show as raw text (`group.ts:558-565`).
- Docs: SPEC (S-AC-8), ARCHITECTURE (§11 at `:595`, and the IPC row at `:394`), and PROTOCOLS (`:338`). Also this plan
  and ROADMAP.

**Removed:**
- `Core::switch_session_account` (`lib.rs:599-637`) and `SessionService::set_account` (`sessions/mod.rs:1403-1417`).
- The command `session_set_account` (`src-tauri/src/commands/auth.rs:141-149`, registered at `main.rs:119`).
- `Api.sessionSetAccount` (`api.ts:403`, `fake.ts:2637`, `tauri.ts:672`).

**Rules.**
- `sessions.account_id` stays, as "the account of the last launch". Details shows it (`DetailsPane.tsx:245`), usage
  uses it, and T04 compares it with the choice. No migration, so an older database opens as it is.
- `agent_switch::facts::current_account` (`agent_switch/facts.rs:44-55`) reads the choice. A `SwitchTarget.account_id`
  other than the choice is refused. §23 has no UI, so this only keeps the code honest.

- [x] **Failing tests:**
  - `no_per_session_account_remains` (`source_guards.rs`, cites S-AC-8). There is no `switch_session_account`,
    `set_account(` or `session_set_account` in non-test code. RED: they exist.
  - `an_old_database_with_session_accounts_opens_and_follows_the_choice` (`crates/ac-core/tests/core_open.rs`, cites
    S-AC-8). Rows written with `account_id` = B and the choice A: the next launch is on A. Not RED, since the launch
    already reads the choice. It keeps an old database working once `set_account` is gone.
  - Fake: `fake_has_no_session_account_switch`. RED: `sessionSetAccount` is on the FakeApi.
- [x] **Verify:** the named tests, typecheck, vitest, and the full check in CI.
  - Done as written, with these notes. `ChatRuntime::launch_account` had no caller left once `current_account` reads
    the choice, so it went too (`sessions/runtime_chat/mod.rs`); the agent's own `launch_account` state stays.
  - The switch-lock test in `accounts_review.rs` tested only the removed switch and went with it. `account_matrix.rs`
    seeds the session row through `bind_launch_account`, as `source_control_g1.rs` does.
  - `agent_switch.rs::switch_never_writes_cli_folders` switched onto an account other than the selection. It now runs on
    the selection, and a switch that names another account is refused.
  - PROTOCOLS `:336` still says S-AC-8 clears `agent_ref` on a switch; T04a rewrites that paragraph.

### Task M30-T04a (R): A switch keeps the conversation

**Why this task exists:** owner decision 5. Today a session that launches on another account loses its conversation
without a word (audit proof 1). With T02 the conversation is in the shared store, so it can resume.

**Size:** M. **Risk:** a resume of the wrong conversation, a chat stopped in the middle of a turn. **Depends:** T03c.

**Files:**
- Core: `crates/ac-core/src/sessions/mod.rs` (`bind_launch_account`), `crates/ac-core/src/sessions/runtime_chat/mod.rs`,
  `crates/ac-core/src/sessions/terminal.rs` (`terminal_command` and the start), `crates/ac-core/src/lib.rs`
  (`select_account`), and `crates/ac-core/src/account_history.rs` (`claude_transcript_exists`).
- Tests: `crates/ac-core/tests/accounts_review.rs` (`:243-249` keeps its wake on the new account and now also expects
  `--resume`), and `crates/ac-core/tests/account_matrix.rs`.
- UI: `ui/src/i18n/settings/m30t04a.{en,vi}.ts`.
- Docs: SPEC (new S-AC-16 parts 1-2, S-AC-2's "never changes a running agent" sentence, the §23 status note), and
  PROTOCOLS (`:336`). Also this plan and ROADMAP.

**Interfaces.**

```rust
// sessions/mod.rs: records the launch account. Keeps agent_ref when the old and the new account both use the shared
// history (System default counts as shared); otherwise clears it and says so. Writes the notices below when the
// account changed.
pub fn bind_launch_account(&self, id: &str, account: Option<&Account>, shared: bool) -> Result<LaunchBind>;
pub enum LaunchBind { Same, Resumes, Fresh }

// runtime_chat/mod.rs: under the agent's operation lock, a chat whose agent runs on another account than `current` is
// stopped the way the app's idle sleep stops it (`sleep_if`, :2506) when it is idle. When it is in a turn, it is
// marked and stopped at the turn's end.
pub(crate) fn release_off_account(&self, session_id: &str, current: Option<&str>) -> Result<Release>;
pub(crate) enum Release { NotRunning, Same, Stopped, AfterTurn }

// account_history.rs: `<store>/projects/*/<id>.jsonl` exists (one level, no read of the file)
pub fn claude_transcript_exists(store: &Path, id: &str) -> bool;
```

**Notices** (keys in vi and en):
- `notice.account_now|<label>`: "Now on <label>".
- `notice.account_now_system`: "Now on System default".
- `notice.account_fresh|<label>`: "Now on <label>: this account cannot see the earlier conversation, so the agent
  starts fresh."

**Rules.**
- `select_account` calls `release_off_account` for every chat of that provider. An idle chat is stopped, and its next
  message starts it on the new account with `--resume` (Codex: `thread/resume`). A chat in a turn finishes that turn on
  the old account, then stops. Team leads and workers count as chats here.
- A local Claude terminal session starts with `--session-id <new id>` when it has no `agent_ref`, and records it as
  `agent_ref`. It starts with `--resume <agent_ref>` only when `claude_transcript_exists` finds it. When it is not
  found, it starts fresh and records a new id.
  - `/clear` in a terminal starts a new conversation that Termplex does not know about, so a later resume brings back
    the one before `/clear`. This is named in Risks.
- §23 is not built, so its account rules only get the status note of Appendix A.

- [x] **Failing tests:**
  - `a_wake_on_another_account_resumes_and_says_so` (`accounts_review.rs`, cites S-AC-16). Uses audit proof 1's setup,
    with both accounts shared. Expected: the args have `--resume conversation-made-on-a`, and the transcript has
    `notice.account_now|b@example.com`. RED: no `--resume`, and no notice.
  - `a_wake_on_an_unshared_account_starts_fresh_and_says_so`, cites S-AC-16. RED: there is no notice.
  - `selecting_another_account_stops_idle_chats_only`. An idle chat stops. A chat held in a turn (`AC_FAKE_STDIN_GATE`)
    keeps running until its turn ends, then stops. Both start on B with `--resume`. RED: neither stops today.
  - `a_claude_terminal_records_its_conversation_and_resumes_it`. The first start has `--session-id <id>`. After sleep,
    with `projects/x/<id>.jsonl` in the store, the start has `--resume <id>`. Without the file, a new `--session-id`.
    RED: no `--session-id`.
  - Matrix rows: wake, restart and terminal start after a switch, with the expected args.
- [x] **Verify:** the named tests, `--test account_matrix`, and the full check in CI.
  - Done as written, with these notes. `SessionService::bind_launch` gives `bind_launch_account` its `shared`: the last
    launch's account and this one both keep their conversations in the store (System default does; an account removed
    since counts too, since S-AC-9 cleared the conversations of an unshared one). The chat start and the terminal start
    both go through it. "Shared" here means the history folders are junctions into the store; Claude's `history.jsonl`
    (the prompt history, which the CLI may rewrite apart from the store's) does not decide a resume.
  - A notice is written only when the session had a conversation: a first launch gets none. A fourth key,
    `notice.account_fresh_system`, covers the fresh start on System default after an unshared account, which the three
    keys above did not.
  - `RuntimeReporter` (`sessions/runtime.rs`, outside the list): `bind_account` takes the account and it gains
    `set_agent_ref`, since the terminal reaches the session row only through it. `source_control_g1.rs` follows the new
    `bind_launch_account` signature.
  - `terminal_command` takes `ClaudeConversation` (`Resume` / `New`) instead of a resume reference. The transcript is
    looked for in the folder the launch runs in: its `CLAUDE_CONFIG_DIR` (the account's, or the launch settings' on
    System default), else System default's; for a shared account that is the store.
  - A chat released at the end of its turn sends the queue's first message at once, which starts it on the new choice.
  - The matrix has a `TerminalWake` row, the launch settings log the fake agent's arguments, and
    `account_matrix_a_launch_after_a_switch_resumes_the_conversation` checks the restart, wake and terminal rows on
    shared accounts. `orca_global_selection_changes_future_launches_but_not_running_agents` shares a and b and expects
    `--resume`; it is Windows-only now, as sharing is.

### Task M30-T04b (R+U): Running Claude terminals: "Switched to <account>"

**Why this task exists:** owner decision 5. A running Claude terminal keeps its old login, so the user must be asked.
The reference app's dialog and setting are given above.

**Size:** M. **Risk:** a restart that ends work in progress. **Depends:** T04a.

**Files:**
- Core: the new `crates/ac-core/src/settings_blocks/accounts.rs`, `crates/ac-core/src/settings_blocks/mod.rs`,
  `crates/ac-core/src/model.rs` (`Settings` at `:837` and `SettingsPatch` at `:954`), `crates/ac-core/src/events.rs`, and
  `crates/ac-core/src/lib.rs`.
- Tauri: `src-tauri/src/commands/accounts.rs`, `src-tauri/src/main.rs` and `src-tauri/src/bridge.rs`.
- UI: generated `ui/src/bindings/`, `ui/src/ipc/{api,fake,tauri}.ts`, and `ui/src/ipc/fake.accounts.test.ts`.
- UI components: the new `ui/src/features/accounts/AccountSwitchDialog.tsx` and its test,
  `ui/src/features/accounts/AccountDialogs.tsx` (the host at `:7-13`), and
  `ui/src/features/settings/panes/accounts/index.tsx` with its test.
- UI strings: `ui/src/i18n/settings/m30t04b.{en,vi}.ts`.
- Docs: SPEC (S-AC-16 part 3, and the out-of-scope line at `:244`), and ARCHITECTURE (the events list and the IPC
  table). Also this plan and ROADMAP.

**Interfaces.**

```rust
// settings_blocks/accounts.rs; Settings gets `#[serde(default)] pub accounts: AccountsSettings`, and SettingsPatch the
// same field as an Option.
#[derive(Default)] pub struct AccountsSettings { pub running_claude: RunningSwitch }
#[derive(Default)] pub enum RunningSwitch { #[default] Ask, Restart, Keep }   // TS: "ask" | "restart" | "keep"

// events.rs: window event "account-switch-ask"; never merged in the bridge.
CoreEvent::AccountSwitchAsk(SwitchAsk)
pub struct SwitchAsk { pub id: String, pub account_label: Option<String>, pub sessions: Vec<SwitchAskSession> }
pub struct SwitchAskSession { pub session_id: String, pub title: String, pub resumes: bool }

// lib.rs; command account_switch_answer(ask_id, restart, always_restart) -> ()
pub fn account_switch_answer(&self, ask_id: &str, restart: Vec<String>, always_restart: bool) -> Result<()>;
```

```ts
// api.ts
accountSwitchAnswer(askId: string, restart: string[], alwaysRestart: boolean): Promise<void>;
// events map
"account-switch-ask": SwitchAsk;
```

**Rules.**
- **Which sessions.** After a Claude switch, the running local Claude terminal sessions whose launch account is not the
  new choice. Team members are left out (the reference app does the same).
  - Keep: nothing happens.
  - Restart: each one restarts in place.
  - Ask: one `AccountSwitchAsk` is sent. A newer switch replaces an unanswered ask, and the old id is then refused.
- **Restart in place** = the terminal's sleep (not marked as stopped by the user), then its start. The start reads the
  choice and resumes (T04a). A session that cannot resume shows `resumes: false`, and the dialog says it starts fresh.
- **The dialog** (reference: `AccountSwitchPromptDialog.tsx:74-143`):
  - Title "Switched to <account>". Body: "These Claude terminals still use <old account>. Restart them to use <account>;
    each one continues its conversation."
  - When there are 2 or more sessions, a ticked list.
  - "Don't ask again (restart automatically)", with the hint "You can change this in Settings › Accounts."
  - Buttons: "Keep as is" and "Restart session" / "Restart N sessions".
- **Settings › Accounts › Claude** gets the row "When you switch accounts, running Claude terminals", with Ask / Restart
  / Keep.

- [x] **Failing tests:**
  - `a_claude_switch_asks_about_running_terminals_on_the_old_account` (core, cites S-AC-16). RED: there is no event.
  - `restart_answers_resume_in_place_and_keep_answers_nothing`, and
    `always_restart_sets_the_setting_and_a_stale_ask_is_refused`.
  - `team_members_are_never_listed`.
  - UI: `the_switch_dialog_lists_and_restarts_the_ticked_sessions` and `settings_accounts_running_switch_row`.
  - Fake: `fake_account_switch_ask_and_answer`.
- [x] **Step:** screenshots of the dialog with 1 and 3 sessions, light and dark, at 1536×816.
- [x] **Verify:** the named tests, `export_bindings`,
  `npm --prefix ui test -- src/features/accounts/AccountSwitchDialog.test.tsx`, typecheck, and the full check in CI.
  - Done as written, with these notes. The core tests are in `accounts_review.rs`, on T04a's `Switch` set-up; its
    terminals take no `CLAUDE_CONFIG_DIR` in the launch settings, which a launch on a managed account refuses.
  - The hint says "Settings > Accounts": S-VI-4 allows no `›` in a string, and the app writes settings paths with `>`.
  - One terminal reads as one by key, not by plural rules (Vietnamese has no singular form): `accounts.switch.bodyOne`,
    and `accounts.switch.bodyFresh` when it cannot resume. In the list, a session that cannot resume says "Starts a new
    conversation", as the reference app's row reason does.
  - The old account is not in `SwitchAsk`: the dialog names it from the listed sessions' `account_id` in the session
    list, and joins the labels when they differ.
  - Closing the dialog (Esc, backdrop) is Keep as is with "Don't ask again" as ticked, as the reference app's
    `onOpenChange`. A refused answer (`not_found`: a newer switch replaced the question) closes it without a message.
  - A Claude switch clears the open question even when it lists nothing. Restart in place skips a listed session that
    no longer runs, and one failed restart does not stop the others; the start waits for the old PTY's end (at most
    10 s).
  - The fake lists the same sessions and says every one resumes (it has no transcripts).
  - The out-of-scope line loses "terminal restart policy and"; "Codex stale-session overlay" goes with T04c.
  - Outside the list: `ui/src/ipc/seed.ts` (the `accounts` block default, which the `Settings` type now needs),
    `ui/src/features/accounts/accounts.css` (the dialog's list and checkbox row), and ARCHITECTURE §11's "One choice"
    sentence (Appendix A, without T04c's Codex part).

### Task M30-T04c (R+U): Running Codex terminals: chip, banner, restart

**Why this task exists:** owner decision 5. A Codex terminal keeps its account, as in the reference app. It needs to say
so, and to offer a restart that keeps the conversation. Today a Codex terminal never resumes (`terminal.rs:1296-1323`).

**Size:** M. **Risk:** resuming another worktree's thread. **Depends:** T04b.

**Files:**
- Core: `crates/ac-core/src/sessions/terminal.rs` (`terminal_command`, the restart), the new
  `crates/ac-core/src/sessions/codex_thread.rs`, and `crates/ac-core/src/lib.rs`.
- Tauri: `src-tauri/src/commands/sessions.rs` (one command) and `src-tauri/src/main.rs`.
- UI: `ui/src/ipc/{api,fake,tauri}.ts`, the terminal view's header area (`ui/src/features/terminal/TerminalView.tsx`),
  `ui/src/features/statusbar/StatusBar.tsx` and its accounts test, and `ui/src/i18n/settings/m30t04c.{en,vi}.ts`.
- Docs: SPEC (S-AC-16 part 4, and the out-of-scope line), and PROTOCOLS (`:296`). Also this plan and ROADMAP.

**Interfaces.**

```rust
// codex_thread.rs: the newest rollout in <store>/sessions/YYYY/MM/DD/rollout-*.jsonl that was written after `since`,
// whose first line is a session_meta with this `cwd`, and that no other live session holds as agent_ref. Only the
// first line of a file is read. This is the layout hosts/conversation.rs already reads (its test
// find_codex_rollout_by_cwd at hosts/conversation.rs:704).
pub fn find_thread(store: &Path, cwd: &Path, since: SystemTime, taken: &[String]) -> Option<String>;

// lib.rs; command session_restart_on_choice(session_id) -> Session
/// Codex terminal: find and record the thread, then sleep and start with `codex resume <thread>`. It starts fresh, with
/// a notice, when no thread is found.
pub fn restart_on_choice(&self, session_id: &str) -> Result<Session>;
```

**Rules.**
- The UI computes "stale": a running Codex terminal session whose `account_id` is not the Codex choice.
  - In the terminal's header: the chip "On <old account>".
  - When the chip opens, the reference app's words: "Codex is still signed in as <old account>" and "Restart this
    session to use <account>. It stays on the previous account until you do.", with "Keep old account" and "Restart".
  - In the status bar: "N Codex sessions are still on the previous account", with "Restart all".
- `terminal_command` for Codex adds `resume <id>` when `resume_ref` is set. Today that only happens after
  `restart_on_choice` recorded it. A later wake then resumes too.

- [x] **Failing tests:**
  - `find_thread_picks_this_folders_newest_unclaimed_rollout` (`codex_thread.rs`). Covers another `cwd`, an older file,
    a claimed id, and a broken first line. RED: there is no `find_thread`.
  - `restart_on_choice_resumes_the_codex_thread_on_the_new_account`, cites S-AC-16. Expected args `["resume", <id>]`,
    and the env on B. RED: Codex never resumes.
  - `a_codex_terminal_without_a_thread_restarts_fresh_with_a_notice`.
  - UI: `a_stale_codex_terminal_shows_the_chip_and_the_status_line`.
- [x] **Step:** screenshots of the chip and the status line, light and dark.
- [x] **Verify:** the named tests, `npm --prefix ui test -- src/features/statusbar/StatusBar.accounts.test.tsx`,
  typecheck, and the full check in CI.
  - Done as written, with these notes. `terminal_command` takes the thread as `ClaudeConversation::Resume` (Codex has no
    `New`: it chooses its own ids), with Codex's options before `resume`, as on a remote host. Only
    `restart_on_choice` records a local Codex terminal's `agent_ref`.
  - `find_thread` looks in the folder the restart's launch uses (its `CODEX_HOME`, else System default's), so the
    thread of an old account that does not share its history is not found. Folders compare after `canonicalize`
    (Windows without case), the id must be a UUID, and a first line over 1 MiB is not read. The resume test also writes
    a newer rollout of another worktree, which is never taken.
  - When no thread is found and the session has one recorded (the thread its run resumed, whose rollout may not have
    changed since), it keeps that one. With none, the notice is `notice.codex_fresh|<label>` or
    `notice.codex_fresh_system`: `bind_launch_account` writes none for a session that had no conversation.
  - Team members' terminals are left out by the window and refused by the core, as for a Claude switch. A lock keeps
    two restarts from claiming one thread, and "Restart all" restarts them one after another. Known limit: two Codex
    terminals in one folder share the newest-rollout rule, so the first to restart takes the newest thread written
    since it started.
  - The chip sits in the terminal's own line (its prompt line), before Find, and opens a `Menu` dialog in the exit
    card's type, as the composer's model chip opens its `Menu`. Focus goes to "Keep old account", never to Restart, as
    in the reference app. "Keep old account" takes the session out of the status bar's count for that choice, as the
    reference app's dismissed notices; the chip stays, since it says which account the terminal runs on.
  - With one session the status bar's button says "Restart"; with more, "Restart all". The window keeps the session
    the command answers.
  - Outside the list: `crates/ac-core/src/sessions/mod.rs` (the module line), `ui/src/features/terminal/terminal.css`
    and `ui/src/features/statusbar/statusbar.css` (the card's width, the line's warning text), ARCHITECTURE (the IPC
    row and §11's Codex part, Appendix A), and the generated TRACEABILITY.md.

### Task M30-T05a (R+U): Launch guards and the API key

**Why this task exists:** owner decision 6.
- Today nothing checks, before a launch, that the account is still signed in.
- Codex accounts can be selected while signed out. Only Claude is checked, and that check sits in a Tauri command
  (`src-tauri/src/commands/accounts.rs:54-81`).
- `account_set_default` skips the check (`src-tauri/src/commands/accounts.rs:119-123`).
- An `ANTHROPIC_API_KEY` in Termplex's environment silently beats every Claude account (PROTOCOLS `:322`).

**Size:** M. **Risk:** a launch refused for a login that is fine (a false negative). **Depends:** T04c.

**Files:**
- Core: `crates/ac-core/src/{accounts.rs,lib.rs,error.rs,pty.rs}`, `crates/ac-core/src/agents/{mod.rs,process.rs}`
  (`env_remove`), `crates/ac-core/src/shell_wrappers.rs`, and every `PtySpec {` literal (one more field, a mechanical
  change).
- Tauri: `src-tauri/src/commands/accounts.rs` and `src-tauri/src/main.rs`.
- UI: `ui/src/ipc/{api,fake,tauri}.ts`, `ui/src/features/settings/panes/accounts/index.tsx` and its test,
  `ui/src/ipc/errorText.test.ts`, and `ui/src/i18n/settings/m30t05a.{en,vi}.ts`.
- Docs: SPEC (new S-AC-17, and S-AC-2's last sentence), and the ARCHITECTURE IPC rows. Also this plan and ROADMAP.

**Interfaces.**

```rust
// accounts.rs
pub const CLAUDE_AUTH_VARS: [&str; 4] = ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_OAUTH_TOKEN",
    "AWS_BEARER_TOKEN_BEDROCK"];
/// The folder exists (never created here) and holds the login file (metadata only), else the CLI's status is asked
/// once. Otherwise AccountSignedOut.
pub(crate) fn ensure_signed_in(account: &Account, settings: &Settings) -> Result<()>;
/// The names of the CLAUDE_AUTH_VARS that Termplex's own environment has. Values are never returned.
pub fn inherited_auth_vars() -> Vec<String>;

// error.rs: "Sign in to this account again." (the UI adds the Sign in again action)
ErrorCode::AccountSignedOut

// pty.rs and agents: names removed from the child's environment after it is built
pub struct PtySpec { /* … */ pub env_remove: Vec<String> }
pub struct SpawnOptions { /* … */ pub env_remove: Vec<String> }

// lib.rs: the Settings warning reads it; command `accounts_env_warning`
pub fn accounts_env_warning(&self) -> Vec<String>;
```

**Rules.**
- `agent_env` (T03a) calls `ensure_signed_in` for a managed account. Every launch in the matrix is then refused the same
  way, with the account's e-mail and Sign in again. There is no fallback to another login.
- `select_account` refuses a signed-out account for both providers ("Sign in to this account again before selecting
  it."). The check moves from `src-tauri/src/commands/accounts.rs:61-76` into the core.
- `account_set_default` (the command, `Api.accountSetDefault` at `api.ts:376`, `fake.ts:2515`) goes. Selection has one
  path.
- **API key.**
  - A managed Claude launch removes `CLAUDE_AUTH_VARS` from the child's environment.
  - The `claude` wrapper removes them for that one run when the pointer names a managed account.
  - System default keeps them: they are the user's own set-up.
  - Settings › Accounts › Claude shows a warning when `accounts_env_warning` is not empty: "<NAME> is set in Termplex's
    environment. It overrides System default's Claude login; managed accounts do not use it." Names only.
- A missing account folder is never created. Claude would create it and run signed out (PROTOCOLS `:316`).

- [x] **Failing tests:**
  - `a_signed_out_account_is_refused_on_every_launch_path` (`account_matrix.rs`, cites S-AC-17). The login file is
    removed from B's folder, and every row on B answers `AccountSignedOut` with no fake CLI started. RED: today they
    start.
  - `a_missing_account_folder_is_refused_not_created`. RED: Claude-style launches create it today.
  - `selecting_a_signed_out_codex_account_is_refused`. RED: only Claude is checked, and only in src-tauri.
  - `managed_claude_launches_never_see_the_api_key` (`account_matrix.rs` with `AC_FAKE_ENV_JSON`).
    - Setup: a child test process (the pattern of `claude_process.rs:222-250`) with `ANTHROPIC_API_KEY=test` in its
      environment.
    - Expected: `auth_vars` is empty on A and B, and lists the name on System default.
    - RED: today it is inherited.
  - `wrapper_drops_the_api_key_for_a_managed_account` (`shell_wrappers.rs`).
  - UI: `settings_warns_about_an_inherited_api_key`.
- [x] **Verify:** the named tests, `--test account_matrix`, typecheck, vitest, and the full check in CI.
  - Done as written, with these notes. `ensure_signed_in` looks for the login file by name only; without it, the CLI's
    status is asked once. A named folder's Claude status is asked without the four auth variables (`auth.rs`, outside the
    list): with `ANTHROPIC_API_KEY` set, `claude auth status` says logged in even for an empty folder (PROTOCOLS `:322`),
    and the launch that follows has no key.
  - A refusal's text names the account: "<e-mail>: Sign in to this account again." The window shows the code's title,
    "Sign in to this account again", with that text under Details. The Sign in again action is the account's own row in
    Settings > Accounts; the chat and terminal error views have no button for it (their files are not in this task).
  - The first prompt's helper falls back to its own branch name on any helper failure, so its matrix row checks only that
    no CLI started. The team worker's row reads the refusal from its lead, which runs on the same choice.
  - `LineProcess::spawn_removing_env` carries `SpawnOptions.env_remove`; `spawn` is it with nothing removed, so its
    other callers did not change. The source guard also looks for the new name.
  - `accounts::agent_env_remove` gives the names. The chat (`runtime_chat/mod.rs`), a terminal's `pty_spec`, the recipe
    helpers (`commit_message.rs`) and the ledger draft (`ledger/draft.rs`) apply it.
  - `AccountService::set_default` stays as a row primitive the tests use; the command and `Api.accountSetDefault` went.
  - Settings disables a Codex row whose status says signed out, as it already did for Claude.
  - Tests that launch on a managed account write an empty login file into its temp folder (`accounts_review.rs`,
    `core_open.rs`, `ledger_draft.rs`, `source_control_g1.rs`, `shell_wrappers.rs`, and two unit tests). The error's
    title is in `st08.{en,vi}.ts`, which lists every code, and `errorText.ts` maps it.

### Task M30-T05b (R+U): Sign-in help and duplicate Codex accounts

**Why this task exists:** owner decision 6.
- The Claude sign-in shows no link, and it cannot take a code: its stdin is null.
- A Codex account can be added twice.
  - `add_authenticated` checks duplicates for Claude only (`crates/ac-core/src/accounts.rs:205-213`).
  - Codex add selects the new row (`accounts.rs:219`).

**Size:** M. **Risk:** a sign-in that hangs on a pipe. **Depends:** T05a.

**Files:**
- Core: `crates/ac-core/src/{login.rs,accounts.rs,error.rs}`.
- Tests: `crates/ac-core/tests/login.rs`.
- Tauri: `src-tauri/src/commands/accounts.rs` and `src-tauri/src/main.rs`.
- UI: `ui/src/ipc/{api,fake,tauri}.ts`, `ui/src/state/accounts.ts` and its test, the sign-in UI in
  `ui/src/features/settings/panes/accounts/index.tsx` with `AccountsSection.login.test.tsx`, and
  `ui/src/i18n/settings/m30t05b.{en,vi}.ts`.
- Docs: SPEC (S-AC-3, S-AC-7), and the ARCHITECTURE IPC rows. Also this plan and ROADMAP.

**Interfaces.**

```rust
// login.rs: writes `code` and a newline to the running Claude sign-in's stdin. NotFound when there is none.
pub fn account_login_code(&self, request_id: &str, code: &str) -> Result<()>;
// parse_login_url also accepts https://claude.ai/… and https://claude.com/… OAuth links (as the reference app's
// claude-sign-in-link.ts:7-13), still refusing any other host.

// error.rs: "This Codex account is already added."
ErrorCode::CodexAccountExists
```

```ts
accountLoginCode(requestId: string, code: string): Promise<void>;
```

**Rules.**
- The Claude sign-in's stdin is piped and kept open until it ends. It is closed on cancel. Stdout and stderr are scanned
  for the link, and the link reaches the window by the existing `onUrl` channel (`ui/src/state/accounts.ts:111-140`).
- The window shows Copy link and Open for both CLIs. Claude also gets a "Paste code" field, with the hint "If the
  browser shows a code instead of returning here, paste it here."
- A code is at most 512 characters and holds no control character. It is never logged or stored.
- Codex add: the same e-mail (case-insensitive) and the same workspace as an existing Codex account gives
  `CodexAccountExists`. The new folder is deleted, and the selection is unchanged. Another workspace under the same
  e-mail is a new account, as S-AC-3 already says.

- [x] **Failing tests:**
  - `claude_sign_in_shows_its_link_and_takes_a_pasted_code` (`tests/login.rs`, cites S-AC-7). The fake `claude.cmd`
    prints an OAuth link and waits for a line. The link reaches `on_url`, and the code written arrives as the fake's
    input. RED: stdin is null, and the Claude link is not parsed.
  - `a_second_codex_account_with_the_same_workspace_is_refused`, cites S-AC-3. RED: it is added and selected.
  - `the_same_codex_email_in_another_workspace_is_added`.
  - UI: `the_claude_sign_in_shows_the_link_and_a_paste_code_field`.
- [x] **Verify:** the named tests, `npm --prefix ui test -- src/features/settings/AccountsSection.login.test.tsx`,
  typecheck, and the full check in CI.
  - Done as written, with these notes. The Claude link is parsed as the reference app's
    `claude-pasted-code-login.ts:9-11,23-41` does (`claude.ai` / `claude.com`, `/oauth/authorize` or
    `/cai/oauth/authorize`); the plan's citation `claude-sign-in-link.ts:7-13` is about when that app can catch the link.
  - The Claude sign-in's input is held per request (`LoginService`'s pending entry) while the CLI runs and closed when
    `run_hidden` returns, on an end, a cancel or a deadline. `account_login_code` writes outside the locks, so the end of
    a sign-in never waits for a write. A code is trimmed first; an empty one is refused too.
  - The link box shows the link itself in a mono chip with Copy link and Open, for both CLIs, as the reference app's
    sign-in prompt does. Claude's Paste code field sits under it with Continue.
  - `the_same_codex_email_in_another_workspace_is_added` passes before the change: it guards that the new refusal does
    not take another workspace. `orca_hidden_codex_login_captures_url_selects_add_and_keeps_selection_on_reauth` added the
    same e-mail and workspace twice; its second add is now in another workspace.
  - Files outside the list: `crates/ac-core/src/error.rs` holds the code; its title is in `st08.{en,vi}.ts`, which lists
    every code, `errorText.ts` maps it and `errorText.test.ts` has its row.
  - **CEO addition (S-AC-17's Sign in again, which T05a left out).** A chat send or a terminal start refused with
    `account_signed_out` shows its error as a toast, and the toast now offers Sign in again. It opens Settings › Accounts
    at the provider, where the sign-in shows its link and code field, and starts the account row's own sign-in
    (`useAccounts.login`). The refusal names only the e-mail, and one person often has a Claude and a Codex account with
    the same e-mail, so the account is the session's provider's choice with that e-mail (`signInAgainFor` in
    `ui/src/state/accounts.ts`). The places that show these errors pass their session's agent: the chat send
    (`features/chat/send.ts`), the split view's send (`features/grid/GridPane.tsx`), the terminal's Restart, Wake and
    Codex restart (`features/terminal/TerminalView.tsx`) and the session menu's Wake (`features/sidebar/SessionMenu.tsx`).
    Tests: `a_signed_out_chat_send_offers_sign_in_again` (`ui/src/state/accounts.test.tsx`) and
    `a_signed_out_terminal_wake_offers_sign_in_again` (`TerminalView.recover.test.tsx`).
  - Not covered: a terminal session whose first start, at its creation, is refused records the refusal in its transcript
    as text without the code (`sessions/mod.rs`, `AgentEvent::Error`), so no toast shows; the view says Exited, and its
    Restart then shows the toast with Sign in again. The chat's hint line Wake (`HintLine.tsx`, another task's file) is
    not wired either.

### Task M30-T06 (D): Release text

**Why this task exists:** owner decision 7. The release text must say what accounts do, and that remote sessions use
the host's own login.

**Size:** S. **Depends:** T05b.

**Files:** `docs/RELEASE.md`, `README.md` (only if a line there says how accounts work: today `README.md:78` says the
CLIs run "signed in with your own accounts", which stays true), this plan and ROADMAP.

- [x] **Step:** Release scope gets one bullet, "Accounts work across everything you start", covering:
  - one choice per provider, used by chat, terminals, `claude` / `codex` typed in a terminal tab, workers and helpers;
  - history shared across accounts;
  - a switch continues the conversation, asks about running Claude terminals, and marks running Codex terminals;
  - re-sign-in through a temporary folder;
  - Termplex never logs you out.
- [x] **Step:** the Experimental section (`docs/RELEASE.md:115-118`) adds: "Remote sessions (WSL, SSH, Docker) use the
  host's own Claude and Codex login; the account you pick in Termplex applies on this computer only."
- [x] **Step:** Known limits add:
  - an API key in Termplex's environment applies to System default only;
  - a terminal's `/clear` starts a conversation that a later switch cannot resume;
  - a WSL tab does not follow the account choice;
  - from M31-T04 (CEO decision 1 of M31): "A Codex terminal session starts a new conversation after it restarts; a Codex
    chat keeps its conversation."
- [x] **Step:** the smoke checklist (`docs/RELEASE.md:180-221`) adds one step: "With two Claude accounts, switch
  accounts while a chat is idle and a Claude terminal runs: the chat continues the conversation on the new account,
  the terminal asks Keep or Restart, and `claude auth status` in a terminal tab shows the new account."
- [x] **Verify:** `git diff --check`, and `node scripts/check-version.mjs` if the release text is version-checked.
  - Done with these notes. The Codex terminal limit says what T04c built: a Codex terminal restarted from an account
    switch continues its conversation (S-AC-16), any other restart starts a new one. The scope bullet also names what
    T05b added (Claude's link and pasted code, an account already added is refused, Sign in again on a refused launch).
    Known limits also say that an imported account or a folder on another drive keeps its own history (S-AC-15), and
    the `/clear` limit uses the plan's words, as the restart may continue the conversation from before `/clear`.
    `check-version.mjs` passes; it does not read the release text.

### Task M30-T07a (R): Fake-CLI matrix and tripwire in CI

**Why this task exists:** owner decision 8. The matrix has grown task by task. This task completes it and adds the proof
that no test touches the real System default folders.

**Size:** M. **Risk:** a redirected home that breaks cargo or git in CI. **Depends:** T05b.

**Files:**
- `crates/ac-core/tests/account_matrix.rs` and `crates/ac-core/tests/source_guards.rs`.
- `scripts/cargo-test-tmp.mjs` and `scripts/cargo-test-tmp.test.mjs`.
- `crates/ac-core/src/team/mod.rs` and `crates/ac-core/src/usage_analytics.rs` (their home lookups go through
  `primary_dir`).
- SPEC (the last sentence of S-AC-14). Also this plan and ROADMAP.

**Rules.**
- **The matrix.**
  - Paths: every spawn path (T03a, T03b), the "+" picker, a team worker, the helpers, chat restart and wake, terminal
    sleep and restart, the tab wrapper, and the chat shell.
  - Columns: System default, managed A, managed B.
  - Plus one switch row per path, checking the resume args (Claude `--resume <id>`, Codex `thread/resume` / `resume
    <id>`).
  - A Git Bash wrapper row is skipped, with a printed note, when Git Bash is absent.
- **`scripts/cargo-test-tmp.mjs`.**
  - It runs cargo with `USERPROFILE` and `HOME` set to `<runRoot>/home`.
  - It pins `CARGO_HOME`, `RUSTUP_HOME` and `GIT_CONFIG_GLOBAL` to their resolved values first.
  - It removes `CLAUDE_CONFIG_DIR`, `CODEX_HOME` and the four `CLAUDE_AUTH_VARS` from the test environment.
  - After the run it fails when `<runRoot>/home` holds `.claude`, `.claude.json` or `.codex`, naming the path.
- **Source guard `home_folders_resolve_in_one_place`.** In non-test code, only `accounts.rs` reads `USERPROFILE` or
  `HOME` to find a CLI folder. `team::codex_user_dir` (`team/mod.rs:2035-2061`) and `usage_analytics::roots`
  (`usage_analytics.rs:220-260`) call `primary_dir`.

- [ ] **Failing tests:**
  - `account_matrix_switch_rows_resume_on_every_path`. RED for any path that drops the resume. If every path already
    resumes after T04a, the rows stay as regression rows.
  - `a_primary_folder_in_the_test_home_fails_the_run` (`scripts/cargo-test-tmp.test.mjs`). RED: the script does not
    look.
  - `cargo_tests_run_with_a_home_of_their_own`. The env passed to cargo has `USERPROFILE` under the run root, and no
    `CLAUDE_CONFIG_DIR`. RED: it does not.
  - `home_folders_resolve_in_one_place` (`source_guards.rs`, cites S-AC-14). RED: `team/mod.rs:2057-2058` reads
    `USERPROFILE`.
- [ ] **Verify:** `node --test scripts/cargo-test-tmp.test.mjs`, `cargo test -p ac-core --all-features --test
  account_matrix`, and `npm run check` in CI. A Windows CI run must be green twice in a row.

### Task M30-T07b (L): Live run on disposable folders

**Why this task exists:** owner decision 8. Sign-in, switch and resume have never run against a real managed account.
The fake CLI cannot prove four things:
- where Claude keeps its login on Windows;
- that `--session-id` and `--resume` work across shared folders;
- that `codex resume <id>` and `sqlite_home` work;
- that the wrapper works in a real shell.

**Size:** M plus the owner's time. **Risk:** touching the owner's real login; the run guards against it. **Depends:**
T06, T07a, and the owner's spare test accounts: two Claude and two Codex, which he does not have yet.

**Files:**
- The new `crates/ac-core/tests/live_accounts.rs`. It is `#[ignore]`d, and it runs only with `AC_LIVE=1` and
  `AC_LIVE_ACCOUNTS=1`.
- The new checklist `docs/reviews/ACCOUNTS_LIVE.md`, with the run's results and no account e-mails.
- This plan and ROADMAP.

**Rules.**
- **Where it runs.** On a machine where no other Claude or Codex runs during the test, with a temporary data folder.
  The primary override points at a temporary store, so even the shared-history junctions stay inside temp folders.
- **The owner's own login is System default** and gets status checks only (`claude auth status`, `codex login status`).
  - Before and after the run, the test records `symlink_metadata` (size, modification time) of `~/.claude.json`,
    `~/.claude/.credentials.json`, `~/.claude/settings.json`, `~/.codex/auth.json` and `~/.codex/config.toml`. It never
    opens them. The run fails on any difference (the precedent is `home_problems`,
    `crates/ac-core/tests/live_meeting_claude.rs:1008`).
- **The owner signs in to the test accounts in the browser** when the run asks. The run does the rest:
  1. Claude A: start a chat, send "remember the word kumquat", and get a reply.
  2. Switch to B: the idle chat stops. The next message "what word?" resumes on B (check `--resume`) and the reply
     contains it.
  3. A terminal tab runs `claude auth status` through the wrapper. It shows A, then B after the switch, in the same
     shell.
  4. A Claude terminal session on A: switch to B, answer Restart, and the conversation continues.
  5. Codex A, then B: the same chat, then a Codex terminal restarted from the chip with `resume <id>`.
  6. Re-auth B through the staging folder. Signing in as A at the prompt is refused, and B still works.
  7. Remove B: the temporary store's history is still there.
  8. The stamps are unchanged.
- **Optional, when the owner agrees:** the same run on a clean Windows user account, where that account's real
  `~/.claude` is the store. This is the one check of sharing into a real primary folder (Open question 3).
- The results fill `docs/reviews/ACCOUNTS_LIVE.md` and settle Open questions 2 and 4. A fix that the run finds is its
  own task before release.

- [ ] **Step:** write `live_accounts.rs` and the checklist. Dry-run them with the fake CLI (no `AC_LIVE`).
- [ ] **Step (owner time):** the live run, at
  `$env:AC_LIVE='1'; $env:AC_LIVE_ACCOUNTS='1'; cargo test -p ac-core --all-features --test live_accounts -- --ignored --nocapture`.
- [ ] **Verify:** the checklist is complete, the stamps are unchanged, and no account e-mail appears in the repo.

---

## Open questions (the plan could not settle them)

1. **Sharing the user's own Claude and Codex set-up with managed accounts.** This covers `settings.json`, `CLAUDE.md`,
   skills, plugins, MCP servers, and Codex's `config.toml` and `AGENTS.md`. The reference app links or copies these.
   Proposed: not in M30. A managed account starts with the CLI's defaults (Later).
2. **Codex `sqlite_home` pointing at `~/.codex`.** The reference app does this, so every account shares one thread
   database in the primary folder. Is it acceptable that managed Codex accounts write there? T07b checks that resume
   needs it. If it does not, T02 drops the line.
3. **Real history writes.** Sharing writes managed-account conversations into the owner's real `~/.claude/projects` and
   `~/.codex/sessions`, the same as the reference app. The first run of that against a real primary folder happens after
   release, unless the optional clean-user-account check of T07b is done.
4. **Behaviour only a live run can show.** Claude's login file on Windows (`.credentials.json`), `claude --session-id`
   and `--resume` across shared folders, and `codex resume <id>`. T07b settles them. T01b and T04a name their fallbacks.
5. **A redirected home in CI.** If it breaks a tool in CI (T07a), the fallback is lstat stamps of the real folders
   before and after the run, as `home_problems` does.

No new dependency is needed. Junctions use `mklink /J` through the process helper, hard links use the standard library,
and the TOML line is plain text.

## Later (not planned)

- **Accounts inside WSL (0.3.1).** A pointer and `WSLENV` so that a WSL tab and remote sessions in a distro follow the
  choice, with the accounts living in the distro. For 0.3.0 the release text says remote sessions use the host's own
  login. Accounts on SSH and Docker hosts come after that.
- Sharing the user's own CLI set-up with managed accounts (Open question 1).
- Automatic switching when an account hits its limit (the reference app's limit-based switch). §23 stays dropped.
- Usage polling per account (S-AC "Out of scope" keeps "Claude usage polling setting").
- Codex's `--no-daemon` and identity flags in the `codex` wrapper, as in the reference app's shell function.
- A Codex device-code sign-in (`codex login --device-auth`) for machines without a browser.

## Risks

- **Damage to a real login.** Every task touching sign-in or folders is reviewed for it (Review focus). T07a's tripwire
  and T07b's stamps are the proof.
- **A link that a delete follows.** `unlink_shared` runs first, and current Rust's `remove_dir_all` does not walk into a
  junction either. T02's tests cover both.
- **The CLI rewrites `history.jsonl`.** That splits the hard link, and prompt history then diverges until the next
  launch check joins the files (T02).
- **`/clear` in a Claude terminal.** Termplex does not see the new id, so a later resume brings back the conversation
  from before `/clear`. Known limit (T06).
- **A wrapper shadowed by the user's profile.** A PowerShell profile or `.bashrc` that puts another `claude` first on
  PATH bypasses the wrapper. The shell's environment still names the account chosen when the shell started.
- **cmd quoting.** The wrappers are ASCII and take every path from the environment. Arguments pass through `%*`
  unchanged, and the T03b tests cover spaces and quotes.
- **Release date.** M30 is 14 PRs before 0.3.0, and T07b waits for the owner's test accounts.

## Appendix A — Spec wording (lands with the task named)

**§16 S-AC-1** (T01a), one sentence appended: "Termplex never signs in, writes a login file or deletes anything in
System default's folders (`~/.claude`, `~/.claude.json`, `~/.codex`, or the folders `CLAUDE_CONFIG_DIR` / `CODEX_HOME`
name in Termplex's own environment); System default is only asked for its status (S-AC-14)."

**S-AC-2** (T03a; T03b adds the terminal part; T04a changes the running-agent sentence; T05a the last sentence), whole
text:
- "Selection is global per provider, and it is the only account choice. Every process Termplex starts for that
  provider uses the selection at its launch: chat and terminal sessions, team workers, sessions started from "+", the
  helpers that write a title, a first prompt, a commit message or a ledger entry, and `claude` / `codex` typed in a
  terminal tab, a Blank terminal session or a chat session's shell (through a wrapper that reads the selection at each
  run)."
- "A running process keeps the environment it started with; S-AC-16 says what a switch does to running sessions."
- "A signed-out Claude or Codex account cannot be selected ("Sign in to this account again before selecting it.")."

**S-AC-3** (T05b): replace "Codex permits multiple workspaces under one email." with "Codex duplicates compare email
(case-insensitive) and workspace: the same pair is refused ("This Codex account is already added."), its new folder is
deleted and the selection does not change; another workspace under the same email is a new account."

**S-AC-4** (T01b): replace "Reauthentication uses the same folder and updates identity/time." with:
- "Reauthentication signs in inside a new temporary folder under `accounts/`."
- "Only when the CLI reports the same email (case-insensitive) and organization/workspace does the new login file
  replace the account's (moved by rename, never read), and identity/time are updated."
- "Another identity is refused ("You signed in as <email>. Sign in again as <account email>."), the temporary folder is
  deleted, and the account's working login is left as it was."

**S-AC-7** (T01a; T05b the link and code part), whole text:
- "Sign-in runs `claude auth login --claudeai` (10 minute timeout) or `codex login` (3 minute timeout), hidden with
  CREATE_NO_WINDOW on Windows."
- "It runs only inside a folder Termplex made under `accounts/` (S-AC-14), with CLAUDE_CONFIG_DIR/CODEX_HOME set last,
  so neither Termplex's environment nor the launch settings can point it elsewhere. No command signs in to a folder the
  caller names."
- "Add shows a spinner, and Cancel kills the process tree."
- "Each CLI's sign-in link is shown with Copy link/Open as soon as the CLI prints it. For Claude, a Paste code field
  sends the code the browser shows when the automatic return does not work."
- "Cancellation is silent; provider failures and missing identity are surfaced."

**S-AC-8** (T03c), whole text:
- "There is no per-session account. No menu, command or IPC moves one session to another account, and changing the
  provider's selection never applies to one session only."
- "`sessions.account_id` records the account of the session's last launch (for Details, usage and S-AC-16). It is not a
  choice and is never read as one. §23's account switch is not built."

**S-AC-9** (T02): replace "deletes only its owned isolated folder with existing path-safety checks, clears the affected
resume references" with:
- "first unlinks the folder's history links without following them, then deletes only its owned isolated folder with
  existing path-safety checks";
- "shared history stays (S-AC-15)";
- "it clears the resume references only of sessions whose conversation was in an unshared folder".

**S-AC-13** (T01a, T01b):
- Add: "A profile whose folder is, holds, or is inside a System default folder is skipped."
- Replace "Reauthentication intentionally uses the linked CLI folder." with "Reauthentication of an imported account
  signs in inside a new folder of Termplex's own (S-AC-4). On success the account moves to that folder and stops being
  linked to the reference app's folder, and an exclusion keeps sync from importing that profile again. The reference
  app's folder is never written."

**S-AC-14** (new, T01a; T07a the last sentence). **Never damage a login.**
- "Termplex never logs out and never revokes a token."
- "It never signs in, writes a login file or deletes anything in a folder it did not make: System default's folders
  (S-AC-1) and an imported account's folder are only read for status."
- "A folder is Termplex's when it is a direct child of `<data_dir>/accounts` named `claude-…` or `codex-…`, is inside
  that folder once resolved, and is neither inside nor holding a System default folder."
- "Login files (`.credentials.json`, the account part of `.claude.json`, `auth.json`) are never read."
- "Tests never write the real System default folders. A testing build has none unless the test names one, and the CI
  run fails when one appears in its home folder."

**S-AC-15** (new, T02). **Shared history.**
- "Each provider has one history store: System default's folder."
- "The history folders of every account Termplex made are junctions into it. For Claude: `projects`, `session-env`,
  `file-history`, `shell-snapshots`, `todos`, `paste-cache`, `tasks`, `plans`, `transcripts`. For Codex: `sessions`,
  `archived_sessions`, `rollout-migrations`."
- "Claude's `history.jsonl` is a hard link to the store's, and a Codex account's own `config.toml` gets `sqlite_home`
  set to the store."
- "Login files, settings and every other file stay private to the account."
- "An account folder that already had history is merged into the store when it is first shared. Entries move in,
  nothing in the store is overwritten, and a name already there stays in the account under `<name>.termplex-merge`."
- "A folder on another drive, or an imported account's folder, is not shared and keeps its own history."
- "Junctions need no administrator rights and no Developer Mode (S-HD-3)."

**S-AC-16** (new; T04a parts 1-2, T04b part 3, T04c part 4). **Switching.** Selecting another account moves the work to
it without losing a conversation:
1. "A chat that is idle on the old account ends its agent, and its next message starts it on the new account, resuming
   the same conversation. A chat in the middle of a turn finishes that turn on the old account first."
2. "A session whose next launch is on another account than its last one resumes its conversation when both folders share
   history (S-AC-15), and its transcript gets "Now on <account>". When they do not share it, it starts a new
   conversation and the transcript says so. A local Claude terminal session starts with a conversation id Termplex
   chooses, so that it can be resumed."
3. "Running Claude terminal sessions on the old account (team members excepted) follow the Settings › Accounts setting
   "When you switch accounts, running Claude terminals":
   - Ask (default) opens "Switched to <account>", listing them, with Keep as is / Restart and "Don't ask again (restart
     automatically)";
   - Restart ends the session's Claude and starts it again on the new account, resuming its conversation in place;
   - Keep leaves them as they are."
4. "Running Codex terminal sessions keep their account. Each shows "On <old account>", and the status bar says "N Codex
   sessions are still on the previous account", each with Restart, which resumes the same Codex conversation on the new
   account."

**S-AC-17** (new, T05a). **Launch guards.**
- "Before a launch on a managed account, Termplex checks that its folder exists (never creating it) and holds a login:
  its login file is present, or else the CLI's status says logged in. Otherwise the launch is refused with "Sign in to
  this account again" and the Sign in again action, and it never runs on another login."
- "A managed launch is also refused when the launch settings set CLAUDE_CONFIG_DIR or CODEX_HOME."
- "`ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`, `CLAUDE_CODE_OAUTH_TOKEN` and `AWS_BEARER_TOKEN_BEDROCK` are removed from
  every managed Claude launch, and from `claude` typed in a terminal while a managed account is selected."
- "When Termplex's own environment has one of them, Settings › Accounts warns with its name, never its value, that it
  overrides System default."

**§16 Out of scope** (T04b, T04c): remove "terminal restart policy and Codex stale-session overlay;" from the line at
`docs/product/SPEC.md:244`.

**§23 status** (T04a), one sentence appended to the status paragraph: "Its account rules (S-SW-1's "cannot be resumed
under another account" and S-SW-12 item 1) are superseded by S-AC-8, S-AC-15 and S-AC-16 (M30)."

**ARCHITECTURE.**
- Rule 3 at `:490` (T03a, T03b): "Every spawned agent or helper process gets `cwd` = the session's worktree path and the
  environment of `accounts::agent_env`: the launch settings, then the selected account's `CLAUDE_CONFIG_DIR` /
  `CODEX_HOME` last (S-AC-2). Shells get `shell_wrappers::shell_env` and the `claude` / `codex` wrappers."
- §11 at `:593` (T01a): "**The app does not log anyone in.** `LoginService::account_login` runs the CLI's own sign-in
  hidden, only in a folder `AccountService::ensure_owned` accepts (S-AC-14), with the account's variable set last; a
  re-auth goes through a temporary folder (S-AC-4)." The rest of the bullet stays, without `login-ended`.
- §11 at `:595` (T03c, T04a): "**One choice.** Selecting an account (status bar, palette, Settings) goes through
  `Core::select_account`, and every launch reads it (S-AC-2). A switch releases idle chats, asks about running Claude
  terminals and marks running Codex terminals (S-AC-16). There is no per-session account (S-AC-8)."
- §11 at `:597` (T02): append "Its history folders are junctions into System default's folder (`account_history`,
  S-AC-15); `forget_folder` unlinks them before it deletes."
- `:1125` (T02): "**Accounts.** A switch never writes a CLI's login files and never copies conversation files; history is
  shared by junctions (S-AC-15)."
- The IPC rows at `:389-394`: changed by T01a (`account_add` and the `login_*` rows go; `auth_status` takes a listed
  folder only), T03c (`session_set_account` goes), T04b (`account_switch_answer`), T04c (`session_restart_on_choice`),
  T05a (`account_set_default` goes, `accounts_env_warning`) and T05b (`account_login_code`).

**PROTOCOLS §5.**
- `:296` (T04c): "`codex` (`resume <thread id>` when a Codex terminal restarts after an account switch, M30-T04c;
  `resume --last` is not used)".
- `:336` (T04a): "**Resume across login folders.** When each login folder keeps its own history, a conversation made
  under account A and resumed under account B fails: Claude `--resume <id>` answers `No conversation found with session
  ID: …`, and Codex `thread/resume` answers `no rollout found for thread id …`. Since M30 the history folders are shared
  (S-AC-15), so the conversation is found. An account whose folder is not shared still starts fresh, and the transcript
  says so (S-AC-16)."
- `:338` (T03c): "**Every session follows the selection.** A launch reads the provider's selection (S-AC-2) and records
  it in `sessions.account_id`; nothing pins a session to an account. Removing an account clears `agent_ref` only of
  sessions whose conversation was in an unshared folder."
