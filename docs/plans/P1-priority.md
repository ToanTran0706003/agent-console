# P1 Priority: accounts and SSH sessions

**Goal:** Verify account restarts and concurrent SSH terminals with local fakes.

**Constraints:** No real logins, remote hosts or SSH chat. Preserve duplicate-start rejection. Run the full repository checks before handoff.

## P1-T01 — Restart Codex after an account switch

- [x] In `accounts_review.rs`, delay the old fake process exit and immediately restart on account B. Distinguish a live PTY from a pending exit callback. Verify exactly one successor resumes the original thread and reject duplicate starts.
- [x] Run 200 attempts unless the race reproduces. Change production code only for a demonstrated cause.

All 200 attempts passed. The restart waited while the old PTY was live, then waited for the tracker to clear after the live flag fell. The successor resumed the same thread on B. Only the deliberate duplicate wake returned `PtyAlreadyAlive`. The original failure remains unexplained.

## P1-T02 — Run three terminals on one SSH host

- [ ] In `sessions/terminal.rs`, verify concurrent Claude, Codex and Blank terminals use distinct tmux targets. Drop all transports with exit 255 and reattach to the original targets without creating any. Report a missing target without relaunching.
- [ ] Verify host selection and reconnect behavior with the fake UI in `CreateWorktreeDialog.host.test.tsx` and `TerminalView.tmux.test.tsx`.
