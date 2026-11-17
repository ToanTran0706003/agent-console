# M8 — Ticket Ledger Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every session tied to a ticket leaves a reviewed entry in the project's ledger file. Every new session on that ticket starts knowing which approaches were already tried and rejected.

**Architecture:** A new `ledger` module in `ac-core`:
- pure functions: ticket detection, ledger Markdown parse/upsert, template rendering, prompt building;
- one I/O helper that runs a one-shot `claude -p --output-format json`;
- a `LedgerService` that stores drafts in SQLite (`0002_ledger.sql`) and writes the ledger file under the project root.

The UI adds a review dialog, a prior-attempts panel in the Create worktree dialog, and three chips on session cards. Nothing is ever committed.

**Tech Stack:** Rust (`ac-core`, tokio::process, rusqlite, `regex`), Tauri commands, React + zustand, `react-markdown` + `remark-gfm` for preview, Vitest.

**Spec:** `docs/product/SPEC.md` §15 (S-LG-1 … S-LG-6), `docs/architecture/ARCHITECTURE.md` §3–§6.

## Global Constraints

- Ledger file path is relative to `project.root_path`. Absolute paths and paths that escape the root (`..`) are rejected with `Ledger path must stay inside the project folder`.
- The app never runs `git add` / `git commit` on the ledger file (ARCHITECTURE §8 rule 1).
- Ledger files are UTF-8. Keep the file's existing line ending style (CRLF stays CRLF). Always end with exactly one trailing newline.
- Writes are atomic: write `<file>.tmp` in the same folder, then rename over the original.
- Ticket matching in headings is exact on the ticket id: `## TICKET-1` never matches `## TICKET-12`.
- Placeholders in templates: `{ticket} {title} {date} {commit} {symptom} {root_cause} {fix} {tests} {rejected} {risks}`. Unknown `{…}` text is left as-is.
- Labels recognised as the rejected-approaches block, case-insensitive: `Tried, rejected` and `ĐÃ THỬ, KHÔNG DÙNG`.
- One-shot drafting: 180 s timeout; prompt sent on stdin (never on the command line); env from the default Claude account (`account_env`); cwd = the session worktree.
- Every user-visible string goes through `t()` with keys in both `vi.ts` and `en.ts`.
- New dependency: the `regex = "1"` crate (ticket patterns are user-supplied regex). Add it to the ARCHITECTURE §1 table in M8-T01's first commit.

## Review Focus

1. **Prefix collision.** Ledger has `## TICKET-1 …` and `## TICKET-12 …`; upserting `TICKET-1` must replace only the first one. Test `upsert_does_not_match_longer_ticket` (M8-T02).
2. **CRLF ledger files** saved by Windows editors stay CRLF after an upsert. Test `upsert_preserves_crlf` (M8-T02).
3. **Ledger path outside the project root** (`../x.md`, `C:\x.md`) is refused when the config is saved and again at write time. Tests `ledger_path_outside_root_is_rejected` (M8-T01) and `write_refuses_path_outside_root` (M8-T04).
4. **Agent missing, failing, or timing out while drafting** still yields an editable draft from the template, with a note saying why. Test `draft_falls_back_to_template_when_agent_fails` (M8-T03).
5. **The ledger file is edited by hand between "draft" and "write".** The write re-reads the file and keeps those edits. Test `write_rereads_file_at_write_time` (M8-T04).

---

### Task M8-T01: Ledger config per project + ticket detection + chip

> NOTE (17/11): core part done; src-tauri + ui parts still TODO
> DEVIATION (17/11): First-message ticket detection is applied atomically in `SessionService::append_event` when the first `UserMessage` is persisted, rather than inside the auto-name-only rename path. This also covers explicitly named sessions and keeps `runtime_chat.rs` and `db/sessions.rs` untouched.

**Files:**
- Modify: `docs/architecture/ARCHITECTURE.md` §1 table (add `regex`), §4 (`LedgerConfig` fields)
- Modify: `crates/ac-core/Cargo.toml` (add `regex = "1"`)
- Modify: `crates/ac-core/src/model.rs` (`LedgerConfig`; `ProjectConfig.ledger: Option<LedgerConfig>` with `#[serde(default)]`; `AppInfo.default_ledger_template: String`, filled by `Core::app_info` with `DEFAULT_LEDGER_TEMPLATE`, so the UI (M9-T02) can show it)
- Create: `crates/ac-core/src/ledger/mod.rs`, `crates/ac-core/src/ledger/ticket.rs`
- Modify: `crates/ac-core/src/lib.rs` (`pub mod ledger;`)
- Modify: `crates/ac-core/src/projects.rs` (`update`: validate `ticket_pattern` and `ledger.path`)
- Modify: `crates/ac-core/src/sessions/mod.rs` (set `ticket` in `create` and on first user message)
- Test: `crates/ac-core/src/ledger/ticket.rs` (unit), `crates/ac-core/tests/ledger_config.rs`

**Interfaces:**
- Consumes:
  - `ProjectService::update(&self, id: &str, patch: ProjectPatch) -> Result<Project>` (M1-T05)
  - `SessionService::create(&self, input: CreateSessionInput) -> Result<Session>` (M2-T04)
  - the first-message rename path in `SessionService` (M4-T06), which already knows when a message is the session's first user message
  - `Session.ticket: Option<String>` (ARCHITECTURE §3)
- Produces:
  - `pub struct LedgerConfig { pub path: String, pub template: String }` (serde, TS)
  - `pub const DEFAULT_LEDGER_TEMPLATE: &str` (below)
  - `pub fn detect_ticket(pattern: &str, title: &str, branch: &str, first_message: Option<&str>) -> Option<String>`: first regex match searching title, then branch, then first message; an invalid pattern → `None`
  - `pub fn validate_ticket_pattern(pattern: &str) -> Result<(), CoreError>`
  - `pub fn validate_ledger_path(root: &Path, rel: &str) -> Result<PathBuf, CoreError>`: returns the joined absolute path
  - `ProjectService::update` errors: `Invalid ticket pattern: <regex error>` and `Ledger path must stay inside the project folder`

`DEFAULT_LEDGER_TEMPLATE` (exact copy):

```markdown
## {ticket} — {title}

- **Retest** {date}. Commit `{commit}`.
- **Symptom**: {symptom}
- **Root cause**: {root_cause}
- **Fix**: {fix}
- **Tests**: {tests}
- **Tried, rejected**:
{rejected}
- **Open risks / not proven**: {risks}
```

