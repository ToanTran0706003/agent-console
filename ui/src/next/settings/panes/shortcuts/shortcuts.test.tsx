import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { setLanguage, t } from "../../../../i18n";
import { useSettings } from "../../../../state/settings";
import { useUi } from "../../../../state/ui";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../../Settings";
import { settingsRegistry } from "../../../../features/settings/registry";
import css from "./shortcuts.css?raw";
import settingsCss from "../../../../features/settings/settings.css?raw";
import primitiveCss from "../../../../ui/primitives.css?raw";
import en from "../../../../i18n/settings/k.en";
import viCopy from "../../../../i18n/settings/k.vi";
import App from "../../../../app/App";
import { FakeApi } from "../../../../ipc/fake";
import { shortcutActions } from "./actions";
import { useHotkey } from "../../../../ui/hotkeys";
import { keybindingMessage, parentFolder } from "./index";
import type { KeybindingsReload } from "../../../../bindings/KeybindingsReload";

beforeEach(() => setLanguage("en"));

// S-VI-12
it.each(["en", "vi"] as const)("shortcuts_render_as_table (%s)", async language => {
  setLanguage(language);
  renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await screen.findByRole("button", { name: t("settings.k.file.reload") });
  const table = screen.getByRole("table", { name: t("settings.section.shortcuts") });
  expect(screen.getAllByRole("table")).toHaveLength(1);
  expect(within(table).getAllByRole("columnheader").map(cell => cell.textContent)).toEqual(
    language === "en" ? ["Command", "Key", "Actions"] : ["Lệnh", "Phím", "Thao tác"],
  );
  expect(table.querySelectorAll("tr[data-row]")).toHaveLength(shortcutActions.length);
  for (const action of shortcutActions) expect(table.querySelectorAll(`[data-row="${action.rowId}"]`)).toHaveLength(1);
  expect(screen.queryByRole("heading", { name: language === "en" ? "Keyboard shortcuts" : "Phím tắt bàn phím", level: 3 })).toBeNull();
  for (const cell of within(table).getAllByRole("columnheader")) expect(cell.querySelector(".section-label")).not.toBeNull();
  expect(within(table).getAllByRole("columnheader")[2]!.querySelector(".sr-only")).not.toBeNull();
  for (const heading of within(table).getAllByRole("heading", { level: 3 })) expect(heading).toHaveClass("section-label");
  expect(within(table).getByText("Ctrl+Shift+G")).toBeVisible();
});

// S-VI-12
it.each(["en", "vi"] as const)("row_actions_on_hover_and_focus (%s)", async language => {
  setLanguage(language);
  const api = new FakeApi();
  api.seed.settings.shortcuts.bindings.palette = ["Ctrl+Alt+K"];
  const { user, container } = renderWithApi(<><style>{css}</style><SettingsPage initialSection="shortcuts" /></>, api);
  const action = shortcutActions.find(action => action.id === "palette")!;
  const label = t(action.labelKey);
  const edit = await screen.findByRole("button", { name: t("settings.k.changeFor", { action: label }) });
  const row = container.querySelector(`[data-row="${action.rowId}"]`)!;
  const actions = row.querySelector(".shortcuts-row-actions");
  expect(actions).not.toBeNull();
  expect(getComputedStyle(actions!)).toHaveProperty("opacity", "0");
  expect(css).toMatch(/tr:hover[^{}]*\.shortcuts-row-actions[^{}]*\{[^}]*opacity:\s*1/);
  expect(css).toMatch(/tr:focus-within[^{}]*\.shortcuts-row-actions[^{}]*\{[^}]*opacity:\s*1/);
  const reset = within(actions as HTMLElement).getByRole("button", { name: t("settings.k.resetFor", { action: label }) });
  const clear = within(actions as HTMLElement).getByRole("button", { name: t("settings.k.disableFor", { action: label }) });
  const add = within(actions as HTMLElement).getByRole("button", { name: t("settings.k.addBinding", { action: label }) });
  const remove = within(row as HTMLElement).getByRole("button", { name: t("settings.k.removeBinding", { action: label, combo: "Ctrl+Alt+K" }) });
  expect(add).toHaveClass("btn-icon-xs");
  expect(add).toHaveTextContent("");
  expect(getComputedStyle(remove).opacity).toBe("0");
  expect(css).toMatch(/tr:hover[^{}]*\.shortcuts-remove[^{}]*\{[^}]*opacity:\s*1/);
  expect(css).toMatch(/tr:focus-within[^{}]*\.shortcuts-remove[^{}]*\{[^}]*opacity:\s*1/);
  act(() => remove.focus());
  await user.tab();
  expect(add).toHaveFocus();
  await user.tab();
  expect(edit).toHaveFocus();
  expect(actions).toContainElement(edit);
  edit.focus();
  await user.tab();
  expect(reset).toHaveFocus();
  await user.tab({ shift: true });
  expect(edit).toHaveFocus();
  await user.tab();
  await user.tab();
  expect(clear).toHaveFocus();
});

// S-VI-12 (M28-T09: Alt 1–9 is the tab row now; Ctrl 1–9 the workspace row, numbered the same way)
it.each(["en", "vi"] as const)("alt_digits_are_one_row (%s)", async language => {
  setLanguage(language);
  const { container } = renderWithApi(<><style>{css}</style><SettingsPage initialSection="shortcuts" /></>);
  const action = shortcutActions.find(action => action.id === "tab-number")!;
  fireEvent.click(await screen.findByRole("button", { name: t("settings.k.changeFor", { action: t(action.labelKey) }) }));
  const row = container.querySelector(`[data-row="${action.rowId}"]`)!;
  expect(row.tagName).toBe("TR");
  expect(container.querySelectorAll(`[data-row="${action.rowId}"]`)).toHaveLength(1);
  expect(getComputedStyle(row.querySelector(".shortcuts-combos")!)).toHaveProperty("flexDirection", "row");
  for (let digit = 1; digit <= 9; digit++) {
    expect(within(row as HTMLElement).getByRole("button", { name: t("settings.k.editBinding", { action: t(action.labelKey), combo: `Alt+${digit}` }) })).toBeEnabled();
  }
  if (language === "vi") expect(row).toHaveTextContent("Chọn tab 1–9");
});

// S-VI-12
it.each(["en", "vi"] as const)("alt_digits_compact_at_rest (%s)", async language => {
  setLanguage(language);
  const api = new FakeApi();
  api.seed.settings.shortcuts.bindings["tab-number"] = Array.from({ length: 9 }, (_, index) => `alt+${index + 1}`);
  const { user, container } = renderWithApi(<SettingsPage initialSection="shortcuts" />, api);
  const action = shortcutActions.find(action => action.id === "tab-number")!;
  const edit = await screen.findByRole("button", { name: t("settings.k.changeFor", { action: t(action.labelKey) }) });
  const row = container.querySelector(`[data-row="${action.rowId}"]`)!;
  const compact = () => {
    expect(row.querySelectorAll("kbd")).toHaveLength(1);
    expect(row.querySelector("kbd")).toHaveTextContent("Alt+1 … Alt+9");
    expect(row.querySelectorAll(".shortcuts-combo-trigger")).toHaveLength(0);
  };
  compact();
  await user.click(edit);
  expect(row.querySelectorAll(".shortcuts-combo-trigger")).toHaveLength(9);
  expect(edit).toHaveAttribute("aria-expanded", "true");
  expect(edit).toHaveAttribute("aria-pressed", "false");
  await user.keyboard("{Escape}");
  compact();
  expect(container.querySelector(".shortcuts-pane")).toBeVisible();
  await user.click(edit);
  await user.click(screen.getByRole("searchbox", { name: t("settings.k.find") }));
  compact();
  await user.click(edit);
  await user.click(within(row as HTMLElement).getByRole("button", { name: t("settings.k.editBinding", { action: t(action.labelKey), combo: "alt+5" }) }));
  await user.keyboard("{Escape}");
  compact();
  await user.click(edit);
  await user.click(within(row as HTMLElement).getByRole("button", { name: t("settings.k.editBinding", { action: t(action.labelKey), combo: "alt+5" }) }));
  await user.click(screen.getByRole("searchbox", { name: t("settings.k.find") }));
  compact();
  expect(api.calls.filter(call => call.name === "settingsSet")).toHaveLength(0);
});

