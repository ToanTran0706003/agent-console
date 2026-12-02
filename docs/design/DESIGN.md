# Design: Termplex, identity B "Terminal"

Approved by the user on 26/11/2026: mocks B3 and B4, the B5 layout notes and the after-plan demo D1–D8. Reference
images: [identity/](identity/README.md). Values: [DESIGN_SYSTEM.md](DESIGN_SYSTEM.md). Words: [GLOSSARY.md](GLOSSARY.md).
Requirements: SPEC §26 (S-VI-1..14). The Messenger (16/11) and reference-modelled (17/11) directions before it are in git
history.

## Colour has one job each (S-VI-1)

- Orange (`--agent-question`, `--need-*`) means only "needs you".
- Cyan (`--primary`, `--link`, `--selection-mark`, `--ring`) means only the primary action, a link, the selection or
  the focus.
- Red, green and amber appear only as small state marks, diff lines, danger controls and warning text.
- Everything else is grey. No segment, chip or tag has a tinted fill, except the one solid "◆ n cần bạn" block.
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

## "›" marks four things only (S-VI-4)

The logo; the selected row (sidebar session, settings nav, palette option, split pane); the user's prompt in the
transcript; the composer caret. Focus is shown by the ring, not by "›".
Settings paths in text use " > " with spaces, following Windows and Apple help.

## Type (S-VI-3)

- Geist for prose. JetBrains Mono, with ligatures off, for paths, branches, commands, hosts, times, counts, sizes,
  tokens and money.
- Section labels: mono 11px uppercase, letter-spacing .08em, with room above for Vietnamese marks (S-GL-11).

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
Where a B mock and a D demo differ, the D demo wins.