- [x] **Step 1: Write the failing tests**

```rust
// crates/ac-core/src/ledger/ticket.rs  (#[cfg(test)] mod tests)
#[test] fn detects_in_title_first() {
    assert_eq!(detect_ticket(r"TICKET-\d+", "TICKET-12 rounding", "me/TICKET-99-x", None), Some("TICKET-12".into()));
}
#[test] fn falls_back_to_branch_then_first_message() {
    assert_eq!(detect_ticket(r"TICKET-\d+", "triton", "me/ticket-7-x", None), None); // case-sensitive as written
    assert_eq!(detect_ticket(r"(?i)TICKET-\d+", "triton", "me/ticket-7-x", None), Some("ticket-7".into()));
    assert_eq!(detect_ticket(r"TICKET-\d+", "triton", "me/triton", Some("please fix TICKET-3 today")), Some("TICKET-3".into()));
}
#[test] fn invalid_pattern_detects_nothing() {
    assert_eq!(detect_ticket(r"TICKET-(\d+", "TICKET-1", "b", None), None);
}
```

```rust
// crates/ac-core/tests/ledger_config.rs
#[test] fn invalid_ticket_pattern_rejected() {
    // Core with a TestRepo project; update config.ticket_pattern = Some("TICKET-(\\d+".into())
    let err = core.projects.update(&pid, patch_pattern("TICKET-(\\d+")).unwrap_err().to_string();
    assert!(err.starts_with("Invalid ticket pattern:"), "{err}");
}
#[test] fn ledger_path_outside_root_is_rejected() {
    for bad in ["../LEDGER.md", "C:\\LEDGER.md", "docs/../../x.md"] {
        let err = core.projects.update(&pid, patch_ledger(bad)).unwrap_err().to_string();
        assert_eq!(err, "Ledger path must stay inside the project folder");
    }
    assert!(core.projects.update(&pid, patch_ledger("docs/LEDGER.md")).is_ok());
}
#[test] fn old_project_config_without_ledger_still_loads() {
    let cfg: ProjectConfig = serde_json::from_str(r#"{"branch_prefix":"git_username"}"#).unwrap();
    assert!(cfg.ledger.is_none());
}
#[test] fn session_ticket_set_on_create_and_on_first_message() {
    // project ticket_pattern = "TICKET-\\d+"
    let s = core.sessions.create(input_named("TICKET-12 rounding")).unwrap();
    assert_eq!(s.ticket.as_deref(), Some("TICKET-12"));
    let s2 = core.sessions.create(input_named("")).unwrap();           // creature name, no ticket
    assert_eq!(s2.ticket, None);
    // tests/common/mod.rs (M4-T05): send_first_message(core, id, text) = core.chat.send(id, text, vec![], false); the fake agent was set with set_test_program before create
    send_first_message(&core, &s2.id, "fix TICKET-40 please");
    assert_eq!(core.sessions.get(&s2.id).unwrap().ticket.as_deref(), Some("TICKET-40"));
}
```

- [x] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p ac-core --all-features ticket` and `cargo test -p ac-core --all-features --test ledger_config`
Expected: FAIL to compile: `cannot find function 'detect_ticket'` / `no field 'ledger'` or `cannot find type 'LedgerConfig'`.

- [x] **Step 3: Implement**

- `ledger/ticket.rs`: `detect_ticket` with `Regex::new(pattern).ok()?` and `find` over the three inputs in order; `validate_ticket_pattern` maps the regex error text into the message above.
- `validate_ledger_path`: reject when `Path::new(rel).is_absolute()`, when it has a prefix/root component, or when a `ParentDir` component makes the depth go below 0. Pure component walk; no `canonicalize`, because the file may not exist yet.
- `ProjectService::update`: when `patch.config` has `ticket_pattern: Some(p)`, call `validate_ticket_pattern(p)`; when it has `ledger: Some(l)`, call `validate_ledger_path(root, &l.path)`.
- `SessionService::create`: `ticket = cfg.ticket_pattern.as_deref().and_then(|p| detect_ticket(p, &title, &branch, None))`.
- First-message path (M4-T06): when `ticket` is `None`, re-detect with `Some(text)`, store it, emit `SessionChanged`.

The ticket chip is already drawn by the SessionCard (S-SB-6, M2-T07) from `session.ticket`, so no UI change is needed.

- [x] **Step 4: Run the tests to verify they pass**

Run: `cargo test -p ac-core --all-features ticket && cargo test -p ac-core --all-features --test ledger_config`
Expected: PASS (7 tests).

- [ ] **Step 5: Full check**

Run: `npm run check`
Expected: all green; `ui/src/bindings/LedgerConfig.ts` regenerated.

- [ ] **Step 6: Commit**

```bash
git add docs/architecture/ARCHITECTURE.md crates/ac-core ui/src/bindings
git commit -m "feat(M8-T01): ledger config, ticket pattern validation and ticket detection"
```

---

### Task M8-T02: Ledger file parse / upsert (pure)

> NOTE (17/11): core part done; src-tauri + ui parts still TODO

**Files:**
- Create: `crates/ac-core/src/ledger/file.rs`
- Modify: `crates/ac-core/src/model.rs` (`LedgerSection`, `Rejected`, `DraftFields`, exported to TS)
- Test: `crates/ac-core/src/ledger/file.rs` (unit, `#[cfg(test)]`)

**Interfaces:**
- Consumes: `DEFAULT_LEDGER_TEMPLATE` (M8-T01)
- Produces:
  - `pub struct LedgerSection { pub ticket: String, pub heading: String, pub body: String, pub rejected: Vec<Rejected>, pub last_retest: Option<String> }`
  - `pub struct Rejected { pub approach: String, pub evidence: Option<String> }`
  - `pub struct DraftFields { pub ticket: String, pub title: String, pub date: String, pub commit: String, pub symptom: String, pub root_cause: String, pub fix: String, pub tests: String, pub rejected: Vec<Rejected>, pub risks: String }` (`Default`)
  - `pub fn parse_ledger(md: &str) -> Vec<LedgerSection>`
  - `pub fn upsert_section(md: &str, ticket: &str, new_section: &str) -> String`
  - `pub fn render_template(template: &str, f: &DraftFields) -> String`

