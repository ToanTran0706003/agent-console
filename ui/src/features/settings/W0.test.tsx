import { act, fireEvent, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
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
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";

beforeEach(() => setLanguage("en"));

// S-SE-2
it("S-SE-2 grouped nav rows are full-width left-aligned buttons without tooltips or a selected marker", async () => {
  renderWithApi(<><style>{primitiveCss}{css}</style><SettingsPage /></>);
  await screen.findByLabelText("Permission timeout (minutes)");
  const nav = screen.getByRole("navigation", { name: "Settings" });
  const row = screen.getByRole("button", { name: "General" });
  // SG pins its progress tooltip above the groups; ordinary pane rows keep the W0 contract.
  expect(nav.querySelector(".settings-nav-group .tooltip-trigger")).toBeNull();
  expect(screen.getByRole("button", { name: "Get started" }).closest(".tooltip-trigger")).not.toBeNull();
  expect(row).not.toHaveClass("btn");
  expect(row.parentElement).toHaveClass("settings-nav-group");
  expect(row.querySelector("svg")).toHaveAttribute("width", "16");
  expect(row.querySelector("span")).toHaveTextContent("General");
  const style = getComputedStyle(row);
  expect(style.display).toBe("flex");
  expect(style.justifyContent).toBe("flex-start");
  expect(style.width).toBe("100%");
  expect(style.height).toBe("32px");
  expect(style.padding).toBe("0px 8px");
  expect(style.gap).toBe("8px");
  expect(style.borderRadius).toBe("6px");
  expect(style.fontSize).toBe("13px");
  expect(style.lineHeight).toBe("18px");
  expect(style.fontWeight).toBe("500");
  expect(style.boxShadow).not.toContain("inset");
  expect(css).toMatch(/\.settings-nav-item:hover\s*\{[^}]*background:\s*var\(--hover-fill\)/);
  expect(css).toMatch(/\.settings-nav-item\[aria-current="page"\]\s*\{[^}]*background:\s*var\(--sidebar-accent\)[^}]*color:\s*var\(--sidebar-accent-foreground\)/);
});

// S-SE-2
it("S-SE-2 search rows align left at 40px and expose the keyboard-active descendant", async () => {
  const { user } = renderWithApi(<><style>{primitiveCss}{css}</style><SettingsPage /></>);
  const search = screen.getByRole("combobox", { name: "Search settings" });
  await user.type(search, "notification");
  await user.keyboard("{ArrowDown}");
  const row = screen.getAllByRole("option")[0]!;
  expect(row).not.toHaveClass("btn");
  expect(getComputedStyle(row).justifyContent).toBe("flex-start");
  expect(getComputedStyle(row).height).toBe("40px");
  expect(row.querySelector("svg")).toHaveAttribute("width", "16");
  expect(getComputedStyle(row.querySelector("b")!).fontSize).toBe("13px");
  expect(getComputedStyle(row.querySelector("b")!).lineHeight).toBe("18px");
  // the pane name shows only when it differs from the title, so check it on a row that has one
  const small = screen.getAllByRole("option").map(o => o.querySelector("small")).find(Boolean)!;
  expect(getComputedStyle(small).fontSize).toBe("12px");
  expect(getComputedStyle(small).lineHeight).toBe("16px");
  expect(row).toHaveAttribute("aria-selected", "true");
  expect(search).toHaveAttribute("aria-activedescendant", row.id);
  expect(css).toMatch(/\.settings-search-result\[aria-selected="true"\]\s*\{[^}]*background:\s*var\(--sidebar-accent\)/);
});

// S-SE-2
it("S-SE-2 opening or jumping to a pane scrolls to top without highlighting it", async () => {
  const { container, user } = renderWithApi(<SettingsPage />);
  await screen.findByLabelText("Permission timeout (minutes)");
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
  await screen.findByLabelText("Permission timeout (minutes)");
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
  await screen.findByLabelText("Permission timeout (minutes)");
  act(() => useUi.setState({ view: "settings" }));
  const search = screen.getByRole("combobox");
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

// S-SE-2
it("S-SE-2 Escape leaves Settings unless a dialog or key recorder owns it", async () => {
  renderWithApi(<SettingsPage />);
  await screen.findByLabelText("Permission timeout (minutes)");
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
      id: "foo", group: "interface", icon: "sun", titleKey: "settings.section.appearance", descKey: "settings.pane.appearance.description",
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
  expect(css).toMatch(/\.settings-control\s*\{[^}]*width:\s*280px/);
  expect(css).toContain("font-variant-numeric: tabular-nums");
  expect(css).toContain("scrollbar-gutter: stable");
  expect(css.startsWith("/* @scale-checked */")).toBe(true);
});
