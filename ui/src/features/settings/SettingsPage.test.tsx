import { screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { setLanguage, t } from "../../i18n";
import { renderWithApi } from "../../test/render";
import { SettingsPage } from "./SettingsPage";
import { SETTING_ROWS, SECTIONS } from "./rows";
import { SHORTCUTS } from "./shortcuts";

beforeEach(() => setLanguage("en"));
it("changing theme saves immediately", async () => {
  const { api, user } = renderWithApi(<SettingsPage />);
  await user.selectOptions(await screen.findByLabelText("Theme"), "dark");
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ theme: "dark" }] });
});
it("search shows matching rows across sections", async () => {
  const { user } = renderWithApi(<SettingsPage />);
  await user.type(screen.getByRole("searchbox", { name: "Search settings" }), "notif");
  expect(await screen.findByRole("button", { name: "Send test notification" })).toBeInTheDocument();
  expect(screen.queryByLabelText("Theme")).toBeNull();
});
it("custom_prefix_requires_text", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="git" />);
  await user.selectOptions(await screen.findByLabelText("Default branch prefix"), "custom");
  await user.click(screen.getByLabelText("Custom prefix"));
  await user.tab();
  expect(screen.getByText("Enter a prefix or choose another option")).toBeInTheDocument();
  expect(api.calls.some(c => c.name === "settingsSet" && "default_branch_prefix" in (c.args[0] as object))).toBe(false);
});
it("test notification control stays enabled while notifyTest is unavailable", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="notifications" />);
  await user.click(await screen.findByRole("button", { name: "Send test notification" }));
  expect(screen.getByRole("button", { name: "Send test notification" })).toBeEnabled();
  expect(api.calls.some(c => c.name === "notifyTest")).toBe(false);
});
it("shortcuts section lists every shortcut", async () => {
  renderWithApi(<SettingsPage initialSection="shortcuts" />);
  expect(await screen.findAllByRole("row")).toHaveLength(SHORTCUTS.length);
});
it("no placeholder rows", async () => {
  const { container, user } = renderWithApi(<SettingsPage />);
  await screen.findByLabelText("Theme");
  const ids = new Set<string>();
  for (const section of SECTIONS) {
    await user.click(screen.getByRole("button", { name: t(section.labelKey) }));
    if (section.id === "projects") await user.click(await screen.findByRole("tab", { name: "Project C" }));
    if (section.id === "accounts") await user.click(screen.getByRole("button", { name: "Add account" }));
    await waitFor(() => expect(container.querySelector("[data-row]")).not.toBeNull());
    container.querySelectorAll<HTMLElement>("[data-row]").forEach(el => ids.add(el.dataset.row!));
  }
  expect([...ids].sort()).toEqual(SETTING_ROWS.map(r => r.id).sort());
});
it("search finds account form fields without opening the form first", async () => {
  const { user } = renderWithApi(<SettingsPage />);
  await user.type(screen.getByRole("searchbox"), "Config folder");
  expect(await screen.findByLabelText("Config folder")).toBeInTheDocument();
  expect(screen.queryByLabelText("Label")).toBeNull();
});
it("Ctrl F focuses search and empty results are explicit", async () => {
  const { user } = renderWithApi(<SettingsPage />);
  await user.keyboard("{Control>}f{/Control}");
  expect(screen.getByRole("searchbox")).toHaveFocus();
  await user.type(screen.getByRole("searchbox"), "no-such-setting");
  expect(await screen.findByText("No settings match")).toBeInTheDocument();
});
