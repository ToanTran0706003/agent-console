# P1 Priority: accounts and SSH sessions

**Goal:** Verify account restarts and concurrent SSH terminals with local fakes.

**Constraints:** No real logins, remote hosts or SSH chat. Preserve duplicate-start rejection. Run the full repository checks before handoff.

## P1-T01 — Restart Codex after an account switch

- [x] In `accounts_review.rs`, delay the old fake process exit and immediately restart on account B. Distinguish a live PTY from a pending exit callback. Verify exactly one successor resumes the original thread and reject duplicate starts.
- [x] Run 200 attempts unless the race reproduces. Change production code only for a demonstrated cause.

All 200 attempts passed. The restart waited while the old PTY was live, then waited for the tracker to clear after the live flag fell. The successor resumed the same thread on B. Only the deliberate duplicate wake returned `PtyAlreadyAlive`. The original restart race remains open and unreproduced in 200/200 gated runs. The exit probe is compiled only with the testing feature.

The following clock probes would require a controllable restart clock or new synthetic exit behavior. The test gates the PTY and callback directly.

| Status | Unit | Detail | Timing or proposed wording |
|---|---|---|---|
| Deferred | `R-1d6748da25abcf00` | Wait 8,000 ms for physical PTY exit | — |
| Deferred | `R-706ca2a623f26439` | Wait 10,000 ms for recorded exit evidence | — |
| Deferred | `R-cbb511b0dc658e06` | Allow 1,000 ms for exit after master close | — |
| Deferred | `R-fcbb93daf7fbdca8` | Suppress duplicate synthetic exits for 30,000 ms | — |
| Deferred | `R-14a4e08da16f9633` | Recheck liveness 100 ms after stopping | — |
| Deferred | `R-9db6e6ae43f04228` | Limit session liveness checks to 2,000 ms | — |

## P1-T02 — Run three terminals on one SSH host

- [x] In `sessions/terminal.rs`, verify concurrent Claude, Codex and Blank terminals use distinct tmux targets. Drop all transports with exit 255 and reattach to the original targets without creating any. Report a missing target without relaunching.
- [x] Verify host selection and reconnect behavior with the fake UI in `CreateWorktreeDialog.host.test.tsx` and `TerminalView.tmux.test.tsx`.

Retain the 5, 15, 30, then 60 second retry schedule with a 30 minute cutoff. Only SSH exit 255 triggers automatic retry. A missing exit code means disconnected. Other SSH exit codes mean exited. Check output on all three clients before and after reconnect, including rejection of input while disconnected and no replay.

The following timing variants, buffering and additional UI copy are deferred. Recovery must never replace a missing target.