// S-VI-12, S-SE-6
it.each(["en", "vi"] as const)("alt_digit_slot_edits_alone (%s)", async language => {
  setLanguage(language);
  const api = new FakeApi();
  api.seed.settings.shortcuts.bindings.palette = ["Ctrl+Alt+K"];
  api.seed.settings.shortcuts.terminal_policy = "terminal_first";
  const { user, container } = renderWithApi(<SettingsPage initialSection="shortcuts" />, api);
  const action = shortcutActions.find(action => action.id === "tab-number")!;
  const label = t(action.labelKey);
  await user.click(await screen.findByRole("button", { name: t("settings.k.changeFor", { action: label }) }));
  const row = container.querySelector(`[data-row="${action.rowId}"]`)!;
  const slot = within(row as HTMLElement).getByRole("button", { name: t("settings.k.editBinding", { action: label, combo: "Alt+5" }) });
  await user.click(slot);
  expect(slot).toHaveFocus();
  api.failNext("settingsSet", "slot save refused");
  fireEvent.keyDown(window, { key: "F5", ctrlKey: true, shiftKey: true });
  expect(await screen.findByRole("alert")).toHaveTextContent("slot save refused");
  expect(row).toBeInTheDocument();
  expect(useSettings.getState().settings?.shortcuts.bindings["tab-number"]).toBeUndefined();
  expect(row.querySelectorAll(".shortcuts-combo-trigger")).toHaveLength(9);
  fireEvent.keyDown(window, { key: "F5", ctrlKey: true, shiftKey: true });
  const expected = action.defaults.map((combo, index) => index === 4 ? "Ctrl+Shift+F5" : combo);
  await waitFor(() => expect(useSettings.getState().settings?.shortcuts).toEqual({ terminal_policy: "terminal_first", bindings: { palette: ["Ctrl+Alt+K"], "tab-number": expected } }));
  await user.click(screen.getByRole("searchbox", { name: t("settings.k.find") }));
  expect(row.querySelectorAll(".shortcuts-combo-trigger")).toHaveLength(9);
  for (const combo of expected) expect(within(row as HTMLElement).getByRole("button", { name: t("settings.k.editBinding", { action: label, combo }) })).toBeEnabled();
  expect(row.querySelector("th")).not.toHaveTextContent(t("settings.k.modified"));
  expect(row.querySelector("td")).toHaveTextContent(t("settings.k.modified"));
});

// S-VI-12, S-SE-2
it.each([
  { language: "en", focus: "edit" }, { language: "vi", focus: "edit" },
  { language: "en", focus: "slot" }, { language: "vi", focus: "slot" },
] as const)("alt_slots_escape_keeps_settings ($language/$focus)", async ({ language, focus }) => {
  setLanguage(language);
  const { user, container } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  act(() => useUi.setState({ view: "settings" }));
  const action = shortcutActions.find(action => action.id === "tab-number")!;
  const edit = await screen.findByRole("button", { name: t("settings.k.changeFor", { action: t(action.labelKey) }) });
  await user.click(edit);
  const row = container.querySelector(`[data-row="${action.rowId}"]`)!;
  expect(row.querySelectorAll(".shortcuts-combo-trigger")).toHaveLength(9);
  if (focus === "slot") act(() => (row.querySelector(".shortcuts-combo-trigger") as HTMLButtonElement).focus());
  expect(edit).toHaveAttribute("aria-pressed", "false");
  await user.keyboard("{Escape}");
  expect(useUi.getState().view).toBe("settings");
  expect(container.querySelector(".shortcuts-pane")).toBeVisible();
  expect(row.querySelectorAll("kbd")).toHaveLength(1);
  expect(row.querySelector("kbd")).toHaveTextContent("Alt+1 … Alt+9");
  expect(edit).toHaveFocus();
  await user.keyboard("{Escape}");
  expect(useUi.getState().view).toBe("chat");
});

// S-VI-12
it.each(["en", "vi"] as const)("filter_by_key (%s)", async language => {
  setLanguage(language);
  const { user, container } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  const query = await screen.findByRole("searchbox", { name: t("settings.k.find") });
  await user.type(query, "Ctrl+Shift+↑");
  const cycle = shortcutActions.find(action => action.id === "session-cycle")!;
  expect(container.querySelector(`[data-row="${cycle.rowId}"]`)).toBeVisible();
  expect(container.querySelectorAll("tr[data-row]:not([hidden])")).toHaveLength(1);
  await user.clear(query);
  await user.type(query, "Alt+9");
  const numbered = shortcutActions.find(action => action.id === "tab-number")!;
  expect(container.querySelector(`[data-row="${numbered.rowId}"]`)).toBeVisible();
  expect(container.querySelectorAll("tr[data-row]:not([hidden])")).toHaveLength(1);
});

// S-SE-6
it.each([
  ["unknown shortcut action: custom.action", "The shortcut action wasn't recognized", "Không nhận ra thao tác gắn với phím tắt"],
  ["invalid shortcut combo: Ctrl+Bad", "The shortcut combination is invalid", "Tổ hợp phím tắt không hợp lệ"],
  ["bindings must be an array of shortcut strings", "Bindings must be an array of shortcut strings.", "Danh sách phím tắt phải là một mảng các chuỗi tổ hợp phím."],
  ["bindings must be an object", "Bindings must be an object.", "Các phím tắt phải được khai báo dưới dạng đối tượng."],
  ["terminal_policy must be app_first or terminal_first", "Terminal priority must be app_first or terminal_first.", "Thứ tự ưu tiên terminal phải là app_first hoặc terminal_first."],
  ["could not read keybindings file: Access denied: C:\\keys.json", "Couldn't read the shortcuts file", "Không đọc được tệp phím tắt"],
  ["could not parse keybindings file: expected object: line 2", "The shortcuts file has an invalid format", "Tệp phím tắt không đúng định dạng"],
  ["keybindings file must contain a JSON object", "The keybindings file must contain a JSON object.", "Tệp phím tắt phải chứa một đối tượng JSON."],
  ["keybindings file is larger than 256 KiB", "The keybindings file is larger than 256 KiB.", "Tệp phím tắt vượt quá 256 KiB."],
  ["unrecognized backend message", "unrecognized backend message", "unrecognized backend message"],
])("localizes the keybindings message %s in both languages", (message, english, vietnamese) => {
  expect(keybindingMessage(message, t)).toBe(english);
  setLanguage("vi");
  expect(keybindingMessage(message, t)).toBe(vietnamese);
});

// S-SE-6
it.each([
  ["C:\\Users\\you\\keybindings.json", "C:\\Users\\you"],
  ["C:/Users/you/keybindings.json", "C:/Users/you"],
  ["C:\\keybindings.json", "C:\\"],
  ["/keybindings.json", "/"],
  ["keybindings.json", "."],
])("parent folder of %s is %s", (path, parent) => {
  expect(parentFolder(path)).toBe(parent);
});

