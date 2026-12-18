# Design system — Termplex (the Mac look)

## Look v2 (18/12/2026, M39)

The next interface uses the scoped dark tokens in `ui/src/next/tokens.css`.

| Role | Value |
|---|---|
| Frame, base, pane, pop | `#0e0e14`, `#0a0a0f`, `#14141c`, `#17171f` |
| Ink, soft, mute, faint | `#ecebf2`, `#b3b1c0`, `#a09db0`, `#918ea2` |
| Rule, strong rule | white at 7%, 11% |
| Running, attention, done, error | `#7ba8ff`, `#e8b45a`, `#5fd39a`, `#f07a7a` |
| Added, removed, modified | `#81b88b`, `#e07a6a`, `#e2c08d` |
| Claude, Codex | `#e07a4f`, `#b4a4f5` |

One colour, one meaning. Blue marks running sessions and the active pane's thin focus glow. Amber means waiting for the user, green means done, and red means error. Diff colours describe file changes. Agent colours identify their agents, including the respective active pane glow. Selection uses white at 7% and a white ring at 11%.

Text contrast is at least 4.5:1 on frame, pane, pop and their composited selections. Status graphics reach at least 3:1 on frame and pane. Mute and faint are lighter than the original mockup to meet this requirement. The existing light theme keeps its surface and selection aliases.

Use Geist with Segoe UI Variable Text and Segoe UI fallbacks, and preserve the user override. The local Geist bundle (Vietnamese, latin and latin-ext subsets) is a follow-up; until then, use installed Geist or the fallbacks. Use JetBrains Mono with Cascadia Mono and Consolas fallbacks for terminal text, branches, paths, commands and code. Radii are 8 px for controls, 11 px for cards, 13 px for panes and 16 px for windows. Motion uses 150 and 200 ms with `cubic-bezier(.22,1,.36,1)`; reduced motion sets durations to zero and stops the running-dot pulse.

## Mac values (02/12/2026, S-VI-3, S-VI-19)

These values and the current type rules in DESIGN.md supersede the historical sections below. T29 changes foundation only; terminal rows below belong to T32.

Values come from demo 3, `.stage.mac.dark` / `.light` with the `.t3` text colours. When a token is not listed here,
its current value stays. The same applies to the state colours, `--primary`, `--link`, `--ring`, `--selection-mark`,
the `--need-*` tokens, the diff tokens, the shadows of menus and dialogs, `--overlay` and the window-close tokens.

| Token | Dark | Light |
|---|---|---|
| `--background` (the sheet) | `#1d1e21` | `#ffffff` |
| `--chrome`, `--sidebar` | `#2a2b2f` | `#e8e8eb` |
| `--card` | `#242528` | `#f7f7f8` |
| `--popover`, `--dialog-surface` | `#2a2b2f` | `#ffffff` |
| `--code-surface` | `#26272b` | `#f5f5f7` |
| `--foreground` (and the `*-foreground` that follow it) | `#dcdcdf` | `#242427` |
| `--muted-foreground` | `#a1a3a9` | `#55575e` |
| `--meta-foreground` | `#9597a0` | `#66686f` |
| `--border` (and the borders that follow it) | `#303236` | `#e4e4e7` |
| `--panel-line` (new) | `#36383d` | `#d6d6db` |
| `--input` | `#3d3f45` | `#cfd0d6` |
| `--fill` (new); `--secondary`, `--muted`, `--accent`, `--hover-fill` take its value | `#36383d` | `#dcdce1` |
| `--sidebar-accent` (row hover) | `rgb(255 255 255 / 0.06)` | `rgb(0 0 0 / 0.05)` |
| `--field` (new; search and filter) | `#35373c` | `#dcdce0` |
| `--field-raised` (new; inputs, text areas) | `#26272b` | `#f4f4f6` |
| `--selection-fill` (new) | `#324e59` | `#c9d7de` |
| `--tab-on` (new; M28-T11: `--foreground` 19 % / 14 % over `--chrome`, the reference app's selected tab) | `#4c4c50` | `#cdcdd0` |
| `--tab-divider` (M28-T11; the line between two unselected tabs) | `rgb(255 255 255 / 0.16)` | `rgb(0 0 0 / 0.1)` |
| `--tab-shadow` (new) | `0 1px 2px rgb(0 0 0 / 0.35)` | `0 1px 2px rgb(0 0 0 / 0.1), 0 0 0 1px #d6d6db` |
| `--segment-on` (new) | `#4a4c52` | `#ffffff` |
| `--chat-user-bg` | `#2e3034` | `#f0f0f2` |
| `--composer-bg` (new) | `#26272b` | `#ffffff` |
| `--composer-shadow` (new) | `0 10px 28px rgb(0 0 0 / 0.35)` | `0 8px 24px rgb(0 0 0 / 0.08), 0 1px 2px rgb(0 0 0 / 0.06)` |
| `--kbd-bg` / `--kbd-border` | `#35373c` / `#45474d` | `#f0f0f2` / `#cfd0d6` |
| `--terminal-bg` / `--terminal-fg` (T32) | `#111113` / `#d9d9d9` | `#ffffff` / `#1d1d1f` |
| `--terminal-selection` (T32) | `rgb(76 201 240 / 0.25)` | `rgb(8 108 143 / 0.18)` |

These two are the same in both themes: `--radius-bubble: 18px` and `--font-data: var(--font-sans)`.

**Floating surfaces (M28-T02, 08/12/2026).** Menus, popovers, dialogs, toasts and tooltips take the reference app's edges,
depth and motion. In dark the edges are see-through, so they stand out from the surface's own fill (measured on
`--popover`). Radii: menu 12 (`--radius-menu`), dialog and toast 10 (`--radius-lg`).

| Token | Dark | Light |
|---|---|---|
| `--menu-border` (menu, popover, palette, menu separator) | `rgb(255 255 255 / 0.08)`, 1.28:1 | `#e4e4e7` |
| `--dialog-border` (dialog, toast) | `rgb(255 255 255 / 0.13)`, 1.51:1 | `#e4e4e7` |
| `--shadow-menu` | `0 12px 32px rgb(0 0 0 / 0.45)` + highlight | unchanged |
| `--shadow-dialog` | `0 24px 72px rgb(0 0 0 / 0.55)` + highlight | unchanged |
| `--shadow-toast` (new) | `0 16px 40px -8px rgb(0 0 0 / 0.5), 0 3px 8px rgb(0 0 0 / 0.3)` + highlight | `0 12px 32px -8px rgb(0 0 0 / 0.16), 0 2px 6px rgb(0 0 0 / 0.08)` |
| `--focus-fill-menu` (menu row highlight) | `rgb(255 255 255 / 0.14)` | `rgb(0 0 0 / 0.08)` |

The highlight is a 1 px top line, `inset 0 1px 0 rgb(255 255 255 / 0.06)`, in dark only.


**T29 measured contrast NOTE (02/12/2026).** The table above preserves Appendix G. These ink/edge exceptions use the first passing uniform 8-bit RGB step toward white (dark) or black (light), clamping at 0/255; one smaller step fails. All text floors stay 4.5:1 and mark/edge floors 3:1. The checks include the twelve opaque surfaces and default wallpaper plates at both extreme pixels. Backgrounds and terminal tokens stay as planned.

| Theme | Token | Planned | Verified | Minimum ratio |
|---|---|---|---|---|
| dark | `--meta-foreground` | `#9597a0` | `#a1a3ac` | 4.528099:1 |
| dark | `--destructive-text` | `#f45b5b` | `#ff7a7a` | 4.510117:1 |
| dark | `--agent-sleeping` | `#6c727d` | `#7e848f` | 3.028275:1 |
| dark | `--control-border` | `#737373` | `#818181` | 3.011621:1 |
| light | `--meta-foreground` | `#66686f` | `#5f6168` | 4.524754:1 |
| light | `--agent-question-text` | `#be3f0b` | `#b33400` | 4.509371:1 |
| light | `--status-warning-text` | `#9a5d06` | `#8f5200` | 4.553589:1 |
| light | `--link` | `#086c8f` | `#05698c` | 4.512238:1 |
| light | `--agent-question` | `#e7570b` | `#dc4c00` | 3.026973:1 |
| light | `--agent-sleeping` | `#7b828e` | `#767d89` | 3.034097:1 |
| light | `--status-success` | `#14713a` | `#137039` | 4.514006:1 |
| light | `--agent-working` | `#9a5d06` | `#975a03` | 4.543667:1 |
| light | `--control-border` | `#838383` | `#7d7d7d` | 3.012336:1 |

**Project inks (CEO 02/12/2026).** Stored project colours remain unchanged. `projectInk` maps their display swatch to a semantic ink token; the monogram keeps its 60% ink / 40% foreground mix. Each theme passes AA for letters, 3:1 for swatches, state-hue separation ≥30°, saturation ≤46% and pairwise OKLab distance ≥0.1.

| Token | Dark | Light |
|---|---|---|
| `--project-sage` | `#98a282` | `#747f5c` |
| `--project-slate` | `#7d808e` | `#5a5d6c` |
| `--project-blue` | `#959dc8` | `#7179a6` |
| `--project-indigo` | `#846fc5` | `#6249a4` |
| `--project-orchid` | `#cf86d1` | `#ab5daf` |
| `--project-mauve` | `#b06895` | `#8e4273` |

## Historical decisions and implementation record

> **27/11/2026:** identity B "Terminal" (approved 26/11/2026) replaces the reference-modelled values below wherever they
> differ. The values come from Appendix A of `docs/plans/M20-new-look.md` and the images in `identity/`, not from the reference app;
> the rules are in [DESIGN.md](DESIGN.md). D1 and D3 are superseded, D2 gains a mono font, and §4's rule for section
> labels changed.

Status: proposal, 17/11/2026. Supersedes the Messenger-class direction in `DESIGN.md` (16/11/2026); P1 must mark that file superseded. Evidence for every change: `UI_AUDIT.md` (finding ids P0-xx / P1-xx / P2-xx).
Source of truth for values: the reference app's renderer (`src/renderer/src/assets/main.css`, `components/ui/{button,badge,input,tabs,select,switch,card,dialog,tooltip,menu-item,menu-surface}.tsx`, `sonner.tsx`, `lib/…`). Where a value deviates from the reference app for a measured reason, it is marked **[dev]** with the reason.

## 0. Decisions needed (defaults are what the packages implement)