| Status | Unit | Detail | Timing or proposed wording |
|---|---|---|---|
| Deferred | `R-f0f3b24f27536735` | Alternative creation retry intervals. Reconnect remains attach-only. | 250, 500, 1000, 2000, 4000, 8000, 15000, 30000 ms |
| Deferred | `R-f2a5f707688f822c` | Alternative creation retry budget. A missing target stays missing. | 250, 500, 1000, 2000, 4000, 8000, 15000, 30000 ms |
| Deferred | `R-7d091e6f4cee2cbf` | Show transport closure separately from tmux exit | Remote terminal stream closed. |
| Deferred | `R-1d9772827e30f908` | Optional buffer prompt after reconnect. Silent replay is forbidden. | 300,000 ms grace |
| Deferred | `R-fb86a01733687d00` | Flag stalled input acknowledgment without automatic replay | 5000 ms |
| Deferred | `R-44a9d8170d3a4091` | Bound each tmux reattachment attempt separately from overall reconnect | 15,000 ms per attempt |
| Deferred | `R-432ae1bae640b583` | Poll for a restored tmux session | 150 ms |
| Deferred | `R-517b49b965a1f995` | Cap attachment polling intervals | 1000 ms |
| Deferred | `R-4d9c25fa44bc2673` | Bound the tmux attachment wait | 15000 ms |
| Deferred | `R-bd8bc81d394b8347` | Guard reuse of recently closed session identifiers | 10000 ms |
| Deferred | `R-88bd9def03471976` | Back off repeated loss of the same session | 1000, 2000, 4000, 8000, 15000, 30000 ms |
| Deferred | `R-cc00b72235847e05` | Cap status retries at the remaining recovery budget | 250, 500, 1000, 2000, 4000, 8000, 15000, 30000 ms |
| Deferred | `R-93256799f2e902a8` | Offer SSH pane recovery within the bounded tmux reconnect flow. | 30000 ms grace |
| Deferred | `R-788433c93f828b86` | Let explicit reconnect replace an old background attempt | 5000 ms |
| Deferred | `R-cc83ae778fda9837` | Use bounded jitter for repeated brief connections and count failed handshakes separately. | Flaps capped at 5000 ms, failed attempts use 1000/2000/5000/5000/10000/10000/10000/30000/30000 ms |
| Deferred | `R-2ee4559bbe8da005` | Space initial SSH retries within the bounded reconnect plan. | 2000 ms |
| Deferred | `R-a8c5973fe967d3e2` | Recheck whether an SSH tmux launch session ended | 600000 ms |
| Deferred | `R-77f48eb4ba9f435a` | Show a disconnected SSH host before creating a workspace | SSH not connected |
| Deferred | `R-f67a754afd70110c` | Show SSH connection in progress | Connecting SSH... |
| Deferred | `R-47b674f07590ca21` | Describe tmux preparation during SSH startup | Preparing SSH connection... |
| Deferred | `R-b3ebfdc6e92d9beb` | Show the Machines reconnect countdown in creation | Reconnecting SSH... |
| Deferred | `R-f8f374b44f5003f0` | Identify exhausted reconnect attempts | SSH reconnection failed |
| Deferred | `R-a2fa608e9e735416` | Include the connection failure detail | SSH connection failed: {{message}} |
| Deferred | `R-bf556fc0f0e47c89` | Show server outages as a session recovery card | — |
| Deferred | `R-3a7d597f4156334b` | Present reconnect controls on the affected pane (additional presentation only) | — |
| Deferred | `R-49b44337930055e8` | Identify transport failure and offer reconnect | The SSH connection to {{value0}} failed. Connect again to continue this terminal session. |
| Deferred | `R-8ef89faead681e95` | Explain automatic tmux reattachment when available | Connecting to {{value0}}. This terminal will resume after the host is available. |
| Deferred | `R-6fd437c535af5561` | Confirm the SSH link is back | SSH is connected. |
| Deferred | `R-ebbfd2bc6afdb3f3` | Name the host blocking terminal access | This terminal is waiting for {{value0}}. Connect to continue this SSH session. |
| Deferred | `R-60442b1beec34677` | Title the SSH failure | SSH connection failed |
| Deferred | `R-26bc2162423b58a3` | Place the reconnect message over the affected terminal | — |
| Deferred | `R-658c7f9fa40771b0` | Combine recovery details and actions in a session card | — |
| Deferred | `R-90af5059c39d4335` | Place recovery actions on the affected session (additional presentation only) | — |
| Deferred | `R-f709f1118affe609` | Show terminal reattachment in progress | Reattaching terminal |
| Deferred | `R-deec800b9f16f0d3` | Explain automatic recovery after a stream closes | {{server}} closed this terminal's stream. Termplex is reattaching it automatically. |
| Deferred | `R-0f6f92512e84e9d3` | Show ongoing attachment after interruption | Reattaching terminal |
| Deferred | `R-72aa2303dde91e7b` | Name the machine being reattached | Termplex is reattaching this terminal to {{server}} automatically. |
| Deferred | `R-d81984029350f881` | Identify the host still awaited | Waiting for {{server}} |
| Deferred | `R-1c8f961766157590` | Explain when the tmux session can resume | Termplex reattaches this terminal when the server offers it again or the connection changes. Reconnect |
| Deferred | `R-a2ab4b098c84b684` | Show elapsed downtime | Down for {{duration}} |
| Deferred | `R-2ea9fc9ca91210cd` | Use a generic machine name when no label exists | the server |
| Deferred | `R-a8b5ba6a032d5dbd` | Identify an ended terminal stream | Remote terminal stream ended. |
| Deferred | `R-241f106e9ab92eaa` | Distinguish failed delivery from normal completion | Remote terminal stream failed. |
| Deferred | `R-847a2232b1e151a1` | Report the machine connection closing | Remote runtime connection closed. |
| Deferred | `R-23bace508fe9a24c` | Explain failed terminal input delivery | Remote terminal transport write failed. |
| Deferred | `R-3f1b052674ec896d` | Bound the reconnect display and offer manual retry | 180000 ms |
| Deferred | `R-5df1f405c5e93b82` | Block local creation while targeting a remote runtime | “Local terminal creation is unavailable while a remote runtime is active” |
| Deferred | `R-7def4bed8237d253` | Retain remote exit evidence for 2,000 ms | — |
| Deferred | `R-14fb9607946fbaa3` | Explain failed remote recovery in the selected host panel | “Remote terminal recovery snapshot failed.” |
| Deferred | `R-df6c825f7010aa56` | Cache confirmed absent panes for 15,000 ms | — |
| Deferred | `R-0971c8b7f2027851` | Allow 10,000 ms for pending attachment | — |
| Deferred | `R-20cec0a318797945` | Name the workspace when terminal startup fails | “Could not open a terminal for this workspace” |
| Deferred | `R-3eca5f1866a4c25b` | Show terminal creation failure | “Terminal creation failed” |
| Deferred | `R-14cc01625bc67cb7` | Bound multiplexer attachment lookup to 1,000 ms | — |
| Deferred | `R-083350e59d438fd4` | Limit secondary multiplexer query to 1,000 ms | — |

