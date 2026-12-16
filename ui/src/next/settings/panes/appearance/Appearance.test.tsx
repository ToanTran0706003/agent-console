import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { setLanguage, t } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { useSettings } from "../../../../state/settings";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../../Settings";
import { SettingsEffects } from "../../../../features/settings/SettingsEffects";
import { buildSettingsIndex, searchSettings } from "../../../../features/settings/filter";
import { pane } from "./index";
import { pane as generalPane } from "../general";
import { pane as gitPane } from "../../../../features/settings/panes/git";
import settingsCss from "../../../../features/settings/settings.css?raw";

afterEach(() => vi.restoreAllMocks());
// S-VI-17
it("ui_font_stack_appends_inter_and_preloads_bundled", async () => {
  const previous = Object.getOwnPropertyDescriptor(document, "fonts");
  const load = vi.fn().mockResolvedValue([]);
  Object.defineProperty(document, "fonts", { configurable: true, value: { load } });
  try {
    const api = new FakeApi();
    api.seed.settings.appearance.app_font_family = "Arial, Inter, Arial";
    const view = renderWithApi(<><SettingsEffects /><SettingsPage initialSection="appearance" /></>, api);
    await screen.findByLabelText(t("settings.u.font"));
    await waitFor(() => expect(document.documentElement.style.getPropertyValue("--font-sans")).toBe('"Arial", "Inter", "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif'));
    expect(load).toHaveBeenCalledTimes(2);
    expect(load).toHaveBeenCalledWith('13px "JetBrains Mono"', "aĂẪ");
    expect(load).toHaveBeenCalledWith('14px "Inter"', "aĂẪ");
    act(() => useSettings.getState().set({ ...api.seed.settings, appearance: { ...api.seed.settings.appearance, app_font_family: "" } }));
    expect(document.documentElement.style.getPropertyValue("--font-sans")).toBe("");
    view.unmount();
  } finally {
    if (previous) Object.defineProperty(document, "fonts", previous);
    else Reflect.deleteProperty(document, "fonts");
  }
});

// S-VI-17, T29: the default font help and search metadata name the bundled face.
it.each(["en", "vi"] as const)("names Inter in the default font copy (%s)", language => {
  setLanguage(language);
  expect(t("settings.u.fontDescription")).toContain("Inter");
  expect(t("settings.u.defaultFont")).toContain("Inter");
  expect(pane.entries.find(entry => entry.id === "appearance.font")?.keywords).toContain("Inter");
});

// S-SE-8
it.each(["en", "vi"] as const)("offers System first, saves it and resolves its display language from Windows (%s)", async language => {
  vi.spyOn(navigator, "language", "get").mockReturnValue("vi-VN");
  setLanguage(language);
  const { api, user } = renderWithApi(<SettingsPage initialSection="general" />);
  const select = await screen.findByLabelText(t("settings.language"));
  expect(select.tagName).toBe("SELECT");
  const options = within(select).getAllByRole("option");
  expect(options.map(option => option.getAttribute("value"))).toEqual(["system", "en", "vi"]);
  expect(options[0]).toHaveTextContent(language === "en" ? "System (follows Windows)" : "Hệ thống (theo Windows)");
  await user.selectOptions(select, "system");
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ language: "system" }] });
  expect(api.seed.settings.language).toBe("system");
  expect(await screen.findByLabelText("Ngôn ngữ")).toHaveValue("system");
  for (const query of ["system", "hệ thống"]) {
    const index = buildSettingsIndex([generalPane], { panes: [generalPane], contributions: [] }, t);
    expect(searchSettings(query, index).some(hit => hit.sectionId === "general.language")).toBe(true);
  }
});

// S-SE-8
it("shows the Git-ignored files switch and saves it while preserving other appearance preferences", async () => {
  setLanguage("en");
  const { api, user } = renderWithApi(<SettingsPage initialSection="git" />);
  await screen.findByRole("switch", { name: "Show Git-ignored files" });
  const toggle = screen.queryByRole("switch", { name: "Show Git-ignored files" });
  expect(toggle).toBeInTheDocument();
  expect(toggle).toHaveAttribute("aria-checked", "true");
  await user.click(toggle!);
  await waitFor(() => expect(api.seed.settings.appearance.show_git_ignored).toBe(false));
  expect(api.seed.settings.appearance.app_font_family).toBe("");
  act(() => setLanguage("vi"));
  expect(await screen.findByRole("switch", { name: "Hiện tệp bị Git bỏ qua" })).toHaveAttribute("aria-checked", "false");
});

