import type { Key } from "../../i18n";

export const SHORTCUTS: { combo: string; labelKey: Key }[] = [
  { combo: "Ctrl K", labelKey: "settings.shortcut.palette" },
  { combo: "Ctrl N", labelKey: "settings.shortcut.create" },
  { combo: "Ctrl B", labelKey: "settings.shortcut.sidebar" },
  { combo: "Ctrl Shift G", labelKey: "settings.shortcut.changes" },
  { combo: "Esc", labelKey: "settings.shortcut.escape" },
  { combo: "Enter", labelKey: "settings.shortcut.send" },
  { combo: "Ctrl Enter", labelKey: "settings.shortcut.steer" },
  { combo: "A / D", labelKey: "settings.shortcut.permission" },
  { combo: "J / K", labelKey: "settings.shortcut.panes" },
  { combo: "R / Enter", labelKey: "settings.shortcut.reply" },
  { combo: "O", labelKey: "settings.shortcut.open" },
  { combo: "Ctrl Shift ArrowUp / Ctrl Shift ArrowDown", labelKey: "settings.shortcut.session-cycle" },
  // M28-T09: Ctrl 1–9 opens the workspace of the n-th session in sidebar order (Alt 1–9 became the tabs')
  { combo: "Ctrl 1 / Ctrl 2 / Ctrl 3 / Ctrl 4 / Ctrl 5 / Ctrl 6 / Ctrl 7 / Ctrl 8 / Ctrl 9", labelKey: "settings.shortcut.session-number" },
  { combo: "Ctrl Shift 0", labelKey: "settings.shortcut.focus-sessions" },
  { combo: "Ctrl P", labelKey: "settings.shortcut.go-to-file" },
  { combo: "", labelKey: "settings.shortcut.new-claude-session" },
  { combo: "", labelKey: "settings.shortcut.new-codex-session" },
  { combo: "Ctrl Shift D", labelKey: "settings.shortcut.open-database" },
  // S-GL-4, S-SH-4 (M20-T27, M28-T09): the open workspace's tabs. Ctrl Tab shows the tabs by recent use outside a terminal; inside
  // one it leaves it (S-GL-6). Alt 1–9 picks tab n.
  { combo: "Ctrl Shift ] / Ctrl Shift [", labelKey: "settings.shortcut.tab-cycle" },
  { combo: "Ctrl Tab / Ctrl Shift Tab", labelKey: "settings.shortcut.tab-recent" },
  { combo: "Alt 1 / Alt 2 / Alt 3 / Alt 4 / Alt 5 / Alt 6 / Alt 7 / Alt 8 / Alt 9", labelKey: "settings.shortcut.tab-number" },
  { combo: "", labelKey: "settings.shortcut.close-tab" },
  // M28-T08: Ctrl W closes the file or diff tab on screen, outside a terminal (there it stays the shell's)
  { combo: "Ctrl W", labelKey: "settings.shortcut.close-file-tab" },
  // M28-T09: the open workspace's last closed tab comes back; nothing wakes
  { combo: "Ctrl Shift T", labelKey: "settings.shortcut.reopen-tab" },
  { combo: "", labelKey: "settings.shortcut.nav-back" },
  { combo: "", labelKey: "settings.shortcut.nav-forward" },
  { combo: "", labelKey: "settings.shortcut.pin-tab" },
  { combo: "", labelKey: "settings.shortcut.move-tab-left" },
  { combo: "", labelKey: "settings.shortcut.move-tab-right" },
  { combo: "", labelKey: "settings.shortcut.new-tab" },
  // M27-T02: a new terminal tab in the open workspace, for the session of its active tab (the reference app's Mod+T)
  { combo: "Ctrl T", labelKey: "settings.shortcut.new-terminal" },
  { combo: "Ctrl F", labelKey: "settings.shortcut.settings.search" },
  { combo: "Ctrl Shift B", labelKey: "settings.shortcut.board" },
];
