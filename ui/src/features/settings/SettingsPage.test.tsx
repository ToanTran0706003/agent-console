import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { setLanguage, t } from "../../i18n";
import { renderWithApi } from "../../test/render";
import { SettingsPage } from "./SettingsPage";
import { paneEntries, settingsRegistry, settingsPanes } from "./registry";
import { useProjects } from "../../state/projects";
import { SHORTCUTS } from "./shortcuts";

beforeEach(() => setLanguage("en"));
// S-SE-1
it("changing theme saves immediately", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="appearance" />);
  await user.click(within(await screen.findByRole("radiogroup", { name: "Theme" })).getByRole("radio", { name: "Dark" }));
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ theme: "dark" }] });
});
// S-SE-1
it("S-SE-2 search lists matching rows and opens the selected pane", async () => {
  const { user } = renderWithApi(<SettingsPage />);
  await user.type(screen.getByRole("combobox", { name: "Search settings" }), "notif");
  await user.click(await screen.findByRole("option", { name: /Send test notification/ }));
  expect(await screen.findByRole("button", { name: "Send test notification" })).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("button", { name: "Send test notification" })).toHaveFocus());
  expect(screen.queryByLabelText("Theme")).toBeNull();
});
// S-SE-1
it("custom_prefix_requires_text", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="git" />);
  // The prefix row is G2's (S-SE-5) since the W0 row was removed; an empty custom prefix is still never saved.
  await user.click(await screen.findByRole("radio", { name: "Custom" }));
  await user.click(screen.getByLabelText("Custom branch prefix"));
  await user.tab();
  expect(api.calls.some(c => c.name === "settingsSet" && "default_branch_prefix" in (c.args[0] as object))).toBe(false);
});
// S-SE-1, S-NT-1
it("Send test notification asks the core for a toast and says so; a refusal is shown, and the button stays usable", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="notifications" />);
  await user.click(await screen.findByRole("button", { name: "Send test notification" }));
  expect(api.calls).toContainEqual({ name: "notifyTest", args: [] });
  expect(await screen.findByRole("status")).toHaveTextContent("Test notification sent");
  api.failNext("notifyTest", "Windows refused the toast");
  await user.click(screen.getByRole("button", { name: "Send test notification" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Windows refused the toast");
  expect(screen.queryByRole("status")).toBeNull();
  expect(screen.getByRole("button", { name: "Send test notification" })).toBeEnabled();
});
// S-NT-1: "Toggles per kind in Settings"
it("the two notification toggles save their own setting", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="notifications" />);
  await user.click(await screen.findByLabelText("Needs permission"));
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ notify_permission: false }] });
  expect(api.calls.some(c => c.name === "settingsSet" && "notify_turn_done" in (c.args[0] as object))).toBe(false);
  await user.click(screen.getByLabelText("Turn finished"));
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ notify_turn_done: false }] });
});
// S-GL-1: "Switch in the title bar and in Settings"
it("the language chosen in Appearance switches the interface and is saved", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="appearance" />);
  await user.selectOptions(await screen.findByLabelText("Language"), "vi");
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ language: "vi" }] });
  expect(await screen.findByLabelText("Ngôn ngữ")).toBeInTheDocument();
});
// S-SE-1
it("shortcuts section lists every shortcut", async () => {
  renderWithApi(<SettingsPage initialSection="shortcuts" />);
  for (const { labelKey } of SHORTCUTS) {
    const row = await screen.findByText(t(labelKey));
    expect(row).toBeVisible();
  }
});
// S-SE-1
it("no placeholder rows", async () => {
  const { api, container, user } = renderWithApi(<SettingsPage />);
  // The import row is conditional on finding Orca, so exercise the populated source.
  api.orcaImport = { detected: true, claude: 0, codex: 0 };
  await screen.findByLabelText("Permission timeout");
  const ids = new Set<string>();
  for (const section of settingsPanes(settingsRegistry, useProjects.getState().projects)) {
    await user.click(screen.getByRole("button", { name: section.title ?? t(section.titleKey) }));
    if (section.id === "accounts") await screen.findByRole("switch", { name: "Use accounts already signed in on this computer" });
    // S-SE-8: duration is a real row, conditional on enabling the cache timer.
    if (section.id === "appearance") await user.click(await screen.findByRole("switch", { name: "Cache timer" }));
    await waitFor(() => expect(container.querySelector("[data-row]")).not.toBeNull());
    container.querySelectorAll<HTMLElement>("[data-row]").forEach(el => ids.add(el.dataset.row!));
  }
  // Conditional controls (custom shell, agent model catalogs) are covered by their pane's own tests.
  const conditional = new Set(["terminal.shell_path", "worktree.claude.model", "worktree.claude.effort", "worktree.codex.model", "worktree.codex.effort"]);
  expect([...ids].sort()).toEqual([...new Set(settingsRegistry.panes.flatMap(p => paneEntries(p, settingsRegistry).map(e => e.id)))].filter(id => !conditional.has(id)).sort());
});
// S-SE-1
it("search finds the provider accounts card", async () => {
  const { user } = renderWithApi(<SettingsPage />);
  await user.type(screen.getByRole("combobox", { name: "Search settings" }), "Claude accounts");
  await user.keyboard("{Enter}");
  expect(await screen.findByRole("region", { name: "Claude" })).toBeInTheDocument();
  expect(screen.queryByLabelText("Label")).toBeNull();
});
// S-SE-1
it("Ctrl F focuses search and empty results are explicit", async () => {
  const { user } = renderWithApi(<SettingsPage />);
  await user.keyboard("{Control>}f{/Control}");
  expect(screen.getByRole("combobox", { name: "Search settings" })).toHaveFocus();
  await user.type(screen.getByRole("combobox", { name: "Search settings" }), "no-such-setting");
  expect(await screen.findByText("No settings match")).toBeInTheDocument();
});
// S-SE-1: "Agents (default agent, default mode, Claude/Codex executable paths with Detect and the version shown)"
it("Agents: the default agent and form save, a path saves when the box is left, and Detect asks for the versions again", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="agents" />);
  await user.selectOptions(await screen.findByLabelText("Default agent"), "codex");
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ default_agent: "codex" }] });
  await user.click(screen.getByRole("radio", { name: "Terminal" }));
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ default_mode: "terminal" }] });
  await user.type(screen.getByLabelText("Claude executable"), "C:/tools/claude.exe");
  await user.tab();
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ claude_path: "C:/tools/claude.exe" }] });
  const before = api.calls.filter(c => c.name === "healthCheck").length;
  await user.click(screen.getByRole("button", { name: "Detect again" }));
  expect(api.calls.filter(c => c.name === "healthCheck").length).toBe(before + 1);
});
// S-SE-1 (CEO 00:22): a result shows its pane name only when it differs from the row title
it("search results never repeat the title as the pane name", async () => {
  const { user, container } = renderWithApi(<SettingsPage />);
  await user.type(screen.getByRole("combobox", { name: "Search settings" }), "Terminal");
  await screen.findAllByRole("option");
  for (const option of container.querySelectorAll(".settings-search-result")) {
    const small = option.querySelector("small");
    if (small) expect(small.textContent).not.toBe(option.querySelector("b")!.textContent);
  }
});