Parsing rules (the implementer cannot infer these):
- A section starts at a line `## <ticket>` where `<ticket>` is the first whitespace-delimited token after `## `, with trailing `:`, `—`, `-` and `·` trimmed. It runs until the next line starting with `## ` or the end of the file. Lines before the first `## ` are preamble and are kept by upsert.
- `heading` = the full heading line without `## `. `body` = the lines after the heading.
- **Rejected block**: the first line in the section that contains a recognised label (Global Constraints), case-insensitive.
  - Items are the following lines that are indented bullets (`  - ` or `\t- `), up to the first non-indented line.
  - If there are none and the label line has text after `:` (bold markers `**` stripped), that text is one item.
  - Each item splits on the first ` — ` or ` - evidence: ` or ` because ` into `approach` and `evidence`.
  - Items equal to `none` (any case) are dropped.
- `last_retest`: the first line containing `Retest` (case-insensitive), with leading `- `, `**Retest**` and surrounding spaces stripped.
- Upsert: replace the section whose `ticket` equals `ticket` exactly. Otherwise append: one blank line, then `new_section`. Line endings: CRLF if the input contains `\r\n`, else LF. The output ends with one newline. Empty input → `new_section` + newline.
- `render_template` rejected list: one line `  - <approach> — evidence: <evidence>` per item, `  - none` when empty. The other fields replace verbatim. Empty fields become `unknown`, except `{commit}`, which becomes `n/a`.

- [x] **Step 1: Write the failing tests**

```rust
const LEDGER: &str = "# Ledger\n\n## TICKET-1 — Totals off by cents\n\n- **Retest** 2026-11-10. Commit `abc123`.\n- **Tried, rejected**:\n  - round in the view — evidence: totals still differ in export\n  - none\n\n## TICKET-12: Duplicate gift line\n- **ĐÃ THỬ, KHÔNG DÙNG**: merge by product code — same bug\n";

#[test] fn parses_sections_rejected_and_retest() {
    let s = parse_ledger(LEDGER);
    assert_eq!(s.len(), 2);
    assert_eq!(s[0].ticket, "TICKET-1");
    assert_eq!(s[0].last_retest.as_deref(), Some("2026-11-10. Commit `abc123`."));
    assert_eq!(s[0].rejected, vec![Rejected { approach: "round in the view".into(), evidence: Some("totals still differ in export".into()) }]);
    assert_eq!(s[1].ticket, "TICKET-12");
    assert_eq!(s[1].rejected, vec![Rejected { approach: "merge by product code".into(), evidence: Some("same bug".into()) }]);
}
#[test] fn upsert_does_not_match_longer_ticket() {
    let out = upsert_section(LEDGER, "TICKET-1", "## TICKET-1 — new\n\n- **Fix**: x");
    assert!(out.contains("## TICKET-1 — new"));
    assert!(!out.contains("Totals off by cents"));
    assert!(out.contains("## TICKET-12: Duplicate gift line"));
    assert!(out.starts_with("# Ledger\n"));
}
#[test] fn upsert_appends_new_ticket_with_one_blank_line() {
    let out = upsert_section("# Ledger\n", "TICKET-5", "## TICKET-5 — a");
    assert_eq!(out, "# Ledger\n\n## TICKET-5 — a\n");
    assert_eq!(upsert_section("", "TICKET-5", "## TICKET-5 — a"), "## TICKET-5 — a\n");
}
#[test] fn upsert_preserves_crlf() {
    let crlf = LEDGER.replace('\n', "\r\n");
    let out = upsert_section(&crlf, "TICKET-12", "## TICKET-12 — b\n- x");
    assert!(!out.replace("\r\n", "").contains('\n'));
    assert!(out.ends_with("\r\n"));
}
#[test] fn render_template_fills_placeholders_and_rejected_list() {
    let f = DraftFields { ticket: "TICKET-12".into(), title: "Gift line".into(), date: "2026-11-16".into(), commit: "".into(),
        rejected: vec![Rejected { approach: "A".into(), evidence: Some("B".into()) }], ..Default::default() };
    let out = render_template(DEFAULT_LEDGER_TEMPLATE, &f);
    assert!(out.starts_with("## TICKET-12 — Gift line\n"));
    assert!(out.contains("Commit `n/a`"));
    assert!(out.contains("- **Symptom**: unknown"));
    assert!(out.contains("  - A — evidence: B"));
    assert_eq!(parse_ledger(&out)[0].rejected.len(), 1);   // round-trip
}
```

