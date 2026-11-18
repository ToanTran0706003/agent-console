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
  { combo: "Ctrl Shift D", labelKey: "settings.shortcut.open-database" },
];
