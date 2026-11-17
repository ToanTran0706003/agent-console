# UI / UX audit — agent-console

Audit date 17/11/2026. Branch `main` @ `3de57d5` (re-check: `git log -1 --format=%h`). Companion: `DESIGN_SYSTEM.md` (the fix).
Reference: Orca v1.4.259 (stablyai/orca, renderer sources read via `gh api`). Rule ids are from the ui-ux-pro-max checklist.

## 1. Method and limits

| Item | Detail |
|---|---|
| What was run | `ui` Vite dev server on port 5291 in FakeApi/seed mode (browser demo, no Tauri). Playwright-core + Edge (same Chromium engine as WebView2), light and dark, 1440x900 plus one 960x600 shot. Dev server and scratch scripts live outside the repo. |
| Screenshots | 25 PNG in `docs/design/audit/before-*.png` (index in section 7). Each was opened and looked at. |
| Keyboard | 40-stop Tab sweep: every stop showed a visible focus indicator (no dead stops). Indicator style is inconsistent, see P1-03. |
| Measurements | Contrast = WCAG 2.x relative luminance computed from the token values in `ui/src/styles/tokens.css` (alpha colours composited over the stated background). Counts = `grep` over `ui/src/**/*.css` and `*.tsx` (re-run the same greps to refresh). |
| Not covered | Toasts (`ui/flash.css`), `LedgerReviewDialog`, `DeleteSessionDialog`, the project "..." menu (capture timed out), hover/pressed frames, real Tauri window chrome. `AccountsSection`, `features/accounts/*`, `features/statusbar/*`, `features/onboarding/*` are being rewritten on `feat/orca-accounts`: only observations, no per-file fixes. |
| Desktop target sizes | The 44x44 rule is a touch rule. For a mouse+keyboard desktop app this audit applies: 24x24 CSS px absolute minimum hit area (WCAG 2.2 SC 2.5.8), 28-32 px for toolbar/icon buttons, 36 px for form controls, 8 px between adjacent small targets (`touch-spacing`). |

Keep (measured good): 88 `aria-label`s, a global `:focus-visible` rule (`base.css:39`), a reduced-motion block (`base.css:60`), `S-GL-6` test that bans outline removal without a replacement ring, text contrast of body copy (section 5).

## 2. Headline numbers (measured 17/11/2026)

| Metric | Value | Command |
|---|---|---|
| Distinct `font-size` values | 15 (10, 10.5, 11, 11.5, 12, 12.5, 13, 13.5, 14, 14.5, 15, 16, 18, 20, 24) | `grep -rhoE "font-size: *[0-9.]+px" --include=*.css ui/src \| sort \| uniq -c` |
| Distinct `border-radius` values | 18 (2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 13, 14, 15, 19, 20, 22 px, 50%, 999px) | same pattern with `border-radius` |
| Distinct interactive control heights | 10 (20, 24, 26, 28, 30, 32, 34, 36, 38, 42 px) | Tab-sweep `getBoundingClientRect` |
| `transition` declarations | 3 (two chevron rotations, one reduced-motion override); 0 `:active` rules | `grep -rn "transition\|:active" --include=*.css ui/src` |
| Different focus treatments | 5 (see P1-03) | section P1-03 |
| `z-index` values | 2, 20, 30, 40, 60, 80 (no scale) | `grep -rhn z-index --include=*.css ui/src` |
| Box-shadow recipes | 8 | `grep -rhoE "box-shadow: *[^;]+"` |
| Raw `#hex` / `rgba()` outside tokens | 24 / 17 | `grep -rnE "#[0-9a-fA-F]{3,8}\b"` |
| Native `<select>` / native checkbox | 16 / 5 | `grep -rn "<select\|type=\"checkbox\"" --include=*.tsx` |
| `title=` used as tooltip | 70 | `grep -rn "title=" --include=*.tsx` |

## 3. P0 — fix first (broken, WCAG failure, or defines the whole product's look)