// S-SE-6
it.each(["C:\\Users\\you\\keybindings.json", "C:/Users/you/keybindings.json"])("shows the file path and opens and reveals %s", async path => {
  const api = new FakeApi();
  vi.spyOn(api, "keybindingsPath").mockResolvedValue(path);
  const { user, container } = renderWithApi(<SettingsPage initialSection="shortcuts" />, api);
  await waitFor(() => expect(container.querySelector(".shortcuts-file-path")).toHaveTextContent(path));
  const displayedPath = container.querySelector(".shortcuts-file-path")!;
  expect(displayedPath).not.toHaveAttribute("title");
  expect(displayedPath.querySelectorAll("wbr")).toHaveLength(3);
  for (const boundary of displayedPath.querySelectorAll("wbr")) expect(boundary.previousSibling?.textContent).toMatch(/[\\/]$/);
  expect(displayedPath.lastElementChild).toHaveTextContent("keybindings.json");
  expect(screen.queryByRole("heading", { name: "Keyboard shortcuts", level: 3 })).toBeNull();
  expect(screen.getByRole("heading", { name: "Shortcuts", level: 2 })).toBeVisible();
  expect(screen.getByRole("heading", { name: "Global", level: 3 })).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Open" }));
  await user.click(screen.getByRole("button", { name: "Reveal" }));
  expect(api.calls).toContainEqual({ name: "openInEditor", args: [path] });
  expect(api.calls).toContainEqual({ name: "openFolder", args: [parentFolder(path)] });
  expect(api.keybindingsPath).toHaveBeenCalledTimes(1);
});

// S-SE-6
it("reload clears the result, stays busy, reports success, and keeps focus", async () => {
  const api = new FakeApi();
  const { user } = renderWithApi(<SettingsPage initialSection="shortcuts" />, api);
  const reload = await screen.findByRole("button", { name: "Reload" });
  const status = screen.getByRole("status");
  expect(status).toBeEmptyDOMElement();
  await user.click(reload);
  expect(await screen.findByText("Reloaded: 0 applied.")).toHaveAttribute("role", "status");
  expect(screen.getByRole("status")).toBe(status);
  let finish!: (value: KeybindingsReload) => void;
  vi.spyOn(api, "keybindingsReload").mockImplementation(() => new Promise(resolve => { finish = resolve; }));
  await user.click(reload);
  expect(reload).toBeDisabled();
  expect(reload).toHaveAttribute("aria-busy", "true");
  expect(screen.queryByText("Reloaded: 0 applied.")).toBeNull();
  expect(status).toBeEmptyDOMElement();
  await act(async () => finish({ applied: 2, invalid: [] }));
  expect(await screen.findByText("Reloaded: 2 applied.")).toHaveAttribute("aria-live", "polite");
  expect(reload).toBeEnabled();
  expect(reload).toHaveFocus();
  expect(screen.queryByRole("alert")).toBeNull();
});

// S-SE-6
it("reload lists every issue and rejected errors preserve bindings", async () => {
  const api = new FakeApi();
  api.keybindingsReloadResult = { applied: 1, invalid: [
    { action: "palette", binding: "Bad", reason: "invalid shortcut combo: Bad" },
    { action: null, binding: null, reason: "bindings must be an object" },
  ] };
  const before = structuredClone(api.seed.settings.shortcuts);
  const { user } = renderWithApi(<SettingsPage initialSection="shortcuts" />, api);
  const reload = await screen.findByRole("button", { name: "Reload" });
  await user.click(reload);
  const status = await screen.findByText("1 applied, 2 not applied:");
  const region = status.closest('[role="status"]') as HTMLElement;
  expect(region).toHaveAttribute("aria-live", "polite");
  const issues = within(region).getAllByRole("listitem");
  expect(issues).toHaveLength(2);
  expect(issues[0]).toHaveTextContent("palette — Bad: The shortcut combination is invalid");
  expect(issues[1]).toHaveTextContent("(file): Bindings must be an object.");
  act(() => setLanguage("vi"));
  expect(issues[0]).toHaveTextContent("palette — Bad: Tổ hợp phím tắt không hợp lệ");
  expect(issues[1]).toHaveTextContent("(tệp): Các phím tắt phải được khai báo dưới dạng đối tượng.");
  api.failNext("keybindingsReload", "could not parse keybindings file: bad JSON");
  await user.click(reload);
  const error = await screen.findByRole("alert");
  expect(error.querySelector("strong")).toHaveTextContent("Tệp phím tắt không đúng định dạng");
  expect(error.querySelector(".raw-detail")).toHaveTextContent("bad JSON");
  expect(screen.queryByText("1 applied, 2 not applied:")).toBeNull();
  expect(api.seed.settings.shortcuts).toEqual(before);
  expect(reload).toHaveFocus();
});

// S-SE-6
it.each(["Open", "Reveal"])("%s failures are inline alerts", async name => {
  const api = new FakeApi();
  api.failNext(name === "Open" ? "openInEditor" : "openFolder", "file action failed");
  const { user } = renderWithApi(<SettingsPage initialSection="shortcuts" />, api);
  await waitFor(() => expect(screen.getByRole("button", { name })).toBeEnabled());
  await user.click(screen.getByRole("button", { name }));
  expect(await screen.findByRole("alert")).toHaveTextContent("file action failed");
});

