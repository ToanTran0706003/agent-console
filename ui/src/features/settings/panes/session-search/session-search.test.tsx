import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { setLanguage, t } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { useSettings } from "../../../../state/settings";
import { useUi } from "../../../../state/ui";
import { renderWithApi } from "../../../../test/render";
import { Palette } from "../../../palette/Palette";
import { SettingsPage } from "../../SettingsPage";

beforeEach(() => setLanguage("en"));

// S-SE-14
it("search session contents opens a focused palette and normal reopening restores all groups", async () => {
  const api = new FakeApi();
  api.seed.settings.usage = { ...api.seed.settings.usage, session_search: true };
  const spy = vi.spyOn(api, "sessionSearch").mockResolvedValue([{ session_id: "s-a1", title: "Earlier fix", snippet: "login timeout resolved", at: "2026-11-18" }]);
  const { user } = renderWithApi(<><SettingsPage initialSection="session-search" /><Palette /></>, api);
  act(() => useUi.getState().openSettings("session-search"));
  await user.click(await screen.findByRole("button", { name: "Search session contents" }));
  expect(useUi.getState()).toMatchObject({ view: "chat", settingsTarget: null, paletteOpen: true, paletteMode: "contents" });
  const input = screen.getByRole("combobox", { name: "Session contents" });
  expect(input).toHaveFocus();
  expect(screen.queryByRole("group", { name: t("palette.actions") })).not.toBeInTheDocument();
  await user.type(input, "login timeout");
  const group = await screen.findByRole("group", { name: "Session contents" });
  expect(within(screen.getByRole("listbox")).getAllByRole("group")).toHaveLength(1);
  expect(spy).toHaveBeenCalledWith("login timeout");
  await user.click(within(group).getByRole("option", { name: /Earlier fix/ }));
  expect(useUi.getState()).toMatchObject({ currentSessionId: "s-a1", paletteOpen: false });
  act(() => useUi.getState().setPaletteOpen(true));
  expect(screen.getByRole("group", { name: t("palette.actions") })).toBeInTheDocument();
});

it("S-SE-14 fake search status counts sessions and clears on opt-out", async () => {
  const api = new FakeApi();
  expect(await api.sessionSearchStatus()).toEqual({ enabled: false, searchable_sessions: 0, backfill_complete: false });
  api.seed.settings.usage.session_search = true;
  const status = await api.sessionSearchStatus();
  expect(status.enabled).toBe(true);
  expect(status.backfill_complete).toBe(true);
  expect(status.searchable_sessions).toBeGreaterThan(0);
  expect(status.searchable_sessions).toBeLessThanOrEqual(api.seed.sessions.length);
  api.seed.settings.usage.session_search = false;
  expect((await api.sessionSearchStatus()).searchable_sessions).toBe(0);
});

// S-SE-14
it("S-SE-14 search copy limits indexing to chat sessions run in the app", async () => {
  renderWithApi(<SettingsPage initialSection="session-search" />);
  expect(await screen.findByText(`Search the chat sessions you ran in ${t("app.name")}.`)).toBeInTheDocument();
  expect(screen.getByRole("switch", { name: `Search chat sessions run in ${t("app.name")}` })).toBeInTheDocument();
});

// S-SE-14
it("S-SE-14 open search closes settings and opens the palette only when enabled", async () => {
  const api = new FakeApi();
  const { user } = renderWithApi(<SettingsPage initialSection="session-search" />, api);
  act(() => useUi.getState().openSettings("session-search"));
  const button = await screen.findByRole("button", { name: "Search session contents" });
  expect(button).toBeDisabled();
  await user.click(button);
  expect(useUi.getState()).toMatchObject({ view: "settings", paletteOpen: false });
  act(() => useSettings.getState().set({ ...api.seed.settings, usage: { ...api.seed.settings.usage, session_search: true } }));
  expect(button).toBeEnabled();
  await user.click(button);
  expect(useUi.getState()).toMatchObject({ view: "chat", settingsTarget: null, paletteOpen: true });
});