| ID | Screen | What is wrong | Rule / reference | Root cause (file:line) | Fix |
|---|---|---|---|---|---|
| P0-01 | Chat header (`before-chat-light.png`, `before-chat-dark.png`) | The state text ("Chờ bạn", "Đang làm") is drawn as a grey pill with pointer cursor and hover fill, so it looks like a button but does nothing. | `cursor-pointer` (inverse), consistency | `ChatHeader.tsx:49` puts `className="cchip …"` on a `<span>`. `.cchip` is defined twice: status text at `chat.css:56-77` and the composer button chip at `toolbar.css:9-31` (26 px, `border-radius:13px`, `background:var(--bg2)`, `cursor:pointer`, hover fill). Both apply to the span. | Rename the header class to `.ch-state` (`ChatHeader.tsx:49`, `chat.css:56-77`). Keep composer `.cchip` (test `ChatView.test.tsx:140` uses `closest(".cchip")`). Stand-alone hotfix H1. |
| P0-02 | Chat (`before-chat-light.png`, `before-question-light.png`) | No reading column. User bubbles pin to the far right edge (x=1422), agent text to the left (x=290): 1130 px of eye travel at 1440 wide. Permission/question cards are a third width (580 px, left). The composer spans the full pane. | `line-length-control` (60-75 ch), `container-width`, `visual-hierarchy`. Orca: `--chat-content-max-width: 46rem` (`main.css:246`). | `chat.css:168-175` (`.tr-list` full width), `chat.css:190` (`.tr-row.mine {justify-content:flex-end}`), `chat.css:193-198` (`.stack {max-width:min(620px,78%)}`), `permission.css:2-4` (`width:min(580px,92%)`), `composer.css:126-131`. | P4: one centred column `max-width: var(--chat-max)` (46rem = 736 px) for list, cards and composer. |
| P0-03 | Chat (`before-chat-light.png`) | Agent output (markdown, tables, code) sits inside a grey 20 px-radius messenger bubble with 6 px "tail" corners: bubble > code block > inline code = three nested boxes; table inside a bubble. Reads as a consumer chat app, not a developer tool. | `visual-hierarchy`, `whitespace-balance`; Orca renders assistant output unboxed and gives only the user message a faint filled surface (`--chat-user-mix: 4%`, border mix 7%). | `chat.css:206-232` (`.bub`: `background:var(--bub)`, `border-radius:20px`, `font-size:15px`, tail radii), `chat.css:322-339` (`.code pre` radius 12 inside bubble). | P4: assistant text with no bubble, 14 px/22 px; user message = `--muted` block with hairline border, radius 10. |
| P0-04 | Everywhere | No scales: 15 font sizes, 18 radii, 10 control heights, 8 shadows, 6 z-indexes. Each feature restyles its own buttons/inputs (about 20 ad-hoc pill buttons, 8 different heights). Looks "unfinished" because nothing lines up. | `font-scale`, `spacing-scale`, `z-index-management`, `motion-consistency`. Orca: Tailwind scale + 5 button sizes (xs 24, sm 32, default 36, lg 40, icon variants) in `button.tsx`. | Every `*.css`; counts in section 2. | P1 tokens + P2 primitives. |
| P0-05 | Everywhere (`before-settings-accounts-light.png`, `before-changes-light.png`, `before-onboarding-light.png`) | No button hierarchy. Primary CTA, secondary, ghost and destructive are all 999 px pills of similar weight; the same blue pill is used for send, Commit, Done. Disabled "Commit" (white on blue at 45% = 1.99:1) reads like a hover state. | `visual-hierarchy`, `loading-buttons`; Orca `button.tsx` variants default / outline / ghost / secondary / destructive. | `settings.css:11-13` (all page buttons `border-radius:999px`), `changes.css:297-320`, `chat.css:118-140` (`.ch-details`), `details.css:18-40`, `permission.css:66-95`, `composer.css:167-177`. | P2 `.btn` variants; each package swaps its ad-hoc buttons. |
| P0-06 | Window at the declared minimum 960x600 (`before-minsize-light.png`) | With Details open the chat column is 348 px: title truncates to "UAT-…", header content overflows by 77 px, bubbles are 240 px wide, composer chips wrap to two rows. | `horizontal-scroll`, `breakpoint-consistency`, `truncation-strategy`. | `tauri.conf.json:20-21` (`minWidth 960`, `minHeight 600`); `layout.css:3-16` (272 px + 340 px fixed); `chat.css:12-20` (`.ch` no wrap, no min-width strategy). | P3/P5: below 1100 px wide Details becomes an overlay instead of a grid column; below 1000 px the sidebar auto-collapses to the 60 px rail. Spec `S-SH-2` says 272/340, so the rule is additive (DESIGN_SYSTEM section 10). |
| P0-07 | Light + dark | Text contrast failures: sidebar count badge white on `#ff3b30` = 3.55:1 (12 px bold, `sidebar.css:68-80`, `tokens.css:30`); dark selected session/nav text `#4c8dff` on 18% blue over `#1c1c1e` = 4.11:1 (`cards.css:60-64`, `sidebar.css:54-58`); placeholders have no rule and fall back to the UA colour `#757575`: 4.13:1 on the light composer (`#f2f2f7`), 3.69:1 on dark inputs, 4.19:1 on the dark composer. | `color-contrast`, `color-accessible-pairs`, `color-dark-mode` | `tokens.css:30` (`--badge`), `tokens.css:50` (dark `--blue-soft`), no `::placeholder` rule anywhere (`grep -rn placeholder --include=*.css` = 0). | P1 tokens (new pairs in DESIGN_SYSTEM section 3). |

