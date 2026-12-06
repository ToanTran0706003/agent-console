import { act, fireEvent, screen, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import App from "../../app/App";
import { TitleBar } from "../../app/TitleBar";
import titlebarCss from "../../app/titlebar.css?raw";
import { setLanguage, t } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { SettingsPage } from "./SettingsPage";
import { createSettingsRegistry, settingsPanes, settingsRegistry } from "./registry";
import { buildSettingsIndex, searchSettings } from "./filter";
import { Disclosure } from "./primitives/Disclosure";
import { SearchableSetting } from "./primitives/SearchableSetting";
import { useSettingsBlock } from "./useSettingsBlock";
import { useSettings } from "../../state/settings";
import css from "./settings.css?raw";
import primitiveCss from "../../ui/primitives.css?raw";
import tokens from "../../styles/tokens.css?raw";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { Segmented } from "./primitives/Segmented";

beforeEach(() => setLanguage("en"));

// S-VI-19: the Settings radio control reuses the shared raised segmented surface.
it("settings_radio_reuses_the_segmented_primitive", () => {
  renderWithApi(<Segmented label="Density" value="one" options={[{ value: "one", label: "One" }, { value: "two", label: "Two" }]} onChange={() => {}} />);
  expect(screen.getByRole("radiogroup", { name: "Density" })).toHaveClass("settings-segmented", "segmented");
  expect(screen.getByRole("radio", { name: "One" })).toHaveAttribute("aria-checked", "true");
  expect(css).not.toMatch(/\.settings-segmented\s*\{/);
});

// S-SE-2
it("S-SE-2 grouped nav rows are full-width left-aligned buttons without tooltips or a selected marker", async () => {
  renderWithApi(<><style>{tokens}{primitiveCss}{css}</style><SettingsPage /></>);
  await screen.findByLabelText("Permission timeout");
  const nav = screen.getByRole("navigation", { name: "Settings" });
  const row = screen.getByRole("button", { name: "General" });
  // SG pins its row above the groups with the same anatomy (a ring where the icon goes) and no tooltip either.
  expect(nav.querySelector(".tooltip-trigger")).toBeNull();
  expect(screen.getByRole("button", { name: "Get started" })).toHaveClass("settings-nav-item");
  expect(row).not.toHaveClass("btn");
  expect(row.parentElement).toHaveClass("settings-nav-group");
  expect(row.querySelector("svg")).toHaveAttribute("width", "14");
  expect(row.querySelector("span")).toHaveTextContent("General");
  const style = getComputedStyle(row);
  expect(style.display).toBe("flex");
  expect(style.justifyContent).toBe("flex-start");
  expect(style.width).toBe("100%");
  expect(style.height).toBe("32px");
  expect(style.padding).toBe("0px 8px");
  expect(style.gap).toBe("8px");
  expect(style.borderRadius).toBe("8px");
  expect(style.fontSize).toBe("12px");
  expect(style.lineHeight).toBe("16px");
  expect(style.fontWeight).toBe("400");
  expect(style.boxShadow).not.toContain("inset");
  expect(css).toMatch(/\.settings-nav-item:hover\s*\{[^}]*background:\s*var\(--hover-fill\)/);
  // S-VI-4: selection is a fill; the logo owns the only chevron glyph.
  expect(css).not.toContain('content: "›"');
  expect(css).toMatch(/\.settings-nav-item\[aria-current="page"\]\s*\{[^}]*background:\s*var\(--selection-fill\)/);
});

// S-SE-2
it("S-SE-2 search rows align left at 40px and expose the keyboard-active descendant", async () => {
  const { user } = renderWithApi(<><style>{tokens}{primitiveCss}{css}</style><SettingsPage /></>);
  const search = screen.getByRole("combobox", { name: "Search settings" });
  await user.type(search, "notification");
  await user.keyboard("{ArrowDown}");
  const row = screen.getAllByRole("option")[0]!;
  expect(row).not.toHaveClass("btn");
  expect(getComputedStyle(row).justifyContent).toBe("flex-start");
  expect(getComputedStyle(row).height).toBe("40px");
  expect(row.querySelector("svg")).toHaveAttribute("width", "14");
  expect(getComputedStyle(row.querySelector("b")!).fontSize).toBe("12px");
  expect(getComputedStyle(row.querySelector("b")!).lineHeight).toBe("16px");
  // the pane name shows only when it differs from the title, so check it on a row that has one
  const small = screen.getAllByRole("option").map(o => o.querySelector("small")).find(Boolean)!;
  expect(getComputedStyle(small).fontSize).toBe("12px");
  expect(getComputedStyle(small).lineHeight).toBe("16px");
  expect(row).toHaveAttribute("aria-selected", "true");
  expect(search).toHaveAttribute("aria-activedescendant", row.id);
  // M20-T20 (N1): the selected result is the Mac selection tint, as every other selected row is
  expect(css).toMatch(/\.settings-search-result\[aria-selected="true"\]\s*\{[^}]*background:\s*var\(--selection-fill\)/);
});

// S-SE-2
it("S-SE-2 opening or jumping to a pane scrolls to top without highlighting it", async () => {
  const { container, user } = renderWithApi(<SettingsPage />);
  await screen.findByLabelText("Permission timeout");
  const content = container.querySelector(".settings-content")!;
  const scroll = vi.fn();
  Object.defineProperty(content, "scrollTo", { value: scroll });
  act(() => useUi.getState().openSettings("appearance"));
  await screen.findByLabelText("Theme");
  expect(container.querySelector(".settings-target-highlight")).toBeNull();
  expect(scroll).toHaveBeenCalledWith({ top: 0 });
  await user.type(screen.getByRole("combobox", { name: "Search settings" }), "appearance");
  await user.click(await screen.findByRole("option", { name: /^Appearance/ }));
  expect(container.querySelector(".settings-target-highlight")).toBeNull();
  act(() => useUi.getState().openSettingsTarget({ pane: "appearance", sectionId: "general.theme" }));
  expect(container.querySelectorAll(".settings-target-highlight")).toHaveLength(1);
  expect(container.querySelector('[data-settings-section="general.theme"]')).toHaveClass("settings-target-highlight");
  act(() => useUi.getState().openSettingsTarget({ pane: "appearance" }));
  expect(container.querySelector(".settings-target-highlight")).toBeNull();
});

// S-SE-2
it("S-SE-2 Escape closes after clicking a nav row even after hovering it", async () => {
  const { user } = renderWithApi(<SettingsPage />);
  await screen.findByLabelText("Permission timeout");
  act(() => useUi.setState({ view: "settings" }));
  const row = screen.getByRole("button", { name: "Appearance" });
  await user.click(row);
  vi.useFakeTimers();
  try {
    fireEvent.pointerEnter(row);
    act(() => vi.advanceTimersByTime(600));
    fireEvent.keyDown(row, { key: "Escape" });
    expect(useUi.getState().view).toBe("chat");
  } finally { vi.useRealTimers(); }
});

// S-SE-2
it("S-SE-2 Escape clears search first and then closes, including with a focused tooltip trigger", async () => {
  const { user } = renderWithApi(<SettingsPage />);
  await screen.findByLabelText("Permission timeout");
  act(() => useUi.setState({ view: "settings" }));
  const search = screen.getByRole("combobox", { name: "Search settings" });
  await user.type(search, "theme");
  await user.tab();
  expect(screen.getByRole("button", { name: "Clear search" })).toHaveFocus();
  expect(screen.getByRole("tooltip")).toBeInTheDocument();
  await user.keyboard("{Escape}");
  expect(search).toHaveValue("");
  expect(useUi.getState().view).toBe("settings");
  await user.keyboard("{Escape}");
  expect(useUi.getState().view).toBe("chat");
});

// S-SE-2
it.each(["en", "vi"] as const)("S-SE-2 %s theme has its own title and entries never duplicate their pane title", language => {
  setLanguage(language);
  const registry = injectedRegistry();
  registry.contributions[0]!.entries.push({ id: "duplicate", titleKey: "settings.section.appearance" });
  const index = buildSettingsIndex(settingsPanes(registry, []), registry, t);
  expect(searchSettings(t("settings.section.appearance"), index).filter(item => item.title === t("settings.section.appearance")).map(item => item.id)).toEqual(["foo"]);
  const standardIndex = buildSettingsIndex(settingsPanes(settingsRegistry, []), settingsRegistry, t);
  expect(standardIndex.find(item => item.id === "appearance:general.theme")?.title).toBe(language === "vi" ? "Chủ đề" : "Theme");
  expect(standardIndex.filter(item => item.pane === "appearance" && item.title === t("settings.section.appearance"))).toHaveLength(1);
});

// S-SE-2
it("S-SE-2 Back and X leave Settings", async () => {
  const { user } = renderWithApi(<SettingsPage />);
  act(() => useUi.setState({ view: "settings" }));
  await user.click(screen.getByRole("button", { name: "Back to app" }));
  expect(useUi.getState().view).toBe("chat");
  act(() => useUi.setState({ view: "settings" }));
  await user.click(screen.getByRole("button", { name: "Close settings" }));
  expect(useUi.getState().view).toBe("chat");
});

const windowCalls = (api: FakeApi) => api.calls.map(c => c.name).filter(name => name.startsWith("window"));
const settingsHeader = (container: HTMLElement) => container.querySelector<HTMLElement>(".settings-header")!;

// S-SH-1, S-SE-2 (c.1): the window has no native frame and the title bar is not mounted in Settings, so this header is the frame
it("S-SH-1 the settings header is a deep drag region and its buttons stay real buttons that Tauri's drag script skips", () => {
  const { container } = renderWithApi(<SettingsPage />);
  const header = settingsHeader(container);
  // tauri 2.12.6 window/scripts/drag.js `isDragRegion`: "deep" = any descendant starts a drag, but a clickable element
  // (button, a, input ...) that has no drag attribute of its own ends the walk, so it keeps its click
  expect(header).toHaveAttribute("data-tauri-drag-region", "deep");
  const buttons = [...header.querySelectorAll("button")];
  expect(buttons.map(b => b.getAttribute("aria-label"))).toEqual(["Close settings", "Minimize", "Maximize", "Close"]);
  for (const button of buttons) expect(button).not.toHaveAttribute("data-tauri-drag-region");
});

// S-SH-1 (c.1)
it("S-SH-1 minimize, maximize and close in Settings call the three window methods and leave Settings open", async () => {
  const { api, user, container } = renderWithApi(<SettingsPage />);
  act(() => useUi.setState({ view: "settings" }));
  const bar = within(settingsHeader(container));
  await user.click(bar.getByRole("button", { name: "Minimize" }));
  await user.click(bar.getByRole("button", { name: "Maximize" }));
  await user.click(bar.getByRole("button", { name: "Close" }));
  expect(windowCalls(api)).toEqual(["windowMinimize", "windowToggleMaximize", "windowClose"]);
  expect(useUi.getState().view).toBe("settings");
});

// S-SE-2 (c.1): two X buttons side by side must not mean the same thing
it("S-SE-2 the settings close button closes Settings only and never touches the window", async () => {
  const { api, user } = renderWithApi(<SettingsPage />);
  act(() => useUi.setState({ view: "settings" }));
  await user.click(screen.getByRole("button", { name: "Close settings" }));
  expect(useUi.getState().view).toBe("chat");
  expect(windowCalls(api)).toEqual([]);
});

// S-SH-1 (c.1)
it("S-SH-1 the window group is the last thing in the header, after the settings close and a 1 px divider, with tooltips and no native title", async () => {
  const { container } = renderWithApi(<><style>{titlebarCss}{css}</style><SettingsPage /></>);
  const header = settingsHeader(container);
  const group = header.querySelector(".winctl")!;
  const divider = header.querySelector(".settings-header-sep")!;
  const settingsClose = screen.getByRole("button", { name: "Close settings" });
  expect(header.lastElementChild!.contains(group)).toBe(true);
  expect(group.parentElement!.lastElementChild).toBe(group);
  expect(settingsClose.compareDocumentPosition(divider) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(divider.compareDocumentPosition(group) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  // a line, not spacing alone: a 1 px left border in --border (a border survives Windows high contrast, a fill does not; windows.test.ts), and it says nothing to a screen reader
  expect(divider).toHaveAttribute("aria-hidden", "true");
  const rule = /\.settings-header-sep\s*\{([^}]*)\}/.exec(css)![1]!;
  expect(rule).toMatch(/border-left:\s*1px solid var\(--border\)/);
  expect(rule).not.toMatch(/background/);
  // the header keeps its 48 px, and no right padding: the window buttons sit against the window's edge
  expect(getComputedStyle(header).getPropertyValue("flex")).toBe("0 0 48px");
  expect(getComputedStyle(header).paddingRight).toBe("0px");
  for (const name of ["Minimize", "Maximize", "Close"]) {
    const button = within(group as HTMLElement).getByRole("button", { name });
    expect(button.parentElement).toHaveClass("tooltip-trigger");
    expect(button).not.toHaveAttribute("title");
  }
  screen.getByRole("button", { name: "Minimize" }).focus();
  expect(await screen.findByRole("tooltip")).toHaveTextContent("Minimize");
});

// S-SH-1 (c.1): the title bar look, the 32 px floor of the hit area, red on window close only, and Settings restyles nothing
it("S-SH-1 window buttons keep the title bar look: 46 px wide, 32 px tall at least, red hover on close only", () => {
  renderWithApi(<><style>{titlebarCss}{css}</style><SettingsPage /></>);
  const style = getComputedStyle(screen.getByRole("button", { name: "Minimize" }));
  expect(style.width).toBe("46px");
  expect(style.getPropertyValue("min-height")).toBe("32px");
  expect(titlebarCss.match(/--window-close-hover/g)).toHaveLength(1);
  expect(titlebarCss).toMatch(/\.winbtn\.close:hover\s*\{[^}]*background:\s*var\(--window-close-hover\)/);
  expect(css).not.toMatch(/\.winbtn|\.winctl/);
});

// S-SH-1, C7 (c.1): one component per pattern
it("S-SH-1 the title bar and the settings header render the same WindowControls", () => {
  renderWithApi(<><TitleBar /><SettingsPage /></>);
  const groups = document.querySelectorAll(".winctl");
  expect(groups).toHaveLength(2);
  expect(groups[0]!.outerHTML).toBe(groups[1]!.outerHTML);
});

// S-SH-1 (c.1): App.tsx still leaves the title bar out while Settings is open, so the header carries the only window buttons
it("S-SH-1 in the app, Settings has one set of window buttons, in its header, and no title bar", async () => {
  const api = new FakeApi();
  api.seed.settings.language = "en";
  const { user } = renderWithApi(<App />, api);
  await screen.findByText("Split view");
  act(() => useUi.getState().openSettings("general"));
  await screen.findByRole("combobox", { name: "Search settings" });
  expect(document.querySelector(".titlebar")).toBeNull();
  const minimize = screen.getAllByRole("button", { name: "Minimize" });
  expect(minimize).toHaveLength(1);
  expect(minimize[0]!.closest(".settings-header")).not.toBeNull();
  await user.click(minimize[0]!);
  expect(windowCalls(api)).toEqual(["windowMinimize"]);
});

// S-SE-2 (c.3)
it.each(["en", "vi"] as const)("S-SE-2 %s breadcrumb reads Settings / pane title and marks only the pane as the current page", async language => {
  setLanguage(language);
  const { user } = renderWithApi(<SettingsPage initialSection="appearance" />);
  const crumb = screen.getByRole("navigation", { name: t("settings.breadcrumb") });
  const [root, divider, pane] = [...crumb.children];
  expect(root).toHaveTextContent(t("sidebar.settings"));
  expect(divider).toHaveTextContent("/");
  expect(divider).toHaveAttribute("aria-hidden", "true");
  expect(pane).toHaveTextContent(t("settings.section.appearance"));
  expect(pane).toHaveAttribute("aria-current", "page");
  expect(crumb.textContent).toBe(`${t("sidebar.settings")}/${t("settings.section.appearance")}`);
  expect(crumb.querySelectorAll("[aria-current]")).toHaveLength(1);
  // it follows the nav
  await user.click(screen.getByRole("button", { name: t("settings.section.notifications") }));
  expect(crumb.textContent).toBe(`${t("sidebar.settings")}/${t("settings.section.notifications")}`);
  expect(within(crumb).getByText(t("settings.section.notifications"))).toHaveAttribute("aria-current", "page");
  expect(crumb.querySelectorAll("[aria-current]")).toHaveLength(1);
});

// S-SE-2
it("S-SE-2 Escape leaves Settings unless a dialog or key recorder owns it", async () => {
  renderWithApi(<SettingsPage />);
  await screen.findByLabelText("Permission timeout");
  act(() => useUi.setState({ view: "settings" }));
  const dialog = document.createElement("div");
  dialog.setAttribute("role", "dialog");
  document.body.append(dialog);
  fireEvent.keyDown(window, { key: "Escape" });
  expect(useUi.getState().view).toBe("settings");
  dialog.remove();
  const recorder = document.createElement("button");
  recorder.dataset.settingsKeyRecorder = "armed";
  document.body.append(recorder);
  fireEvent.keyDown(window, { key: "Escape" });
  expect(useUi.getState().view).toBe("settings");
  recorder.remove();
  fireEvent.keyDown(window, { key: "Escape" });
  expect(useUi.getState().view).toBe("chat");
});

// S-SE-2
it("S-SE-2 search is a combobox, Ctrl F selects it, and content never filters", async () => {
  const { user } = renderWithApi(<SettingsPage initialSection="agents" />);
  await screen.findByLabelText("Default agent");
  const search = screen.getByRole("combobox", { name: "Search settings" });
  await user.type(search, "notification");
  expect(screen.getByLabelText("Default agent")).toBeInTheDocument();
  await user.keyboard("{Control>}f{/Control}");
  expect(search).toHaveFocus();
  expect((search as HTMLInputElement).selectionStart).toBe(0);
  expect((search as HTMLInputElement).selectionEnd).toBe("notification".length);
});

// S-SE-6
it("settings search hints only the first effective binding and hides the hint when disabled", async () => {
  const { api, container } = renderWithApi(<SettingsPage initialSection="agents" />);
  await screen.findByLabelText("Default agent");
  const hints = () => container.querySelectorAll(".settings-search > kbd");
  expect(hints()).toHaveLength(1);
  expect(hints()[0]).toHaveTextContent("Ctrl+F");
  const bind = (bindings: string[]) => act(() => useSettings.getState().set({ ...api.seed.settings, shortcuts: { ...api.seed.settings.shortcuts, bindings: { "settings.search": bindings } } }));
  bind(["Ctrl+Shift+K", "Alt+F"]);
  expect(hints()).toHaveLength(1);
  expect(hints()[0]).toHaveTextContent("Ctrl+Shift+K");
  bind(["Alt+F", "Ctrl+Shift+K"]);
  expect(hints()).toHaveLength(1);
  expect(hints()[0]).toHaveTextContent("Alt+F");
  bind([]);
  expect(hints()).toHaveLength(0);
});

// S-SE-6
it("settings search follows saved bindings live and can be disabled", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="agents" />);
  const field = await screen.findByLabelText("Default agent");
  const search = screen.getByRole("combobox", { name: "Search settings" }) as HTMLInputElement;
  await user.type(search, "notification");
  const bind = (bindings: string[]) => act(() => useSettings.getState().set({ ...api.seed.settings, shortcuts: { ...api.seed.settings.shortcuts, bindings: { "settings.search": bindings } } }));
  bind(["Ctrl+Shift+K", "Alt+F"]);
  field.focus();
  fireEvent.keyDown(field, { key: "f", ctrlKey: true });
  expect(field).toHaveFocus();
  for (const chord of [{ key: "K", ctrlKey: true, shiftKey: true }, { key: "f", altKey: true }]) {
    field.focus();
    fireEvent.keyDown(field, chord);
    expect(search).toHaveFocus();
    expect(search.selectionStart).toBe(0);
    expect(search.selectionEnd).toBe(search.value.length);
  }
  bind([]);
  field.focus();
  for (const chord of [{ key: "f", ctrlKey: true }, { key: "K", ctrlKey: true, shiftKey: true }, { key: "f", altKey: true }]) fireEvent.keyDown(field, chord);
  expect(field).toHaveFocus();
});

// S-SE-2
it("S-SE-2 fake seeds and replaces settings blocks without retaining old fields", async () => {
  const api = new FakeApi();
  expect(await api.settingsGet()).toMatchObject({ terminal: {}, network: {}, agents_launch: {}, chat: {}, appearance: {}, statusbar: {}, notifications: {}, general: {}, quick_commands: {}, source_control: {}, worktree: {}, cleanup: {}, usage: {}, shortcuts: {} });
  const changed = vi.fn();
  api.on("settings-changed", changed);
  await api.settingsSet({ terminal: { old: true, keep: true } } as never);
  const result = await api.settingsSet({ terminal: { keep: false } } as never);
  expect(result).toMatchObject({ terminal: { keep: false }, network: {} });
  expect((result as unknown as { terminal: object }).terminal).not.toHaveProperty("old");
  expect(changed).toHaveBeenLastCalledWith(result);
});

function injectedRegistry() {
  return createSettingsRegistry({
    "./panes/foo/index.tsx": { pane: {
      id: "foo", group: "app", icon: "sun", titleKey: "settings.section.appearance", descKey: "settings.pane.appearance.description",
      entries: [{ id: "font", titleKey: "settings.uiScale", keywords: ["font", "phông chữ"] }],
      Component: () => <Disclosure title="Advanced"><SearchableSetting id="font" title="Interface scale"><p>Font setting</p></SearchableSetting></Disclosure>,
    } },
    "./panes/extra/contrib.tsx": { contributions: [{ pane: "foo", group: "settings.section.general", order: 1,
      entries: [{ id: "extra", titleKey: "settings.timeout", keywords: ["timeout"] }],
      Rows: () => <SearchableSetting id="extra" title="Permission timeout"><p>Contributed setting</p></SearchableSetting>,
    }] },
  });
}

// S-SE-2
it("S-SE-2 an injected pane and contribution appear without a central pane import, and empty nav groups disappear", async () => {
  const { user } = renderWithApi(<SettingsPage registry={injectedRegistry()} />);
  const nav = screen.getByRole("navigation", { name: "Settings" });
  expect(nav.querySelectorAll("[role=group]")).toHaveLength(1);
  expect(screen.queryByRole("group", { name: "Advanced" })).toBeNull();
  await user.click(screen.getByRole("button", { name: "Appearance" }));
  expect(await screen.findByText("Contributed setting")).toBeInTheDocument();
  expect(screen.getByText("Font setting")).not.toBeVisible();
  await user.type(screen.getByRole("combobox", { name: "Search settings" }), "timeout");
  expect(await screen.findByRole("option", { name: /Permission timeout/ })).toBeInTheDocument();
});

// S-SE-2
it("S-SE-2 Enter jumps to the result, reveals its disclosure and removes the highlight after 3 seconds", async () => {
  const original = Element.prototype.scrollIntoView;
  const scroll = vi.fn();
  Element.prototype.scrollIntoView = scroll;
  try {
    const { user, container } = renderWithApi(<SettingsPage registry={injectedRegistry()} />);
    await screen.findByText("Contributed setting");
    const search = screen.getByRole("combobox", { name: "Search settings" });
    await user.type(search, "font");
    await screen.findByRole("option", { name: /Interface scale/ });
    vi.useFakeTimers();
    fireEvent.keyDown(search, { key: "ArrowUp" });
    expect(screen.getByRole("option", { name: /Interface scale/ })).toHaveAttribute("aria-selected", "true");
    fireEvent.keyDown(search, { key: "ArrowDown" });
    fireEvent.keyDown(search, { key: "Enter" });
    const row = container.querySelector('[data-settings-section="font"]')!;
    expect(row).toHaveClass("settings-target-highlight");
    expect(screen.getByText("Font setting")).toBeVisible();
    expect(scroll).toHaveBeenCalled();
    act(() => vi.advanceTimersByTime(2999));
    expect(row).toHaveClass("settings-target-highlight");
    act(() => vi.advanceTimersByTime(1));
    expect(row).not.toHaveClass("settings-target-highlight");
  } finally { vi.useRealTimers(); Element.prototype.scrollIntoView = original; }
});

// S-SE-2
it("jump_scrolls_only_the_settings_pane", async () => {
  const { container } = renderWithApi(<SettingsPage initialSection="appearance" />);
  await screen.findByLabelText("Theme");
  const content = container.querySelector<HTMLElement>(".settings-content")!;
  const row = content.querySelector('[data-settings-section="general.theme"]')!;
  const originalScroll = Element.prototype.scrollIntoView;
  const documentRoot = document.documentElement;
  const originalTop = documentRoot.scrollTop;
  const scroll = vi.fn(() => {
    container.scrollTop = 90;
    documentRoot.scrollTop = 90;
  });
  Element.prototype.scrollIntoView = scroll;
  const contentRect = vi.spyOn(content, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 100, 800, 400));
  const rowRect = vi.spyOn(row, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 520, 800, 60));
  Object.defineProperty(content, "clientHeight", { value: 400 });
  try {
    act(() => useUi.getState().openSettingsTarget({ pane: "appearance", sectionId: "general.theme" }));
    expect(container.scrollTop).toBe(0);
    expect(documentRoot.scrollTop).toBe(0);
    expect(content.scrollTop).toBe(250);
    expect(scroll).not.toHaveBeenCalled();
  } finally {
    Element.prototype.scrollIntoView = originalScroll;
    documentRoot.scrollTop = originalTop;
    contentRect.mockRestore();
    rowRect.mockRestore();
  }
});

