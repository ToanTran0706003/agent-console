import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { setLanguage, t } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { useSettings } from "../../../../state/settings";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../SettingsPage";
import { SettingsEffects } from "../../SettingsEffects";
import { buildSettingsIndex, searchSettings } from "../../filter";
import { pane } from "./index";

// S-SE-8
it("shows the Git-ignored files switch and saves it while preserving other appearance preferences", async () => {
  setLanguage("en");
  const { api, user } = renderWithApi(<SettingsPage initialSection="appearance" />);
  await screen.findByLabelText("Interface scale");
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
it("orders appearance rows by frequency and describes every row, including the conditional TTL", async () => {
  setLanguage("en");
  const api = new FakeApi();
  api.seed.settings.appearance = { ...api.seed.settings.appearance, cache_timer: true };
  const { container } = renderWithApi(<SettingsPage initialSection="appearance" />, api);
  await screen.findByLabelText("Interface scale");
  const rows = [...container.querySelectorAll("[data-settings-row]")];
  expect(rows.map(row => row.getAttribute("data-row"))).toEqual([
    "general.theme", "general.language", "general.scale", "appearance.font",
    "appearance.pinned", "appearance.gitIgnored", "statusbar.usage", "statusbar.claude", "statusbar.codex",
    "appearance.cache", "appearance.ttl", "appearance.tray",
  ]);
  for (const row of rows) expect(row.querySelector(".settings-description")?.textContent).toBeTruthy();
  expect(screen.getByRole("radiogroup", { name: "Theme" })).toBeInTheDocument();
  expect(screen.getByLabelText("Language").tagName).toBe("SELECT");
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
  await user.type(font, "Consolas");
  await user.tab();
  expect(api.seed.settings.appearance).toEqual({ app_font_family: "Consolas", show_git_ignored: true, show_pinned_in_groups: true, cache_timer: true, cache_timer_ttl_secs: 3600, minimize_to_tray_on_close: false });
  await user.click(screen.getByRole("radio", { name: "Remaining" }));
  await user.click(screen.getByRole("switch", { name: "Show Claude chip" }));
  await user.click(screen.getByRole("switch", { name: "Show Codex chip" }));
  expect(api.seed.settings.statusbar).toEqual({ usage_display: "remaining", show_claude: false, show_codex: false });
  for (const call of api.calls.filter(call => call.name === "settingsSet")) {
    const patch = call.args[0] as Record<string, object>;
    for (const key of Object.keys(patch)) expect(Object.keys(patch[key]!)).toHaveLength(key === "appearance" ? 6 : 3);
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
it.each(["en", "vi"] as const)("indexes distinct appearance titles and bilingual keywords for every row in %s", language => {
  setLanguage(language);
  expect(pane.entries).toHaveLength(12);
  const index = buildSettingsIndex([pane], { panes: [pane], contributions: [] }, t);
  for (const entry of pane.entries) {
    expect(t(entry.titleKey)).not.toBe(entry.titleKey);
    expect(t(entry.titleKey)).not.toBe(t(pane.titleKey));
    expect(entry.descKey && t(entry.descKey)).toBeTruthy();
    expect(entry.keywords?.length).toBeGreaterThanOrEqual(2);
  }
  for (const query of ["font", "phông", "pinned", "ghim", "cache", "bộ nhớ", "remaining", "còn lại", "gitignore", "bỏ qua"]) {
    expect(searchSettings(query, index).length, query).toBeGreaterThan(0);
  }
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
  await user.selectOptions(screen.getByLabelText("Language"), "vi");
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ language: "vi" }] });
  expect(screen.getByLabelText("Ngôn ngữ")).toHaveValue("vi");
});