// S-SE-6
it("reserves path height while loading and allows reload after path failure", async () => {
  const api = new FakeApi();
  let fail!: (error: Error) => void;
  vi.spyOn(api, "keybindingsPath").mockImplementation(() => new Promise((_, reject) => { fail = reject; }));
  renderWithApi(<SettingsPage initialSection="shortcuts" />, api);
  await screen.findByRole("button", { name: "Reload" });
  expect(document.querySelector(".shortcuts-file-path")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Open" })).toBeDisabled();
  await act(async () => fail(new Error("path unavailable")));
  expect(await screen.findByRole("alert")).toHaveTextContent("path unavailable");
  expect(document.querySelector(".shortcuts-file-path")).toBeNull();
  expect(screen.getByRole("button", { name: "Reveal" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "Reload" })).toBeEnabled();
});

// S-SE-6
it("file copy has matching localized keys without forbidden terms", () => {
  const entries = Object.entries(en).filter(([key]) => key.startsWith("settings.k.file."));
  expect(entries.length).toBeGreaterThan(0);
  for (const [key, text] of entries) {
    const translated = viCopy[key as keyof typeof viCopy];
    expect(translated).toBeTruthy();
    expect(`${text} ${translated}`).not.toMatch(/tác tử|Orca/i);
  }
});

const PALETTE = "Jump to sessions, projects and settings";
const change = (name = PALETTE) => screen.getByRole("button", { name: `Change shortcut for ${name}` });

// S-SE-6, S-GL-11
it("keeps a recorded long combo readable through its name and tooltip while ellipsizing its text block", async () => {
  const { user, container } = renderWithApi(<><style>{css}</style><SettingsPage initialSection="shortcuts" /></>);
  const edit = await screen.findByRole("button", { name: "Change shortcut for Search settings" });
  act(() => edit.focus());
  await user.keyboard("{Enter}");
  fireEvent.keyDown(window, { key: "PageDown", ctrlKey: true, altKey: true, shiftKey: true });
  const combo = "Ctrl+Alt+Shift+PageDown";
  const trigger = await screen.findByRole("button", { name: `Change ${combo} shortcut for Search settings` });
  const text = within(trigger).getByText("Ctrl+Alt+Shift+PageDown");
  const style = getComputedStyle(text);
  expect(style.display).toBe("block");
  expect(style.overflowX).toBe("clip");
  expect(style.minWidth).toBe("0px");
  expect(style.textOverflow).toBe("ellipsis");
  expect(style.whiteSpace).toBe("nowrap");
  expect(style.textAlign).toBe("left");
  const hint = container.querySelector(".settings-search > kbd")!;
  expect(hint).toHaveTextContent("Ctrl+Alt+Shift+PageDown");
  expect(hint).toHaveAccessibleName("Ctrl+Alt+Shift+PageDown");
  act(() => trigger.focus());
  expect(await screen.findByRole("tooltip")).toHaveTextContent(combo);
  expect(container.querySelector("[title]")).toBeNull();
});

// S-SE-6: both public displays use plus separators and the same navigation glyphs.
it.each([
  ["Ctrl+F", "Ctrl+F"], ["Alt+F12", "Alt+F12"],
  ["Ctrl+ArrowUp", "Ctrl+↑"], ["Alt+ArrowDown", "Alt+↓"],
  ["Ctrl+Shift+ArrowLeft", "Ctrl+Shift+←"], ["Meta+ArrowRight", "Meta+→"],
  ["Ctrl+Alt+Shift+PageDown", "Ctrl+Alt+Shift+PageDown"],
])("displays %s consistently in the pane and live hint", async (combo, display) => {
  const { api, container } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await screen.findByRole("button", { name: "Change shortcut for Search settings" });
  act(() => useSettings.getState().set({ ...api.seed.settings, shortcuts: { ...api.seed.settings.shortcuts, bindings: { "settings.search": [combo] } } }));
  const trigger = screen.getByRole("button", { name: `Change ${combo} shortcut for Search settings` });
  expect(trigger.querySelector("kbd")).toHaveTextContent(display);
  expect(container.querySelector(".settings-search > kbd")).toHaveTextContent(display);
});

// S-SE-6: source assertions cover paint/layout that jsdom cannot simulate.
it("uses the same fixed chip box and visible hover and pressed states for both chip actions", () => {
  expect(css).toMatch(/(?:^|\n)\.shortcuts-combo\s*\{[^}]*max-width:\s*164px;[^}]*height:\s*20px/);
  expect(css).toMatch(/\.shortcuts-binding \.shortcuts-combo\s*\{[^}]*padding-right:\s*var\(--space-6\)/);
  expect(css).toMatch(/\.shortcuts-combo-trigger:hover \.shortcuts-combo[^{}]*\{[^}]*background:\s*var\(--active-fill\)/);
  expect(css).toMatch(/\.shortcuts-remove:hover[^{}]*\{[^}]*background:\s*var\(--active-fill\)/);
  expect(css).toMatch(/\.shortcuts-combo-trigger:active:not\(:focus-visible\)[^{}]*\{[^}]*box-shadow:\s*inset/);
  expect(css).toMatch(/\.shortcuts-remove:active:not\(:focus-visible\)[^{}]*\{[^}]*box-shadow:\s*inset/);
  expect(css).toMatch(/tr\[data-row\]:hover[^{}]*tr\[data-row\]:focus-within[^{}]*\{[^}]*background:\s*var\(--hover-fill\)/);
  expect(css).toMatch(/\.shortcuts-file-path > span\s*\{[^}]*white-space:\s*nowrap/);
  expect(css).toMatch(/\.shortcuts-number-range\s*\{[^}]*white-space:\s*nowrap/);
});

// S-SE-6: computed dimensions complement the source checks, without a browser layout engine.
it("matches read-only and editable chip dimensions and does not shrink policy options", async () => {
  const { container } = renderWithApi(<><style>{primitiveCss}{settingsCss}{css}</style><SettingsPage initialSection="shortcuts" /></>);
  const trigger = await screen.findByRole("button", { name: `Change Ctrl+K shortcut for ${PALETTE}` });
  const editable = getComputedStyle(trigger.querySelector("kbd")!);
  for (const id of ["send", "steer"]) {
    const row = container.querySelector(`[data-row="${shortcutActions.find(action => action.id === id)!.rowId}"]`)!;
    const fixed = getComputedStyle(row.querySelector("kbd")!);
    expect(fixed.width).toBe(editable.width);
    expect(fixed.height).toBe(editable.height);
  }
  const policy = screen.getByRole("radiogroup", { name: "Shortcuts in terminal" });
  expect(getComputedStyle(policy.closest(".settings-control")!).width).toBe("270px");
  expect(getComputedStyle(policy).width).toBe("max-content");
  expect(getComputedStyle(policy).flexShrink).toBe("0");
  for (const option of within(policy).getAllByRole("radio")) expect(getComputedStyle(option).flexShrink).toBe("0");
  expect(getComputedStyle(policy.closest(".settings-field")!).flexWrap).toBe("wrap");
});

// S-SE-6
it("uses a recognisable 16px ban glyph for Disable and consistent Vietnamese deletion copy", async () => {
  renderWithApi(<SettingsPage initialSection="shortcuts" />);
  const disable = await screen.findByRole("button", { name: `Disable ${PALETTE}` });
  expect(disable.querySelector("svg")).toHaveAttribute("width", "16");
  expect(disable.querySelector("circle")).not.toBeNull();
  expect(css).toMatch(/\.shortcuts-disable\.btn \.i\s*\{[^}]*width:\s*16px;[^}]*block-size:\s*16px/);
  act(() => disable.focus());
  expect(await screen.findByRole("tooltip")).toHaveTextContent("Disable shortcut");
  expect(viCopy["settings.k.clearSearch"]).toBe("Xoá tìm kiếm phím tắt");
  expect(viCopy["settings.k.removeBinding"]).toBe("Xoá tổ hợp {combo} cho {action}");
  expect(viCopy["settings.k.group.agents"]).toBe("Agent");
});

// S-SE-6
it("keeps every slot binding trigger in flow and positions only Remove controls absolutely", async () => {
  const { container } = renderWithApi(<><style>{css}</style><SettingsPage initialSection="shortcuts" /></>);
  await screen.findByText("Ctrl+K");
  fireEvent.click(screen.getByRole("button", { name: "Change shortcut for Open workspace 1–9" }));
  const rules = [...container.querySelector("style")!.sheet!.cssRules] as CSSStyleRule[];
  const absoluteRules = rules.filter(rule => rule.style?.position === "absolute");
  expect(absoluteRules).not.toHaveLength(0);
  // one numbered row opens its nine slots at a time
  for (const action of shortcutActions.filter(action => action.defaults.length > 1 && !action.fixed && action.id !== "tab-number")) {
    const row = container.querySelector(`[data-row="${action.rowId}"]`)!;
    const chips = row.querySelectorAll(".shortcuts-binding");
    expect(chips).toHaveLength(action.defaults.length);
    for (const chip of chips) {
      const trigger = chip.querySelector(".shortcuts-combo-trigger")!.parentElement!;
      expect(absoluteRules.some(rule => trigger.matches(rule.selectorText))).toBe(false);
      expect(getComputedStyle(trigger).position).not.toBe("absolute");
      expect(chip.querySelector(".shortcuts-remove")).toBeNull();
    }
  }
  const positioned = [...container.querySelectorAll(".shortcuts-binding *")].filter(node => absoluteRules.some(rule => node.matches(rule.selectorText)));
  expect(positioned.length).toBeGreaterThan(0);
  for (const node of positioned) expect(node.querySelector('button[aria-label^="Remove "]')).not.toBeNull();
});