## 4. P1 — fix next

| ID | Screen | What is wrong | Rule / reference | Root cause | Fix |
|---|---|---|---|---|---|
| P1-01 | Sidebar (`before-empty-light.png`, `before-chat-light.png`) | Chrome before content: Split view (42 px) + "Máy chủ" label + one host row + "Thêm máy chủ" row + the Workspaces header take about 230 px (y=42 to y=270) before the first project. Every session shows its branch slug as a second 11 px mono line, so list rows are 46-48 px and mostly repeat the title. The scroll area clips the last row behind a hairline with no fade ("Terminal trống" cut at y=765). | `content-priority`, `visual-hierarchy` | `sidebar.css:30-45` (`.nv` 42 px/14 px 500), `HostsSection.tsx:20-48`, `Sidebar.tsx:154`, `cards.css:42-110` (`.ns.wc`). | P3: rows 28-32 px; host section collapses into the Workspaces header when one host is enabled; slug only on hover/selected or when it differs from the title. |
| P1-02 | Sidebar, tabs, lists | Hover/selected are too faint or too loud and differ per component. Hover `#e9e9eb` on white = 1.21:1; Details tab selected `--bg2` `#f2f2f7` on white = 1.1:1 so the active tab "Tệp" is barely visible (`before-files-light.png`); sidebar selected = blue tint + blue text (`before-chat-light.png`). | `state-transition`, `press-feedback`, `color-not-only` | `details.css:33-39`, `cards.css:57-64`, `sidebar.css:51-58`. | DESIGN_SYSTEM section 6 state table (one hover token `--accent`, one selected treatment). |
| P1-03 | Every focusable element | Five focus treatments: global 2 px outline offset 2 (`base.css:39`), rows with offset -2 (`cards.css:65-68`, `statusbar.css`), composer/chips `outline:none` + 2 px blue box-shadow (`composer.css:147-150`, `toolbar.css:27-30`), menu items inset shadow (`menu.css:39-42`), and 7 text fields that rely on `border-color: var(--blue)` plus a 3 px halo of `--blue-soft` (`changes.css:285-289`, `create.css:58-63,132-141`, `details.css:190-194`, `addProject.css:139-143`, `cards.css:233-237`, `question.css:85-88`, `permission.css:56-59`). The halo `#e8efff` on white is 1.15:1, so field focus is a 1 px colour change. | `focus-states` (2-4 px visible ring) | as listed. | P2: one ring recipe (`border-color: var(--ring)` + 3 px `--ring-halo`), global outline kept for non-primitive elements. |
| P1-04 | Settings, dialogs (`before-settings-general-light.png`) | 16 native `<select>` draw OS chrome (arrow, Windows radius) next to 12 px-radius inputs and 999 px buttons; 5 native checkboxes for booleans. Select widths vary (78 px to 574 px) because each is shrink-to-content. | consistency; Orca `select.tsx` (h-9, `border-input`, chevron icon), `switch.tsx` | `settings.css:7` (select gets input styles but no `appearance:none`), `NotificationsSection.tsx:20-21`, `ProjectsSection.tsx:56`, `CreateWorktreeDialog.tsx:490`, `DeleteSessionDialog.tsx:56`. | P2 `.select` (native element, `appearance:none`, chevron mask) and `.switch`. Keep native `<select>`: tests use `user.selectOptions` (`AgentModes.test.tsx`, `SettingsPage.test.tsx`, `AccountsSection.test.tsx`). |
| P1-05 | Icon-only buttons everywhere (`before-collapsed-light.png`) | 70 native `title=` tooltips: ~1 s delay, unstyled, never shown on keyboard focus or on disabled buttons. The 60 px collapsed rail has icons only. | `aria-labels` (present), `hover-vs-tap`, `keyboard-nav`; Orca `tooltip.tsx` (`bg-foreground text-background`, z-90). | `grep -rn "title=" --include=*.tsx` (70). | P2 `Tooltip` (no dependency, CSS + portal). Keep `aria-label`. |
| P1-06 | Settings (`before-settings-general-light.png`, `before-settings-general-dark.png`) | 24 px page title, 190 px nav, then one 920 px card (`border-radius:20px`, 24 px padding) per section; labels in a 32% column, controls of random width; sub-groups invisible; 420 px pill search. Dark: pure-black canvas + `#1c1c1e` card = 1.23:1, card edge 1.5:1. | Orca `SettingsGroup/SettingsRow/SettingsSection` (max-w 784 px, group card `rounded-xl border bg-card/50 shadow-xs`, 15 px headings, 12.5 px descriptions). | `settings.css:1-18`. | P6. |
| P1-07 | Details pane (`before-details-light.png`) | A Messenger "contact card" (64 px avatar, centred name, state) repeats what the chat header says and costs 130 px. Worktree path breaks mid-token (`C:\code\project-` / `a\.worktrees\mobile\to` / `i-uu-truy-van`). Note textarea shows the native resize grip; two pill buttons at the bottom. | `truncation-strategy` (ellipsis + full text on hover/copy), `visual-hierarchy` | `details.css:91,137,217` (`overflow-wrap:anywhere`); avatar block `DetailsPane.tsx:133-140` + `.dt-av` 56 px at `details.css:75-83`. | P5: remove the card, middle-ellipsis paths with copy button, key/value rows 24 px. |
| P1-08 | Changes tab (`before-changes-light.png`) | Commit box permanently docks at the bottom with ~100 px of dead space above it; message field is mono 13 px; both actions look disabled-pale; section heads ("Đã stage") 12 px grey with count chips; refresh icon unlabeled; row actions appear only on hover so touch/keyboard users do not see them. | `visual-hierarchy`, `aria-labels` | `changes.css:264-320`, `changes.css:363`. | P5. |
| P1-09 | Composer (`before-chat-light.png`, `before-question-light.png`) | Not one control: attach icon floats outside, send/stop circle outside, 15 px pill field in the middle, Model/Effort/ctx chips as a third row, and a 12 px hint line with a dot above. Focus ring wraps only the textarea pill. | Orca composer = one bordered surface (`--chat-composer-*` tokens). | `composer.css:126-190`, `toolbar.css:1-45`. | P4. |
| P1-10 | Title bar (`before-chat-light.png`) | 42 px bar carries logo+name, a 520 px search pill, a VI/EN switch, theme toggle and 3 window buttons. Language is a set-once preference occupying primary chrome (it also exists in Settings > Chung). | `content-priority` | `titlebar.css:82-111`, `TitleBar.tsx`; pinned by test `S-SH-1` (`spec.test.tsx:73-82`). | P3, needs spec amendment `S-SH-1` (move VI/EN into Settings and the palette). |
| P1-11 | Split view (`before-splitview-light.png`) | 8 cards min 150 px tall with up to 80% blank, disabled-looking pill reply fields, four filter pills with dots, header 14 px. Terminal cards show a hint inside a faux input. | `whitespace-balance` | `grid.css:91-` (`.gridv`), `grid.css:254-269` (`.gp-reply`). | P4. |
| P1-12 | Status bar (`before-statusbar-popover-light.png`) | Chips are 20 px tall inside a 24 px bar (below the 24 px target, adjacent so no spacing exception). Usage popover anchors at x=8 and covers the sidebar, no arrow, weak shadow. Text 11.5 px. | `touch-target-size` (desktop 24 px), `touch-spacing` | `statusbar.css:23-35` (`.sbi {height:20px}`), popover in `StatusBar.tsx`. | P8, after `feat/orca-accounts` merges. |
| P1-13 | Menus (`before-sessionmenu-light.png`) | Icon meaning is wrong: paperclip = "Sao chép đường dẫn", document = "Mở trong VS Code", pause bars = "Cho ngủ". Rows 32 px / 13.5 px / radius 9 inside a 14 px-radius surface with a heavy 16/48 shadow. Opens on top of the row it belongs to. | consistency; Orca `menu-item.ts` (26 px rows, 13 px, 15 px icons at 1.5 stroke), `menu-surface.ts` | `SessionMenu.tsx:89-90,103` (icons `file`, `clip`, `pause`), `menu.css:1-50`. | P7 + icon rule (DESIGN_SYSTEM section 9). |
| P1-14 | Colour discipline | Saturated blue `#1f5eff` carries six jobs: user bubble, send button, selected row, link, count chip, focus ring. Status colours (orange, red, green, amber) then compete with it. Project monograms are loud brand tiles (30 px, orange/blue/green) and are the strongest colour in the sidebar. | `visual-hierarchy`, `color-semantic` | `tokens.css`, `sidebar.css` (`.mono`, `--pc`). | P1: neutral chrome, colour only for state (decision D1). |
| P1-15 | State changes | Everything snaps: 3 transitions in 29 CSS files, no `:active`. | `state-transition`, `press-feedback`, `duration-timing`, `motion-consistency` | whole `ui/src`. | P1 motion tokens + P2. |

