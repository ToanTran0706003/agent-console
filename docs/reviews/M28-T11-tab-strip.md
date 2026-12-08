# M28-T11 — The title-bar tab strip compared with the reference app's, line by line

The owner looked at UI wave 1 and said the way Termplex shows tabs is not like the reference app. Wave 1's rule: take the
reference app's behaviour, layout, sizes, states and motion; keep our own code and our palette (`docs/design/`).

- **Reference:** the reference app's source, version v1.4.295, read as data only (never run). Paths start at
  `src/renderer/src/`.
- **Ours:** `main` before this task. Paths start at `ui/src/`.
- **Which wins:** where the reference conflicts with SPEC or `docs/design/DESIGN.md` / `DESIGN_SYSTEM.md`, the reference's
  look wins (owner wave 1 rule), and colours map onto our tokens. Accessibility floors stay ours (row 6).
- The earlier written comparison got three rows wrong. It said to drop the lines between tabs (the reference draws them,
  row 7), that the strip has an 8 px edge fade (it has none, row 20), and that the title bar is at parity (row 24 and row
  26 say otherwise).

## Table

"Same" means no change. "Changed" means this task changes it. "Not done" rows are explained under the table.

| # | Property | Reference (file:line → value) | Ours before (file:line → value) | Change |
|---|---|---|---|---|
| 1 | **Selected tab fill** | `components/tab-bar/strip/drop-indicator.ts:19` → `bg-pill-active-bg`, `border border-transparent`, no shadow. `assets/main.css:463-470` → `--tab-active` = `--foreground` 14 % mixed into the strip surface; dark 20 % (`main.css:638-643`). | `features/tabs/tabs.css:22` → `--tab-on` (light `#ffffff`, dark `#3a3c41`, `styles/tokens.css:95,190`) plus `--tab-shadow`: a drop shadow, and in light a 1 px outline ring (`tokens.css:96,191`). It reads as a raised, outlined box. | **Changed.** A flat fill, no shadow, 1 px transparent border. `--tab-on` is the same mix over our strip surface `--chrome`: light `#cdcdd0` (14 %), dark `#4c4c50` (19 %: the reference's 20 % leaves our fail glyph at 2.95:1, under the 3:1 of S-GL-9). **Conflict:** DESIGN.md "selected tabs are raised pills". The reference wins, and DESIGN.md is updated. |
| 2 | Unselected tab | `drop-indicator.ts:20` → `bg-pill-bg` (transparent), `text-tab-inactive-foreground` (muted). | `tabs.css:19` → transparent, `--muted-foreground`. | Same. |
| 3 | **Hover fill** | `drop-indicator.ts:20` → `hover:bg-pill-hover-bg hover:text-tab-active-foreground`. `main.css:202-206,478` → `--foreground` 5 % over transparent; dark 6 % (`main.css:645`). | `tabs.css:20` → `--hover-fill` (light `#dcdce1`, dark `#36383d`), text `--foreground`. | Same, mapped. The reference's mix over our `--chrome` is `#dedee1` / `#35363a`, within two steps of `--hover-fill`, so `--hover-fill` stands for it. No new token. |
| 4 | Pressed | `drop-indicator.ts:15-21` → no `active:` state. | `tabs.css:21` → `--active-fill`. | **Changed:** removed. **Conflict:** DESIGN_SYSTEM C9 (a pressed state on every control). The reference wins inside the strip. |
| 5 | Colour motion | `terminal-tabs/SortableTab.tsx:208` and `drop-indicator.ts:15-21` → no transition on the pill: hover and selection change at once. | `tabs.css:19` → 150 ms colour and background transition. | **Changed:** removed. **Conflict:** DESIGN_SYSTEM C9 ("150–200 ms colour transitions"). The reference wins inside the strip. |
| 6 | Focus ring | `drop-indicator.ts:17` → `focus-visible:ring-1 ring-ring`, a 1 px ring outside. | `tabs.css:23-24` → a 2 px ring inside, plus the shadow on the selected tab. | **Kept** at 2 px inside; only the shadow goes. **Conflict:** DESIGN_SYSTEM C9 asks for a 2–3 px focus ring. That is an accessibility floor, not a look, so C9 wins. |
| 7 | **Lines between tabs** | `main.css:1906-1937` → a 1 px rule, `top: 6px; bottom: 6px`, centred in the gap (`right: calc(-0.5 * gap - 0.5px)`). It is the left slot's `::after`, drawn only when both slots are neither selected nor hovered. `--tab-strip-divider`: the sidebar border in light (`main.css:480`), white 16 % in dark (`main.css:647`). | `tabs.css:16-17` → none, on purpose (from the earlier comparison). | **Changed.** Same geometry and rule; hidden while a tab is dragged. Drawn as a 1 px left border rather than a fill, so Windows high contrast keeps it (S-GL-11). New token `--tab-divider`: light `rgb(0 0 0 / 0.1)` (1.24:1 on `--chrome`; the reference's light rule is 1.26:1 on its strip), dark `rgb(255 255 255 / 0.16)` (the reference value). **Conflict:** SPEC S-SH-4 "with no line between them" and DESIGN_SYSTEM "no separator lines". The reference wins; both are updated. |
| 8 | **Leading icon, session tab** | `terminal-tabs/TerminalTabLeadingIcon.tsx:40-44` → one identity icon, the agent's, 12 px, at 70 % opacity when the tab is not selected. A shell tab shows the shell icon by the same rule (`:111-115`). | `features/tabs/SessionTab.tsx:72-73` → always a state glyph plus a 14 px agent icon at full strength. | **Changed.** One agent icon, 12 px, opacity .7 when not selected. A blank terminal shows the terminal icon by the same rule. |
| 9 | **State mark** | `TerminalTabLeadingIcon.tsx:82-97` → a dot beside the identity icon only for live and error states. `terminal-tabs/terminal-tab-activity-status.ts:260-286` lists them: working, monitoring, permission, waiting, blocked, failed, interrupted, unconfirmed. Seen-done and idle show the identity icon alone. A 12 px box (`components/agent/status/AgentStateDot.tsx:104`). | `SessionTab.tsx:72` → a 10 px state glyph for every state. | **Changed.** Our glyph (10 px, our shapes, S-GL-7) shows only for `work`, `attention` and `fail`. `done` and `idle` show the agent icon alone. The state stays in the tab's description for screen readers. |
| 10 | **Unread** | `SortableTab.tsx:143-145` → when unread and not live (a live state wins), a filled 12 px bell (amber) before the identity icon (`TerminalTabLeadingIcon.tsx:66-80`), and a 10 % wash of the highlight colour over the whole pill (`SortableTab.tsx:239-245`). The title keeps its weight. | `tabs.css:27` → the title in 600 weight and `--foreground`. | **Changed.** A filled 12 px bell in `--agent-question-text`, plus a 10 % `--agent-question` wash. Our "needs you" colour is the closest state colour: an unseen finished turn is "needs you" in our status model. No bold. Screen readers hear "Chưa đọc:" before the state (the key `sidebar.unread`, already there). |
| 11 | Space inside the pill | `SortableTab.tsx:273` → label `mr-1`; the icon `mr-1`; dot or bell and identity `gap-1` (`TerminalTabLeadingIcon.tsx:85-90`). All 4 px. | `tabs.css:19` → `gap: 6px`. | **Changed:** 4 px. |
| 12 | Height, padding, radius, text | `SortableTab.tsx:208` → `h-pill` 26 px (`main.css:293`), `px-2` inside a 1 px border, `rounded-md` 8 px, `text-xs` 12/16, weight 400. | `tabs.css:19` → 26 px, `padding: 0 8px`, no border, 8 px radius, 12/16 400. | **Changed:** a 1 px transparent border, so the content box matches. The rest is the same. |
| 13 | Text colour | `drop-indicator.ts:19-20` → muted when not selected; `--foreground` when selected or hovered. | `tabs.css:19-22` → the same. | Same. |
| 14 | **Width** | `components/tab-bar/strip/tab-width-rules.ts:4-6` → `w-max min-w-[88px] max-w-[220px] flex-initial`: as wide as the title, 88–220 px. Tabs **shrink evenly toward 88 px** before the strip scrolls. | `tabs.css:16-18` → 88–220 px, `flex: none`: tabs never shrink and the strip scrolls at once. | **Changed:** `flex: 0 1 auto`. **Conflict:** SPEC S-SH-4 and DESIGN_SYSTEM ("never shrinks"). The reference wins. |
| 15 | Truncation | `tab-width-rules.ts:12` → `min-w-0 flex-1 truncate`. | `tabs.css:26` → ellipsis. | Same. |
| 16 | Close button | `terminal-tabs/SortableTabCloseButton.tsx:19-24,46` → a 16 px slot, a 12 px X, `rounded-sm`, muted. On hover, `bg-muted` and `--foreground`. Always shown on the selected tab. On other tabs it is hidden but keeps its slot, and shows on hover or focus (`drop-indicator.ts:27-28`). | `tabs.css:29-31` → the same slot and rules, but the hover fill is `--border`. | **Changed:** hover fill `--muted`. We still show the × when the tab has keyboard focus: our × is not a separate tab stop, and Delete closes the tab. |
| 17 | **Pinned tab** | `SortableTab.tsx:83,302` → a normal pill with its title and no × (`canClose` is false), under the same width rule. | `tabs.css:33-39`, `SessionTab.tsx:74`, `FileTab.tsx:50` → 40 px wide, icons only. | **Changed:** keeps its title, has no ×. **Conflict:** SPEC S-SH-7 "40 px wide" and DESIGN_SYSTEM "Pinned tab 40". The reference wins; both are updated. |
| 18 | Strip inset | `components/tab-bar/strip/tab-bar-surface.tsx:169-171` → the scroller has `px-tab-strip-inset`, 6 px at both ends (`main.css:292`). "+" follows it with no margin (`:227-234`). | `tabs.css:6` → no inset; the strip starts 12 px after back and forward. `app/titlebar.css:15` → "+" 4 px after the last tab. | **Changed:** a 6 px inset plus a 6 px margin, so the strip still starts 12 px after back and forward (M28-T10). The last tab to "+" is now 10 px (the inset plus "+"'s own 4 px margin), against the reference's 6. "+" is left as it is (D). |
| 19 | Gap between tabs | `main.css:291` → `--tab-strip-gap: 6px`. | `tabs.css:11` → 6 px. | Same. |
| 20 | **Edge fade** | None on the tab strip. The scroller at `tab-bar-surface.tsx:169` has no fade class. The fade classes (`tab-strip-scroll-metrics.ts:68-80`) are used only by the create menu's icon row and the colour row. | `tabs.css:13-15` → an 8 px mask fade on each hidden side. | **Changed:** removed. **Conflict:** SPEC S-SH-4 and DESIGN_SYSTEM ("8 px fade"). The reference wins. |
| 21 | Scroll thumb | `components/tab-bar/strip/TabStripScrollIndicator.tsx:199-230` → a 3 px thumb under the strip, on hover or while scrolling; it can be dragged. | None. | **Not done** (A). |
| 22 | Scroll buttons | `tab-bar-surface.tsx:128-151,196-218` → only on overflow, 20×26, 2 px margin, ghost, a 14 px chevron in the text colour, disabled at the end reached. Each click scrolls 75 % of the width (`tab-strip-scroll-controls.ts:3`). | `tabs.css:8-10` → the same size, rules and step, but a muted 12 px chevron (M28-T10). | **Kept** (B). |
| 23 | Selected tab while scrolled | `main.css:1645-1667` → the selected slot is `position: sticky` and docks at the strip's edge, on an opaque backing, while the strip is scrolled. | `features/tabs/SessionTabs.tsx:104-109` → scrolled into view when selected; the wheel can scroll it away. | **Not done** (C). |
| 24 | Strip surface | `main.css:1798-1801` and `components/tab-group/panel/TabGroupHeaderStrip.tsx:86` → the strip is the top of the pane card. It sits on the pane surface (`--background`) with a 1 px bottom border. The title bar is drawn only on other pages (`app-shell/AppWorkspaceShell.tsx:225-226`). | `app/titlebar.css:10` → the title bar on `--chrome`. | **Not done** (D). The pill mixes (rows 1, 3, 7) are taken over `--chrome`, so the contrast steps match the reference's. |
| 25 | Strip height | `TabGroupHeaderStrip.tsx:86,106` → a 36 px row (`--app-header-height`), 26 px pills centred. | `app/layout.css:4` → a 36 px title bar, 26 px pills centred. | Same. |
| 26 | Back and forward | `app-shell/chrome/TitlebarLeftControls.tsx:218-242` → 12 px arrows in the sidebar's header. The strip starts at the card's edge plus 6 px. | `app/TitleBar.tsx:30` → chevrons that lead the title bar; the strip starts 12 px after them. | **Not done** (D). |
| 27 | "+" | `tab-bar-surface.tsx:227-241` → 26×26, a 14 px plus, `rounded-md`, muted turning `--foreground` on hover, the pill hover fill. | `app/TitleBar.tsx:33`, `ui/primitives.css:73,83` → 28×28 ghost, a 16 px plus in the text colour. | **Not done** (D). |
| 28 | "…" | None beside "+": the pane's actions live in the pane. | `features/bar/CommandsMenu.tsx` → the commands menu (S-SH-1, M22-T01m). | Kept: it is our commands menu. |
| 29 | **File tab icon** | `strip/TabLeadingIcon.tsx:125,165-172` → a file-type icon, 12 px, `--foreground` when selected, muted otherwise (also on hover). | `features/tabs/FileTab.tsx:49` → a generic file glyph, 14 px, in the tab's text colour. | **Changed:** 12 px, muted unless selected. The file-type icons are **not done** (E). |
| 30 | Diff tab icon | `editor-tabs/editor-file-tab-mode-icon.ts:22-23` → `GitCompareArrows`, 12 px. | `FileTab.tsx:49` → our `diff` glyph, 14 px. | **Changed:** 12 px. The glyph stays ours (our icon set). |
| 31 | Diff status letter | `editor-tabs/EditorFileTab.tsx:312-318` → 10 px semibold, `leading-none tracking-wide`, in the status colour, 4 px after the name. The name takes the status colour too (`:287-288`). | `FileTab.tsx:23-30`, `features/changes/changes.css:117` → 12/16 600 in a 16 px slot; the name keeps the tab's colour. | **Changed:** 10 px 600 with tracking, in a 10 px slot, so the letter coming in still never widens the tab (M28-T10). The name colour is **not done** (F). |
| 32 | Drag look | `components/tab-group/drag/TabDragPreview.tsx:9` → the dragged tab is a floating preview: the popover surface, the floating border and shadow. The other tabs stay put, and a 2 px insertion bar marks the drop point (`drop-indicator.ts:4-12`, `SortableTab.tsx:111`). | `tabs.css:43-45` → the lifted tab on `--tab-on` with `--tab-shadow`; the other tabs slide out of its way. | **Changed:** the lifted tab takes `--popover`, `--menu-border` and `--shadow-floating`. The insertion bar is **not done** (G). |
| 33 | Hover tooltip | `components/tab-bar/strip/TabHoverCard.tsx:36` → a hover card (icon, title, program), shown only when the title is cut. | `SessionTab.tsx:65-67` → a tooltip "title · agent", always. | **Not done** (H). |
| 34 | Unfocused window | `main.css` has no window-focus rule for tabs. | None. | Same. |
| 35 | Unfocused split group | `main.css:208-216,482-490` → the selected pill of an unfocused group is dimmed. | One strip, no split groups. | Does not apply. |
| 36 | Open, close, move | Tabs appear and leave at once. In a drag the other tabs stay anchored (`SortableTab.tsx:111`). | No motion on open or close; the other tabs slide 150 ms in a drag (`tabs.css:43`). | Kept (G). |
| 37 | Light and dark | `main.css:463,478,480` (light) and `:638,645,647` (dark) → mix 14 % / 20 %, hover 5 % / 6 %, divider sidebar border / white 16 %. | One `--tab-on` and `--tab-shadow` per theme. | **Changed:** mapped per theme (rows 1, 3, 7). |
| 38 | Window drag | `drop-indicator.ts:14` → the pills are no-drag, so the gaps above and below them drag the window. | `app/TitleBar.tsx:28` → a deep drag region that skips buttons. | Same. |
| 39 | Tab colour dot, progress ring | `SortableTab.tsx:277-283` (a user colour per tab); `AgentStateDot.tsx` progress ring. | None. | Does not apply: our tab model has neither. |

## Left different, and why

- **(A) Scroll thumb.** The reference's thumb is mostly the overflow cue for strips under 260 px, where its chevrons
  hide. Ours always shows the chevrons on overflow, which covers it. A draggable thumb is new interaction code beyond
  this look task. It is a follow-up if wanted.
- **(B) Scroll chevrons stay 12 px and muted.** In the reference, back and forward sit over the sidebar, away from the
  strip. Ours stand right before it. M28-T10 made the strip's chevrons quieter so they do not pass for back and forward.
  That reason holds until (D) moves the history pair.
- **(C) Docking the selected tab.** Our drag (`features/tabs/reorder.ts:143`) measures the tabs when the pointer goes
  down. A docked tab would report its stuck place, not its place in the row, and a drag that starts on it would jump.
  Docking needs a change to the drag model, so it waits with (G).
- **(D) The title bar itself.** The strip's surface (the pane surface plus a bottom line), back and forward over the
  sidebar, and "+" as a 26 px pill right after the strip are all shell changes. "+" and the tab model have their own
  comparison and later tasks (M28-T12 and after). They touch `app/TitleBar.tsx`, `app/titlebar.css`, the sidebar
  header and S-SH-1 ("28 px action buttons"). They are outside this task's files and are proposed for the wave 2 shell and
  sidebar work. This is the largest difference left: the reference's strip reads as the top of the page, ours as part of
  the window frame.
- **(E) File-type icons.** We have no per-file-type icon set, and adding one is the wave 2 "Icons" item.
- **(F) The diff name in its status colour.** On the new selected fill, our status inks for 12 px text fall under 4.5:1 in
  light. For example `--status-warning-text` on `#cdcdd0` is about 3.9:1. The reference uses darker "tab decoration" inks
  for this. That needs new tokens per status and is a follow-up.
- **(G) Drag model.** The reference keeps the other tabs still and moves a 2 px insertion bar. Ours moves them out of the
  way (S-SH-7, `features/tabs/reorder.ts`). Changing that rewrites the drag and its tests, beyond a look task. Only the
  lifted tab's look changes here.
- **(H) Hover card.** The reference's card is a new component (icon, title, program, shown only when the title is cut).
  Our tooltip carries the agent's name,, which our accessible name also says. It stays.
- **A pinned file tab** has no 16 px slot. The reference's editor tab keeps an empty one. Ours would be clickable as ×
  through the shared click handler, so it is left out; the difference is 16 px.