// S-SE-2
it("S-SE-2 a deep link selects a pane, opens a collapsed disclosure and delivers its intent", async () => {
  const { container } = renderWithApi(<SettingsPage registry={injectedRegistry()} />);
  await screen.findByText("Contributed setting");
  const reveal = vi.fn();
  container.addEventListener("settings-target-reveal", reveal);
  act(() => useUi.getState().openSettingsTarget({ pane: "foo", sectionId: "font", intent: "edit" }));
  expect(screen.getByText("Font setting")).toBeVisible();
  expect(container.querySelector('[data-settings-section="font"]')).toHaveClass("settings-target-highlight");
  expect(reveal.mock.calls[0]![0].detail).toEqual({ pane: "foo", sectionId: "font", intent: "edit" });
  expect(useUi.getState().settingsTarget).toBeNull();
});

// S-SE-2
it("S-SE-2 openSettings remains an alias and closing restores the previous view", () => {
  renderWithApi(<SettingsPage />);
  act(() => {
    useUi.getState().setView("grid");
    useUi.getState().openSettings("agents");
  });
  expect(useUi.getState()).toMatchObject({ view: "settings", settingsSection: "agents" });
  fireEvent.click(screen.getByRole("button", { name: "Back to app" }));
  expect(useUi.getState().view).toBe("grid");
});