- [x] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p ac-core --all-features ledger::file`
Expected: FAIL to compile: `cannot find function 'parse_ledger'`.

- [x] **Step 3: Implement** the three functions in `ledger/file.rs` with the rules above. Line-based scan, no Markdown library. Normalise to LF internally and convert back at the end.

- [x] **Step 4: Run the tests to verify they pass**

Run: `cargo test -p ac-core --all-features ledger::file`
Expected: PASS (5 tests).

- [ ] **Step 5: Full check**: `npm run check` (green).

- [ ] **Step 6: Commit**

```bash
git add crates/ac-core ui/src/bindings
git commit -m "feat(M8-T02): ledger markdown parse, upsert and template rendering"
```

---

### Task M8-T03: Draft an entry with a one-shot agent call (+ template fallback)

> NOTE (17/11): done
> NOTE (17/11): the ledger demo lives on seed project `c` (ticket pattern, ledger `docs/LEDGER.md`, session `s-ticket`, fake file in `Seed.ledgerFiles`); the A/B/C seed is otherwise unchanged.
> NOTE (17/11): The real-Claude live test was not added or run because this worker is explicitly forbidden to spawn the real CLI. No ledger file writes are introduced in T01–T03; atomic writes belong to T04.

**Files:**
- Create: `crates/ac-core/src/db/migrations/0002_ledger.sql`
- Modify: `crates/ac-core/src/db/mod.rs` (register migration 0002)
- Create: `crates/ac-core/src/ledger/draft.rs`, `crates/ac-core/src/ledger/service.rs`
- Modify: `crates/ac-core/src/model.rs` (`LedgerDraft`, `DraftStatus`, `DraftSource`, `DraftResult`)
- Modify: `crates/ac-core/src/sessions/mod.rs` (`transcript_tail`)
- Modify: `crates/ac-core/src/lib.rs` (`Core.ledger: LedgerService`)
- Create: `src-tauri/src/commands/ledger.rs` (`ledger_draft`); Modify: `src-tauri/src/main.rs` (register)
- Modify: `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts` (`ledgerDraft`)
- Test: `crates/ac-core/src/ledger/draft.rs` (unit), `crates/ac-core/tests/ledger_draft.rs`, `ui/src/ipc/fake.ledger.test.ts`

**Interfaces:**
- Consumes:
  - `render_template`, `DraftFields`, `DEFAULT_LEDGER_TEMPLATE` (M8-T01/T02)
  - `run_git` (M1-T01)
  - `AccountService::default_for(&self, provider: Provider) -> Option<Account>` and `account_env(&Account) -> Vec<(String, String)>` (M4-T02)
  - `Settings.claude_path` (M0)
  - `TranscriptItem`, `AgentEvent` (ARCHITECTURE §4–§5)
- Produces:
  - `0002_ledger.sql`:
    ```sql
    CREATE TABLE ledger_drafts (
      id TEXT PRIMARY KEY,
      session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
      project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
      ticket TEXT NOT NULL,
      body_md TEXT NOT NULL,
      status TEXT NOT NULL CHECK (status IN ('draft','written','discarded')),
      created_at TEXT NOT NULL,
      written_at TEXT);
    CREATE INDEX ledger_drafts_session ON ledger_drafts(session_id);
    ```
  - `pub enum DraftStatus { Draft, Written, Discarded }`
  - `pub struct LedgerDraft { id, session_id, project_id, ticket, body_md, status: DraftStatus, created_at, written_at: Option<String> }`
  - `pub enum DraftSource { Agent, Template }`
  - `pub struct DraftResult { pub draft: LedgerDraft, pub source: DraftSource, pub note: Option<String> }`
  - `pub const DRAFT_INSTRUCTIONS: &str` (below)
  - `pub fn build_draft_prompt(transcript: &[TranscriptItem], diff: &str, template: &str) -> String`
  - `pub async fn run_draft(prompt: &str, account: Option<&Account>, claude_path: Option<&str>, cwd: &Path) -> Result<String, CoreError>`
  - `pub fn normalize_draft(md: &str, ticket: &str, title: &str) -> String`: prepends `## {ticket} — {title}\n\n` when the text does not start with `## <ticket>`
  - `SessionService::transcript_tail(&self, id: &str, limit: usize) -> Result<Vec<TranscriptItem>>`: read-only; does not change `seen_seq`
  - `LedgerService::draft(&self, session_id: &str) -> Result<DraftResult>`
  - command `ledger_draft(session_id) -> DraftResult`
  - `Api.ledgerDraft(sessionId: string): Promise<DraftResult>`

`DRAFT_INSTRUCTIONS` (exact copy):

```
You are writing one entry for a project ledger. Fill the template below using ONLY facts from the session transcript and the diff.
Output ONLY the filled Markdown section, starting with its "## " heading. Keep the template's lines and labels.
Under "Tried, rejected" list every approach the session tried and abandoned, one per line as "  - <approach> — evidence: <why it was rejected>". Write "  - none" if there were none.
Write "unknown" for anything the transcript does not show. Never invent test results or commit ids.
```

Prompt layout:

```
{DRAFT_INSTRUCTIONS}

<template>
…the template with {ticket} {title} {date} {commit} already substituted…
</template>

<transcript>
…rendered lines…
</transcript>

<diff>
…diff…
</diff>
```

Transcript lines use only the last 200 items. Each text is cut to 2,000 chars plus `…`. One line per event:
- `[user] …`
- `[agent] …`
- `[tool <name>] <input JSON, 300 chars> → ok|failed: <preview>` (`ToolStarted` and `ToolFinished` are paired by id)
- `[file <kind>] <path>`
- `[notice] …`
- `[error] …`

All other events are skipped.

The diff is `run_git(worktree, &["diff", base_ref])`. When it is longer than 60,000 bytes, it is cut on a char boundary and followed by `\n[… diff truncated: N bytes omitted …]\n`.

`{commit}` = `git rev-parse --short HEAD`, followed by ` + uncommitted changes` when `git status --porcelain` is not empty.

`run_draft` spawns `<claude_path or "claude"> -p --output-format json` through `proc::cmd` with stdin = prompt, the account env, `CREATE_NO_WINDOW`, and a 180 s timeout. It parses stdout as JSON:
- `is_error == true` → `Err(<.result>)`;
- otherwise `Ok(.result)`.

`LedgerService::draft` does the following:
1. Load the session and project. Error `Session has no ticket` when the session has no ticket. Error `Ledger is not configured for this project` when the project has no ledger config.
2. Build the prompt.
3. Run `run_draft`. On `Err(e)`: `source = Template`, body = `render_template(template, fields with ticket/title/date/commit)`, `note = Some(format!("Drafted from the template only: {e}"))`.
4. Apply `normalize_draft`, insert a `draft` row, return it.

- [x] **Step 1: Write the failing tests**

  - [x] Core unit and integration tests written, including a compiled fake one-shot program (no real Claude).
  - [x] UI template draft, template substitution, validation, prior lookup, notice and failure tests in `fake.ledger.test.ts`.

```rust
// ledger/draft.rs unit tests
#[test] fn prompt_is_bounded() {
    let items: Vec<TranscriptItem> = (0..500).map(|i| user_item(i, &"x".repeat(5000))).collect();
    let diff = "d".repeat(200_000);
    let p = build_draft_prompt(&items, &diff, DEFAULT_LEDGER_TEMPLATE);
    assert_eq!(p.matches("[user]").count(), 200);
    assert!(p.contains("[… diff truncated: 140000 bytes omitted …]"));
    assert!(p.len() < 200 * 2_100 + 61_000 + 2_000);
    assert!(p.starts_with(DRAFT_INSTRUCTIONS));
}
#[test] fn prompt_pairs_tool_runs() {
    let items = vec![tool_started("t1", "Bash", json!({"command":"cargo test --all-features"})), tool_finished("t1", false, "1 failed")];
    assert!(build_draft_prompt(&items, "", DEFAULT_LEDGER_TEMPLATE).contains("[tool Bash] {\"command\":\"cargo test --all-features\"} → failed: 1 failed"));
}
#[test] fn normalize_adds_heading_when_missing() {
    assert_eq!(normalize_draft("- **Fix**: x", "TICKET-12", "Gift"), "## TICKET-12 — Gift\n\n- **Fix**: x");
    assert_eq!(normalize_draft("## TICKET-12 — G\n- a", "TICKET-12", "Gift"), "## TICKET-12 — G\n- a");
}
```