## 5. P2 — polish

| ID | Where | What is wrong | Rule | Root cause | Fix |
|---|---|---|---|---|---|
| P2-01 | Global | Body font `Segoe UI Variable Text` 14 px / 1.4 only; falls back to other faces off Windows. 12 px Vietnamese text with 1.4 line-height lets stacked diacritics touch the line above (sidebar meta). | `line-height`, `font-scale` | `base.css:27-28`. | P1: Geist (Vietnamese verified, see DESIGN_SYSTEM section 4), body 14/20, small 12/16 minimum, 13/18 for dense list titles. |
| P2-02 | Empty states (`before-empty-light.png`) | One grey 14 px line in a blank 1170 px pane, no action. "Không có thay đổi" is plain text. | `whitespace-balance`, `escape-routes` | `layout.css:28-33` (`.main-empty`). | P4/P5 empty-state pattern with one primary action. |
| P2-03 | Shadows | 8 recipes (`0 1px 2px .06`, `0 2px 10px .25`, `0 24px 64px -16px .35`, `0 16px 48px .18` x3, `0 1px 3px .14`, `0 1px 2px .04`, `0 -1px 0`). | `motion-consistency` (token sets) | `modal.css:15`, `menu.css`, `palette.css`, `titlebar.css`. | Three shadow tokens. |
| P2-04 | z-index | Modal 30 (`modal.css:4`), palette 40 (`palette.css:4`), menu 60 (`menu.css:3`), flash 80 (`flash.css:5`), composer popup 20 (`composer.css:196`), chat sticky 2 (`chat.css:504`). A menu opened from a dialog sits above its own dialog but the palette sits below menus. | `z-index-management` | `grep -rhn z-index`. | Scale 10 / 50 / 60 / 70 / 90 / 100. |
| P2-05 | Raw colours | 24 raw hex (`#fff` x10, `#e81123` close button, `#174be0` send hover) and 17 `rgba()` outside tokens. | `color-semantic` | `layout.css:80`, `titlebar.css:37,151`, `composer.css:171`, `changes.css:252,259,321`, ... | Replace with tokens in the owning package. |
| P2-06 | Icons | about 45 hand-copied lucide paths in `Icon.tsx`, sizes locked to 12/14/16/20, one stroke width; no 15 px menu size. | consistency | `ui/Icon.tsx:53`. | DESIGN_SYSTEM section 9. |
| P2-07 | Kbd/pills | `Ctrl K` (mono, in title bar), `Ctrl+N` (sans pill, in palette), `A`/`D` (tiny tiles on permission buttons). | consistency | `titlebar.css`, `palette.css`, `permission.css`. | One `.kbd` primitive. |
| P2-08 | Palette (`before-palette-light.png`) | Each row ends with a grey kind tag ("Dự án", "Thao tác", "Cần quyền") plus a state tag; 43 px rows; group labels 12 px. Fine functionally, noisy visually. | `visual-hierarchy` | `palette.css:34` (`.palette-badge`). | P7: 32 px rows, kind tag only in search results that mix kinds. |
| P2-09 | Scrollbar / selection | 8 px thumb without hover state; `::selection` raw rgba. | `color-semantic` | `base.css:44-58`. | Tokens. |
| P2-10 | Dev mode | No favicon: console 404 in browser demo. | n/a | `ui/index.html`. | Add `<link rel="icon">`. |
| P2-11 | Branch chips | Branch name appears as mono text in four places at once (header chip, sidebar slug, Details row, Changes head). | `visual-hierarchy` | `ChatHeader.tsx`, `cards.css`, `DetailsPane.tsx`, `changes.css:39`. | One style `.mono-chip`, show once per view. |