it("S-SE-14 clearing search requires confirmation and preserves other usage fields", async () => {
  const api = new FakeApi();
  api.seed.settings.usage = { ...api.seed.settings.usage, session_search: true, claude_enabled: true };
  const { user } = renderWithApi(<SettingsPage initialSection="session-search" />, api);
  expect(await screen.findByRole("switch", { name: `Search chat sessions run in ${t("app.name")}` })).toBeChecked();
  const toggle = screen.getByRole("button", { name: "Advanced", expanded: false });
  expect(toggle).toHaveClass("settings-disclosure-toggle");
  expect(toggle).not.toHaveClass("btn");
  await user.click(toggle);
  expect(toggle).toHaveAttribute("aria-expanded", "true");
  await user.click(screen.getByRole("button", { name: "Clear" }));
  let dialog = screen.getByRole("alertdialog", { name: "Clear search data on this computer?" });
  await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
  expect(api.seed.settings.usage.session_search).toBe(true);
  await user.click(screen.getByRole("button", { name: "Clear" }));
  dialog = screen.getByRole("alertdialog");
  await user.click(within(dialog).getByRole("button", { name: "Clear" }));
  await waitFor(() => expect(api.seed.settings.usage).toMatchObject({ session_search: false, claude_enabled: true, range: "d30" }));
  expect(screen.getByRole("switch", { name: `Search chat sessions run in ${t("app.name")}` })).not.toBeChecked();
});

it("S-SE-14 palette requests debounced hits only when enabled and opens the selected session", async () => {
  const api = new FakeApi();
  const spy = vi.spyOn(api, "sessionSearch").mockResolvedValue([{ session_id: "s-a1", title: "Earlier fix", snippet: "login timeout resolved", at: new Date().toISOString() }]);
  const { user } = renderWithApi(<Palette />, api);
  act(() => { useSettings.getState().set(api.seed.settings); useUi.getState().setPaletteOpen(true); });
  await user.type(screen.getByRole("combobox"), "login timeout");
  await new Promise(resolve => setTimeout(resolve, 350));
  expect(spy).not.toHaveBeenCalled();
  act(() => useSettings.getState().set({ ...api.seed.settings, usage: { ...api.seed.settings.usage, session_search: true } }));
  const group = await screen.findByRole("group", { name: "Session contents" });
  expect(spy).toHaveBeenCalledTimes(1);
  expect(spy).toHaveBeenCalledWith("login timeout");
  await user.click(within(group).getByRole("option", { name: /Earlier fix/ }));
  expect(useUi.getState()).toMatchObject({ currentSessionId: "s-a1", paletteOpen: false });
});

it("S-SE-14 disabling search ignores an in-flight response", async () => {
  const api = new FakeApi();
  api.seed.settings.usage = { ...api.seed.settings.usage, session_search: true };
  let resolve!: (hits: { session_id: string; title: string; snippet: string; at: string }[]) => void;
  vi.spyOn(api, "sessionSearch").mockImplementation(() => new Promise(done => { resolve = done; }));
  const { user } = renderWithApi(<Palette />, api);
  act(() => { useSettings.getState().set(api.seed.settings); useUi.getState().setPaletteOpen(true); });
  await user.type(screen.getByRole("combobox"), "needle");
  await waitFor(() => expect(resolve).toBeDefined());
  act(() => useSettings.getState().set({ ...api.seed.settings, usage: { ...api.seed.settings.usage, session_search: false } }));
  await act(async () => resolve([{ session_id: "s-a1", title: "Stale hit", snippet: "needle", at: "2026-01-01" }]));
  expect(screen.queryByRole("group", { name: "Session contents" })).not.toBeInTheDocument();
});

it("S-SE-14 failed clear keeps search enabled and allows retry in the confirmation", async () => {
  const api = new FakeApi();
  api.seed.settings.usage = { ...api.seed.settings.usage, session_search: true };
  const { user } = renderWithApi(<SettingsPage initialSection="session-search" />, api);
  await screen.findByRole("switch", { name: `Search chat sessions run in ${t("app.name")}` });
  await user.click(screen.getByRole("button", { name: "Advanced", expanded: false }));
  await user.click(screen.getByRole("button", { name: "Clear" }));
  const dialog = screen.getByRole("alertdialog");
  api.failNext("settingsSet", "disk full");
  await user.click(within(dialog).getByRole("button", { name: "Clear" }));
  expect(await within(dialog).findByRole("alert")).toHaveTextContent("disk full");
  expect(api.seed.settings.usage.session_search).toBe(true);
  await user.click(within(dialog).getByRole("button", { name: "Clear" }));
  await waitFor(() => expect(api.seed.settings.usage.session_search).toBe(false));
});

it("S-SE-14 fake session search returns conversation snippets only after opt-in", async () => {
  const api = new FakeApi();
  expect(await api.sessionSearch("Đơn hàng")).toEqual([]);
  api.seed.settings.usage = { ...api.seed.settings.usage, session_search: true };
  expect(await api.sessionSearch("đơn hàng")).toEqual(expect.arrayContaining([expect.objectContaining({ session_id: "s-a1", snippet: expect.stringContaining("Đơn hàng") })]));
  expect(await api.sessionSearch("  ")).toEqual([]);
  await api.settingsSet({ usage: { ...api.seed.settings.usage, session_search: false } });
  expect(await api.sessionSearch("đơn hàng")).toEqual([]);
});