```rust
// tests/ledger_draft.rs  (Core + TestRepo + project with ticket_pattern and ledger config, session "TICKET-12 gift")
#[tokio::test] async fn draft_falls_back_to_template_when_agent_fails() {
    core.settings.set(SettingsPatch { claude_path: Some(Some("does-not-exist-claude.exe".into())), ..Default::default() }).unwrap();
    let r = core.ledger.draft(&sid).await.unwrap();
    assert_eq!(r.source, DraftSource::Template);
    assert!(r.note.unwrap().starts_with("Drafted from the template only:"));
    assert!(r.draft.body_md.starts_with("## TICKET-12 — "));
    assert_eq!(r.draft.status, DraftStatus::Draft);
}
#[tokio::test] async fn draft_requires_ticket_and_config() {
    assert_eq!(core.ledger.draft(&no_ticket_sid).await.unwrap_err().to_string(), "Session has no ticket");
    assert_eq!(core.ledger.draft(&unconfigured_sid).await.unwrap_err().to_string(), "Ledger is not configured for this project");
}
#[tokio::test] #[ignore] async fn live_draft_uses_claude() { /* AC_LIVE=1: source == Agent, body starts with "## TICKET-12" */ }
```

```ts
// ui/src/ipc/fake.ledger.test.ts
it("fake ledgerDraft returns a template draft for a seeded ticket session", async () => {
  const api = new FakeApi(defaultSeed());
  const r = await api.ledgerDraft("s-ticket");
  expect(r.draft.ticket).toBe("TICKET-12");
  expect(r.draft.body_md.startsWith("## TICKET-12")).toBe(true);
});
```

- [x] **Step 2: Run the tests to verify they fail**

  - [x] Core tests failed on missing draft functions, model types, `Core.ledger`, and `transcript_tail` before implementation.
  - [x] UI failed with missing `ledgerDraft`, `ledgerPriorForText`, ledger seed and panel import before implementation (7 failed tests + 1 failed suite).

Run: `cargo test -p ac-core --all-features ledger::draft`, `cargo test -p ac-core --all-features --test ledger_draft`, `npm --prefix ui test -- src/ipc/fake.ledger.test.ts`
Expected: FAIL: `cannot find function 'build_draft_prompt'`; TS `Property 'ledgerDraft' does not exist on type 'FakeApi'`.

- [x] **Step 3: Implement** the migration, the draft module, `transcript_tail`, `LedgerService::draft`, the command, and Api/TauriApi/FakeApi `ledgerDraft`.
  - [x] Core migration, draft module, `transcript_tail`, `LedgerService::draft`, model types and `Core.ledger`.
  - [x] Registered `ledger_draft` and added `ledgerDraft` to Api/TauriApi/FakeApi; seeded session `s-ticket` on project `c`.
  - Seed: add project id `l` ("Ledger demo") with `config.ticket_pattern: "TICKET-\\d+"`, ledger config `docs/LEDGER.md` + default template, and session id `s-ticket` titled `TICKET-12 Duplicate gift line`, `ticket: "TICKET-12"`, in state Done. Tests below use these ids.
  - FakeApi drafts with a template body.

- [x] **Step 4: Run the tests to verify they pass** (same commands). Expected: PASS; the live test is ignored.
  - UI: `npm --prefix ui test -- --pool=threads src/ipc/fake.ledger.test.ts src/features/ledger/PriorAttemptsPanel.test.tsx src/features/create/CreateWorktreeDialog.test.tsx src/i18n/i18n.test.ts` — 45 passed. Core draft test results are recorded above by the core worker.

- [ ] **Step 5: Full check**: `npm run check` (green).

- [ ] **Step 6: Commit**

```bash
git add crates/ac-core src-tauri ui/src
git commit -m "feat(M8-T03): draft ledger entries with one-shot claude call and template fallback"
```

---

### Task M8-T04: Review dialog + write to ledger + "logged" / "not logged" chips

> NOTE (17/11): done: Details pane "Draft ledger entry" button opens the existing ledger review when the session has a ticket and its project has a ledger config.
> NOTE (17/11): Core write/discard/badges, atomic writes, LedgerChanged and generated LedgerBadge binding implemented; ledger_write passes 7 tests. Tauri commands use the existing generic bridge (CoreEvent::name/payload). UI implementation and tests are on disk but dialog-dependent checks cannot pass until the dependency blocker is resolved. The new tests were corrected to use the existing menuitemradio role and valid getByRole options; pre-existing tests are unchanged.

(`LedgerBadge.tried` is computed here; its chip is drawn in M8-T05.)

**Files:**
- Modify: `crates/ac-core/src/ledger/service.rs` (`write`, `discard`, `badges`)
- Modify: `crates/ac-core/src/events.rs` (`CoreEvent::LedgerChanged`), `crates/ac-core/src/model.rs` (`LedgerBadge`)
- Modify: `src-tauri/src/commands/ledger.rs` (`ledger_write`, `ledger_discard`, `ledger_badges`), `src-tauri/src/bridge.rs` (event `ledger-changed`)
- Modify: `ui/src/ipc/api.ts`, `tauri.ts`, `fake.ts`
- Create: `ui/src/state/ledger.ts`, `ui/src/features/ledger/LedgerReviewDialog.tsx`, `ui/src/features/ledger/ledger.css`
- Modify: the SessionCard from M2-T07 (`ui/src/features/sidebar/SessionCard.tsx`): chips. The session context menu from M2-T08: "Move to status › Done" opens the review when eligible. The Details pane from M7-T06: a "Draft ledger entry" button.
- Modify: `ui/src/i18n/vi.ts`, `ui/src/i18n/en.ts`
- Test: `crates/ac-core/tests/ledger_write.rs`, `ui/src/features/ledger/LedgerReviewDialog.test.tsx`, `ui/src/features/sidebar/SessionCard.ledger.test.tsx`

**Interfaces:**
- Consumes:
  - `upsert_section`, `parse_ledger`, `validate_ledger_path` (T01/T02)
  - `LedgerService::draft` (T03)
  - `Modal`, `flash`, `renderWithApi`, `t()` (M0)
  - `SessionCard` (M2-T07), session menu (M2-T08), Details pane (M7-T06)