## 6. Contrast measurements (WCAG 2.x, computed 17/11/2026)

Body text needs 4.5:1, large text (>=18 px, or >=14 px bold) and UI/icons need 3:1.

### Light (current tokens)

| Pair | Ratio | Verdict |
|---|---|---|
| `--text #111113` on `--surface #ffffff` | 18.86 | pass |
| `--sub #636366` on `#ffffff` | 5.99 | pass |
| `--sub` on `--bg2 #f2f2f7` (composer, chips) | 5.37 | pass |
| `--sub` on `--bg3 #e9e9eb` (hover, bubble) | 4.94 | pass |
| `--text` on `--bub #e9e9eb` | 15.56 | pass |
| `--faint #6e6e73` on `--bg3 #e9e9eb` | 4.18 | FAIL (hovered row meta) |
| `--faint` on `--blue-soft #e8efff` | 4.40 | FAIL (selected row meta, 11 px) |
| `--acc #1650f0` on `#ffffff` / on `--blue-soft` | 6.10 / 5.30 | pass |
| white on `--blue #1f5eff` (user bubble, primary) | 5.12 | pass |
| white on `--badge #ff3b30` (session count) | 3.55 | FAIL (12 px bold) |
| white on `--ok #1a7f37` (Allow) / `--bad #c42b1c` (danger) | 5.08 / 5.66 | pass |
| `--warn #8a5a00` on `--warn-soft #fff5dd` | 5.46 | pass |
| UA placeholder `#757575` on `--bg2 #f2f2f7` / on white | 4.13 / 4.61 | FAIL / pass |
| `--line #e5e5ea` / `--line-strong #d1d1d6` on white (borders) | 1.26 / 1.52 | decorative edges only; inputs rely on them, see DESIGN_SYSTEM `--control-border` |
| focus halo `--blue-soft` on white | 1.15 | invisible (P1-03) |
| terminal `#d8dee9` on `#0f1720` | 13.36 | pass |