function BlockProbe() {
  const [value, patch] = useSettingsBlock("terminal");
  return <><output aria-label="block">{JSON.stringify(value)}</output><button onClick={() => void patch({ ...value, font_size: 14 })}>Replace</button></>;
}

// S-SE-2
it("S-SE-2 useSettingsBlock writes a complete block and updates from the response", async () => {
  const { api, user } = renderWithApi(<BlockProbe />);
  const terminal = { ...SETTINGS_BLOCK_DEFAULTS.terminal, font_size: 20 };
  act(() => useSettings.getState().set({ ...api.seed.settings, terminal }));
  expect(screen.getByLabelText("block")).toHaveTextContent('"font_size":20');
  await user.click(screen.getByRole("button", { name: "Replace" }));
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ terminal: { ...terminal, font_size: 14 } }] });
  expect(screen.getByLabelText("block")).toHaveTextContent('"font_size":14');
});

// S-SE-2
it("S-SE-2 C1 chrome and controls have fixed widths and the column is capped at 784px", () => {
  expect(css).toMatch(/\.settings-sidebar\s*\{[^}]*width:\s*280px/);
  expect(css).toMatch(/\.settings-column\s*\{[^}]*max-width:\s*784px/);
  expect(css).toMatch(/\.settings-control\s*\{[^}]*width:\s*270px/);
  expect(css).toContain("font-variant-numeric: tabular-nums");
  expect(css).toContain("scrollbar-gutter: stable");
  expect(css.startsWith("/* @scale-checked */")).toBe(true);
});
