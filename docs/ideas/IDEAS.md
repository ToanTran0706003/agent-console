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
- Preview | `?scenario=slow` in the browser preview: every fake call waits 800 ms, so loading states get designed and reviewed like the others | UI_AUDIT_2 could not see a single skeleton or spinner | S | UI lead
- Onboarding | After "Bắt đầu" on an empty install, open the Add project picker straight away and then the create dialog with that project, so the first session is two clicks from first launch | first-run time to value | S | UI lead
- Sidebar | Per-project "Hiện thêm N phiên" remembers its state across restarts and auto-expands when one of the hidden sessions needs attention | a capped list must never hide a session that is waiting for the user | S | UI lead
- Errors | One shared error-state component (icon, one-line title, raw detail in mono, Try again) used by Changes, Files, ledger and usage, with "Sao chép chi tiết" | every failure looks the same and can be reported | S | UI lead
- Grid | Parallel-view cards size to their content (min height) and the grid packs them, instead of equal tall cards that are mostly empty at 1920 | more sessions visible at once on large screens | M | UI lead
- Window | Tray icon and "Thu nhỏ xuống khay khi đóng" (Orca appearance.12, Windows, off by default): closing the window while sessions run hides it to the tray (menu Mở / Thoát) instead of quitting | today closing the window stops every running agent turn and terminal | M | Rust lead
- Tests | Testing builds never fall back to the `claude` / `codex` found on PATH: a chat session started in a test fails with a clear error unless the test sets claude_path | a test that creates a chat session through Core::open starts the user's real CLI with the user's config; 500 of them ran the machine out of memory on 18/11 | S | Rust lead