- Produces:
  - `pub struct LedgerBadge { pub session_id: String, pub logged: bool, pub not_logged: bool, pub tried: u32 }`
    - `not_logged` = has a ticket, the project has a ledger config, `state == Done || work_status == Done`, and no `written` draft.
    - `tried` = `rejected.len()` of the ticket's section (0 when there is none).
  - `LedgerService::write(&self, draft_id: &str, body_md: &str) -> Result<LedgerDraft>`
    - re-reads the file at write time;
    - `upsert_section`, atomic write, creating missing parent folders;
    - sets `status = written`, `written_at`, and `body_md` to the edited text;
    - emits `LedgerChanged`.
  - `LedgerService::discard(&self, draft_id: &str) -> Result<()>` (status `discarded`)
  - `LedgerService::badges(&self) -> Result<Vec<LedgerBadge>>` (reads each configured ledger file at most once per call)
  - `CoreEvent::LedgerChanged(LedgerBadge)` → event `ledger-changed`
  - Commands: `ledger_write(draft_id, body_md) -> LedgerDraft`, `ledger_discard(draft_id) -> ()`, `ledger_badges() -> Vec<LedgerBadge>`
  - Api: `ledgerWrite(draftId: string, body: string)` (`tauri.ts` maps it to `{ draftId, bodyMd: body }`), `ledgerDiscard(draftId)`, `ledgerBadges()`, event `"ledger-changed"`
  - `useLedger` store: `{ badges: Record<string, LedgerBadge>; load(api): Promise<void>; reviewSessionId: string | null; openReview(id): void; closeReview(): void }`
  - `<LedgerReviewDialog sessionId={string} onClose={() => void} />`

Dialog behaviour (S-LG-3/4):
- Title `t("ledger.title", { ticket })` ("Ledger entry · TICKET-12").
- While drafting: spinner + `t("ledger.drafting")`.
- Then a source note: "Drafted by Claude from the session", or the fallback note in orange.
- Segmented Edit | Preview: a textarea (monospace, 18 rows), or `react-markdown` + `remark-gfm`.
- Footer: Discard (secondary) and **Write to ledger** (primary, disabled while the text is empty).
- Write success → flash `t("ledger.written", { path })`, then close.
- Errors show inline above the footer, and the dialog stays open.
- Opens when:
  - the user picks "Move to status › Done" on a session whose badge would be `not_logged`;
  - the user clicks "Draft ledger entry" in Details (shown when the session has a ticket and the project has a ledger config).

Chips on SessionCard (detailed layout, after the ticket chip):
- `logged` (green text) → `t("ledger.chip.logged")`;
- `not_logged` → orange chip `t("ledger.chip.notLogged")`.

- [x] **Step 1: Write the failing tests**

```rust
// tests/ledger_write.rs
#[tokio::test] async fn write_creates_file_and_marks_logged() {
    let r = core.ledger.draft(&sid).await.unwrap();
    let d = core.ledger.write(&r.draft.id, "## TICKET-12 — Gift\n\n- **Tried, rejected**:\n  - A — evidence: B").unwrap();
    assert_eq!(d.status, DraftStatus::Written);
    let text = std::fs::read_to_string(repo.path.join("docs/LEDGER.md")).unwrap();
    assert!(text.starts_with("## TICKET-12 — Gift"));
    let b = core.ledger.badges().unwrap().into_iter().find(|b| b.session_id == sid).unwrap();
    assert!(b.logged && !b.not_logged);
    assert_eq!(b.tried, 1);
    assert!(sink.events().iter().any(|e| matches!(e, CoreEvent::LedgerChanged(b) if b.session_id == sid)));
    assert_eq!(run_git(&repo.path, &["status", "--porcelain"]).unwrap().trim(), "?? docs/");   // written, never staged
}
#[tokio::test] async fn write_rereads_file_at_write_time() {
    let r = core.ledger.draft(&sid).await.unwrap();
    std::fs::write(repo.path.join("docs/LEDGER.md"), "# Ledger\n\n## TICKET-3 — hand edit\n").unwrap();
    core.ledger.write(&r.draft.id, "## TICKET-12 — Gift").unwrap();
    let text = std::fs::read_to_string(repo.path.join("docs/LEDGER.md")).unwrap();
    assert!(text.contains("## TICKET-3 — hand edit") && text.contains("## TICKET-12 — Gift"));
}
#[tokio::test] async fn write_refuses_path_outside_root() {
    // insert a project config row directly with ledger.path = "../escape.md" (bypassing update validation)
    let err = core.ledger.write(&draft_id, "## TICKET-12 — x").unwrap_err().to_string();
    assert_eq!(err, "Ledger path must stay inside the project folder");
}
#[tokio::test] async fn done_unlogged_session_is_not_logged() {
    core.sessions.update(&sid, SessionPatch { work_status: Some(WorkStatus::Done), ..Default::default() }).unwrap();
    let b = badge(&core, &sid);
    assert!(b.not_logged && !b.logged);
}
```

```tsx
// LedgerReviewDialog.test.tsx
beforeEach(() => setLanguage("en"));
it("drafts, edits and writes", async () => {
  const onClose = vi.fn();
  const { api, user } = renderWithApi(<LedgerReviewDialog sessionId="s-ticket" onClose={onClose} />);
  const box = await screen.findByRole("textbox", { name: /ledger entry/i });
  expect((box as HTMLTextAreaElement).value.startsWith("## TICKET-12")).toBe(true);
  await user.clear(box); await user.type(box, "## TICKET-12 — edited");
  await user.click(screen.getByRole("button", { name: "Write to ledger" }));
  expect(api.calls.at(-1)).toEqual({ name: "ledgerWrite", args: [expect.any(String), "## TICKET-12 — edited"] });
  expect(onClose).toHaveBeenCalled();
});
it("shows the template fallback note", async () => { /* FakeApi configured to return source Template + note → note text visible */ });
it("keeps the dialog open and shows the error when writing fails", async () => { /* api.failNext("ledgerWrite", "Ledger path must stay inside the project folder") → text visible, onClose not called */ });
it("write is disabled for empty text", async () => { /* clear → button disabled */ });
```