### Dark (current tokens)

| Pair | Ratio | Verdict |
|---|---|---|
| `--text #f2f2f7` on `--surface #1c1c1e` | 15.25 | pass |
| `--sub #aeaeb2` on `#1c1c1e` / on `--bg3 #2c2c2e` / on `--bg2 #0e0e10` | 7.69 / 6.30 / 8.72 | pass |
| `--acc #4c8dff` on `#1c1c1e` | 5.32 | pass |
| `--acc` on `--blue-soft` over `#1c1c1e` (selected row) | 4.11 | FAIL |
| `--text` on `--bub #2c2c2e` | 12.49 | pass |
| white on `--ok #3fb950` (Allow button, dark) | 2.54 | FAIL if white text is used; code uses `--surface` text (5.96) so verify |
| `--faint #98989d` on `#1c1c1e` | 5.93 | pass |
| UA placeholder `#757575` on `#1c1c1e` / on `#0e0e10` | 3.69 / 4.19 | FAIL |
| sidebar `#0e0e10` vs main `#1c1c1e` (region separation) | 1.13 | too weak, only a hairline separates them |
| settings card `#1c1c1e` vs canvas `#000` / card border `#2c2c2e` vs `#000` | 1.23 / 1.51 | weak |
| `--line #2c2c2e` / `--line-strong #3a3a3c` on `#1c1c1e` | 1.22 / 1.50 | decorative only |