// S-SE-6
it("C10 gives the first visible filtered row no top edge and retains later separators", async () => {
  const { user, container } = renderWithApi(<><style>{settingsCss}{css}</style><SettingsPage initialSection="shortcuts" /></>);
  await screen.findByText("Ctrl+K");
  await user.type(screen.getByRole("searchbox", { name: "Find shortcuts" }), "ctrl+shift");
  const rows = [...container.querySelectorAll(".settings-shortcuts tbody:not([hidden]) tr[data-row]:not([hidden])")];
  expect(rows.length).toBeGreaterThan(1);
  expect(rows[0]!.previousElementSibling).not.toBeNull();
  const rules = [...container.querySelector("style")!.sheet!.cssRules] as CSSStyleRule[];
  const border = (cell: Element) => rules.filter(rule => rule.selectorText && cell.matches(rule.selectorText) && rule.style.getPropertyValue("border-top")).at(-1)?.style.getPropertyValue("border-top");
  expect(parseFloat(border(rows[0]!.firstElementChild!)!)).toBe(0);
  expect(border(rows[1]!.firstElementChild!)).toBe("1px solid var(--border)");
});

// S-SE-6
it.each(["New Claude session", "New Codex session"])("C10 leaves %s unassigned without Disabled or Enable even with an empty override", async name => {
  const { api } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  const row = (await screen.findByText(name)).closest("[data-row]") as HTMLElement;
  const check = () => {
    expect(within(row).getByText("Unassigned")).toBeVisible();
    expect(within(row).queryByText("Disabled")).toBeNull();
    expect(within(row).queryByRole("button", { name: /Enable/ })).toBeNull();
  };
  check();
  const action = shortcutActions.find(action => action.labelKey === (name.includes("Claude") ? "settings.shortcut.new-claude-session" : "settings.shortcut.new-codex-session"))!;
  act(() => useSettings.getState().set({ ...api.seed.settings, shortcuts: { ...api.seed.settings.shortcuts, bindings: { [action.id]: [] } } }));
  check();
});

// S-SE-6
it("C10 distinguishes chip Remove from row Disable with separate glyphs and tooltips", async () => {
  const { user } = renderWithApi(<><style>{css}</style><SettingsPage initialSection="shortcuts" /></>);
  const remove = await screen.findByRole("button", { name: `Remove Ctrl+K binding for ${PALETTE}` });
  const disable = screen.getByRole("button", { name: `Disable ${PALETTE}` });
  expect(remove.closest(".shortcuts-binding")).not.toBeNull();
  expect(getComputedStyle(remove.closest(".tooltip-trigger")!).position).toBe("absolute");
  expect(getComputedStyle(remove.closest(".shortcuts-binding")!).position).toBe("relative");
  expect(remove.querySelector("svg")!.innerHTML).not.toBe(disable.querySelector("svg")!.innerHTML);
  act(() => disable.focus());
  expect(await screen.findByRole("tooltip")).toHaveTextContent("Disable shortcut");
});