```tsx
// SessionCard.ledger.test.tsx
beforeEach(() => setLanguage("en"));
const card = { session: mkSession({ id: "s1", ticket: "TICKET-12" }), layout: "detailed" as const, onOpen: vi.fn(), onContextMenu: vi.fn() };
it("shows not logged / logged chips from badges", () => {
  useLedger.setState({ badges: { s1: { session_id: "s1", logged: false, not_logged: true, tried: 0 } } });
  const { rerender } = renderWithApi(<SessionCard {...card} />);
  expect(screen.getByText("not logged")).toBeInTheDocument();
  useLedger.setState({ badges: { s1: { session_id: "s1", logged: true, not_logged: false, tried: 0 } } });
  rerender(<SessionCard {...card} />);
  expect(screen.getByText("logged")).toBeInTheDocument();
});
it("moving an eligible session to Done opens the ledger review", async () => { /* context menu → Move to status → Done → dialog title "Ledger entry · TICKET-12" */ });
```

(These tests assert English text, so each file sets `beforeEach(() => setLanguage("en"))`; `renderWithApi` keeps the default `vi`.)

- [x] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p ac-core --all-features --test ledger_write`, `npm --prefix ui test -- src/features/ledger src/features/sidebar/SessionCard.ledger.test.tsx`
Expected: FAIL: `no method named 'write'`; `Cannot find module './LedgerReviewDialog'`.

- [ ] **Step 3: Implement** the core methods, event, commands, Api methods (FakeApi keeps written drafts and badges in memory), store, dialog, chips, menu hook, Details button, and i18n keys:
  - `ledger.title`, `ledger.drafting`
  - `ledger.source.agent`, `ledger.source.template`
  - `ledger.edit`, `ledger.preview`
  - `ledger.write`, `ledger.discard`, `ledger.written`
  - `ledger.chip.logged`, `ledger.chip.notLogged`
  - `ledger.draftButton`

  The app's start-up loads badges with `useLedger.load(api)`, and the store updates from `ledger-changed` and `session-changed`; on the latter it re-fetches the badges.

- [ ] **Step 4: Run the tests to verify they pass** (same commands). Expected: PASS.

  Core: `cargo test -p ac-core --all-features --offline --test ledger_write --test ledger_draft --test ledger_prior --test ledger_config` — 19 passed. UI chip/related tests: 5 files, 29 passed. Dialog and menu integration suites cannot load until the Markdown dependencies are prepared.

- [ ] **Step 5: Full check**: `npm run check` (green). Manual: `npm --prefix ui run dev`, open the seeded TICKET-12 session, move it to Done → the dialog opens → Write → the card chip changes to "logged".

  Verification (17/11): workspace all-targets/all-features offline clippy, `cargo check -p agent-console --offline`, and fmt check pass. Full core has only the 3 known sandbox git-clone failures. Full UI: 10 failed suites (missing Markdown imports), 29 passed files / 169 passed tests. Typecheck has only the 2 missing Markdown module errors. Manual review not performed because of the dependency blocker.

- [ ] **Step 6: Commit**

```bash
git add crates/ac-core src-tauri ui/src
git commit -m "feat(M8-T04): ledger review dialog, write to ledger file, logged/not-logged/tried chips"
```

---

### Task M8-T05: Prior attempts on new sessions + "tried N" chip

> NOTE (17/11): done
> NOTE (17/11): "tried N" SessionCard chip + SessionCard.tried.test.tsx implemented with M8-T04 (ledgerBadges); the chip test passes. Full UI checks remain blocked by M8-T04's missing Markdown dependencies.
> NOTE (17/11): Completed checkboxes below cover the core and remaining Tauri/UI panel scope; the SessionCard chip/test are now implemented as noted above.
> NOTE (17/11): `ledger_prior` passes all 4 tests, including fake-agent input capture (prefix once; original user text persisted). Full offline core suite has only the 3 known sandbox git-clone failures (`CreateFileMapping`, Win32 error 5); workspace all-targets/all-features clippy, desktop cargo check and format check pass.

- [x] Core step 1: write `ledger_prior.rs` tests.
- [x] Core step 2: observe missing `prior_context`, `prior`, `prior_for_text`, `create_session` compilation failures before implementation.
- [x] Core step 3: implement prior lookup/context, session notice and first-message prefix, `Core::create_session`, and generated `PriorAttempts` binding.
- [x] Core step 4: run `cargo test -p ac-core --all-features --offline --test ledger_prior` (4 passed).

**Files:**
- Modify: `crates/ac-core/src/ledger/service.rs` (`prior`, `prior_for_text`, `on_session_created`)
- Modify: `crates/ac-core/src/sessions/mod.rs` (`set_first_message_prefix` + use it in the M4-T06 send path)
- Modify: `crates/ac-core/src/lib.rs` (`Core::create_session`)
- Modify: `src-tauri/src/commands/sessions.rs` (`session_create` calls `core.create_session`), `src-tauri/src/commands/ledger.rs` (`ledger_prior_for_text`)
- Modify: `ui/src/ipc/api.ts`, `tauri.ts`, `fake.ts`
- Create: `ui/src/features/ledger/PriorAttemptsPanel.tsx`
- Modify: the Create worktree dialog from M2-T06 (`ui/src/features/create/CreateWorktreeDialog.tsx`): render the panel
- Modify: `ui/src/i18n/vi.ts`, `en.ts`
- Modify: the SessionCard from M2-T07 (`ui/src/features/sidebar/SessionCard.tsx`): "tried N" chip when `badge.tried > 0`
- Test: `crates/ac-core/tests/ledger_prior.rs`, `ui/src/features/ledger/PriorAttemptsPanel.test.tsx`, `ui/src/features/sidebar/SessionCard.tried.test.tsx`

**Interfaces:**
- Consumes:
  - `detect_ticket`, `parse_ledger` (T01/T02)
  - `SessionService::create` (M2-T04)
  - `SessionService::append_event(&self, id: &str, ev: AgentEvent) -> Result<TranscriptItem>` (M4-T05: the single place transcript rows are written)
  - the M4-T06 send path
- Produces:
  - `pub struct PriorAttempts { pub ticket: String, pub section: LedgerSection }`
  - `LedgerService::prior(&self, project_id: &str, ticket: &str) -> Result<Option<LedgerSection>>`
  - `LedgerService::prior_for_text(&self, project_id: &str, text: &str) -> Result<Option<PriorAttempts>>`: detects the ticket in `text` with the project pattern
  - `pub fn prior_context(p: &PriorAttempts) -> String` (exact format below)
  - `LedgerService::on_session_created(&self, s: &Session) -> Result<()>`: when a prior section exists, appends `AgentEvent::Notice { text: prior_context(..) }` and calls `sessions.set_first_message_prefix(&s.id, prior_context(..))`
  - `SessionService::set_first_message_prefix(&self, id: &str, prefix: String)`: in-memory map. The send path pops it on the first user message and sends `prefix + "\n\n---\n\n" + text` to the agent. The transcript `UserMessage` keeps only `text`.
  - `Core::create_session(&self, input: CreateSessionInput) -> Result<Session>` = `sessions.create` + `ledger.on_session_created`
  - command `ledger_prior_for_text(project_id, text) -> Option<PriorAttempts>`; Api `ledgerPriorForText(projectId, text)`
  - `<PriorAttemptsPanel projectId={string} text={string} />`: debounced 300 ms; renders nothing when there is no match

`prior_context` format (exact copy, English, because it is sent to the agent):

```
Prior work on {ticket} (from the project ledger):
Last retest: {last_retest or "none recorded"}
Tried, rejected — do not retry these without new evidence:
- {approach} (evidence: {evidence or "not recorded"})
```

When there are no rejected items, the last block becomes `Tried, rejected: none recorded`.

Panel (in the Create dialog, under "Create from"):
- orange left border;
- heading `t("ledger.prior.title", { ticket })` ("TICKET-12 was worked on before");
- the last-retest line;
- `t("ledger.prior.rejected", { n })` followed by the list `approach — evidence`;
- the footnote `t("ledger.prior.footnote")` ("The agent gets this list with your first message.").

- [x] **Step 1: Write the failing tests**

- UI tests cover the 300 ms debounce, no match, text/project changes, stale responses, unmount, lookup failure, Vietnamese fallback text and the Create dialog integration.

```rust
// tests/ledger_prior.rs — ledger file contains a TICKET-12 section with 2 rejected items and a Retest line
#[test] fn prior_for_text_finds_section() {
    let p = core.ledger.prior_for_text(&pid, "TICKET-12 again").unwrap().unwrap();
    assert_eq!(p.ticket, "TICKET-12");
    assert_eq!(p.section.rejected.len(), 2);
    assert!(core.ledger.prior_for_text(&pid, "TICKET-99").unwrap().is_none());
    assert!(core.ledger.prior_for_text(&pid, "no ticket").unwrap().is_none());
}
#[test] fn prior_context_format() {
    let s = prior_context(&sample_prior());
    assert!(s.starts_with("Prior work on TICKET-12 (from the project ledger):\nLast retest: "));
    assert!(s.contains("- merge by product code (evidence: same bug)"));
}
#[tokio::test] async fn new_session_gets_notice_and_first_message_prefix() {
    let s = core.create_session(input_named("TICKET-12 again")).unwrap();
    let items = core.sessions.transcript_tail(&s.id, 10).unwrap();
    assert!(matches!(&items[0].event, AgentEvent::Notice { text } if text.starts_with("Prior work on TICKET-12")));
    let sent = send_first_message_capturing_agent_input(&core, &s.id, "go");   // fake AgentHandle records what it received
    assert!(sent.starts_with("Prior work on TICKET-12") && sent.ends_with("\n\n---\n\ngo"));
    assert!(matches!(&last_user_message(&core, &s.id), AgentEvent::UserMessage { text, .. } if text == "go"));
    let sent2 = send_message_capturing_agent_input(&core, &s.id, "second");
    assert_eq!(sent2, "second");                                        // prefix only once
}
```

```tsx
// PriorAttemptsPanel.test.tsx
beforeEach(() => setLanguage("en"));
it("shows prior attempts for a matching ticket after debounce", async () => {
  renderWithApi(<PriorAttemptsPanel projectId="l" text="TICKET-12 again" />);
  expect(await screen.findByText("TICKET-12 was worked on before")).toBeInTheDocument();
  expect(screen.getByText(/merge by product code — same bug/)).toBeInTheDocument();
});
it("renders nothing without a match", async () => {
  const { container } = renderWithApi(<PriorAttemptsPanel projectId="l" text="triton" />);
  await new Promise(r => setTimeout(r, 400));
  expect(container).toBeEmptyDOMElement();
});
// SessionCard.tried.test.tsx
beforeEach(() => setLanguage("en"));
it("shows the tried N chip only when N > 0", () => {
  useLedger.setState({ badges: { s1: { session_id: "s1", logged: false, not_logged: false, tried: 2 } } });
  renderWithApi(<SessionCard session={mkSession({ id: "s1", ticket: "TICKET-12" })} layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />);
  expect(screen.getByText("tried 2")).toBeInTheDocument();
});
```

- [x] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p ac-core --all-features --test ledger_prior`, `npm --prefix ui test -- src/features/ledger/PriorAttemptsPanel.test.tsx src/features/sidebar/SessionCard.tried.test.tsx`
Expected: FAIL: `no method named 'prior_for_text'`; `Cannot find module './PriorAttemptsPanel'`.