Proposed pairs (all >= the listed thresholds) are in `DESIGN_SYSTEM.md` section 3.

## 7. Screenshot index (`docs/design/audit/`, 1440x900 unless noted)

| File | Shows |
|---|---|
| `before-empty-light.png` | No session open: sidebar with 3 collapsed projects, blank main pane (P1-01, P2-02) |
| `before-chat-light.png`, `before-chat-dark.png` | Chat, header, bubbles, composer (P0-01..03, P1-09) |
| `before-chat-run-light.png` | Chat while the agent works (stop button, queue hint) |
| `before-question-light.png` | Agent question card + focused composer (P0-02, P1-09) |
| `before-permission-light.png` | Permission card (P0-02, P0-05) |
| `before-terminal-light.png` | Terminal session + Changes tab |
| `before-details-light.png` | Details tab (P1-07) |
| `before-changes-light.png`, `before-changes-dark.png` | Changes tab (P1-08, P0-05) |
| `before-files-light.png` | Files tab, selected tab barely visible (P1-02) |
| `before-diff-light.png` | Diff viewer in main pane |
| `before-statusbar-popover-light.png` | Usage popover from the status bar (P1-12) |
| `before-palette-light.png` | Ctrl K palette (P2-08) |
| `before-create-light.png`, `before-create-dark.png` | Create worktree dialog |
| `before-addproject-light.png` | Add project dialog (modal radius 22) |
| `before-onboarding-light.png` | First-run account setup (being rewritten) |
| `before-sessionmenu-light.png` | Session context menu (P1-13) |
| `before-settings-general-light.png`, `before-settings-general-dark.png` | Settings > Chung (P1-04, P1-06, P0-07) |
| `before-settings-accounts-light.png` | Settings > Tài khoản (being rewritten) |
| `before-splitview-light.png` | Split view (P1-11) |
| `before-collapsed-light.png` | 60 px collapsed rail, Files tab with README preview (P1-05) |
| `before-minsize-light.png` | 960x600, Details open (P0-06) |

The other Settings sections (Agent, Thông báo, Git, Dự án, Máy chủ, Phím tắt, Giới thiệu) use the same `.settings-*` classes and share findings P0-05, P1-04, P1-06; they were captured during the audit but are not kept in the repo to stay within the 25-image budget.
