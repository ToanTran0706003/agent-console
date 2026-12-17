import type { TerminalSettings } from "../../../../bindings/TerminalSettings";
import type { SettingsEntry } from "../../../settingsSections";

type NumberKey = { [K in keyof TerminalSettings]: TerminalSettings[K] extends number | null ? K : never }[keyof TerminalSettings];
type FlagKey = { [K in keyof TerminalSettings]: TerminalSettings[K] extends boolean ? K : never }[keyof TerminalSettings];
export const numbers: { key: NumberKey; group: string; min: number; max: number; integer?: boolean }[] = [
  { key: "font_size", group: "typography", min: 10, max: 24, integer: true },
  { key: "line_height", group: "typography", min: 1, max: 3 },
  { key: "scroll_sensitivity", group: "scrolling", min: 0, max: 100 },
  { key: "fast_scroll_sensitivity", group: "scrolling", min: 0, max: 100 },
  { key: "padding_x", group: "layout", min: 0, max: 64, integer: true },
  { key: "padding_y", group: "layout", min: 0, max: 64, integer: true },
  { key: "max_terminals", group: "limits", min: 1, max: 1024, integer: true },
];
export const flags: { key: FlagKey; group: string }[] = [
  { key: "cursor_blink", group: "cursor" }, { key: "scroll_on_input", group: "scrolling" },
  { key: "copy_on_select", group: "clipboard" }, { key: "copy_trims_gutter", group: "clipboard" },
  { key: "right_click_paste", group: "clipboard" }, { key: "middle_click_paste", group: "clipboard" },
  { key: "allow_osc52", group: "clipboard" }, { key: "select_without_shift", group: "clipboard" }, { key: "use_separate_light", group: "colours" },
  { key: "bell_notify", group: "attention" },
];
export const colourSlots = ["foreground", "background", "cursor", "cursorAccent", "selectionBackground", "selectionForeground",
  "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white", "brightBlack", "brightRed", "brightGreen", "brightYellow", "brightBlue", "brightMagenta", "brightCyan", "brightWhite"] as const;
const rowKeys = ["font_family", "font_weight", "font_weight_bold", ...numbers.map(n => n.key), ...flags.map(f => f.key), "min_contrast", "cursor_style", "scrollback_preset", "word_separator", "theme_dark", "theme_light", "color_overrides", "gpu", "shell", "shell_path", "running"];
export const terminalEntries: SettingsEntry[] = rowKeys.map(key => ({ id: `terminal.${key}`, titleKey: `settings.t.${key}`,
  descKey: `settings.t.${key}Description`,
  keywords: [key.replaceAll("_", " "), "terminal", "cửa sổ lệnh", "phông chữ", "tiếng Việt", "Vietnamese", "clipboard", "bảng nhớ tạm"] }));
terminalEntries.push({ id: "terminal.powershell_version", titleKey: "settings.t.powerShellVersion", descKey: "settings.t.powerShellVersionDescription",
  keywords: ["PowerShell", "version", "phiên bản", "terminal"] });
export const hostSetting = { id: "terminal.keep_terminals_running", titleKey: "m34.keepTerminalsRunning", descKey: "m34.keepTerminalsRunningDescription",
  keywords: ["keep terminals running", "local terminals", "giữ terminal", "đóng ứng dụng"] } satisfies SettingsEntry;
terminalEntries.push(hostSetting);
terminalEntries.push(...colourSlots.map(slot => ({ id: `terminal.color.${slot}`, titleKey: `settings.t.color.${slot}`, keywords: ["colour", "color", "màu", slot] })));