// S-SE-8
// S-BG-3: the Background group follows theme, scale and font; empty, it is one row
it("orders appearance rows by frequency and describes every row, including the conditional TTL", async () => {
  setLanguage("en");
  const api = new FakeApi();
  api.seed.settings.appearance = { ...api.seed.settings.appearance, cache_timer: true };
  const { container } = renderWithApi(<SettingsPage initialSection="appearance" />, api);
  await screen.findByLabelText("Interface scale");
  const rows = [...container.querySelectorAll("[data-settings-row]")];
  expect(rows.map(row => row.getAttribute("data-row"))).toEqual([
    "general.theme", "general.scale", "appearance.font", "background.image",
    "appearance.cardLayout", "appearance.pinned", "statusbar.usage", "statusbar.claude", "statusbar.codex",
    "statusbar.monitor", "appearance.cache", "appearance.ttl",
  ]);
  for (const row of rows) expect(row.querySelector(".settings-description")?.textContent).toBeTruthy();
  expect(screen.getByRole("radiogroup", { name: "Theme" })).toBeInTheDocument();
  expect(screen.getByLabelText("Interface font")).toHaveClass("input");
});

// S-SE-8
it("saves complete appearance and statusbar blocks, preserves siblings, and hides TTL when off", async () => {
  setLanguage("en");
  const { api, user } = renderWithApi(<SettingsPage initialSection="appearance" />);
  const cache = await screen.findByRole("switch", { name: "Cache timer" });
  expect(screen.queryByRole("radiogroup", { name: "Timer duration" })).toBeNull();
  await user.click(cache);
  await user.click(screen.getByRole("radio", { name: "1 hour" }));
  await user.click(screen.getByRole("switch", { name: "Also show pinned sessions in groups" }));
  const font = screen.getByLabelText("Interface font");
  await user.clear(font);
  await user.type(font, "Consolas");
  await user.tab();
  expect(api.seed.settings.appearance).toEqual({ app_font_family: "Consolas", show_git_ignored: true, show_pinned_in_groups: true, cache_timer: true, cache_timer_ttl_secs: 3600, minimize_to_tray_on_close: false });
  await user.click(screen.getByRole("radio", { name: "Remaining" }));
  await user.click(screen.getByRole("switch", { name: "Show Claude chip" }));
  await user.click(screen.getByRole("switch", { name: "Show Codex chip" }));
  await user.click(screen.getByRole("switch", { name: "Machine resources" }));
  expect(api.seed.settings.statusbar).toEqual({ usage_display: "remaining", show_claude: false, show_codex: false, show_monitor: false });
  for (const call of api.calls.filter(call => call.name === "settingsSet")) {
    const patch = call.args[0] as Record<string, object>;
    for (const key of Object.keys(patch)) expect(Object.keys(patch[key]!)).toHaveLength(key === "appearance" ? 6 : 4);
  }
  await user.click(cache);
  expect(screen.queryByRole("radiogroup", { name: "Timer duration" })).toBeNull();
});

// S-SE-8
it("reports block-save failures inline and retains the saved state", async () => {
  setLanguage("en");
  const { api, user } = renderWithApi(<SettingsPage initialSection="appearance" />);
  const cache = await screen.findByRole("switch", { name: "Cache timer" });
  api.failNext("settingsSet", "Save failed");
  await user.click(cache);
  expect(await screen.findByRole("alert")).toHaveTextContent("Save failed");
  expect(cache).toHaveAttribute("aria-checked", "false");
  await user.click(cache);
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
});

// S-SE-8
it("preserves two edits to the same block while the first save is still pending", async () => {
  setLanguage("en");
  const { api, user } = renderWithApi(<SettingsPage initialSection="appearance" />);
  await screen.findByRole("switch", { name: "Cache timer" });
  const original = api.settingsSet.bind(api);
  let finish!: () => void;
  vi.spyOn(api, "settingsSet").mockImplementationOnce(patch => new Promise(resolve => {
    finish = () => { void original(patch).then(resolve); };
  }));
  await user.click(screen.getByRole("switch", { name: "Also show pinned sessions in groups" }));
  await user.click(screen.getByRole("switch", { name: "Cache timer" }));
  await act(async () => finish());
  await waitFor(() => expect(api.seed.settings.appearance).toMatchObject({ show_pinned_in_groups: true, cache_timer: true }));
});

