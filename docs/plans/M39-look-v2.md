# M39 — Look v2

**Goal:** Apply the approved look v2 to the next interface, in six ordered tasks.

## Global Constraints

- Keep the existing IPC and state contracts. Use the scoped tokens, local fonts and both interface languages.
- No new dependencies. Verify each task with FakeApi at 100% and 150% and run the relevant UI tests.

## Review Focus

One colour has one meaning; text contrast reaches 4.5:1, status graphics 3:1, and reduced motion disables animation. Keep layouts usable at smaller window sizes.

## M39-T01 — Tokens, fonts and the contrast guard

- [x] Write the failing contrast guard in `ui/src/next/tokens.test.ts`, including neutral selection composited over frame, pane and pop.
- [x] Apply the look v2 palette, glows, radii, motion, Geist and JetBrains Mono in `ui/src/next/tokens.css`. Update the pinned design rules and tests.
- [x] Keep the application font override and use the installed Geist/system fallback stack while the bundle is pending.
- [x] Update S-VI-17, architecture §22 and the design system. Verify focused and full UI tests, typecheck and traceability.

**Pending follow-up:** Bundle Geist variable woff2 files for latin, latin-ext and Vietnamese, and its OFL licence. Load them locally via `ui/src/styles/fonts.css`.

**Interfaces:** The scoped CSS tokens in `ui/src/next/tokens.css` are the contract for T02–T06. The palette and semantics are documented in `docs/design/DESIGN_SYSTEM.md`; the contrast guard checks their rendered combinations.

## M39-T02 — Frame

- [x] Place each top pane's 36 px strip in the title bar, with drag space and a 184 px reservation for the window controls when the right panel is closed or overlaid. Lower strips keep their height and tab behavior.
- [x] Keep Workspaces and Activity (including the needs-you badge) above Settings and Accounts in a roving-focus toolbar. Projects remains in Settings and the Accounts menu. Machines remains in Settings and the command palette.
- [x] Default the right panel to closed below 1440 px and honor saved choices. At smaller widths, overlay the content with Escape and focus return. Keep the resize seam when docked.
- [x] Use inset pane cards with 6 px gaps and a single focus or running-agent glow, and reduce the status bar to 24 px without the duplicate needs-you count.

## M39-T03 — Sidebar

- [ ] Sidebar header and workspace cards.

## M39-T04 — Tab strip

- [ ] Tab strip.

## M39-T05 — Chat

- [ ] Chat lane and composer.

## M39-T06 — Sessions board

- [ ] Sessions board across machines.