- [x] UI red observed: `Failed to resolve import "./PriorAttemptsPanel"` before implementation. The SessionCard test was later added with M8-T04; its red was the missing ledger store, followed by green.

- [x] **Step 3: Implement** as specified (SessionCard chip completed with M8-T04).
  - [x] `session_create` calls `Core::create_session`; registered `ledger_prior_for_text`; added Api/TauriApi/FakeApi lookup and fake Notice on session creation.
  - [x] Added panel, Create dialog integration, ledger CSS, both languages and the seeded in-memory Markdown.
  - Seed: give `docs/LEDGER.md` for the ledger project a FakeApi in-memory text with a TICKET-12 section (2 rejected items).
  - Wire the panel into CreateWorktreeDialog with the current project id and the name/source input value.
  - Add i18n keys `ledger.prior.title`, `ledger.prior.retest`, `ledger.prior.rejected`, `ledger.prior.footnote`, `ledger.chip.tried` ("tried {n}" / "đã thử {n}").

- [x] **Step 4: Run the tests to verify they pass** (same commands). Expected: PASS.
  - UI: 45 targeted ledger/Create dialog/i18n tests passed; includes 7 panel/integration tests. Core prior tests were already completed above. SessionCard chip test later passed with M8-T04.

- [ ] **Step 5: Full check**: `npm run check` (green). Manual: in the dev UI, type `TICKET-12` in Create worktree → the panel appears; create the session → the first transcript line is the Notice.

- [ ] **Step 6: Commit**

```bash
git add crates/ac-core src-tauri ui/src
git commit -m "feat(M8-T05): show prior ledger attempts on new sessions and pass them to the agent"
```