// S-SE-8
// S-BG-3: seven search entries for the Background group, with bilingual keywords
it.each(["en", "vi"] as const)("indexes distinct appearance titles and bilingual keywords for every row in %s", language => {
  setLanguage(language);
  expect(pane.entries).toHaveLength(18);
  expect(pane.entries.slice(11).map(entry => entry.id)).toEqual(["background.image", "background.fit", "background.dim", "background.panel", "background.blur", "background.paused", "background.pauseInactive"]);
  const index = buildSettingsIndex([pane], { panes: [pane], contributions: [] }, t);
  for (const entry of pane.entries) {
    expect(t(entry.titleKey)).not.toBe(entry.titleKey);
    expect(t(entry.titleKey)).not.toBe(t(pane.titleKey));
    expect(entry.descKey && t(entry.descKey)).toBeTruthy();
    expect(entry.keywords?.length).toBeGreaterThanOrEqual(2);
  }
  for (const query of ["font", "phông", "pinned", "ghim", "cache", "bộ nhớ", "remaining", "còn lại"]) {
    expect(searchSettings(query, index).length, query).toBeGreaterThan(0);
  }
  const gitIndex = buildSettingsIndex([gitPane], { panes: [gitPane], contributions: [] }, t);
  for (const query of ["gitignore", "bỏ qua"]) expect(searchSettings(query, gitIndex).some(hit => hit.sectionId === "appearance.gitIgnored"), query).toBe(true);
  // every Background row is found by its English and its Vietnamese words (S-BG-3)
  for (const [query, id] of [
    ["wallpaper", "background.image"], ["ảnh nền", "background.image"], ["gif", "background.image"],
    ["tile", "background.fit"], ["vị trí", "background.fit"], ["fade", "background.dim"], ["độ phủ", "background.dim"],
    ["transparency", "background.panel"], ["trong suốt", "background.panel"],
    ["blur", "background.blur"], ["làm nhoè", "background.blur"], ["pause", "background.paused"], ["tạm dừng", "background.paused"],
    ["inactive", "background.pauseInactive"], ["không hoạt động", "background.pauseInactive"],
  ] as const) {
    expect(searchSettings(query, index).map(result => result.sectionId), query).toContain(id);
  }
});

// S-SE-8
it("hides scale Reset at 100, shows it at 110, and saves 100 when clicked", async () => {
  setLanguage("en");
  const { api, user, container } = renderWithApi(<><style>{settingsCss}</style><SettingsPage initialSection="appearance" /></>);
  const scale = await screen.findByLabelText("Interface scale");
  const resetSlot = container.querySelector(".settings-scale-reset")!;
  expect(resetSlot).toBeInTheDocument();
  expect(getComputedStyle(resetSlot).visibility).toBe("hidden");
  expect(getComputedStyle(scale.parentElement!).flex).toBe("0 0 100%");
  expect(screen.queryByRole("button", { name: "Reset" })).toBeNull();
  await user.selectOptions(scale, "110");
  const reset = await screen.findByRole("button", { name: "Reset" });
  expect(reset).toHaveClass("btn", "btn-ghost", "btn-sm");
  await user.click(reset);
  await waitFor(() => expect(scale).toHaveValue("100"));
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ ui_scale: 100 }] });
  expect(screen.queryByRole("button", { name: "Reset" })).toBeNull();
});

// S-SE-8
it("associates scale shortcuts and save errors with the select and keeps the alert icon", async () => {
  setLanguage("en");
  const { api, user } = renderWithApi(<SettingsPage initialSection="appearance" />);
  const scale = await screen.findByLabelText("Interface scale");
  expect(scale).toHaveAccessibleDescription(`${t("settings.uiScaleDescription")} Ctrl+= larger / Ctrl+- smaller / Ctrl+0 reset / Ctrl + ${t("settings.uiScaleWheel")}`);
  api.failNext("settingsSet", "Cannot save scale");
  await user.selectOptions(scale, "110");
  const error = await screen.findByRole("alert");
  expect(error).toHaveTextContent("Cannot save scale");
  expect(error.querySelector("svg")).toBeInTheDocument();
  expect(scale).toHaveAttribute("aria-invalid", "true");
  expect(scale.getAttribute("aria-describedby")?.split(" ")).toContain(error.id);
});

// S-SE-8
it.each(["en", "vi"] as const)("shows scale shortcuts in the description with localized actions in %s", async language => {
  setLanguage(language);
  const { container } = renderWithApi(<SettingsPage initialSection="appearance" />);
  await screen.findByLabelText(t("settings.uiScale"));
  const description = container.querySelector('[data-row="general.scale"] .settings-label')!;
  expect([...description.querySelectorAll("kbd.kbd")].map(kbd => kbd.textContent)).toEqual(["Ctrl+=", "Ctrl+-", "Ctrl+0", "Ctrl"]); // M20-T26: the last chip is the wheel's
  for (const word of language === "en" ? ["larger", "smaller", "reset"] : ["to hơn", "nhỏ hơn", "đặt lại"]) expect(description).toHaveTextContent(word);
  expect(description).toHaveTextContent(`Ctrl + ${t("settings.uiScaleWheel")}`);
});

