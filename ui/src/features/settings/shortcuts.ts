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
  { combo: "Alt 1 / Alt 2 / Alt 3 / Alt 4 / Alt 5 / Alt 6 / Alt 7 / Alt 8 / Alt 9", labelKey: "settings.shortcut.session-number" },
  { combo: "Ctrl Shift 0", labelKey: "settings.shortcut.focus-sessions" },
  { combo: "Ctrl P", labelKey: "settings.shortcut.go-to-file" },
  { combo: "", labelKey: "settings.shortcut.new-claude-session" },
  { combo: "", labelKey: "settings.shortcut.new-codex-session" },
  { combo: "Ctrl Shift D", labelKey: "settings.shortcut.open-database" },
  // S-GL-4, S-SH-4 (M20-T27): the session tabs. Ctrl Tab is the previous recent tab outside a terminal; inside one it leaves it (S-GL-6).
  { combo: "Ctrl Shift ] / Ctrl Shift [", labelKey: "settings.shortcut.tab-cycle" },
  { combo: "Ctrl Tab / Ctrl Shift Tab", labelKey: "settings.shortcut.tab-recent" },
  { combo: "", labelKey: "settings.shortcut.close-tab" },
  { combo: "", labelKey: "settings.shortcut.nav-back" },
  { combo: "", labelKey: "settings.shortcut.nav-forward" },
  { combo: "Ctrl F", labelKey: "settings.shortcut.settings.search" },
];
