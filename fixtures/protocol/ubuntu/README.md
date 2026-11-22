# Ubuntu protocol fixtures

- `sudo-l-root.txt`: synthetic, unproven until M13-T01. Ubuntu 22.04/24.04 root check sections; demo identity only.
- `sudo-l-nopasswd.txt`: synthetic, unproven until M13-T01. Ubuntu 22.04/24.04 successful `sudo -n -l reboot` command-only output wrapped in check sections; demo identity only.
- `sudo-l-password.txt`: synthetic, unproven until M13-T01. Ubuntu 22.04/24.04 noninteractive password-required diagnostic in check sections; demo identity only.
- `sudo-l-denied.txt`: synthetic, unproven until M13-T01. Ubuntu 22.04/24.04 denied command diagnostic in check sections; demo names only.

- `conversation-claude-2204.json`: synthetic, unproven until M13-T01. Ubuntu 22.04 Claude transcript layout, newest first, with file contents (JSON lines) for the `FIND_CONVERSATION_SCRIPT` tests: the newest transcript of the shared project folder belongs to the colliding path `a-b` (`/` and `.` both encode to `-`), plus a file name with a dash in place of a hex digit, a non-UUID file name, a file without a top-level `cwd`, a first line whose only `cwd` is nested, and an older matching transcript whose name sorts before the newest one (mtime, not name, decides). The tests build this tree under a temporary `HOME` (mtimes newest first) and run the real script; demo paths only.
- `conversation-codex-2404.json`: synthetic, unproven until M13-T01. Ubuntu 24.04 Codex rollouts, newest first, with file contents: the newest rollout has another cwd on line 1 and a matching `session_meta` on line 2 (never read); an older matching rollout whose path sorts before the newest one; expected finder stdout. Demo paths only.

- `health-2404.txt`: synthetic, unproven until M13-T01. Documented Ubuntu 24.04 health formats; demo names only.
- `health-2204.txt`: synthetic, unproven until M13-T01. Documented Ubuntu 22.04 health formats; demo names only.
- `windows-boot-reg.txt`: synthetic, unproven until M13-T01. Windows registry boot-counter output for the combined WSL boot id; demo counter only.
