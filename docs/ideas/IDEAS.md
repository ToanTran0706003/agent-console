# Ideas beyond Orca (for the user's review)

One line each: area | idea | why | size (S/M/L) | who noted it.


- Core | Kill every agent process tree through a Windows Job Object, so even an app crash leaves no claude/codex/node behind | reliability; today only a clean exit cleans up | S | Rust lead
- Changes | "Discard" of untracked files moves them to the Recycle Bin instead of deleting | the only destructive action in the app becomes undoable | S | Rust lead
- Sessions | Full-text search over all transcripts (SQLite FTS5, already bundled) from Ctrl K | find a past answer or command across sessions | M | Rust lead
- Chat | Auto-restart an agent that crashed mid-turn (once, with backoff) and resume its conversation, with a notice | fewer dead sessions after CLI crashes | M | Rust lead
- Support | "Export diagnostics" in Settings: logs + versions + redacted settings in one zip | fast bug reports without screenshots | S | Rust lead
- Chat | "Jump to latest" pill (with unseen-message count) when the user has scrolled up while the agent streams | long transcripts: the user loses the live tail and cannot tell new output arrived | S | UI lead
- Sidebar | Keyboard row navigation in the session list (Up/Down, Enter opens, F2 renames, Del asks to delete), roving tabindex | a dense developer tool should be fully drivable without the mouse; today every row is a separate Tab stop | S | UI lead
- Composer | Chip sizes measured from the real font (canvas measureText) instead of character count | exact longest-option width in every locale; char count is a close proxy only | S | UI lead
- Details | Collapse the Details overlay (<1100 px) on Esc and on click outside, with focus returned to the header toggle | overlay mode should behave like a drawer | S | UI lead