> **User decisions (18/11/2026):** D1 = neutral monochrome (as proposed). D2 = Geist (as proposed). **D3 = KEEP the Messenger layout**: user messages stay right-aligned bubbles, agent messages left; still fix what the audit found — cap the reading width (one centred column, max ~46rem, so the two sides are not 1130px apart), remove the nested boxes (agent text is NOT inside a grey bubble; only code blocks are boxed), consistent spacing. D4 = move the VI/EN switch to Settings › Chung and Ctrl K (amend `S-SH-1`). D5 not approved (no resizable panes). D6 as proposed.

| ID | Decision | Default | Switch cost |
|---|---|---|---|
| D1 | Accent | **Superseded 26/11/2026 (identity B): the accent is cyan** (`--primary`, `--link`, `--selection-mark`, `--ring`), only for the primary action, links, the selection and focus (S-VI-1). Was: neutral monochrome primary (the reference app): near-black in light, near-white in dark; colour only for state. | Change 4 values to go back to blue: light `--primary:#1f5eff` / `--primary-foreground:#ffffff` (5.12:1), dark `--primary:#4c8dff` / `--primary-foreground:#0a0a0a` (6.19:1), plus `--link`. |
| D2 | Font | Geist variable, bundled (SIL OFL), 69,560 bytes, Vietnamese verified. **Plus JetBrains Mono** (user 26/11/2026): variable woff2, latin, latin-ext and vietnamese subsets, SIL OFL, bundled the same way, for every mono text (S-VI-3). | Delete the `@font-face`; the fallback stack keeps `Segoe UI Variable`. |
| D3 | Chat alignment | **Superseded 26/11/2026 (B3):** the user's prompt is a full-width block marked "›", not a right-aligned bubble; agent text stays full width. Was: **Decided (user): Messenger kept** — one centred 46 rem column, assistant text unboxed on the left, user message a neutral filled bubble on the RIGHT (max 85% of the column). | n/a (implemented in P4) |
| D4 | VI/EN switch in the title bar | Move to Settings > Chung and the palette (needs spec `S-SH-1` amendment, test `spec.test.tsx:73-82`). | Skip; keep it, quieter (ghost xs). |
| D5 | Resizable sidebar/details | Not in the packages (spec `S-SH-2` fixes 272 / 340 px). Handle spec in section 7.14 if approved. | n/a |
| D6 | Density | M20-T25 (01/12, approved D5/D6/D7): ordinary form fields 32 px (`--h-field`), compact fields 28 px; buttons unchanged (default 36 px, toolbar 32 px, inline chips 24 px). | One CSS variable block (section 6). |

## 0.1 Consistency contract (binding for EVERY package; written by the CEO from ui-ux-pro-max after user review 18/11/2026)

The user's verdict on the shipped UI: "values that don't match the competitor, not uniform, not professional; things stick out here and sink in there; changing a value resizes the field/box; UI added wherever someone felt like it". These rules exist to make that impossible. A package that breaks one is not done.

