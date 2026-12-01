# Audit of the mockup → what v1 builds

Audited on 2026-11-16 against `docs/design/mockup.html` (about 3,700 lines, fake data).

**Sources**
- Control-by-control inventory: [`mockup-inventory.md`](mockup-inventory.md). It counts about 250 controls, of which about 116 were placeholders before the 16/11 redesign.
- Reference-app comparison: [`../design/REFERENCE_PARITY.md`](../design/REFERENCE_PARITY.md).

**Decisions**
- **Build**: in v1, with the SPEC id and the milestone.
- **Change**: in v1, but different from the mockup (reason given).
- **Drop**: not in v1 (reason given).
- **Later**: after v1.

The mockup was a throwaway HTML file. Port its look (tokens, spacing, components), **not** its code: it uses global mutable state, string-built HTML and an English-text-keyed i18n dictionary, none of which the real app keeps.

## Window and global

| Mockup element | State in mockup | Decision |
|---|---|---|
| Title bar search pill, Ctrl K palette | works (redesign 16/11) | Build S-PA-*, M7-T02 |
| VI \| EN pill, theme button | works | Build S-GL-1/2, M0-T06/T07 |
| "System" theme | fixed 16/11 | Build: System is the default and follows the OS live |
| Window buttons | drawn only | Build S-SH-1 with Tauri window API, M0-T07 |
| Ctrl N / Ctrl B / Esc / A / D / J / K | works; guarded against open dialogs | Build S-GL-4, M0-T08 (guard), owners per feature |
| Status bar (usage, keep awake, CPU/RAM, ports) | fake data | Build usage (real data from rate-limit events) and keep awake; **Drop** CPU/RAM and ports (no sandbox/VM in v1) |
| Startup toast "Cần bạn duyệt: git push" | fake | Change: real Windows notifications, S-NT-1, M7-T05 |
| Document viewer (MD/HTML sheet) | works | Later (agent text already renders Markdown; file preview comes after v1) |
| English-text i18n with a MutationObserver | works | Change: keyed `t()` strings, M0-T06 |

## Sidebar

| Mockup element | Decision |
|---|---|
| Split view item + count | Build S-SB-1 |
| Hosts section, host filter, "Add host" | Build S-SB-2. Local machine only; WSL is detected but shown as unsupported |
| Workspaces header: options / add project / + | Build S-SB-3/4 |
| Two-line cards, unread bold, pin, children, chips | Build S-SB-6 |
| Group by status (Todo / In progress / In review / Done) | Build S-SB-5 |
| Right-click menu | Build S-SB-7. "Open in VS Code" really runs `code`; "Delete" really removes the worktree |
| Project ⋯ menu | Build S-SB-8 |
| Collapse to icon rail | Build S-SH-2 + Ctrl B |
| "N need you" counts | Build (derived from state + unread) |

## Create worktree / Add project

| Mockup element | Decision |
|---|---|
| Whole dialog (1:1 with the reference app) | Build S-CW-*, M2-T06 |
| "Agent team" option | **Drop**: no multi-role orchestration in v1. Claude Code's own subagents show as tool runs |
| Tabs Smart / ticket source / Branch / Name | Build Smart / Branch / Name; **Later**: ticket-source tab (needs GitHub/Linear) |
| Creature names, first-message rename | Build S-CW-6/9 |
| Add-project flow | Build S-AP-*, M1-T08. Uses the native folder dialog instead of `showDirectoryPicker` |

## Chat

| Mockup element | Decision |
|---|---|
| Header: Pause / Stop / Resume / Run now / Change account / Dequeue / Reopen | Change: keep **Sleep/Wake** only in the header; stopping the running turn is the composer's Send↔Stop button and Esc. The global queue and account switching per session are dropped (accounts are chosen at creation; usage is visible in the status bar) |
| Conflict banner + red conflict line (shown twice) | **Drop** in v1 (needs cross-worktree file tracking); listed under Later |
| Message bubbles, grouped corners, avatars per role | Change: two speakers only (you, the agent). Role avatars belonged to "agent team" |
| Plan card (Approve / Edit scope / Cancel) | **Drop**: Claude's plan mode arrives as text plus a permission request; it is handled by S-CH-7 |
| Permission card (Allow / Deny, reason, countdown, A/D) | Build S-CH-7, M4-T10 |
| Risk labels, "Allow N low-risk commands" | **Drop**: no reliable risk source; may come back after v1 |
| Quick-reply chips | **Drop** (fake suggestions) |
| Composer: attach, Send↔Stop, queue, steer, hint line | Build S-CH-4..8 |
| Secret masking line, compaction line | **Drop** (the agent CLIs do this themselves) |
| Image/doc tiles in messages | Change: attachments the user sent show as chips. Agent-produced files are linked by path. Preview comes later |

## Terminal / Changes / Details

| Mockup element | Decision |
|---|---|
| Terminal tab (sample text; typed input for terminal sessions) | Build real PTY, S-TM-*, M3 |
| Changes tab: prepared commit command (Copy was fake), file list + diffs, "Open in VS Code" (fake) | Build S-CG-*: stage/unstage/discard/commit plus Copy command, M6 |
| Details pane tabs: Task / Environment / Safeguards / Team | Change: a single details panel, S-DT-1. Environment, Safeguards and Team are **Dropped** (fake) |

## Split view

| Mockup element | Decision |
|---|---|
| Grid, filters, pane content, always-visible reply box, keys | Build S-SV-*, M7-T01 |
| "Allow N low-risk commands" | **Drop** (no risk source) |

## Settings

The mockup had 12 sections; only Theme, Language and "Max active sessions" worked.

| Mockup section | Decision |
|---|---|
| Appearance & shortcuts | Build: General + Shortcuts (read-only list) |
| Notifications (13 switches) | Change: 2 real switches + a test button |
| AI accounts | Build: Accounts (label + config folder) |
| Secrets, Integrations, Approval policies, Safeguards, Data retention | **Drop** (fake; no backend behind them) |
| Projects (per-project config) | Build: Projects, including branch prefix, ticket pattern and ledger config |
| Environments (VMs, sandboxes, ports, builds) | Change: Hosts (list + detected WSL, unsupported). VMs and sandboxes come later |
| System health | Change: health dot plus About (versions of git, claude and codex; logs folder) |
| Max active sessions | **Drop**: no global queue in v1 |

## Bugs found in the mockup that the real app must not repeat

These are covered by tests in the named tasks.

1. Esc labelled "Interrupt" but did nothing → S-GL-4, M4-T09 test `esc_stops_running_agent`.
2. "System" theme always light → M0-T06 test `system_theme_follows_media_query`.
3. J/K only lowercase → M7-T01 test `jk_any_case`.
4. A/D fired inside dialogs, and Ctrl N stacked dialogs → M0-T08 test `hotkeys_blocked_while_overlay_open`.
5. Removed projects still listed in Settings → M9-T02 test `removed_project_not_in_settings`.
6. Send button not reachable with Tab → M4-T09 test `send_is_a_button_in_tab_order`.
7. Dialog fields saved but never used (Parent, Note, Branch from, Agent) → M2-T06 tests, one per field.
8. Removing a project left its sessions in the split view → M1-T05 test `remove_project_removes_its_sessions_from_lists`.