// S-SE-6
it("renders Add as a row icon and Enable as a small outlined action", async () => {
  const { user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  const add = await screen.findByRole("button", { name: `Add binding for ${PALETTE}` });
  expect(add).toHaveClass("btn", "btn-ghost", "btn-icon-xs");
  expect(add.closest(".shortcuts-row-actions")).not.toBeNull();
  await user.click(screen.getByRole("button", { name: `Disable ${PALETTE}` }));
  const enable = await screen.findByRole("button", { name: `Enable with default keys for ${PALETTE}` });
  expect(enable).toHaveClass("btn", "btn-outline", "btn-xs");
  expect(screen.getByRole("button", { name: `Add binding for ${PALETTE}` })).toHaveClass("btn-icon-xs");
});

// S-SE-6
it("C10 updates the settings search hint after rebinding without remounting", async () => {
  const { user, container } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await screen.findByText("Ctrl+K");
  const search = screen.getByRole("combobox", { name: "Search settings" });
  const hint = () => container.querySelector(".settings-search > kbd");
  expect(hint()).toHaveTextContent("Ctrl+F");
  await user.click(screen.getByRole("button", { name: "Change shortcut for Search settings" }));
  fireEvent.keyDown(window, { key: "F", ctrlKey: true, shiftKey: true });
  await waitFor(() => expect(hint()).toHaveTextContent("Ctrl+Shift+F"));
  expect(screen.getByRole("combobox", { name: "Search settings" })).toBe(search);
  await user.click(screen.getByRole("button", { name: "Disable Search settings" }));
  await waitFor(() => expect(hint()).toBeNull());
  await user.click(screen.getByRole("button", { name: "Enable with default keys for Search settings" }));
  await waitFor(() => expect(hint()).toHaveTextContent("Ctrl+F"));
});

// S-SE-6: paired handlers consume fixed binding slots, not a list of alternatives.
it("paired permission slots offer no Add binding control", async () => {
  renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await screen.findByText("Allow / deny permission");
  expect(screen.queryByRole("button", { name: "Add binding for Allow / deny permission" })).toBeNull();
});

// S-SE-6
it("paired permission slots offer no per-binding Remove controls and retain row controls", async () => {
  const { user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await screen.findByText("Allow / deny permission");
  expect(screen.queryByRole("button", { name: "Remove A binding for Allow / deny permission" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Remove D binding for Allow / deny permission" })).toBeNull();
  expect(screen.getByRole("button", { name: "Change A shortcut for Allow / deny permission" })).toBeVisible();
  expect(screen.getByRole("button", { name: "Change D shortcut for Allow / deny permission" })).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Disable Allow / deny permission" }));
  await waitFor(() => expect(useSettings.getState().settings?.shortcuts.bindings.permission).toEqual([]));
  expect(screen.queryByRole("button", { name: "Add binding for Allow / deny permission" })).toBeNull();
  expect(screen.getByRole("button", { name: "Reset Allow / deny permission to default" })).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Enable with default keys for Allow / deny permission" }));
  await waitFor(() => expect(useSettings.getState().settings?.shortcuts.bindings.permission).toBeUndefined());
  expect(screen.getByRole("button", { name: "Change D shortcut for Allow / deny permission" })).toBeVisible();
});

// S-SE-6: exercise UI persistence and the actual keydown listener together.
it("a single-default action adds and executes an alternate binding, then removes only that binding", async () => {
  const run = vi.fn();
  function PaletteKey() { useHotkey("mod+k", run); return null; }
  const { user } = renderWithApi(<><PaletteKey /><SettingsPage initialSection="shortcuts" /></>);
  await user.click(await screen.findByRole("button", { name: `Add binding for ${PALETTE}` }));
  fireEvent.keyDown(window, { key: "Y", ctrlKey: true, shiftKey: true });
  await waitFor(() => expect(useSettings.getState().settings?.shortcuts.bindings.palette).toEqual(["Ctrl+K", "Ctrl+Shift+Y"]));
  expect(run).not.toHaveBeenCalled();
  fireEvent.keyDown(window, { key: "Y", ctrlKey: true, shiftKey: true });
  expect(run).toHaveBeenCalledTimes(1);
  await user.click(screen.getByRole("button", { name: `Remove Ctrl+Shift+Y binding for ${PALETTE}` }));
  await waitFor(() => expect(useSettings.getState().settings?.shortcuts.bindings.palette).toEqual(["Ctrl+K"]));
  fireEvent.keyDown(window, { key: "Y", ctrlKey: true, shiftKey: true });
  expect(run).toHaveBeenCalledTimes(1);
  fireEvent.keyDown(window, { key: "k", ctrlKey: true });
  expect(run).toHaveBeenCalledTimes(2);
});

// S-SE-6: shortcuts.5
it("counts filtered shortcuts politely and clears the query with an accessible tooltip", async () => {
  const { user, container } = renderWithApi(<><style>{css}</style><SettingsPage initialSection="shortcuts" /></>);
  const search = await screen.findByRole("searchbox", { name: "Find shortcuts" });
  expect(screen.getByText("32/32")).toHaveAttribute("aria-live", "polite");
  expect(getComputedStyle(screen.getByText("32/32")).fontVariantNumeric).toBe("tabular-nums");
  expect(screen.queryByRole("button", { name: "Clear shortcut search" })).toBeNull();
  fireEvent.change(search, { target: { value: "palette" } });
  expect(screen.getByText("1/32")).toBeVisible();
  const clear = screen.getByRole("button", { name: "Clear shortcut search" });
  expect(clear).not.toHaveAttribute("title");
  act(() => clear.focus());
  expect(await screen.findByRole("tooltip")).toHaveTextContent("Clear shortcut search");
  await user.click(clear);
  expect(search).toHaveValue("");
  expect(screen.getByText("32/32")).toBeVisible();
  expect(container.querySelector("[title]")).toBeNull();
});

// S-SE-6: shortcuts.5
it.each(["bang lenh", "BẢNG LỆNH", "dung dong", "DỪNG ĐÓNG"])("folds diacritics on both sides of shortcut search: %s", async query => {
  renderWithApi(<SettingsPage initialSection="shortcuts" />);
  const search = await screen.findByRole("searchbox", { name: "Find shortcuts" });
  fireEvent.change(search, { target: { value: query } });
  expect(screen.getByText(query.toLowerCase().includes("lenh") || query.includes("LỆNH") ? PALETTE : "Close overlay / stop the running turn")).toBeVisible();
});

// S-SE-6: shortcuts.5
it("caps shortcut search at 2 KiB without splitting Unicode characters", async () => {
  renderWithApi(<SettingsPage initialSection="shortcuts" />);
  const search = await screen.findByRole("searchbox", { name: "Find shortcuts" });
  fireEvent.change(search, { target: { value: "ắ".repeat(1000) } });
  expect(search).toHaveValue("ắ".repeat(682));
});

// S-SE-6: shortcuts.15
it("settings search has default keys, bilingual keywords and reports core rejection at its row", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  const button = await screen.findByRole("button", { name: "Change shortcut for Search settings" });
  const row = button.closest("[data-row]") as HTMLElement;
  expect(within(row).getByText("Ctrl+F")).toBeVisible();
  const action = shortcutActions.find(action => action.id === "settings.search")!;
  expect(action.group).toBe("global");
  expect(action.keywords).toEqual(expect.arrayContaining(["find settings", "tìm cài đặt"]));
  expect(within(row).queryByRole("alert")).toBeNull();
  await user.click(button);
  api.failNext("settingsSet", "unknown shortcut action: settings.search");
  fireEvent.keyDown(button, { key: "K", ctrlKey: true, shiftKey: true });
  expect(await within(row).findByRole("alert")).toHaveTextContent("unknown shortcut action: settings.search");
  expect(useSettings.getState().settings?.shortcuts.bindings["settings.search"]).toBeUndefined();
  expect(within(row).getByText("Ctrl+F")).toBeVisible();
  act(() => setLanguage("vi"));
  expect(within(row).getByText("Tìm trong cài đặt")).toBeVisible();
});

// S-SE-6: shortcuts.9
it("adds a binding after existing keys, refusing conflicts, duplicates and reserved chords", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  const add = await screen.findByRole("button", { name: `Add binding for ${PALETTE}` });
  await user.click(add);
  expect(add).toHaveAttribute("data-settings-key-recorder", "armed");
  for (const chord of [{ key: "n", ctrlKey: true }, { key: "k", ctrlKey: true }, { key: "F4", altKey: true }]) {
    fireEvent.keyDown(window, chord);
    expect(screen.getByRole("alert")).toBeVisible();
    expect(api.calls.filter(call => call.name === "settingsSet")).toHaveLength(0);
  }
  fireEvent.keyDown(window, { key: "K", ctrlKey: true, shiftKey: true });
  await waitFor(() => expect(useSettings.getState().settings?.shortcuts.bindings.palette).toEqual(["Ctrl+K", "Ctrl+Shift+K"]));
});

// S-SE-6: shortcuts.9
it("removes only the selected binding chip", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await screen.findByText("Ctrl+K");
  act(() => useSettings.getState().set({ ...api.seed.settings, shortcuts: { bindings: { palette: ["Ctrl+K", "Ctrl+Shift+K"] }, terminal_policy: "terminal_first" } }));
  await user.click(screen.getByRole("button", { name: `Remove Ctrl+K binding for ${PALETTE}` }));
  await waitFor(() => expect(useSettings.getState().settings?.shortcuts).toEqual({ bindings: { palette: ["Ctrl+Shift+K"] }, terminal_policy: "terminal_first" }));
  expect(screen.getByText("Ctrl+Shift+K")).toBeVisible();
});

// S-SE-6: shortcuts.11 / shortcuts.12
it("Disable button shows Disabled and Enable restores default keys with a Modified badge for custom bindings", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await screen.findByText("Ctrl+K");
  const row = screen.getByText(PALETTE).closest("[data-row]") as HTMLElement;
  act(() => useSettings.getState().set({ ...api.seed.settings, shortcuts: { bindings: { palette: ["Ctrl+Shift+K"], sidebar: ["Alt+B"] }, terminal_policy: "app_first" } }));
  expect(within(row).getByText("Modified")).toHaveClass("badge", "badge-outline");
  await user.click(within(row).getByRole("button", { name: `Disable ${PALETTE}` }));
  await waitFor(() => expect(useSettings.getState().settings?.shortcuts.bindings.palette).toEqual([]));
  expect(within(row).getByText("Disabled")).toHaveClass("badge", "badge-outline");
  expect(within(row).queryByText("Modified")).toBeNull();
  const enable = within(row).getByRole("button", { name: `Enable with default keys for ${PALETTE}` });
  expect(enable).toHaveTextContent("Enable");
  await user.click(enable);
  await waitFor(() => expect(useSettings.getState().settings?.shortcuts.bindings).toEqual({ sidebar: ["Alt+B"] }));
  expect(within(row).getByText("Ctrl+K")).toBeVisible();
  expect(within(row).queryByText("Modified")).toBeNull();
  expect(within(row).queryByText("Disabled")).toBeNull();
});

// S-SE-6: shortcuts.12
it("does not mark an explicit default-equivalent override Modified", async () => {
  const { api } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await screen.findByText("Ctrl+K");
  act(() => useSettings.getState().set({ ...api.seed.settings, shortcuts: { bindings: { palette: ["ctrl+k"] }, terminal_policy: "app_first" } }));
  expect(within(screen.getByText(PALETTE).closest("[data-row]") as HTMLElement).queryByText("Modified")).toBeNull();
  fireEvent.click(screen.getByRole("radio", { name: "Modified" }));
  expect(screen.getByText(PALETTE)).not.toBeVisible();
});

// S-SE-6: shortcuts.9
it("explains why send and steer are display-only in both languages", async () => {
  renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await screen.findByText("Ctrl+K");
  for (const language of ["en", "vi"] as const) {
    act(() => setLanguage(language));
    for (const id of ["send", "steer"]) {
      const row = document.querySelector(`[data-row="${shortcutActions.find(action => action.id === id)!.rowId}"]`)!;
      const hint = row.querySelector<HTMLElement>(".shortcuts-fixed")!;
      expect(hint.closest("td")).not.toBeNull();
      expect(hint).toHaveTextContent(language === "en" ? "Fixed" : "Cố định");
      act(() => hint.focus());
      expect(await screen.findByRole("tooltip")).toHaveTextContent(language === "en" ? "Handled by the message composer; these keys cannot be edited." : "Ô soạn tin nhắn xử lý các phím này nên không thể chỉnh sửa.");
      act(() => hint.blur());
      expect(row.querySelector("button")).toBeNull();
    }
  }
});

// S-SE-6
it("records Ctrl+Shift+K and writes the complete shortcuts block", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await user.click(await screen.findByRole("button", { name: `Change shortcut for ${PALETTE}` }));
  expect(change()).toHaveAttribute("data-settings-key-recorder", "armed");
  fireEvent.keyDown(change(), { key: "K", ctrlKey: true, shiftKey: true });
  await waitFor(() => expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ shortcuts: { bindings: { palette: ["Ctrl+Shift+K"] }, terminal_policy: "app_first" } }] }));
  expect((await screen.findByText("Ctrl+Shift+K")).closest("kbd")).toHaveClass("kbd");
});

