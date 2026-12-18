import { SHORTCUTS } from "../../shortcuts";

const arrowGlyphs: Record<string, string> = { arrowup: "↑", arrowdown: "↓", arrowleft: "←", arrowright: "→" };
export const displayCombo = (combo: string) => combo.split("+").map(key => arrowGlyphs[key.toLowerCase()] ?? key).join("+");

/** Canonical identity for comparing existing call sites, persisted chords and recorder candidates. */
export function comboIdentity(combo: string): string {
  const parts = combo.toLowerCase().split("+");
  let key = parts.pop() ?? "";
  if (key === "esc") key = "escape";
  if (key === " ") key = "space";
  const modifiers = new Set(parts.map(part => part === "mod" ? "ctrl" : part));
  return [...["ctrl", "alt", "shift", "meta"].filter(part => modifiers.has(part)), key].join("+");
}

const keywords: Record<string, string[]> = {
  palette: ["command palette", "bảng lệnh", "tìm phiên dự án"],
  create: ["create worktree", "tạo worktree", "workspace"],
  sidebar: ["toggle sidebar", "thanh bên", "ẩn hiện"],
  board: ["sessions board", "all machines", "bảng phiên", "mọi máy"],
  changes: ["changes diff", "thay đổi", "mã nguồn"],
  escape: ["escape stop close", "dừng đóng", "hộp thoại"],
  send: ["send queue message", "gửi tin nhắn", "hàng chờ"],
  steer: ["steer running turn", "chen lượt", "đang chạy"],
  permission: ["allow deny permission", "cho phép từ chối", "quyền"],
  panes: ["previous next pane", "ô trước tiếp theo", "song song"],
  reply: ["focus reply", "nhập trả lời", "song song"],
  open: ["open session", "mở phiên", "song song"],
  "session-cycle": ["switch sessions", "previous next", "chuyển phiên trước sau"],
  "session-number": ["open numbered workspace", "jump by number", "mở không gian làm việc theo số"],
  "focus-sessions": ["focus sidebar cards", "session list", "chuyển tới danh sách phiên"],
  "go-to-file": ["quick open file", "find file", "tìm và mở tệp"],
  "new-claude-session": ["create Claude worktree", "new agent session", "tạo phiên Claude"],
  "new-codex-session": ["create Codex worktree", "new agent session", "tạo phiên Codex"],
  "open-database": ["open database", "mở cơ sở dữ liệu", "postgresql"],
  "tab-cycle": ["switch tab", "next previous tab", "chuyển tab trước sau"],
  "tab-recent": ["previous recent tab", "recently used tab", "về tab vừa dùng"],
  "tab-number": ["go to tab by number", "jump to tab", "chọn tab theo số"],
  "close-tab": ["close tab", "end session tab", "đóng tab phiên"],
  "close-file-tab": ["close file tab", "close diff tab", "close terminal tab", "đóng tab tệp", "đóng terminal"],
  "reopen-tab": ["reopen closed tab", "undo close tab", "mở lại tab vừa đóng"],
  "nav-back": ["back tab", "navigation history", "quay lại tab"],
  "nav-forward": ["forward tab", "navigation history", "tiến tới tab"],
  "pin-tab": ["pin tab", "unpin tab", "ghim tab"],
  "move-tab-left": ["move tab left", "reorder tabs", "dời tab sang trái"],
  "move-tab-right": ["move tab right", "reorder tabs", "dời tab sang phải"],
  "new-tab": ["new tab", "tab search", "tìm tab mới"],
  "new-terminal": ["new terminal tab", "open a shell", "terminal mới"],
  "settings.search": ["search settings", "find settings", "tìm cài đặt", "tìm trong cài đặt"],
};

const groups: Partial<Record<string, "chat" | "panes" | "agents">> = {
  send: "chat", steer: "chat", permission: "chat",
  panes: "panes", reply: "panes", open: "panes",
  "new-claude-session": "agents", "new-codex-session": "agents",
};

export const shortcutActions = SHORTCUTS.map((row, index) => {
  const id = row.labelKey.slice("settings.shortcut.".length);
  return {
    id, labelKey: id === "session-number" ? "settings.look16.sessionNumber" : row.labelKey, rowId: `shortcut.${index}`,
    defaults: row.combo ? row.combo.split(" / ").map(combo => combo.replaceAll(" ", "+")) : [],
    group: groups[id] ?? ("global" as const),
    keywords: [row.combo, ...(keywords[id] ?? [])].filter(Boolean),
    // the composer handles Enter / Ctrl+Enter itself; until it reads bindings these rows are shown, not rebound
    fixed: id === "send" || id === "steer",
  };
});

export type ShortcutAction = typeof shortcutActions[number];
export const effectiveBindings = (action: ShortcutAction, bindings: Record<string, string[] | undefined>): string[] => bindings[action.id] ?? action.defaults;

/** Interface zoom: `App.tsx` registers these chords itself, so it has no row. It still owns them, so no row can take them (zoom reset would die). */
const zoom: ShortcutAction = { id: "zoom", labelKey: "settings.k.zoom", rowId: "", defaults: ["mod+=", "mod+-", "mod+0"], group: "global", keywords: [], fixed: true };

export function conflictingActions(action: ShortcutAction, combos: string[], bindings: Record<string, string[] | undefined>): ShortcutAction[] {
  const identities = new Set(combos.map(comboIdentity));
  return [...shortcutActions, zoom].filter(other => other.id !== action.id && effectiveBindings(other, bindings).some(combo => {
    const identity = comboIdentity(combo);
    if (!identities.has(identity)) return false;
    // Enter already has contextual defaults (chat send / grid reply). Do not flag that shipped mapping.
    return !(action.group !== other.group && action.defaults.some(value => comboIdentity(value) === identity) && other.defaults.some(value => comboIdentity(value) === identity));
  }));
}

/** The recorder accepts portable modified chords, navigation keys and function keys, never OS-reserved chords. */
export function recordedCombo(event: KeyboardEvent): string | null {
  if (["Control", "Alt", "Shift", "Meta", "AltGraph"].includes(event.key)) return null;
  const digit = /^Digit([0-9])$/.exec(event.code)?.[1];
  const key = digit ?? (event.key === " " ? "Space" : event.key.length === 1 ? event.key.toUpperCase() : event.key);
  const ctrl = event.ctrlKey, alt = event.altKey, meta = event.metaKey, shift = event.shiftKey;
  if (event.getModifierState("AltGraph") || (ctrl && alt && key === "Delete") || (alt && (["Tab", "F4"].includes(key) || /^Numpad[0-9]$/.test(event.code))) || (ctrl && shift && key === "Escape") || (meta && ["L", "D", "Tab"].includes(key))) return "";
  const named = /^(Enter|Tab|Space|Delete|Insert|Home|End|PageUp|PageDown|ArrowUp|ArrowDown|ArrowLeft|ArrowRight|F([1-9]|1[0-9]|2[0-4]))$/.test(key);
  if ((!ctrl && !alt && !meta && !named) || (!named && !/^\S$/u.test(key)) || key === "+") return "";
  return [ctrl && "Ctrl", alt && "Alt", shift && "Shift", meta && "Meta", key].filter(Boolean).join("+");
}