// S-SE-8, S-VI-9
it.each(["en", "vi"] as const)("keeps each scale shortcut with its action when wrapping in %s", async language => {
  setLanguage(language);
  const { container } = renderWithApi(<SettingsPage initialSection="appearance" />);
  await screen.findByLabelText(t("settings.uiScale"));
  const items = container.querySelectorAll('[data-row="general.scale"] .settings-hint-item');
  expect(items).toHaveLength(4); // M20-T26: the three keys, then the wheel
  const words = language === "en" ? ["larger", "smaller", "reset"] : ["to hơn", "nhỏ hơn", "đặt lại"];
  ["Ctrl+=", "Ctrl+-", "Ctrl+0"].forEach((shortcut, index) => {
    expect(items[index]!.querySelector("kbd")!).toHaveTextContent(shortcut);
    expect(items[index]!).toHaveTextContent(words[index]!);
  });
  expect(items[3]!.querySelector("kbd")!).toHaveTextContent("Ctrl"); // the wheel is a chip and its gesture, like the three above (CEO R1)
  expect(items[3]!.textContent).toBe(`Ctrl + ${t("settings.uiScaleWheel")}`);
  expect(settingsCss).toMatch(/\.settings-hint-item\s*\{[^}]*white-space:\s*nowrap/);
});

// S-SE-8
it("saves Compact card layout while preserving sidebar siblings and reflects external store changes", async () => {
  setLanguage("en");
  const api = new FakeApi();
  api.seed.settings.sidebar = { ...api.seed.settings.sidebar, collapsed: true, show_done: true, sort_by: "name" };
  const originalSidebar = { ...api.seed.settings.sidebar };
  const { user } = renderWithApi(<SettingsPage initialSection="appearance" />, api);
  const group = await screen.findByRole("radiogroup", { name: "Card layout" });
  const compact = within(group).getByRole("radio", { name: t("sidebar.layoutCompact") });
  const detailed = within(group).getByRole("radio", { name: t("sidebar.layoutDetailed") });
  expect(detailed).toHaveAttribute("aria-checked", "true");
  await user.click(compact);
  await waitFor(() => expect(compact).toHaveAttribute("aria-checked", "true"));
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ sidebar: { ...originalSidebar, layout: "compact" } }] });
  act(() => useSettings.getState().set({ ...api.seed.settings, sidebar: { ...originalSidebar, layout: "detailed" } }));
  expect(detailed).toHaveAttribute("aria-checked", "true");
  detailed.focus();
  await user.keyboard("{ArrowRight}");
  await waitFor(() => expect(compact).toHaveAttribute("aria-checked", "true"));
  expect(compact).toHaveFocus();
});

// S-SE-8
it("reports a card-layout save failure inline and retains the saved layout", async () => {
  setLanguage("en");
  const { api, user } = renderWithApi(<SettingsPage initialSection="appearance" />);
  const group = await screen.findByRole("radiogroup", { name: "Card layout" });
  api.failNext("settingsSet", "Cannot save layout");
  await user.click(within(group).getByRole("radio", { name: t("sidebar.layoutCompact") }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Cannot save layout");
  expect(within(group).getByRole("radio", { name: t("sidebar.layoutDetailed") })).toHaveAttribute("aria-checked", "true");
});

// S-SE-8
it("applies the saved font live and restores the default font when cleared or unmounted", () => {
  const original = document.documentElement.style.getPropertyValue("--font-sans");
  document.documentElement.style.removeProperty("--font-sans");
  const { api, unmount } = renderWithApi(<SettingsEffects />);
  try {
    act(() => useSettings.getState().set({ ...api.seed.settings, appearance: { ...api.seed.settings.appearance, app_font_family: "Consolas" } }));
    expect(document.documentElement.style.getPropertyValue("--font-sans")).toContain("Consolas");
    act(() => useSettings.getState().set(api.seed.settings));
    expect(document.documentElement.style.getPropertyValue("--font-sans")).toBe("");
    act(() => useSettings.getState().set({ ...api.seed.settings, appearance: { ...api.seed.settings.appearance, app_font_family: "Segoe UI" } }));
    unmount();
    expect(document.documentElement.style.getPropertyValue("--font-sans")).toBe("");
  } finally {
    if (original) document.documentElement.style.setProperty("--font-sans", original);
    else document.documentElement.style.removeProperty("--font-sans");
  }
});

// S-SE-8
it("keeps theme, language and scale as their existing top-level settings", async () => {
  setLanguage("en");
  const { api, user } = renderWithApi(<SettingsPage initialSection="appearance" />);
  await screen.findByLabelText("Interface scale");
  await user.click(within(screen.getByRole("radiogroup", { name: "Theme" })).getByRole("radio", { name: "Dark" }));
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ theme: "dark" }] });
  fireEvent.change(screen.getByLabelText("Interface scale"), { target: { value: "125" } });
  await waitFor(() => expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ ui_scale: 125 }] }));
  await user.click(screen.getByRole("button", { name: "General" }));
  await user.selectOptions(screen.getByLabelText("Language"), "vi");
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ language: "vi" }] });
  expect(screen.getByLabelText("Ngôn ngữ")).toHaveValue("vi");
});