## P1-T03 — Identify the machine that owns sign-in

- [x] In HostPanel and PrepareHost, show the named host's CLI and sign-in checks. Distinguish installation, sign-in, unknown status and readiness. Offer Quick Terminal only on an eligible host, on request. Recheck after sign-in.
- [x] In CreateWorktreeDialog, explain which machine to fix and how. Test that local sign-in cannot authorize remote creation and Blank requires no CLI login. Keep host configuration and account selection unchanged.
- [x] Run the fake host and create tests, type checking and repository checks. Keep both languages in sync.

## P1-T04 — Isolate test homes and complete the fake account matrix

- [x] Give Cargo tests a private home, keep tool caches and Git configuration usable, remove inherited login overrides, and fail on any primary CLI folder or file in that home. Test the runner with synthetic inputs only.
- [x] Guard home lookup in shipped code. Route team launch and usage discovery through the existing account service and its test overrides.
- [x] Exercise System default, A and B for both providers, including live wrappers, helper launches and conversation resumption. Verify wrong-person reauthentication, cancelled or stale login and removal during launch without fallback. Keep the three-minute login limit.
- [x] Run the script, source guard, fake account and full repository checks. Real sign-ins and remote CI runs are separate. Do not change restart logic without a reproduced cause.

P4 passed locally on Windows with 26 script tests, 2,853 Rust tests (36 ignored), type checking, lint, formatting, traceability and 4,379 UI tests. Only Claude supports the headless helpers. Both providers ran through the picker, worker, shell wrappers, chat and terminal. M30-T07a remains open for two consecutive CI runs. The P1 race did not reproduce.

## P1-T09a — Isolate direct Cargo wrapper tests

- [x] Reproduce the System default wrapper mismatch with synthetic parent overrides under direct Cargo. Run both shells without those overrides in the test process only, preserving production inheritance and other concurrent tests.
- [x] Recheck the direct invocation, the isolated runner and full repository checks.

## P1-T09b — Give wrapper shells a private test profile

- [x] Prove inherited provider variables reach the old child with synthetic flags. Clear the child environment, allow only Windows runtime essentials, and use a disposable home and temp folder.
- [x] Keep the two shells active without a separate chat agent. Verify direct Cargo and isolated runner results before handoff.

## P1-T09 — Review and stop local sessions before switching (DC-68)

- [x] Test explicit selection and new Codex login with live local fake sessions. Review runs before changing a choice. Include hidden and busy sessions, preserve other providers and remote sessions, and refuse stale reviews or uncertain stops. Avoid implicit team reassignment.
- [x] Under the existing launch gate, snapshot ownership and validate it again before publishing the selection. Save conversation references and state, verify chat and terminal exits, block the switch if any stop fails, and retain the old selection on cancellation or failure.
- [x] Expose a separate account-switch-review event and confirmation through core, IPC and FakeApi. On success return individual resume choices with fresh starts clearly identified. Resume only approved, still-stopped sessions, once. Existing React screens are outside this task pending the UI rewrite.
- [x] Run targeted Rust and FakeApi tests, regenerate bindings and run full repository checks. No live credentials or remote interaction.
