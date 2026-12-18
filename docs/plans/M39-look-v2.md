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

- [ ] Tabs in the title bar, a rail with three main destinations, and the right panel closed below 1440 px.

## M39-T03 — Sidebar

- [ ] Sidebar header and workspace cards.

## M39-T04 — Tab strip

- [ ] Tab strip.

## M39-T05 — Chat

- [ ] Chat lane and composer.

## M39-T06 — Sessions board

- [ ] Sessions board across machines.
