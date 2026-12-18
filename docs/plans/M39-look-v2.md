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

- [x] Combine workspace search, display options and Add project in the filter popover. Keep the section fold and direct new-session action with its shortcut.
- [x] Group visible workspaces by machine only when sessions span multiple machines. Show the machine name, connection state and session count, with independently collapsible machine and project groups.
- [x] Render one card per worktree with the first session's title, status and relative time, one selectable agent activity line per session, and the branch below. Use neutral selection, an attention hairline and dim idle metadata. Keep existing order, session menus and keyboard navigation. Use cached transcript and monitor state; line-change totals are unavailable in the existing changes store.
- [x] Keep project marks, menus, hidden projects and pending/error/loading states. The project plus preselects that project, including projects with no sessions.

## M39-T04 — Tab strip

- [x] Render 26 px pills in the existing 36 px per-pane strip, with adaptive widths, neutral focused and unfocused selection, and a visible keyboard focus ring.
- [x] Show kind-specific leading marks, a separate agent state dot, and a reserved 16 px close or pin slot. Middle-click respects pinned tabs.
- [x] Show full title and branch or file path in the shared tooltip, dismiss it during drag and menus, and keep the active pill visible in the horizontally scrolling strip with clipped-edge fades.
- [x] Keep the creation and pane action menus, keyboard navigation, drag space, moving and splitting tabs, and the pending creation state. Verify the tab behavior with tests and FakeApi screenshots.

## M39-T05 — Chat

- [x] Chat lane and composer. Comfortable width is 560 px, with the existing wide and full settings retained. User bubbles, assistant prose and tool rows follow the new reading lane. The composer uses the session agent’s border and glow, keeps its narrow-width overflow and send/stop behavior, and shows only machine and branch below the input. The shared prompt line's folder is optional; folder information and copy remain available in session details.

## M39-T06 — Sessions board

- [x] Add the Sessions board rail destination and palette command (Ctrl Shift B), temporarily hiding both side panels and preserving the workspace selection.
- [x] Add one machine and multi-state filter row, responsive or manual columns, urgency ordering with reduced-motion support, and stable card previews from the shared peek hook.
- [x] Add the named shared reply, permission actions and board keyboard navigation, including disconnected and empty states.
- [x] Allow `session_peek` to request 1–14 shell lines, defaulting to three. Keep the peek shape and agent terminal behavior.
- [x] Cover the board and tail in S-SV-5 and verify the focused UI and core suites.
