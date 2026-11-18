# UI audit 2 — the whole app, every state (18/11/2026)

Scope: every screen outside Settings (shell, sidebar, chat, details/changes/files, terminal, parallel view, palette,
create dialog, onboarding, status bar) in these states: default, empty (no projects or sessions), long values
(60-character names, long branches and paths, huge numbers), many items (50 sessions, 200 files), errors (git
failure, CLI and git missing, sessions in error), first run. Widths 960, 1440 and 1920; light and dark; keyboard only.

How to reproduce: the browser preview takes `?scenario=empty|long|many|error|onboarding` (`ui/src/ipc/preview.ts`,
preview only). Shots come from `audit2.mjs` (lead scratchpad). Referenced shots are `docs/design/audit/before-a2-*.png`
and `after-a2-*.png`.

Ranked P0 (breaks the app) > P1 (wrong or confusing at first contact) > P2 (looks unfinished) > P3 (polish).

| Id | Rank | Where | Finding | Shot | Fix |
|---|---|---|---|---|---|
| A1 | P0 | Create dialog | Ctrl+N on a fresh install (no projects) throws `Cannot read properties of null (reading 'run')` and the whole window falls to the error screen. Regression from G2 (`setupChoice?.projectId === project?.id` is `undefined === undefined`). | before-a2-empty-create-light-1440 | ui/audit2 (lead), test `CreateWorktreeDialog.empty.test.tsx` |
| A2 | P1 | Main, no projects | Says "Chọn một phiên bên trái hoặc nhấn Ctrl N" while the left is empty and Ctrl N cannot work without a project. Needs "Thêm dự án đầu tiên" with an Add project button. | before-a2-empty-home-light-1440, -dark | A2-A |
| A3 | P1 | Every dialog | Opening a dialog puts focus on the X, so the "Đóng" tooltip pops over the title on open (create dialog, onboarding). Focus belongs on the first control. | before-a2-error-create-light-1440, before-a2-onboarding-home-light-960 | ui/audit2 (lead), `Modal.tsx`, test `ui/audit2.test.tsx` |
| A4 | P2 | Tooltips | Tooltips that repeat the label the button already shows ("Xem song song", "Đánh thức", "Chi tiết") cover the content beside them (the parallel-view heading). | before-a2-default-grid-light-1920 | Lead, after A2-A/A2-B land: drop the tooltip at the call sites whose label is always visible (sidebar "Xem song song"; chat header actions keep it only while their label is hidden). A blanket rule in `Tooltip.tsx` was tried and rejected: screen-reader-only text counts as visible text, so it silenced real tooltips (11 tests). |
| A5 | P1 | Onboarding | First run embeds the whole Accounts pane in a modal; at 960x600 it scrolls and leads with dense management UI. Needs one calm screen: tools check, one sign-in row per provider, "Bắt đầu". | before-a2-onboarding-home-light-960 | A2-A |
| A6 | P1 | Changes tab | A git failure shows raw stderr in a red band, no title, no retry. | before-a2-error-changes-light-1440 | A2-A |
| A7 | P2 | Changes tab | Branch chip truncates at ~120px ("demo/sua-loi-d…") with the bar mostly empty. | before-a2-default-changes-dark-1440 | A2-A |
| A8 | P2 | Chat header | A session in error offers "Đánh thức" (the sleeping word). It should read "Khởi động lại". | before-a2-error-session-light-1440, -dark | A2-A |
| A9 | P1 | Create dialog, main | Claude or git not installed is not surfaced: the create dialog offers "Claude Code · mặc định" and Create stays enabled; nothing says git is missing. | before-a2-error-create-light-1440 | A2-A |
| A10 | P2 | Sidebar | Project names truncate after ~90px ("Hệ thống quả…") because the hidden hover actions reserve their width. | before-a2-long-sidebar-light-1440 | A2-B |
| A11 | P3 | Sidebar | Pinned subtitle is cut mid-letter, no ellipsis. | before-a2-long-sidebar-light-1440 | A2-B |
| A12 | P3 | Sidebar | Long branch clips the trailing ticket icon. | before-a2-long-grid-light-1440 | A2-B |
| A13 | P2 | Sidebar | 50 sessions in one project are all listed and push the other projects off screen; no "show more". | before-a2-many-sidebar-light-1440 | A2-B |
| A14 | P3 | Collapsed rail (960) | "Đã ghim" wraps onto two lines; every project avatar reads "P". | before-a2-default-session-light-960, before-a2-long-session-light-960 | A2-B |
| A15 | P3 | Status bar | Opening the usage popover scrolls the whole window up 1px. | before-a2-long-statusbar-light-1440 | A2-B |

## What passed

- Keyboard: the first 25 tab stops all show a visible ring in both themes (before-a2-default-focus-14-dark-1440); order is
  title bar → sidebar → main → status bar; Esc closes the palette and the create dialog, topmost first.
- Long values elsewhere: chat header title, details value column, palette rows and parallel-view card titles all end in a
  clean ellipsis (before-a2-long-details-light-1440, before-a2-long-palette-light-1440).
- 200 files: the Files tab shows collapsed folders, no layout stress (before-a2-many-run-files-light-1440).
- Huge numbers: the context meter shows "98%"; no number overflows its slot.
- 1920: chat column stays at its reading width; the parallel view fills the width with even cards.
- Dark mode: no contrast failures spotted in the audited screens.

## Not covered (gaps)

- Loading states: the fake answers instantly, so skeletons and spinners were not seen. Add a `?scenario=slow` (delay every
  fake call) when a loading regression is suspected.
- Agent crash mid-turn inside a live transcript (the fake has one seeded `error` item in "Báo cáo doanh thu"; it reads well).
- Real Tauri window chrome (snap, DPI 125/150%): browser preview only.

## Status (18/11/2026, 09:00)

| Ids | Landed in | Notes |
|---|---|---|
| A1, A3 | 9a03a08 (ui/audit2) | |
| A10–A15 | ad59679 (ui/a2b) | "Hiện thêm N phiên" after 10 sessions per project |
| A2, A5–A9 | 93deda1 (ui/a2a) | onboarding retitled "Bắt đầu với {app}" |
| A4 | ui/a4 | Sidebar nav buttons show their tooltip only in the collapsed rail. Chat-header action tooltips stay on purpose: their labels hide when the chat column is ≤ 520px (container query), and the tooltip is hover-only after 500 ms. |