| # | Rule | ui-ux-pro-max | How it is checked |
|---|---|---|---|
| C1 | **No value-driven layout shift.** A control whose text changes (model, effort, mode, context %, counts, branch, timers) has a stable box: fixed `width`, or `min-width` = its longest option, label `overflow:hidden; text-overflow:ellipsis; white-space:nowrap` + full value in Tooltip/aria-label. Numbers use `font-variant-numeric: tabular-nums`. Switching a value must not move any neighbour. | `layout-shift-avoid`, `content-jumping`, `number-tabular`, `truncation-strategy` | test: render the control with the shortest and longest value, `getBoundingClientRect().width` equal; screenshot pair |
| C2 | **One shape per role.** Every chip in one row has the same height, radius, padding, font (12/16 500), icon size (12–14) and gap (4). A state (danger, active, warning) changes ONLY colour (text + icon, optionally a 1 px border or the token's soft fill) — never size, padding, radius or weight. | `consistency`, `state-clarity`, `elevation-consistent` | computed-style probe on each chip in a row: identical height/radius/padding/font |
| C3 | **Only scale values.** Font sizes, line-heights, radii, control heights (24/28/32/36), spacing (multiples of 4; 2 and 6 allowed inside chips), shadows, z-index and colours come from §2/§4/§5/§6 tokens. No raw hex/rgb outside `tokens.css`. | `spacing-scale`, `font-scale`, `color-semantic`, `z-index-management` | `ui/src/styles/scale.test.ts` (below) |
| C4 | **One container, one edge.** Things that belong together sit inside one container and share its padding edges: the composer is ONE bordered box holding attach, textarea, toolbar chips, context meter and send; nothing floats outside it. Left edges of stacked items align to the same x (±0 px); vertical centres of items in a row align. | `visual-hierarchy`, `whitespace-balance`, `alignment` | probe: left edges equal, row items share the same centre y |
| C5 | **One label grammar.** A chip shows its VALUE, prefixed by the control's icon, not "Label: value" (the reference app). The full "Model: Claude Sonnet 4.5" lives in tooltip + aria-label. App-owned words are translated in the current locale (vi: "Mặc định", en: "Default"); CLI-owned names (model display names) are shown as the CLI gives them, but decorations like "(recommended)" go into the menu as a badge, never into the chip. Never mix languages in one row. | `consistency`, `aria-labels` | i18n test: no chip text contains ":"; no English app word in vi locale for the toolbar |
| C6 | **No placeholder glyphs as data.** Unknown values are not shown as "—"/"--"/"?" in a control. Hide the control until data exists, or show the control's name in muted text ("Context"). | `empty-states`, `loading-states` | test: meter with no data renders no "—" |
| C7 | **One component per pattern.** Every dropdown chip uses the same trigger primitive (P2 `.btn-ghost.btn-xs` + chevron) and the same Menu component (current value checked, optional description line, danger items last and separated). No per-feature re-implementation of a chip, menu, tooltip, badge or dialog. | `consistency`, `system-controls` | review: grep for new `*.css` rules that restyle `.btn`/`.menu` |
| C8 | **Dangerous = colour + icon + text, same shape.** Bypass/destructive states use `--destructive-text` text and `--destructive` icon (and at most the soft destructive fill), same box as the neutral chip. | `color-not-only`, `destructive-emphasis` | probe C2 |
| C9 | **States on every interactive element:** hover fill `--hover-fill`, pressed, `:focus-visible` ring (`--ring` + 2 px halo on ordinary fields, 3 px on other primitives), disabled (.5, no pointer events), selected. 150–200 ms colour transitions only; nothing animates size. | `focus-states`, `state-transition`, `transform-performance` | a11y test + Tab sweep screenshot |
| C10 | **Every package ships before/after screenshots** of its screens in light and dark at 1440×900 and 960×600 (`docs/design/audit/after-*.png`), and the CEO compares them with the matching image in `docs/design/identity/` before merge. | pre-delivery checklist | CEO review |

> C10 NOTE (03/12/2026, CEO): From M20 on, after-images live outside the public repo in `agent-console-files\screenshots\<dd-mm>\<milestone>\` because the pictures are large; the review files name them.

### Enforcement: `ui/src/styles/scale.test.ts`
P1 creates it; each later package adds the CSS files it migrated to its `MIGRATED` list (so unmigrated files do not fail yet; P9 replaces the list with "all files"). For every declaration in a migrated file it fails when: `font-size`/`line-height` not in the §4 scale; `border-radius` not in {0, 4, 6, 8, 10, 12, 14, 9999px, 50%} or a `--radius-*` var; `height`/`min-height` of a control-like selector not in {24, 28, 32, 36}px or a var; any `#hex`/`rgb(`/`hsl(` literal; `z-index` not a `--z-*` var; margin/padding/gap px values not multiples of 2 (and not > 4 unless multiple of 4). Allowed exceptions are listed inline in the test with a reason.

### Composer toolbar (applies C1–C8; owner P4)
Inside the single composer container (radius 14, padding 12): row 1 textarea; row 2 (h32) = left: attach `btn-icon-sm` ghost; then chips `[mode] [model] [effort]` as `btn-ghost btn-xs` (h24, radius 6, padding 0 8, gap 4, 12/16 500, icon 14 + chevron 12), each as wide as its LONGEST option (hidden `::after { content: attr(data-longest) }` sizer, `ChipLabel` in `AgentControls.tsx`), capped at mode 200 / model 256 / effort 140 with ellipsis + tooltip beyond (amended in P4: fixed 132/168/104 truncated the default value; model 256 in M28); right: context meter (h24, tabular-nums, fixed 64, hidden until first reading, tooltip with tokens/cost), then send `btn-icon-sm` filled `--primary` (32). Bypass mode: same chip, `--destructive` text+icon (+ soft fill), never larger. Model chip value = what runs: the model's version name ("Opus 5.5"), then ` · ` and the translated effort ("Thấp"/"Low"…, left out while unknown; "Ultracode" when on), then ` · Nhanh`/`Fast` when on. In its menu, the effort row is [label, 12/500, a column as wide as its longest label] [slider, flex 1] [Fast and Ultracode toggles, `btn-outline btn-xs`, pressed = `--fill` with a `--foreground` border, never cyan].

## 1. Principles

1. Chrome is neutral; colour means state (working, needs you, failed, done) and nothing else.
2. Content first: a 736 px reading column, unboxed assistant output, hairline borders, no large shadows on in-flow surfaces.
3. One scale for everything: 3 font weights, 10 font sizes (10, 11, 12, 12.5, 13, 14, 15, 16, 18, 20), 7 radii (4, 6, 8, 10, 12, 14, full), 5 control heights (24, 28, 32, 36, 40), 5 shadows, 6 z-indexes, 5 motion durations.
4. Every state is designed: default, hover, active, focus-visible, disabled, selected, invalid, loading (section 6).
5. Dense but not tiny: nothing interactive under 24 px; text never under 11 px; body 14/20.
6. Keep what already works: `aria-label`s, global focus rule, reduced-motion block, native `<select>` (tests depend on it).

## 2. Tokens

All colour tokens exist for both themes. `html[data-theme]` is `light` or `dark` (the app resolves "system" itself).

### 2.1 Colour — light

```css
:root,
[data-theme="light"] {
  color-scheme: light;
  /* surfaces */
  --background: #ffffff;          /* main pane (chat, files, settings page) */
  --foreground: #0a0a0a;
  --card: #ffffff;                /* details pane, settings group, dialog base */
  --card-foreground: #0a0a0a;
  --popover: #ffffff;             /* menus, popovers, palette */
  --popover-foreground: #0a0a0a;
  --sidebar: #f5f5f5;             /* title bar, sidebar, status bar (the shell) */
  --sidebar-foreground: #0a0a0a;
  --sidebar-accent: #eaeaea;      /* selected row in the shell */
  --sidebar-accent-foreground: #171717;
  --sidebar-border: #e5e5e5;
  /* actions */
  --primary: #171717;
  --primary-foreground: #fafafa;
  --secondary: #f5f5f5;
  --secondary-foreground: #171717;
  --muted: #f5f5f5;               /* fields, code blocks, table heads */
  --muted-foreground: #696969;    /* secondary text */
  --accent: #f5f5f5;              /* ghost hover, menu hover */
  --accent-foreground: #171717;
  --hover-fill: #f5f5f5;          /* row hover on --background / --card (shell rows use --sidebar-accent) */
  --active-fill: rgb(0 0 0 / 0.08);          /* pressed / menu focus (the reference app's black/8) */
  /* lines and rings */
  --border: #e5e5e5;
  --input: #e5e5e5;
  --control-border: #838383;      /* M20-T02: checkbox, switch-off, radio edge; at least 3.23:1 on the new light surfaces */
  --ring: #808080;                /* [dev] the reference app's grey is below 3:1; this is 3.95:1 on white, 3.28:1 on a selected shell row (UI_AUDIT_3) */
  --ring-halo: color-mix(in srgb, var(--ring) 50%, transparent);
  --split-divider: #868690;       /* from the reference app; 3.6:1 on white */
  /* state */
  --destructive: #e40014;
  --destructive-foreground: #ffffff;
  --destructive-text: #c10007;    /* [dev] error text: --destructive is 4.05-4.47:1 on hovered, selected and tinted rows; this is 5.34:1 or more */
  --status-success: #147638;
  --status-warning: #ca8a04;
  --status-warning-text: color-mix(in srgb, var(--status-warning) 70%, var(--foreground)); /* 5.75:1 */
  --agent-working: #a16207;       /* [dev] the reference app's yellow-500 is below 3:1 on white; 4.92:1 */
  --agent-question: #d9510b;      /* [dev] dot / icon: the reference app's orange is below 3:1 on a selected shell row; this is 3.40:1 (4.09:1 on white) */
  --agent-question-text: #c2410c; /* text, 5.18:1 */
  --unread: #3b82f6;
  --link: #0969da;                /* 5.19:1 */
  /* chat */
  --chat-user-bg: color-mix(in srgb, var(--foreground) 4%, var(--background));
  --chat-user-border: color-mix(in srgb, var(--foreground) 7%, transparent);
  --chat-composer-border: color-mix(in srgb, var(--foreground) 11%, transparent);
  --diff-add-bg: color-mix(in srgb, var(--status-success) 12%, transparent);
  --diff-del-bg: color-mix(in srgb, var(--destructive) 10%, transparent);
  --terminal-bg: #0f1720;
  --terminal-fg: #d8dee9;
  /* overlays and elevation */
  --overlay: rgb(0 0 0 / 0.55);
  --dialog-surface: color-mix(in srgb, var(--background) 96%, transparent);
  --shadow-xs: 0 1px 2px rgb(0 0 0 / 0.05);
  --shadow-sm: 0 1px 3px rgb(0 0 0 / 0.1), 0 1px 2px -1px rgb(0 0 0 / 0.1);
  --shadow-menu: 0 1px 2px rgb(0 0 0 / 0.04), 0 8px 24px rgb(0 0 0 / 0.08);
  --shadow-floating: 0 10px 24px rgb(0 0 0 / 0.18);
  --shadow-dialog: 0 20px 60px rgb(0 0 0 / 0.28);
  --menu-border: rgb(0 0 0 / 0.07);
  --dialog-border: rgb(0 0 0 / 0.14);
  --focus-fill-menu: rgb(0 0 0 / 0.08);
}
```

### 2.2 Colour — dark

```css
[data-theme="dark"] {
  color-scheme: dark;
  --background: #0a0a0a;
  --foreground: #f0f0f0;
  --card: #171717;
  --card-foreground: #f0f0f0;
  --popover: #171717;
  --popover-foreground: #f0f0f0;
  --sidebar: #2a2a2a;             /* the reference app's "lifted worktree sidebar": 1.38:1 vs --background */
  --sidebar-foreground: #f0f0f0;
  --sidebar-accent: #353535;
  --sidebar-accent-foreground: #f0f0f0;
  --sidebar-border: rgb(255 255 255 / 0.07);
  --primary: #e5e5e5;
  --primary-foreground: #171717;
  --secondary: #262626;
  --secondary-foreground: #f0f0f0;
  --muted: #262626;
  --muted-foreground: #acacac;
  --accent: #404040;
  --accent-foreground: #f0f0f0;
  --hover-fill: color-mix(in srgb, #404040 50%, transparent);   /* the reference app's ghost: dark:hover:bg-accent/50 */
  --active-fill: rgb(255 255 255 / 0.14);                    /* the reference app's white/14 */
  --border: rgb(255 255 255 / 0.07);
  --input: rgb(255 255 255 / 0.15);
  --control-border: #737373;      /* M20-T02: at least 3.56:1 on the new dark surfaces; separate from decorative --input */
  --ring: #949494;                /* [dev] #737373 was 2.19:1 on --accent and 2.59:1 on --sidebar-accent; this is 3.42:1 and 4.04:1 */
  --ring-halo: color-mix(in srgb, var(--ring) 50%, transparent);
  --split-divider: #71717a;
  --destructive: #ff6568;
  --destructive-foreground: #450a0a;
  --destructive-text: #ffa2a2;    /* [dev] error text: --destructive is 3.61:1 on --accent; this is 5.40:1 */
  --status-success: #86efac;
  --status-warning: #eab308;
  --status-warning-text: #eab308;
  --agent-working: #eab308;       /* 9.35:1 on card */
  --agent-question: #f97316;
  --agent-question-text: #fdba74; /* 10.63:1 on card */
  --unread: #60a5fa;
  --link: #6cb6ff;                /* [dev] #4493f8 was 3.34:1 on a selected row (--accent); this is 4.83:1 there, 8.34:1 on card */
  --chat-user-bg: color-mix(in srgb, var(--foreground) 4%, var(--background));
  --chat-user-border: color-mix(in srgb, var(--foreground) 7%, transparent);
  --chat-composer-border: color-mix(in srgb, var(--foreground) 11%, transparent);
  --diff-add-bg: color-mix(in srgb, var(--status-success) 12%, transparent);
  --diff-del-bg: color-mix(in srgb, var(--destructive) 14%, transparent);
  --terminal-bg: #0a0e14;
  --terminal-fg: #d4dae3;
  --overlay: rgb(0 0 0 / 0.55);
  --dialog-surface: rgb(23 23 23 / 0.96);
  --shadow-xs: 0 1px 2px rgb(0 0 0 / 0.4);
  --shadow-sm: 0 1px 3px rgb(0 0 0 / 0.5), 0 1px 2px -1px rgb(0 0 0 / 0.5);
  --shadow-menu: 0 12px 32px rgb(0 0 0 / 0.45);
  --shadow-floating: 0 10px 24px rgb(0 0 0 / 0.5);
  --shadow-dialog: 0 24px 72px rgb(0 0 0 / 0.55);
  --menu-border: rgb(255 255 255 / 0.09);
  --dialog-border: rgb(255 255 255 / 0.14);
  --focus-fill-menu: rgb(255 255 255 / 0.14);
}
```

### 2.3 Non-colour tokens (both themes)

```css
:root {
  /* font */
  --font-sans: "Geist", "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif;
  --font-mono: "Cascadia Mono", "Cascadia Code", ui-monospace, "SF Mono", Menlo, Consolas, monospace;
  /* radius (the reference app: --radius .625rem and calc multipliers) */
  --radius: 10px;
  --radius-sm: 6px;   /* 0.6 x */
  --radius-md: 8px;   /* 0.8 x: buttons, inputs, rows, menu items, tabs */
  --radius-lg: 10px;  /* dialog, user message, option tile */
  --radius-xl: 14px;  /* composer, permission card; settings groups use --radius-md */
  --radius-menu: 12px;/* reference-app menu-surface */
  --radius-full: 9999px;
  /* spacing, 4 px base */
  --space-0: 0; --space-1: 4px; --space-1h: 6px; --space-2: 8px; --space-2h: 10px; --space-3: 12px;
  --space-4: 16px; --space-5: 20px; --space-6: 24px; --space-8: 32px; --space-10: 40px;
  /* control heights */
  --h-xs: 24px; --h-sm: 32px; --h-md: 36px; --h-field: 32px; --h-lg: 40px; --h-field-compact: 28px;
  /* layout */
  --chat-max: 46rem;          /* 736 px, the reference app's chat content max width */
  --settings-max: 49rem;      /* 784 px */
  --z-sticky: 10; --z-dialog: 50; --z-popover: 60; --z-menu: 70; --z-tooltip: 90; --z-toast: 100;
  /* motion */
  --dur-fast: 120ms;   /* hover colour, icon fade */
  --dur-base: 150ms;   /* default state transition (Tailwind default) */
  --dur-enter: 200ms;  /* dialog, popover, menu enter (reference-app duration-200) */
  --dur-exit: 140ms;   /* about 70% of enter */
  --dur-slow: 300ms;   /* panel slide, never longer */
  --ease-standard: cubic-bezier(0.4, 0, 0.2, 1);
  --ease-out: cubic-bezier(0.2, 0, 0, 1);
  --ease-in: cubic-bezier(0.4, 0, 1, 1);
}
```

### 2.4 Compatibility layer (P1 adds it, P9 deletes it)

So that P3-P7 can migrate file by file, P1 keeps every old token name alive. Neutral and status names re-point to the new tokens; the blue family stays as is until its users migrate (white `#fff` text is hard-coded on `--blue` in 6 places, so blue cannot become neutral globally in P1 without making dark-mode send buttons unreadable).

| Old token | New value (P1) | Notes |
|---|---|---|
| `--canvas` | `var(--background)` | |
| `--surface` | `var(--card)` | menus/dialogs keep working |
| `--shell` | `var(--sidebar)` | |
| `--bg2` | `var(--muted)` | |
| `--bg3` | `var(--sidebar-accent)` | hover fill and agent bubble; `--secondary` is too close to `--sidebar` to show a hover |
| `--hover` | `var(--sidebar-accent)` | visible on both white and `--sidebar`; the new row token is `--hover-fill` |
| `--line` | `var(--border)` | |
| `--line-strong` | `var(--input)` | borders get paler; inputs get `--control-border` in P2 |
| `--text` | `var(--foreground)` | |
| `--sub`, `--faint` | `var(--muted-foreground)` | `--faint` merged: measured 4.18-4.54:1, below spec on grey |
| `--ok`, `--ok-soft` | `var(--status-success)`, `color-mix(in srgb, var(--status-success) 10%, transparent)` | `--status-success-bg` is gone (M20-T19: its last user was the dev tag of the database list) |
| `--warn`, `--warn-soft` | `var(--status-warning-text)`, `color-mix(in srgb, var(--status-warning) 12%, transparent)` | |
| `--bad`, `--bad-soft` | `var(--destructive)`, `color-mix(in srgb, var(--destructive) 10%, transparent)` | |
| `--org`, `--org-soft` | `var(--agent-question-text)`, `color-mix(in srgb, var(--agent-question) 12%, transparent)` | |
| `--term`, `--termtext` | `var(--terminal-bg)`, `var(--terminal-fg)` | |
| `--shadow` | `var(--shadow-xs)` | |
| `--r` | `var(--radius-xl)` | |
| `--mono` | `var(--font-mono)` | |
| `--blue`, `--blue-soft`, `--acc`, `--acc-hover`, `--on-acc`, `--bub`, `--badge`, `--branch` | unchanged | removed by the package that owns each user; P9 deletes the rest |

### 2.5 Wallpaper mode

Wallpaper mode is opt-in through `html[data-bg="on"]`. One fixed, decorative `.app-bg` layer sits behind the app; shell, canvas and Details surfaces use the plates below. Cleared wrappers sit inside a plate; cards, inputs, code, diffs, data, dialogs, menus and the terminal (DOM or WebGL) retain their existing fills. `features/background/surfaces.ts` records the inventory and its test rejects unclassified canvas, sidebar or card backgrounds.

| Token | Light alpha | Dark alpha | Base colour |
|---|---|---|---|
| `--bg-alpha-canvas` | 97% | 80% | `--background` |
| `--bg-alpha-shell` | 97% | 92% | `--sidebar` |
| `--bg-alpha-card` | 97% | 84% | `--card` |

These alphas are plain percentages in each theme block. The shared tokens below are declared once in `:root`:

| Token | Value |
|---|---|
| `--bg-panel-less` | `0%` |
| `--bg-panel-canvas` | `color-mix(in srgb, var(--background) calc(var(--bg-alpha-canvas) - var(--bg-panel-less)), transparent)` |
| `--bg-panel-shell` | `color-mix(in srgb, var(--sidebar) calc(var(--bg-alpha-shell) - var(--bg-panel-less)), transparent)` |
| `--bg-panel-card` | `color-mix(in srgb, var(--card) calc(var(--bg-alpha-card) - var(--bg-panel-less)), transparent)` |
| `--bg-blur-radius` | `8px` |

A separate Settings control may subtract 0–30 percentage points. The AA proof covers the DEFAULT only: reducing plate opacity gives up the arbitrary-image guarantee. Blur affects only the picture and extends its bounds by the blur radius to cover the viewport edges. Forced colours and reduced transparency hide the picture; reduced motion removes its opacity transition. With wallpaper off, no plate or cleared-wrapper override applies.

## 3. Contrast of the proposed pairs (WCAG 2.x, computed 17/11/2026)

Thresholds: text 4.5, UI/icon/ring 3. "dec." = decorative edge, not required.

| Pair | Light | Dark |
|---|---|---|
| `--foreground` on `--background` | 19.80 | 17.37 |
| `--foreground` on `--card` | 19.80 | 15.73 |
| `--foreground` on `--sidebar` | 18.16 | 12.60 |
| `--muted-foreground` on `--background` | 5.49 | 8.72 |
| `--muted-foreground` on `--card` / `--muted` | 5.49 / 5.04 | 7.90 / 6.67 |
| `--muted-foreground` on `--sidebar` | 5.04 | 6.32 |
| `--muted-foreground` on `--sidebar-accent` (selected row) | 4.56 | 5.4 |
| `--primary-foreground` on `--primary` | 17.18 | 14.23 |
| `--destructive-text` (error text) on `--card` / `--sidebar-accent` / its 14 % tint | 6.42 / 5.34 / 4.99 | 9.34 / 6.39 / 7.72 |
| `--destructive` (dot, icon) on `--card` / `--sidebar-accent` | 4.87 / 4.05 | 6.24 / 4.27 |
| `--destructive-foreground` on `--destructive` | 4.87 | 5.62 |
| `--status-success` on `--card` / `--sidebar` | 5.71 / 5.24 | 12.77 / 10.22 |
| `--status-warning-text` on `--card` | 5.75 | 9.35 |
| `--agent-working` on `--card` / `--sidebar` | 4.92 / 4.52 | 9.35 / 7.48 |
| `--agent-question` (dot) on `--card` / `--sidebar-accent` | 4.09 / 3.40 | 6.40 / 4.38 |
| `--agent-question-text` on `--card` | 5.18 | 10.63 |
| `--link` on `--card` / `--accent` (the R of a renamed file on a selected row) | 5.19 / 4.76 | 8.34 / 4.83 |
| `--unread` (dot) on `--card` | 3.68 | n/a |
| `--ring` on `--background` / `--card` | 3.95 / 3.95 | 6.53 / 5.91 |
| `--ring` on `--sidebar-accent` / `--accent` (selected or hovered row) | 3.28 / 3.62 | 4.04 / 3.42 |
| `--control-border` on `--background` / `--sidebar` (M20-T02 palette) | 3.79 / 3.54 | 3.98 / 4.07 |
| `--border` / `--input` on `--card` | 1.26 / 1.26 dec. | 1.20 / 1.57 dec. |
| Region separation `--sidebar` vs `--background` | 1.09 + 1 px border | 1.38 + 1 px border |
| Selected/hover row fill (`--sidebar-accent` vs `--sidebar`) | 1.10 | 1.17 |

Every pair a token is drawn on, selected, hovered and tinted rows included, is computed from `tokens.css` by `ui/src/a11y.test.tsx` (S-GL-9, UI_AUDIT_3); a token below its minimum fails the build.

Known limits, accepted: `--border` and `--input` are decorative (reference-app values); an input is identified by its label and fill, not by its 1.26:1 edge, so text inputs/selects keep `--input`, while controls whose only visible shape is an edge (checkbox, switch off-state, radio) use `--control-border` (3:1). Because the shell fills differ by only 1.10-1.17:1 (reference-app values), **[dev]** selected shell rows add a 2 px inset leading bar in `--foreground` and weight 600, plus `aria-current`; hover is the fill alone.

### Wallpaper worst case (default plates)

`background.contrast.test.ts` reads base colours and plain theme alphas with `themeTokens()` and uses the shared colour helpers from `test/colour.ts` to composite each default plate over both black and white pixels at Fade 0, including translucent hover fills over that same plate. A structural companion checks the shared root formulae and zero transparency default. It checks the applicable text pairs at 4.5:1 and marks at 3:1, and verifies that their luminance stays on the opposite side of the whole possible backdrop interval. Opaque selected rows, fields, tints and action fills retain their existing contrast pairs.

| Plate | Light minimum text / marks | Dark minimum text / marks |
|---|---|---|
| Canvas | 4.61 / 3.70 | 4.75 / 3.55 |
| Card | 4.61 / 3.70 | 4.71 / 3.52 |
| Shell | 4.72 / 3.39 | 4.75 / 3.55 |

These are the Appendix A worst-case rows, rounded to two decimals; the test against current tokens is authoritative. Increasing Fade moves pixels toward the window colour. Text directly on the picture is outside this guarantee; the surface inventory must keep text inside a plate. Any nonzero `--bg-panel-less` also falls outside the default AA guarantee.

## 4. Typography

**Font**: Geist variable, `wght` axis 100-900 (we use 400/500/600), file `Geist-Variable.woff2` (the one the reference app ships), 69,560 bytes, SIL Open Font License 1.1 (ship `OFL.txt` beside it). Coverage checked with fontTools on that file: all of U+1EA0-1EF9 and U+0102/0103/0110/0111/0128/0129/0168/0169/01A0/01A1/01AF/01B0 are present (Vietnamese complete); only `U+20AB` (dong sign) is missing and falls back to Segoe UI in the stack. Place in `ui/src/assets/fonts/`, load with a local `@font-face { font-family: "Geist"; src: url("…woff2") format("woff2"); font-weight: 100 900; font-display: swap; }`. A font file is not an npm dependency; do not add the `geist` package.

Body defaults: `font-family: var(--font-sans); font-size: 14px; line-height: 20px; letter-spacing: 0.01em (the reference app); -webkit-font-smoothing: antialiased;`. Mono: `--font-mono`, same sizes minus 1 px optically.

| Role | Size / line-height | Weight | Use |
|---|---|---|---|
| Page title | 20 / 28 | 600 | Settings page, empty-state title uses Section |
| Dialog title | 18 / 28 (15 / 21 in unified dialogs = the reference app `unified`) | 600 | |
| Section heading | 15 / 21 (the reference app `settings-heading`) | 600 | settings group, panel heads |
| Body | 14 / 20 | 400 | inputs, buttons, settings labels (500), chat prose uses 14 / 22 |
| Dense row | 13 / 16-18 | 400-500 | menu items (13/16 the reference app), sidebar rows, tabs in dialogs |
| Detail | 12.5 / 17 (the reference app `settings-detail`, 1.35) | 400 | description under a setting |
| Small | 12 / 16 | 400-500 | badges, meta, table head, chips |
| Caption | 11 / 16 (the reference app `2xs`) | 500 | status bar, kbd, counts, timestamps |
| Micro | 10 / 14 (the reference app `3xs`) | 500 | host/context badge only |
| Code (chat) | 12 / 18 | 400 | blocks; inline code 12.5 |
| Mono UI | 12 / 16 | 400 | branch chips, paths, diff |

Rules: weights 400/500/600 only (no 700). Numbers that change (counts, usage %, timers) use `font-variant-numeric: tabular-nums`. Never go under 11 px. Section labels (`.section-label`) are mono 11px/16px uppercase, letter-spacing .08em, with 2px of room above for Vietnamese marks (S-GL-11, identity B; this replaces the 18/11 sentence-case rule). Headings in chat markdown: h1 16/24, h2 15/22, h3 14/20, all 600.

## 5. Radius, spacing, elevation, layering

| Element | Radius | Padding | Shadow |
|---|---|---|---|
| Button, input, select, tab trigger, row, menu item, kbd | 8 (`--radius-md`); xs buttons and kbd 6/4 | see section 7 | input none, outline button `--shadow-xs` |
| Badge, count chip, status dot, switch | full | 8 x 2 | none |
| Host/context badge | 4 | 6 | none |
| User message, option tile, dialog | 10 (`--radius-lg`) | 12 x 8 / 8 12 / 24 | dialog `--shadow-dialog` |
| Menu, popover, palette | 12 (`--radius-menu`) | 6 (menu), 12 (popover) | `--shadow-menu` |
| Settings group | 8 (`--radius-md`) | 20 x 0 rows | none |
| Composer, permission/question card, toast | 14 (`--radius-xl`), toast 10 | 12, 16, 12 | toast `--shadow-toast` |
| Code block, table | 8 | 12 | none |

Spacing is the 4 px scale (section 2.3). Defaults: gap between icon and label 6-8; row gap in lists 2; section gap 24; settings row vertical padding 14; dialog padding 24, internal gap 16 (confirm and form dialogs 20 and 12); chat paragraph gap 12.

Z-index scale (replaces 2/20/30/40/60/80): sticky 10, dialog + palette 50, popover 60, menu 70, tooltip 90, toast 100.

Scrollbar: 8 px, track transparent, thumb `color-mix(in srgb, var(--foreground) 22%, transparent)`, hover 38%, radius 8, `background-clip: padding-box` with a 2 px transparent border. Selection: `color-mix(in srgb, var(--link) 25%, transparent)`.

## 6. Controls and states

Control heights (the reference app `button.tsx`, `input.tsx`, `tabs.tsx`, `select.tsx`):

| Size | Height | Horizontal padding | Text | Icon | Use |
|---|---|---|---|---|---|
| xs | 24 | 8 (6 with icon) | 12/16 | 12 | chips, row actions, composer chips, status bar chips |
| sm | 32 | 12 (10 with icon) | 14/20 | 16 | toolbars, chat header, panel actions |
| md (default) | 36 | 16 (12 with icon) | 14/20 | 16 | dialogs, settings, forms |
| lg | 40 | 24 | 14/20 | 16 | rare (onboarding) |
| icon-xs / sm / md / lg | 24 / 32 / 36 / 40 square | 0 | n/a | 12 / 16 / 16 / 16 | icon buttons |
| Input / select trigger | 32 (compact 28, `text-xs`, `px-2`) | 12 | 14 (compact 12) | 16 chevron | |
| Tabs: list | 36 default (28 `sm`) | container padding 3 | 14 (12 `sm`) | | segmented = muted track + white thumb; `line` variant = 2 px underline |
| Checkbox / radio | 16 x 16, radius 4 / full | | | | |
| Switch | 32 x 18 track, 14 thumb (compact 28 x 16 / 12) | | | | |
| Menu item | 26 (py 5 + 16 line; compact 24) | 10 | 13/16 | 15, stroke 1.5, muted | |
| Sidebar row | 28 single line, 44 two line, project row 32 | 8 | 13/18 | 16 | |

Hit areas: nothing below 24 x 24; where a visual is smaller (status dot 8 px, caret) the button around it is at least 24 x 24; adjacent small targets keep 4-8 px between them (`touch-spacing`, desktop-adapted, see `UI_AUDIT.md` section 1).

State recipes (primitives implement these; no component invents its own):

| State | Rule |
|---|---|
| Hover | ghost: `background: var(--hover-fill)` (shell rows: `var(--sidebar-accent)`); outline: `border-color: color-mix(in srgb, var(--muted-foreground) 35%, transparent)` + `--accent` fill; primary/default: `background: color-mix(in srgb, var(--primary) 90%, transparent)`; destructive: 90%; rows: `--hover-fill`; menu items: `--focus-fill-menu` |
| Active (pressed) | `background: var(--active-fill)` for ghost/rows; primary 80%; no scale transform |
| Focus-visible | primitives: `outline: none; border-color: var(--ring); box-shadow: 0 0 0 3px var(--ring-halo)`; ordinary input/textarea/select fields use a 2px halo (compact fields stay 3px). Inside overflow-hidden rows/menus: `box-shadow: inset 0 0 0 2px var(--ring)`. Everything else: the global `:focus-visible { outline: 2px solid var(--ring); outline-offset: 2px }` stays in `base.css` (test `a11y.test.tsx:329`). Never remove the outline without one of the above (test `S-GL-6`). |
| Disabled | `opacity: .5; pointer-events: none; cursor: default`; the disabled primary stays solid (do not fade it to a pale blue that reads as hover) |
| Selected (tab, row, toggle) | row/tab-in-shell: `background: var(--sidebar-accent); color: var(--sidebar-accent-foreground); font-weight: 600; box-shadow: inset 2px 0 0 var(--foreground)`; rows on `--card`/`--background`: `--accent` fill + weight 600; settings segmented: 32px `--background` track with 2px padding, 26px `--accent` tile with a decorative `--input` border; selection is also conveyed by foreground text and `aria-checked`; line tab: 2 px `--foreground` underline; always paired with `aria-selected` / `aria-current` / `aria-pressed` |
| Invalid | `border-color: var(--destructive); box-shadow: 0 0 0 3px color-mix(in srgb, var(--destructive) 20%, transparent)` (40% in dark); message below the field in `--destructive-text`, 12/16, with an icon |
| Loading | spinner replaces the icon, width unchanged, `aria-busy="true"`, button disabled |
| Transition | `transition: color, background-color, border-color, box-shadow, opacity var(--dur-base) var(--ease-standard)` on every interactive primitive |

## 7. Components

### 7.1 Button

| Variant | Light | Dark | Use |
|---|---|---|---|
| default | `--primary` bg, `--primary-foreground` text | same tokens | one per view/dialog: Send, Commit, Create, Allow |
| outline | `--background` bg, `1px solid var(--border)`, `--shadow-xs` | `--input` at 30% bg, `--input` border | secondary: Cancel, Deny, Refresh |
| ghost | transparent | transparent | toolbar and row actions, composer chips |
| secondary | `--secondary` bg | `--secondary` | rare |
| destructive | `--destructive` bg, white text | `--destructive` 60% bg, white text | Delete, Discard (never the first/default focus) |
| link | `--link` text, underline on hover | same | inline |

Gap 8 (xs 4, sm 6). Icon-only buttons need `aria-label` and a Tooltip. Pills (`border-radius:999px`) are no longer used for buttons.

### 7.2 Badge, chip, kbd, status dot

| Part | Spec |
|---|---|
| Badge | `inline-flex`, full radius, `px 8 py 2`, 12/16 500, 1 px transparent border; variants default (primary), secondary (`--secondary`), outline (`--border`), destructive, success/warning (`--status-*-bg` + border + text) |
| Host/context badge | h16, radius 4, `px 6`, 10/14, `--accent` bg, muted text, `--border` |
| Count chip | min-width 16, h16, `px 4`, 11 tabular, full radius; "needs you" count = `--primary` bg/`--primary-foreground` (17:1), never red |
| Kbd | h20, min-w 20, `px 6`, radius 4, `--muted` bg, `--border`, 11 mono, `--muted-foreground` |
| Status dot | 8 px circle; working = `--agent-working` + spinner ring, needs you = `--agent-question`, failed = `--destructive`, done = `--status-success`, idle = 1.5 px ring in `--muted-foreground`. State always also in text/aria (`color-not-only`) |
| Branch chip | mono 12/16, `--muted` bg, radius 4, `px 6`; shown once per view |

### 7.3 Fields

Input: h32 (`--h-field`), line/padding-sized with `padding-block: calc((var(--h-field) - 22px) / 2)` to preserve Vietnamese capitals (UI_AUDIT_4), 14/20, `1 px solid var(--input)`, radius 6, `--background` fill in both themes, no shadow, placeholder `--muted-foreground`. Textarea: `min-height 64`, `py 8`. Inside a dialog an input, text area or select has no fill of its own, so it never sinks below the dialog (M28-T02). Compact: h28, input line-height 18 (UI_AUDIT_4), `px 8`, `bg --input/50`, no shadow. Select: native `<select>` (tests use `user.selectOptions`), `appearance: none`, h32, `padding-right 32`, chevron as a CSS mask in `--muted-foreground` at right 12, same border/radius as input. Label above control or in the row (14/500); helper 12.5 muted; error 12 `--destructive`. Checkbox: 16 px, radius 4, `--control-border`, checked = `--primary` fill + check. Switch: 32 x 18, off `--control-border`-tinted `--input` track, on `--primary`, thumb 14 `--background`, `role="switch"` button. Rule: checkbox = chosen now, committed later with the form (dialogs); switch = applies immediately (Settings).

### 7.4 Card / settings group / row

Group: `border: 1px solid var(--border); border-radius: var(--radius-md)` (8px), `background: var(--card); padding: 0 20px`; no shadow. Heading above the group: 15/21 600 + optional 12.5 muted description, margin-bottom 12. Row: `display:flex; justify-content:space-between; gap:16; padding:14px 0; border-bottom:1px solid var(--border)` (last none); label 14/500, description 12.5/17 muted max 480 wide; control right-aligned in a fixed 270px column at 1440 and 960; no percentage cap. Font-preview, multiline and image rows align at the top. Scale fills that column and its reset sits below when available; the inactive reset is hidden. Background Fit options wrap within the column. Agent path/arguments/environment use `--font-mono`. Page: content column `max-width: 784px`, sections gap 24. Account/list rows inside groups: `border-radius 8; border 1px; padding 10 12` (reference-app account row `rounded-md border px-3 py-2.5`).

### 7.5 Menu / popover

Menu surface (the reference app `menu-surface.ts`): `radius 12; border 1px solid var(--menu-border); background: var(--popover); padding: 6; box-shadow: var(--shadow-menu)`, `min-width 176`, z 70. Item: `flex; gap 8; padding 5px 10px; radius 8; 13/16 400`; icon 15 px stroke 1.5 in `--muted-foreground`; hover/focus `background: var(--focus-fill-menu)`, and keyboard focus has no ring (forced colours keep the outline); a highlighted row draws its description, shortcut and destructive label in `--foreground` (S-GL-9), the icons keep their colour; disabled opacity .4; destructive item: text `--destructive-text`; section label 11/16 600 muted, `px 10 pt 6 pb 2`; separator 1 px `--menu-border`, margin `6 -6` (full width); shortcut plain text 12/16 muted, `padding-left 16`, not a key cap; check mark right or left 15 px. Enter: fade + scale .98 + a 4 px slide away from the anchor, `--dur-base` `--ease-out`; exit: fade + scale .98, `--dur-exit` `--ease-in` (M28-T02). Popover: same surface, `padding 12`, `width 256` default, z 60. Menus anchor to their trigger (below, left-aligned, flip at viewport edge), never over the trigger's own row.

### 7.6 Dialog

Overlay `--overlay` (black 55%). Content: `radius 10; border 1px solid var(--dialog-border); background: var(--dialog-surface); padding 24; gap 16; box-shadow: var(--shadow-dialog)`; widths: confirm 420, form 480, list 520, default 512 (`max-width: calc(100% - 2rem)`). Title 18/28 600; description 14/20 muted. Confirm and form dialogs (`size="confirm"` / `"form"`, class `.modal-compact`, the reference app's unified layout): padding 20, gap 12, title 15/21, description 13/18, footer buttons 32 at 13 px (M28-T02). footer `flex; justify-content:flex-end; gap:8`, primary last; the destructive confirm puts Cancel as the focused default. Close: icon-xs 24 at `top 16 right 16`, 16 px icon, opacity .7 -> 1 on hover, no grey disc. Enter: fade + scale .95 -> 1, `--dur-enter` `--ease-out`, the overlay fades in; exit: the overlay fades out and the dialog scales to .95, `--dur-exit` `--ease-in`. Focus trapped, `Esc` closes, focus returns to the trigger (`escape-routes`).

### 7.7 Tabs

Segmented (dialog modes, Details tabs when 3 or fewer short labels): track `--muted`, padding 3, radius 10 (`rounded-lg`), h36 / sm h28; trigger radius 8, `px 8`, 14 (sm 12) 500, `--foreground` at 60% -> 100% on hover, active = `--background` + `--shadow-sm` (dark: `--input` 30% + border). Line variant (Details/Changes/Files): list transparent, gap 4, h28, active text `--foreground` + 2 px underline `--foreground` (underline sits on the pane's bottom border), count chip after the label. `role="tablist"`, arrow-key navigation (already present in `DetailsPane`).

Title-bar tab strip (S-SH-4, M28-T09; M28-T11 takes the reference app's look, compared in `docs/reviews/M28-T11-tab-strip.md`):
pill h26, radius 8, 1 px transparent border, `px 8`, 12/16 400, gap 4 inside, 6 between tabs, a 6 inset at each end of the
strip. Unselected transparent in `--muted-foreground`; hover `--hover-fill` + `--foreground`; selected `--tab-on` +
`--foreground`, flat (no shadow); no pressed state and no colour transition. A 1 px `--tab-divider` line (a border, so forced colours
keep it), 6 short of the pill's top and bottom, centred in the gap, stands between two tabs neither selected nor hovered. Leading: the agent icon 12 (opacity
.7 unless selected; a file or diff icon 12 in `--muted-foreground` unless selected), after the state glyph only for work,
attention and fail, or a filled 12 bell in `--agent-question-text` with a 10 % `--agent-question` wash for an unseen finished
turn. A tab is as wide as its title, 88 to 220 (title cut beyond), and tabs shrink evenly toward 88 before the strip scrolls;
the × has a fixed 16 slot after the title, hidden but kept, hover `--muted`; a pinned tab keeps its title and has no ×. The
dragged tab: `--popover`, `--menu-border`, `--shadow-floating`. On overflow only: ‹ › ghost buttons 20×26 at the strip's ends,
disabled at the end reached; no edge fade. M28-T10: the strip starts 12 after
back / forward, and its ‹ › are quieter than theirs: icon 12 in `--muted-foreground`, `--foreground` and the hover fill only on
hover. A diff tab shows its file's status letter (the Changes list's `.chg-st`, 12/16 600 in its status colour; 10 px with
`.025em` tracking in a 10 slot in the strip) after the name, in the strip, the Ctrl Tab list and the palette. Ctrl Tab list: the menu surface, width `min(360, 100vw - 48)`, `top 12vh`, rows
h26 12/16 with the selection fill, no pointer events.

### 7.8 Tooltip

`background: var(--foreground); color: var(--background); radius 8; padding 6px 12px; 12/16; z 90; max-width 260`; open after 500 ms of hover, instantly on keyboard focus-visible, close on `Esc`/blur/leave; 150 ms fade + scale .96 in (`--dur-base`), out in `--dur-exit` (M28-T02), 100 ms delay for the second tooltip within 1 s; arrow 10 px rotated square radius 2. Content = the accessible name plus the shortcut in a `.kbd` when one exists. Native `title=` is removed in the package that touches the file (70 sites).

### 7.9 Toast

Width `min(26rem, 100vw - 2rem)`, radius 10, `background: var(--popover)`, 1 px `--dialog-border`, `--shadow-toast` (M28-T02), padding 12 14, icon 16 (success `--status-success`, error `--destructive`, warning `--status-warning-text`, info `--muted-foreground`), title 14/20 500, body 12.5 muted, action = ghost sm. Bottom-right, offset 16, stack gap 8, z 100. Duration 5 s (8 s with an action, persistent for errors that block work). Enter slide-up 8 px + fade `--dur-enter`; `role="status"` (errors `role="alert"`). No toast when the affected session is the focused one (existing core rule).

### 7.10 Sidebar and title bar (shell)

Title bar height uses `--titlebar-height` (36 px), `background: var(--sidebar)`, bottom border `--sidebar-border`; left: logo 20 px + name 13/600; centre: search trigger `max-width 480`, h28, radius 8, `--muted` bg, 12/16 muted text, kbd chip inside; right: theme icon-sm, window buttons 46 px wide and the height of the bar (close hover `#e81123` is the one allowed raw colour, Windows convention). Sidebar 272 px (rail 60), `--sidebar` bg, right border `--sidebar-border`, padding 8, row gap 2.

| Row | Height | Content | States |
|---|---|---|---|
| Navigation (Split view) | 32 | icon 16, label 13/500, count chip right | hover `--sidebar-accent`, selected fill + leading bar + 600 |
| Project | 32 | 20 px neutral tile (`--secondary`, first letter 11/600, radius 6; **no brand colours**), name 13/500, session count 11 muted, chevron; `+` and `...` icon-xs shown on hover, focus-within and when selected | same as above |
| Session | 44 (28 when no meta) | status dot 8, title 13/500 truncate, meta line 11/14 muted, pinned/unread icons 12. A branch slug that repeats the title goes on the selected card's meta line. On an unselected card, hover shows it in the tooltip and on the meta line if the card already has one. | same as above |
| Section label | 24 | 12/16 500 muted, no uppercase | |
| Host section | collapses to a chip in the Workspaces header when one host is enabled | | |
| Footer | 2 x 32: Settings, Collapse | | |

The list scrolls under a 16 px fade at the bottom edge (mask), not a clipped row. Collapsed rail: 60 px, icon-md 36 buttons, each with Tooltip (right) and `aria-label`; count badge sits on the icon's top-right, 16 px, outside the glyph (P1-05).

### 7.11 Chat

Column: `max-width: var(--chat-max); margin: 0 auto; padding: 16px 24px` for list, cards and composer alike. Header: 48 px, title 15/600 truncate, state as text + dot (`.ch-state`, no background, not interactive), branch chip, right side ghost sm buttons (Sleep, Details).

| Part | Spec |
|---|---|
| Assistant message | no bubble, 14/22 `--foreground`, paragraphs gap 12, lists `padding-left 20`, links `--link` underline |
| User message | `background: var(--chat-user-bg); border: 1px solid var(--chat-user-border); radius 10; padding 8 12; 14/22`, max-width 85% of column, right aligned (D3: Messenger kept) |
| Inline code | `--muted` bg, 1 px `--border`, radius 4, `px 4`, 12.5 mono |
| Code block | `--muted` bg, 1 px `--border`, radius 8, `padding 12`, 12/18 mono, header row (language, copy ghost xs) |
| Table | `border-collapse`, outer 1 px `--border` radius 8, th `--muted` 12/16 600, cells `6 10` |
| Tool/think group | one 28 px ghost row (12/16 muted, chevron), expanded content in a bordered mono block |
| Meta/system line | 11/16 muted, centred in column |
| Permission / question card | `radius 14; border: 1px solid color-mix(in srgb, var(--agent-question) 14%, var(--border))` (dark 16%); `padding 16`; header icon + title in `--agent-question-text`; command in a code block; options = tiles (`radius 10`, border `color-mix(in srgb, var(--agent-question) 16%, var(--border))` dark 12%, hover `--accent`, selected 2 px `--foreground` border + check); actions: Allow = default, Deny = outline, "Allow always" = ghost, kbd hints in `.kbd`; countdown 12 muted |
| Composer | one container: `radius 14; border: 1px solid var(--chat-composer-border); background: var(--background); padding 12`; textarea 14/20, no border/bg, 2 rows min (44) to 8 rows max (176); toolbar row h32 under it: attach icon-sm, mode / model / effort chips (ghost xs with chevron 12), context meter; send/stop icon-sm 32 filled `--primary` (stop = square icon, hover `--destructive`) at the right; `:focus-within` -> border `--ring` + 3 px halo; hints ("Enter to queue ...") as a 11/16 muted line under the container, only while the agent works |

### 7.12 Details, Changes, Files

Pane 340 px, `--card`, left border `--border`. Tabs: line variant sm (7.7) in a 36 px header. Details: key/value rows 24 px (key 12 muted 96 px column, value 13 `--foreground`), paths in 12 mono with middle-ellipsis (two spans: dirname ellipsis, basename fixed) + copy icon-xs, note textarea (compact, `resize: none`), actions ghost sm. No avatar block. Changes: section header 24 px (12/16 500 muted + count badge), file row 28 (status letter 12 mono 600 in `--status-*` text colour, name 13, directory 12 muted truncate; actions icon-xs always at 60% opacity, 100% on hover/focus), commit area docked at the bottom: textarea 3 rows 13/20 **sans**, `Commit` default sm, `Copy git command` ghost sm. Files: filter input compact, tree rows 24, indent 12, folder/file icon 14, selected `--accent`, git state as letter + colour + `sr-only` text. Empty states: section 7.13.

### 7.13 Empty state, status bar, split view

Empty state: centred column `max-width 360`; 32 px icon (stroke 1.5, `--muted-foreground`), title 15/600, description 13/18 muted, one default sm button + one ghost sm, kbd hint (`Ctrl N`). Status bar: 24 px (spec), `--sidebar` bg, top border `--sidebar-border`, chips h24 (full bar height) `px 8`, 11/16, hover `--sidebar-accent`, focus inset ring, separators 1 px; usage popover = popover surface 288 wide, anchored above the chip, left-aligned to it, clamped, progress 4 px high `--muted` track, fill `--status-success` (warning >= 80%, `--destructive` >= 95%). Split view: card `radius 14, border 1px --border, background --card`; header: the title 13/600 on its own line and the state (dot + 12/16 label) under it, their text on the same left edge as the preview and the reply field; preview 13/18 clamped to 3 lines (spec `S-SV-3`), reply field compact; a card is at least 150 px tall, a quiet one (asleep, nothing unread) holds only title, state and reply field, and rows are as tall as their cards (spec `S-SV-1`).

### 7.14 Resize handle (only if D5 is approved)

4 px hit area centred on the 1 px divider, `cursor: col-resize`, divider `--border` -> `--split-divider` on hover/drag, double-click resets, keyboard: arrows 8 px, `role="separator" aria-orientation="vertical" aria-valuenow`. Clamp sidebar 220-360, details 280-520; persisted. Changes spec `S-SH-2`.

## 8. Motion

| Use | Duration | Easing | Properties |
|---|---|---|---|
| Hover, focus, selected | 120-150 ms | standard | colour, background, border, shadow, opacity |
| Dialog enter | 200 ms (`--dur-enter`) | ease-out | opacity, transform (scale .95 -> 1) |
| Menu, popover, tooltip enter | 150 ms (`--dur-base`) | ease-out | opacity, transform (scale .98 or .96, translateY 4 -> 0) |
| Exit | 140 ms (`--dur-exit`) | ease-in | same |
| Panel / toast slide | 200-300 ms | ease-out | transform, opacity |
| Chevron / caret rotate | 150 ms | standard | transform |
| Spinners | linear, 0.8-1 s | | transform |

Exit (M28-T02): the owner unmounts a menu, dialog or tooltip at once, so focus, Esc and the accessibility tree move on at once. A copy marked `[data-closing]`, `aria-hidden` and `inert`, without ids, plays the exit animation and is removed on `animationend`, or after 1 s at most when a hidden window never reports the end (`leaveClosingCopy` in `ui/src/ui/overlay.ts`). Under reduced motion, or without an exit rule, there is no copy.

Rules: transform and opacity only for movement (no animating width/height/top/left); one or two animated things per view; every animation expresses a cause (open, close, change of state); never block input; interruptible. Reduced motion: keep the existing `base.css` block (`animation: none !important; transition: none !important`) so the spinner/`tr-in` tests keep passing; replace spinners with a static "working" glyph + text when reduced. Message-row entrance `tr-in` (0.22 s translateY 6) is removed from list rows (it replays on re-mount); only a newly streamed message may fade in.

## 9. Icons

One set: Lucide, 24 x 24 viewBox, stroke icons, `currentColor`, `fill:none`, `stroke-linecap/linejoin: round`. Source stays the local `PATHS` map in `ui/src/ui/Icon.tsx` (paths copied from lucide.dev, ISC licence) so no dependency is added (`AGENTS.md`: "No new dependency unless ARCHITECTURE.md §1 lists it"). Sizes: 12 (chips, xs buttons), 14 (inline text), 16 (default, rows, buttons, menus), 20 (empty states, title bar), 32 (empty-state hero). Stroke width 1.5 at <= 16 px in menus/rows (reference-app menu icons), 2 elsewhere. Default colour `--muted-foreground` in menus and rows, `currentColor` in buttons. One name = one meaning: add `copy` (replaces `clip` for "copy path"), `external-link` or `code` (replaces `file` for "open in editor"), keep `moon` for "sleep" and drop `pause` from the Sleep item; `clip` stays for attachments only. No emoji anywhere, no raw SVG in features.

## 10. Layout and responsive

Frozen by spec `S-SH-2`: sidebar 272 px, rail 60 px, details 340 px, title bar `--titlebar-height` (36 px), status bar 24 px. Additions that do not change those numbers:

| Rule | Value |
|---|---|
| Window minimum | 960 x 600 (`tauri.conf.json`) |
| Below 1100 px wide | Details opens as an overlay over the right 340 px (z 60, `--shadow-floating`), it no longer takes a grid column |
| Below 1000 px wide | Sidebar auto-collapses to the rail unless the user pinned it open |
| Chat column | `min(100% - 48px, 46rem)`, centred |
| Header | `.ch` never overflows: title truncates, secondary buttons collapse to icon-only below 520 px column width |
| Settings | column `min(100% - 48px, 784px)`; nav collapses to a select below 700 px |
| Split view | `repeat(auto-fill, minmax(320px, 1fr))`, rows as tall as their cards: a card at least 150 px, a quiet one compact (spec) |

## 11. Migration plan

Dependency graph: `H1` any time; `P1 -> P2 -> {P3, P4, P5, P6, P7}` (P3-P7 touch disjoint files and run in parallel); the accounts branch merge `-> P8, P9`. Each package is merged and shippable alone because P1's compatibility layer keeps old tokens working. After each package: `npm --prefix ui test`, `npm --prefix ui run typecheck`, re-shoot the package's screens light + dark into `docs/design/audit/after-*.png`, and re-run the contrast probe on the new pairs. Shared files have one owner: `styles/*` P1; `ui/primitives.css`, `ui/Tooltip.tsx`, `ui/Switch.tsx`, `ui/Icon.tsx` P2; `ui/modal.css`, `ui/menu.css`, `ui/Menu*.tsx` P7; `app/layout.css` P3. i18n: every user-visible string through `t()` with keys in both `i18n/vi.ts` and `i18n/en.ts`; each package appends its keys in its own commented block at the end of both files to avoid merge conflicts.

Size key: S = under 0.5 day, 5 files or fewer; M = 0.5-1.5 days, 6-15 files; L = 1.5-3 days, 15+ files or 600+ CSS lines touched. Estimates are for one developer; P3-P7 can run in parallel.

| Package | Scope | Size | Depends on |
|---|---|---|---|
| H1 | State chip class collision | S (2 files, 15 min) | none |
| P1 | Tokens, base, font, compatibility layer | S-M (6 files, ~300 lines) | none |
| P2 | Primitives (buttons, fields, badge, kbd, tabs, switch, tooltip), icon additions | M (8 files + 2 tests) | P1 |
| P3 | Shell: title bar + sidebar + rail + responsive | L (12 files, ~930 CSS lines) | P1, P2 |
| P4 | Chat, composer, permission/question, split view, empty states | L (20 files, ~1,300 CSS lines) | P1, P2 |
| P5 | Details, Changes, Files, diff/file viewer, terminal chrome | M-L (14 files, ~1,000 CSS lines) | P1, P2 |
| P6 | Settings page and sections (except accounts) | M (14 files) | P1, P2 |
| P7 | Dialogs, menus, palette, create-worktree, add-project, delete-session, ledger | M-L (14 files, ~900 CSS lines) | P1, P2 |
| P8 | Status bar + usage popover — after the accounts branch merges | S (3 files) | P1, P2, merge |
| P9 | Accounts section/dialogs, onboarding, alias removal — after the accounts branch merges | S-M | P3-P8, merge |

Total about 11-14 developer-days; critical path with parallel P3-P7 is about 6-7 days.

### H1 — State chip collision (UI_AUDIT P0-01)

Files: `ui/src/features/chat/ChatHeader.tsx:49`, `ui/src/features/chat/chat.css:56-77`. Change: rename the header span class `cchip` -> `ch-state`, move the four colour rules with it; leave `toolbar.css` `.cchip` (test `ChatView.test.tsx:140`). Acceptance: header state text has no background, `cursor: auto`, no hover change (computed style probe); composer chips unchanged; `ChatView.test.tsx` green. Tests to update: none expected.

### P1 — Tokens, base, font

Files: `ui/src/styles/tokens.css` (sections 2.1-2.4), `ui/src/styles/base.css`, new `ui/src/styles/fonts.css` + `ui/src/assets/fonts/Geist-Variable.woff2` + `OFL.txt`, `ui/index.html` (icon link, `<meta name="color-scheme" content="light dark">`), `docs/design/DESIGN.md` (mark superseded). Changes: all tokens; body font, size 14/20, letter-spacing .01em; global focus rule keeps `outline: 2px` but colour `--ring`; `::placeholder { color: var(--muted-foreground) }` globally; scrollbar and selection tokens; remove the `tr-in` blanket (UI_AUDIT P2) only if owned by P4 (leave). Acceptance:
1. Every pair in section 3 >= its threshold (re-run the contrast script against the built CSS; 0 failures).
2. `document.fonts.check("14px Geist")` is true, no network request for fonts; the string "Tiếng Việt ẳ ằ ẵ ặ ơ ư đ ỷ ỹ" renders without missing glyphs at 12, 13 and 14 px, diacritics not clipped at line-height 16/18/20.
3. Re-shot 25 screens light and dark: no unreadable text, no layout box moves more than 2 px, dark sidebar visibly lifted from the main pane, hover/selected fills visible.
4. Placeholders measure >= 4.5:1 in both themes on composer and inputs.
Tests to update: `a11y.test.tsx:324,329` keep passing (reduced-motion block and `outline: 2px` retained); `spec.test.tsx` S-GL-6 unchanged. Risk: Geist width differs from Segoe UI by about 3%: check the sidebar title truncation and the 340 px Details column.

### P2 — Primitives

Files: new `ui/src/ui/primitives.css` (`.btn` + `.btn-{default,outline,ghost,secondary,destructive,link}` + sizes `-xs/-sm/-lg` + `.btn-icon[-xs|-sm|-lg]`, `.input`, `.textarea`, `.select`, `.checkbox`, `.switch`, `.badge`, `.chip-count`, `.kbd`, `.tabs`, `.tab-line`, `.card-group`, `.row`, `.menu-surface` helper, `.tooltip`), new `ui/src/ui/Tooltip.tsx`, new `ui/src/ui/Switch.tsx`, `ui/src/ui/Icon.tsx` (new icons: `copy`, `external-link`, `code`, `chevron-up`, size 15 allowed), tests `Tooltip.test.tsx`, `Switch.test.tsx`. No i18n keys (tooltip text comes from callers). Nothing consumes the primitives yet. Acceptance (Playwright computed-style probe, light + dark): `.btn` 36 px, `-sm` 32, `-xs` 24, radius 8; ghost hover background = `--hover-fill`; Tab to a `.btn` -> `box-shadow` contains `3px` and `border-color` = `--ring`; disabled opacity .5 and `pointer-events: none`; `.select` is a native `<select>`, `appearance: none`, 36 px; `.switch` 32 x 18, `role="switch"`, Space toggles, `aria-checked` tracks; Tooltip opens at 500 ms on hover, immediately on keyboard focus, closes on Esc, has `role="tooltip"` and trigger `aria-describedby`. Tests to update: none existing (new files only).

### P3 — Shell: title bar, sidebar, rail

Files: `ui/src/app/titlebar.css`, `app/TitleBar.tsx`, `app/layout.css`, `features/sidebar/{sidebar.css,cards.css,Sidebar.tsx,HostsSection.tsx,ProjectRow.tsx,WorkspacesHeader.tsx,SessionMenu.tsx (icons only),ProjectMenu.tsx (icons only),...}` (9 tsx), `i18n/{vi,en}.ts`. Changes per sections 7.10, 10: nav/project/session rows, neutral project tiles, count chip in `--primary`, host section collapse, bottom fade, rail with tooltips, below-1100/1000 px behaviour, ghost-xs language switch (or removal if D4). Acceptance at 1440x900 and 960x600: nav row 32 px, project row 32, session row 44 / 28, section label 12/16; sidebar first project row at y <= 150 (was 286); selected-row text contrast >= 4.5:1 light and dark; every collapsed-rail button has a Tooltip and `aria-label`; no sidebar element has `border-radius > 8px` except tiles (6) and dots; focus ring visible on every stop of a Tab sweep; at 960 px the sidebar is the 60 px rail, the main pane is 900 px wide with Details closed, and opening Details overlays the right 340 px instead of squeezing the chat column to 348 px. Tests to update: `spec.test.tsx` S-SH-1 (only if D4 is accepted: `names` list at `spec.test.tsx:73-82`), `S-SH-2` stays as is; sidebar tests that query `.nprow`, `.hc`, `.wst.work` keep class names; `SessionMenu.test.tsx` unchanged (icons only).

### P4 — Chat, composer, cards, split view

Files: `features/chat/{chat.css,composer.css,toolbar.css,permission.css,question.css,ChatHeader.tsx,ChatView.tsx,Composer*.tsx,PermissionCard.tsx,QuestionCard.tsx,AgentControls.tsx,ModeChip.tsx,...}` (14 tsx), `features/grid/{grid.css,GridPane.tsx,SplitView.tsx}`, `app/layout.css` `.main-empty` block (coordinate with P3: owner is P3, P4 supplies the empty-state component), `i18n`. Changes: sections 7.11, 7.13 (empty, split view), H1 if not done. Acceptance at 1440 and 1100: list, cards and composer share one `max-width: 736px` centred column (probe `getBoundingClientRect().width <= 736` and equal left edges within 1 px); assistant text has no background; user block radius 10; composer is one bordered element containing textarea + toolbar, rest height <= 96 px, `:focus-within` shows `--ring` border + 3 px halo; header height 48, state text has no background (H1); permission card actions: exactly one default button (Allow), Deny outline; no `border-radius` above 14 px in the package; split view cards keep `grid-auto-rows: minmax(150px, 1fr)` and 3-line clamp; empty chat shows a default button + kbd hint; dark theme text contrast >= 4.5:1 on all message types; 960 px: header never overflows (probe `scrollWidth <= clientWidth`). Tests to update: `ChatView.test.tsx:140` (`closest(".cchip")` stays valid: composer chips keep `.cchip`), selectors `.tr-list`, `.compose`, `.ctools`, `.cstate`, `.qc .qt`, `.fchip`, `.slash-name`, `.gridv [role=group]`, `input.gp-reply` keep class names or update with the move; `spec.test.tsx` S-SV-1 (`grid-auto-rows: minmax(150px, 1fr)`) and S-SV-3 (`-webkit-line-clamp: 3`) regexes must still match `grid.css`. Risk: largest package; split into P4a (chat list + header + cards) and P4b (composer + split view) if one developer.

### P5 — Details, Changes, Files, viewers

Files: `features/details/{details.css,DetailsPane.tsx}`, `features/changes/*` (5 tsx, `changes.css`), `features/files/*` (3 tsx, css), `features/terminal/terminal.css`, `i18n`. Changes: section 7.12 (remove avatar block `DetailsPane.tsx:133-140`, `.dt-av` `details.css:75-83`; path middle-ellipsis; line tabs; commit area; row actions visible; sans commit message). Acceptance: Details key/value row 24 px, worktree path never wraps mid-token (probe: one text line, `scrollWidth` of path <= container); tab underline 2 px, selected tab contrast >= 4.5 and underline >= 3:1 against the pane; Changes rows 28 px, actions visible without hover at 60%; commit textarea is the sans font; Files row 24 px; at 340 px no horizontal scroll; diff add/remove backgrounds `--diff-add-bg/--diff-del-bg` with text >= 4.5:1; terminal pane unchanged apart from header. Tests to update: selectors `.fv-text`, `.fv-gutter`, `.dl.add`, `.dl.del`, `.dl.hunk`, `.dl.ctx .no`, `.fl-name`, `.chg-diff`, `aside .dl` keep their class names; no role changes expected.

### P6 — Settings

Files: `features/settings/{settings.css,SettingsPage.tsx,SettingsNav.tsx,Field.tsx,controls.tsx}` and `sections/{General,Agents,Git,Notifications,Projects,Hosts,Shortcuts,About}Section.tsx`, `StartModeField.tsx`; **not** `AccountsSection.tsx` (P9). Changes: section 7.4 (SettingsGroup/Row layout, 784 px column, page title 20/28, nav 32 px rows radius 8, compact search), native `<select>` with `.select`, immediate-apply booleans become `.switch` (`NotificationsSection.tsx:20-21`, `ProjectsSection.tsx:56`), keep label association (`Field`). Acceptance: content column <= 784 px and centred; every row has label left, control right, description 12.5; light and dark group edge visible (card vs background >= 1.2:1 plus border); every `<select>` 36 px with identical chevron; switches keyboard-operable with `aria-checked`; narrow (<= 700 px) nav becomes a select; the 7 sections share one visual structure (screenshot diff by eye on all 7). Tests to update: `SettingsPage.test.tsx`, `AgentModes.test.tsx`, `uiScale.test.tsx` use `getByLabelText` + `user.selectOptions` (keep native select and `<label for>`); any test that does `getByRole("checkbox")` on the two converted settings must switch to `getByRole("switch")` (grep first: none found in settings tests on 17/11/2026, the three `checkbox` roles live in `SessionMenu.test.tsx`).

### P7 — Dialogs, menus, palette

Files: `ui/modal.css`, `ui/menu.css`, `ui/Menu*.tsx`, `features/palette/{palette.css,Palette.tsx}`, `features/create/{create.css,CreateWorktreeDialog.tsx}`, `features/projects/{addProject.css,AddProjectDialog.tsx}`, `features/sidebar/DeleteSessionDialog.tsx`, `features/ledger/*`, `ui/flash.css` (toast), `i18n`. Changes: sections 7.5, 7.6, 7.9, z-index scale, icon semantics (`SessionMenu.tsx:89-90,103`: `copy`, `external-link`, `moon`), palette rows 32 px without kind tags except mixed results, segmented tabs in Create worktree, kbd primitives. Acceptance: dialog radius 10, padding 24, close button 24 px with no background; menu radius 12, item 26 px/13 px, icons 15 px; overlay `rgba(0,0,0,.55)`; z-order dialog 50 < popover 60 < menu 70 < tooltip 90 < toast 100 verified by opening a menu from inside a dialog; focus trap and Esc intact; palette rows 32 px, group labels 11/16; toast 416 px max width, bottom-right. Tests to update: `Palette.test.tsx` (`.palette-footer`), `CreateWorktreeDialog.test.tsx` and `.branch.test.tsx` (`selectOptions`/combobox: keep native `<select>` and inputs), `[role=dialog],[role=alertdialog]` queries in `a11y.test.tsx`, `SessionMenu.test.tsx` (checkbox role: keep native checkbox styled `.checkbox` in confirm dialogs).

### P8 — Status bar (after the accounts branch merges)

Files: `features/statusbar/{statusbar.css,StatusBar.tsx}` plus usage popover. Changes: section 7.13. Acceptance: bar 24 px, chips 24 px tall (probe `getBoundingClientRect().height === 24`), popover anchored above the clicked chip without covering other chips, progress bars 4 px, colours by threshold, all chips keyboard reachable with visible inset ring. Tests: whatever `StatusBar.test.tsx` asserts on classes (`.sbi`, `.ub i`); keep class names.

### P9 — Accounts, onboarding, cleanup (after the accounts branch merges)

Files: `features/settings/sections/AccountsSection.tsx`, `features/accounts/*`, `features/onboarding/*`, `styles/tokens.css` (delete compatibility layer). Changes: adopt `.card-group`, `.row`, `.btn`, `.badge`, `.switch`; delete section 2.4 aliases and the blue legacy family. Acceptance: `grep -rnE "var\(--(canvas|surface|shell|bg2|bg3|line|line-strong|text|sub|faint|blue|blue-soft|acc|acc-hover|on-acc|bub|badge|ok|ok-soft|warn|warn-soft|bad|bad-soft|org|org-soft|branch|r|mono|term|termtext|shadow)\)" ui/src` returns nothing before the aliases are deleted; raw `#hex` outside `tokens.css`/`fonts.css` is 1 (close-button hover); full `npm --prefix ui test` and typecheck green; all 25 screens re-shot as `after-*.png`. Tests: `AccountsSection.test.tsx`, `AccountDialogs.test.tsx` (select/label stay).

## 12. Out of scope and open risks

| Item | Note |
|---|---|
| Rust/Tauri window chrome | unchanged (window is `decorations:false`, chrome drawn by React) |
| Spec amendments | D4 touches `S-SH-1`; D5 touches `S-SH-2`; neither is done by any package without approval |
| Real-device check | all measurements are from a Chromium (Edge) browser in FakeApi mode; run the same probes once inside `npm run tauri dev` after P1 |
| Dark `--sidebar #2a2a2a` | copied from the reference app's lifted worktree sidebar; if it feels too light next to `#0a0a0a`, `#202020` still gives 1.2:1 and passes every text pair; one-token change |
| Geist at 11-12 px | verified for glyph coverage only; P1 acceptance includes a visual diacritic check |
| Existing `DESIGN.md` | describes a Messenger-class direction chosen on 16/11/2026; this document replaces it, mark it superseded in P1 |