// S-SE-6
it.each([{ key: "x" }, { key: "Delete", ctrlKey: true, altKey: true }])("rejects a reserved chord inline without saving: %j", async chord => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await user.click(await screen.findByRole("button", { name: `Change shortcut for ${PALETTE}` }));
  fireEvent.keyDown(change(), chord);
  expect(screen.getByRole("alert")).toHaveTextContent("Choose a shortcut with Ctrl, Alt or Meta; system shortcuts are reserved.");
  expect(change()).toHaveAttribute("data-settings-key-recorder", "armed");
  expect(api.calls.filter(c => c.name === "settingsSet")).toHaveLength(0);
  expect(screen.getByText("Ctrl+K")).toBeInTheDocument();
});

// S-SE-6
it("shows who owns a conflicting chord and blocks saving it", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await user.click(await screen.findByRole("button", { name: `Change shortcut for ${PALETTE}` }));
  fireEvent.keyDown(change(), { key: "n", ctrlKey: true });
  expect(screen.getByRole("alert")).toHaveTextContent("Used by Create new session");
  expect(api.calls.filter(c => c.name === "settingsSet")).toHaveLength(0);
});

// S-SE-6
it.each([
  { key: "0", code: "Digit0", ctrlKey: true },
  { key: "=", code: "Equal", ctrlKey: true },
  { key: "-", code: "Minus", ctrlKey: true },
])("rejects Ctrl+$key for New Claude session because it is used by Interface zoom", async chord => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  const button = await screen.findByRole("button", { name: "Change shortcut for New Claude session" });
  await user.click(button);
  fireEvent.keyDown(button, chord);
  expect(screen.getByRole("alert")).toHaveTextContent("Used by Interface zoom");
  expect(api.calls.filter(call => call.name === "settingsSet")).toHaveLength(0);
});

// S-SE-6
it("Backspace disables and Reset restores the default while retaining unrelated settings", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await screen.findByText("Ctrl+K");
  act(() => useSettings.getState().set({ ...api.seed.settings, shortcuts: { bindings: { sidebar: ["Alt+B"] }, terminal_policy: "terminal_first" } }));
  await user.click(change());
  fireEvent.keyDown(change(), { key: "Backspace" });
  await waitFor(() => expect(useSettings.getState().settings?.shortcuts.bindings.palette).toEqual([]));
  await user.click(screen.getByRole("button", { name: `Reset ${PALETTE} to default` }));
  await waitFor(() => expect(useSettings.getState().settings?.shortcuts).toEqual({ bindings: { sidebar: ["Alt+B"] }, terminal_policy: "terminal_first" }));
  expect(screen.getByText("Ctrl+K")).toBeInTheDocument();
});

// S-SE-6
it("a failed save leaves the previous binding and shows the backend error", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await user.click(await screen.findByRole("button", { name: `Change shortcut for ${PALETTE}` }));
  api.failNext("settingsSet", "invalid shortcut combo: Ctrl+Shift+K");
  fireEvent.keyDown(change(), { key: "K", ctrlKey: true, shiftKey: true });
  expect(await screen.findByRole("alert")).toHaveTextContent("invalid shortcut combo: Ctrl+Shift+K");
  expect(screen.getByText("Ctrl+K")).toBeInTheDocument();
  expect(useSettings.getState().settings?.shortcuts.bindings.palette).toBeUndefined();
});

// S-SE-6
it("filters unassigned rows, searches in both languages and saves terminal policy", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await user.click(await screen.findByRole("radio", { name: "Unassigned" }));
  expect(screen.getByText(PALETTE)).not.toBeVisible();
  await user.click(screen.getByRole("radio", { name: "All" }));
  await user.type(screen.getByRole("searchbox", { name: "Find shortcuts" }), "bảng lệnh");
  expect(screen.getByText(PALETTE)).toBeInTheDocument();
  expect(screen.getByText("Create new session")).not.toBeVisible();
  await user.click(screen.getByRole("radio", { name: "Terminal first" }));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ shortcuts: { bindings: {}, terminal_policy: "terminal_first" } }] }));
});

// S-SE-6
it("Escape cancels recording, then a second Escape leaves Settings", async () => {
  const { user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  act(() => useUi.setState({ view: "settings" }));
  await user.click(await screen.findByRole("button", { name: `Change shortcut for ${PALETTE}` }));
  fireEvent.keyDown(change(), { key: "Escape" });
  expect(change()).not.toHaveAttribute("data-settings-key-recorder", "armed");
  expect(useUi.getState().view).toBe("settings");
  fireEvent.keyDown(change(), { key: "Escape" });
  expect(useUi.getState().view).toBe("chat");
});

// S-SE-6
it("modified/conflict filters reflect persisted bindings and all rows have bilingual search entries", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await screen.findByText("Ctrl+K");
  act(() => useSettings.getState().set({ ...api.seed.settings, shortcuts: { bindings: { palette: ["Ctrl+N"] }, terminal_policy: "app_first" } }));
  await user.click(screen.getByRole("radio", { name: "Modified" }));
  expect(screen.getByText(PALETTE)).toBeInTheDocument();
  expect(screen.getByText("Create new session")).not.toBeVisible();
  await user.click(screen.getByRole("radio", { name: "Conflicts" }));
  expect(screen.getByText(PALETTE)).toBeInTheDocument();
  expect(screen.getByText("Create new session")).toBeInTheDocument();
  expect(screen.getByText("Toggle sidebar")).not.toBeVisible();
  const entries = settingsRegistry.panes.find(p => p.id === "shortcuts")!.entries;
  expect(entries).toHaveLength(33); // M20-T28: all six unbound navigation rows; M28-T08: Ctrl W for file and diff tabs; M28-T09: Alt 1–9 and Ctrl Shift T; M27-T02: Ctrl T
  expect(entries).toContainEqual(expect.objectContaining({ titleKey: "settings.shortcut.open-database" }));
  expect(entries.every(entry => (entry.keywords?.length ?? 0) >= 3)).toBe(true);
  const filters = screen.getByRole("radiogroup", { name: "Shortcut status filters" });
  expect(within(filters).getByRole("radio", { name: "Conflicts" })).toHaveAttribute("aria-checked", "true");
});

