# M23 — Ngay sau bản đầu (Right after the first release) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Goal:** the changes the user wants right after Termplex 0.3.0, kept out of the release.
- Asked by the user on 30/11/2026 (option A): Claude subagents as a compact group in M20-T22, before the release;
  Codex subagents right after it.
- **Position:** starts when M22 is closed.

**Spec:** S-VI-15 (M20-T22) gains Codex.

---

### Task M23-T01 (R+U): Codex subagents in the same group

**Files:**
- `crates/ac-core/src/agents/codex.rs`: maps the subagent items.
- `fixtures/protocol/codex-subagent.jsonl` (new recording) and `crates/ac-core/src/agents/fixtures.rs` if the
  fixture needs registering.
- Docs:
  - `docs/architecture/PROTOCOLS.md`: the Codex section;
  - `docs/product/SPEC.md`: S-VI-15 names Codex.
- Their tests. `ui/src/features/chat/` only if a Codex field needs a label.

**Depends:** M20-T22, and M22 closed.

**Interfaces:**
- Today `PROTOCOLS.md` says Codex collab and subagent tools need experimental features that the app leaves disabled,
  so a Codex session never starts a subagent.
- **Step 1, preflight, written as a NOTE here before any code:**
  - Record a session that starts two subagents with the installed Codex CLI (`AC_LIVE=1`, model `gpt-6-luna`).
  - Write which items and fields arrive (`collabAgentToolCall` and `subAgentActivity`, per
    `docs/research/feature-gaps-claude-codex.md`) and which setting turns them on.
  - If they need an experimental flag, stop and ask the CEO. Turning one on is the user's decision; the proposal is
    an opt-in setting, off by default.
- **Step 2:** map them to the events Claude uses, so M20-T22's group and rows show them without UI changes:
  - `TaskStarted` with the description and agent type;
  - `TaskStep`;
  - `TaskProgress`, with usage when Codex reports it;
  - `TaskFinished`.

- [ ] **Failing tests** (`// S-VI-15`, on the recorded fixture):
  - `codex_collab_call_starts_a_task`;
  - `codex_subagent_activity_maps_steps`;
  - `codex_subagent_end_maps_status`.
- [ ] **Verify:**
  - `cargo test -p ac-core --all-features codex_`
  - `npm run check`
  - the live test with `AC_LIVE=1`, once.

**Benchmark:** the Codex app lists its subagents under the call. Termplex shows them in the same group as Claude's.
