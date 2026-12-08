# Design: Termplex, the Mac look

Approved by the user on 26/11/2026: mocks B3 and B4, the B5 layout notes and the after-plan demo D1–D8. Reference
images: [identity/](identity/README.md). Values: [DESIGN_SYSTEM.md](DESIGN_SYSTEM.md). Words: [GLOSSARY.md](GLOSSARY.md).
Requirements: SPEC §26 (S-VI-1..19). The Messenger (16/11) and reference-modelled (17/11) directions before it are in git
history.

## The Mac look (S-VI-19, approved for now 02/12/2026)

Demo 3 in [identity/mac/](identity/mac/demo-3.html) replaces the older identity images. Solid surfaces, Inter, a full-height sidebar and a main sheet with a 12px top-left corner; selected tabs are raised pills (since M28-T11 the title-bar tabs are flat filled pills, as the reference app's). Fields are filled, cards have 12px corners, the composer has a soft rounded frame and shadow, menu chips have an up/down chevron and Stop is round. Details uses a centred segmented control. Layout changes belong to T30–T32. User background images retain their existing transparency controls.

## Colour has one job each (S-VI-1)

- Orange (`--agent-question`, `--need-*`) means only "needs you".
- Cyan (`--primary`, `--link`, `--selection-mark`, `--ring`) means only the primary action, a link, the selection or
  the focus.
- Red, green and amber appear only as small state marks, diff lines, danger controls and warning text.
- Everything else is grey. No segment, chip or tag has a tinted fill, except the one solid "◆ n cần bạn" block and `--selection-fill`.
- Project colours avoid the state hues and cyan.
- No colour literal outside `tokens.css`, the terminal palette, the project palette and the fakes.

## A state is a shape (S-VI-2)

| State | Shape | Colour |
|---|---|---|
| working | a spinning arc (still under reduced motion) | `--agent-working` |
| needs you | ◆ | `--agent-question` |
| error | ✕ | `--destructive` |
| done | ✓ | `--status-success` |
| starting, sleeping, exited, waiting (seen) | ○ | `--agent-sleeping` |

`StateGlyph` draws every state, the same way in the sidebar, the header, the split pane, the queue, the palette and the
status bar. It always comes with a label or a tooltip. The shape alone tells the state, so it reads under forced colours
and colour blindness.

## "›" is the logo's glyph only (S-VI-4, amended 02/12/2026)

Selected sidebar rows, settings nav items and palette options use `--selection-fill`; a selected split pane has the cyan ring. User messages are right-aligned bubbles. The composer has no caret mark. Settings paths in prose use ">", as in "Cài đặt > Chung".

## Type (S-VI-3, replaced 02/12/2026)

- Inter, bundled, 400 for interface text; 500 for the primary button and selected segment; 600 for titles, section labels, counts, badges and the needs-you block.
- JetBrains Mono 400, ligatures off, only for code, commands, terminal and fields where a path or command is typed.
- Paths, branches, hosts, times, counts, sizes, tokens and money use the interface font with tabular figures (`--font-data`).
- Section labels: 600 11px/16px, sentence case, .005em tracking and 2px above for Vietnamese marks (S-GL-11).
- Bundled Inter has latin, latin-ext and vietnamese subsets and optical sizing on. A stored Geist choice is not migrated; the existing fallback note applies (S-VI-17).

## Layout budgets (S-VI-9)

At 1440×900:
- the resting composer is at most 128px tall;
- the terminal has one bar above it and one line below it;
- a host is one 28px row, and the Hosts section collapses;
- Details opens over the content when the main column would be narrower than 760px;
- split view drops a column before a pane gets narrower than 340px.

At 960×600 nothing scrolls sideways.

## Checking a screen

Compare it with its image in [identity/](identity/README.md) at 1440×900 and 960×600, in dark and light, in vi and en.
Demo 3 in `identity/mac/` wins over the older B and D images. The M20 plan wins where it differs from the demo.