// S-SE-6
it("compact recorder action keeps its width in every state (T16), with shared primitives and translated labels", async () => {
  const { user, container } = renderWithApi(<><style>{css}</style><SettingsPage initialSection="shortcuts" /></>);
  const button = await screen.findByRole("button", { name: `Change shortcut for ${PALETTE}` });
  const before = getComputedStyle(button).width;
  expect(before).toBe("24px");
  act(() => button.focus());
  await user.keyboard("{Enter}");
  expect(getComputedStyle(button).width).toBe(before);
  expect(button).toHaveClass("btn", "btn-ghost", "btn-icon-xs");
  expect(css).toMatch(/\.shortcuts-combos\s*\{[^}]*flex-direction:\s*row/);
  expect(css).toContain("font-variant-numeric: tabular-nums");
  expect(css.startsWith("/* @scale-checked */")).toBe(true);
  expect(container.querySelector("[title]")).toBeNull();
  expect(Object.keys(en).sort()).toEqual(Object.keys(viCopy).sort());
  act(() => setLanguage("vi"));
  expect(screen.getByRole("radio", { name: "Đã đổi" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Đổi phím tắt cho Chuyển tới phiên, dự án và cài đặt" })).toHaveAttribute("aria-pressed", "true");
  expect(container.querySelector("#shortcut-detail-palette [role=status]")).toHaveTextContent(t("settings.k.recordingHelp"));
  expect(container.textContent).not.toMatch(/Orca/);
});

// S-SE-6
it("changing an alternate paired binding keeps the other slot", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  const button = await screen.findByRole("button", { name: "Change D shortcut for Allow / deny permission" });
  await user.click(button);
  fireEvent.keyDown(button, { key: "Y", ctrlKey: true, shiftKey: true });
  await waitFor(() => expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ shortcuts: { bindings: { permission: ["A", "Ctrl+Shift+Y"] }, terminal_policy: "app_first" } }] }));
});

// S-SE-6
it("paired commands cannot give both handlers the same shortcut", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await user.click(await screen.findByRole("button", { name: "Change A shortcut for Allow / deny permission" }));
  fireEvent.keyDown(window, { key: "Y", ctrlKey: true });
  await waitFor(() => expect(useSettings.getState().settings?.shortcuts.bindings.permission).toEqual(["Ctrl+Y", "D"]));
  const deny = screen.getByRole("button", { name: "Change D shortcut for Allow / deny permission" });
  await user.click(deny);
  const writes = api.calls.filter(call => call.name === "settingsSet").length;
  fireEvent.keyDown(deny, { key: "y", ctrlKey: true });
  expect(screen.getByRole("alert")).toHaveTextContent("Used by Allow / deny permission");
  expect(api.calls.filter(call => call.name === "settingsSet")).toHaveLength(writes);
});

// S-SE-6
it("a deep-link reveal clears local filters and reveals the target row", async () => {
  const { user, container } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await user.click(await screen.findByRole("radio", { name: "Unassigned" }));
  const row = container.querySelector('[data-settings-section="shortcut.0"]')!;
  expect(row).not.toBeVisible();
  act(() => useUi.getState().openSettingsTarget({ pane: "shortcuts", sectionId: "shortcut.0" }));
  expect(row).toBeVisible();
  expect(row).toHaveClass("settings-target-highlight");
});

// S-SE-6
it("the mounted app opens its actual palette with the rebound chord and stops using Ctrl+K", async () => {
  const api = new FakeApi();
  api.seed.settings.language = "en";
  const { user } = renderWithApi(<App />, api);
  await screen.findByTestId("shell-empty");
  act(() => useUi.getState().openSettings("shortcuts"));
  await user.click(await screen.findByRole("button", { name: `Change shortcut for ${PALETTE}` }));
  fireEvent.keyDown(change(), { key: "K", ctrlKey: true, shiftKey: true });
  await waitFor(() => expect(useSettings.getState().settings?.shortcuts.bindings.palette).toEqual(["Ctrl+Shift+K"]));
  act(() => useUi.getState().closeSettings());
  fireEvent.keyDown(window, { key: "k", ctrlKey: true });
  expect(screen.queryByRole("dialog", { name: "Jump to…" })).toBeNull();
  fireEvent.keyDown(window, { key: "K", ctrlKey: true, shiftKey: true });
  expect(await screen.findByRole("dialog", { name: "Jump to…" })).toBeInTheDocument();
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog", { name: "Jump to…" })).toBeNull();
});

// S-SE-6: rows whose consumer does not read bindings yet are shown, not offered for rebinding
it("send and steer show their keys without Add, Remove or Change buttons", async () => {
  setLanguage("en");
  renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await screen.findByRole("button", { name: `Change shortcut for ${PALETTE}` });
  for (const id of ["send", "steer"]) {
    const row = document.querySelector(`[data-settings-section="${shortcutActions.find(a => a.id === id)!.rowId}"]`)!;
    expect(row.querySelector(".shortcuts-change")).toBeNull();
    expect(row.querySelector("button")).toBeNull();
    expect(row.querySelector("kbd")).not.toBeNull();
  }
});

// S-GL-4
it("shows session controls, displays arrow glyphs, and records and resets unassigned agent shortcuts", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  expect(await screen.findByText("Previous / next session")).toBeVisible();
  expect(screen.getByText("Ctrl+Shift+↑").closest("kbd")).toHaveClass("kbd");
  expect(screen.getByText("Ctrl+Shift+↓").closest("kbd")).toHaveClass("kbd");
  expect(screen.getByText("Open workspace 1–9")).toBeVisible();
  expect(screen.getByText("Focus the session list")).toBeVisible();
  expect(screen.getByText("Go to file")).toBeVisible();
  for (const name of ["New Claude session", "New Codex session"]) {
    expect(within(screen.getByText(name).closest("[data-row]") as HTMLElement).getByText("Unassigned")).toBeVisible();
  }

  const claude = "New Claude session";
  await user.click(change(claude));
  fireEvent.keyDown(change(claude), { key: "p", ctrlKey: true });
  expect(screen.getByRole("alert")).toHaveTextContent("Used by Go to file");
  fireEvent.keyDown(change(claude), { key: ")", code: "Digit0", ctrlKey: true, shiftKey: true });
  expect(screen.getByRole("alert")).toHaveTextContent("Used by Focus the session list");
  expect(api.calls.filter(call => call.name === "settingsSet")).toHaveLength(0);
  fireEvent.keyDown(change(claude), { key: "ArrowLeft", ctrlKey: true });
  expect((await screen.findByText("Ctrl+←")).closest("kbd")).toHaveClass("kbd");
  expect(useSettings.getState().settings?.shortcuts.bindings["new-claude-session"]).toEqual(["Ctrl+ArrowLeft"]);
  await user.click(screen.getByRole("button", { name: `Reset ${claude} to default` }));
  await waitFor(() => expect(within(screen.getByText(claude).closest("[data-row]") as HTMLElement).getByText("Unassigned")).toBeVisible());
  act(() => setLanguage("vi"));
  for (const label of ["Phiên trước / phiên sau", "Mở không gian làm việc 1–9", "Chuyển tới danh sách phiên", "Đi tới tệp", "Phiên Claude mới", "Phiên Codex mới"]) {
    expect(screen.getByText(label)).toBeVisible();
  }
});
