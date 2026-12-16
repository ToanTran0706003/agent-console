import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import type { SessionSearchStatus } from "../../../../bindings/SessionSearchStatus";
import { setLanguage, t } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { useSettings } from "../../../../state/settings";
import { useUi } from "../../../../state/ui";
import { renderWithApi } from "../../../../test/render";
import { Palette } from "../../../../features/palette/Palette";
import { SettingsPage } from "../../../Settings";

beforeEach(() => setLanguage("en"));

// S-SE-14, M20-T18: the state is said once, in the status line; the palette row says what its button does.
it("session_search_prints_its_state_once: off, on and failing", async () => {
  const api = new FakeApi();
  const first = renderWithApi(<SettingsPage initialSection="session-search" />, api);
  const { user } = first;
  const toggle = await screen.findByRole("switch");
  const off = "Search is off. No conversation text is indexed for search.";
  expect(screen.getAllByText(off)).toHaveLength(1);
  expect(screen.getByRole("button", { name: "Search session contents" })).toBeDisabled();
  expect(screen.getByText("Turn search on above to use this.")).toBeInTheDocument();
  await user.click(toggle);
  await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent(/sessions searchable/));
  expect(screen.queryByText(off)).toBeNull();
  expect(screen.queryByText(/Search is (on|off)/)).toBeNull();
  expect(screen.getByText("Find conversation text in the command palette.")).toBeInTheDocument();
  expect(screen.queryByText("Turn search on above to use this.")).toBeNull();
  await user.click(toggle);
  await waitFor(() => expect(screen.getAllByText(off)).toHaveLength(1));
  // An unreadable index reports itself once, and the row below it does not repeat it. The first pane goes away first, so there is one status line to find.
  first.unmount();
  const failing = new FakeApi();
  failing.seed.settings.usage = { ...failing.seed.settings.usage, session_search: true };
  vi.spyOn(failing, "sessionSearchStatus").mockRejectedValue(new Error("index unreadable"));
  renderWithApi(<SettingsPage initialSection="session-search" />, failing);
  await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("Could not check search status"));
  expect(screen.getAllByText(/Could not check search status/)).toHaveLength(1);
  expect(screen.getByText("Find conversation text in the command palette.")).toBeInTheDocument();
});

// S-SE-14
it("search status backs off consecutive errors, caps retries, and resets after success", async () => {
  const api = new FakeApi();
  api.seed.settings.usage = { ...api.seed.settings.usage, session_search: true };
  const check = vi.spyOn(api, "sessionSearchStatus").mockRejectedValue(new Error("offline"));
  vi.useFakeTimers();
  const { unmount } = renderWithApi(<SettingsPage initialSection="session-search" />, api);
  try {
    await act(async () => {});
    let calls = 1;
    for (const delay of [2000, 4000, 8000, 16000, 30000, 30000]) {
      await act(async () => { await vi.advanceTimersByTimeAsync(delay - 1); });
      expect(check).toHaveBeenCalledTimes(calls);
      await act(async () => { await vi.advanceTimersByTimeAsync(1); });
      expect(check).toHaveBeenCalledTimes(++calls);
    }
    check.mockResolvedValueOnce({ enabled: true, searchable_sessions: 3, backfill_complete: false });
    await act(async () => { await vi.advanceTimersByTimeAsync(30000); });
    expect(check).toHaveBeenCalledTimes(++calls);
    for (const delay of [2000, 2000, 4000]) {
      await act(async () => { await vi.advanceTimersByTimeAsync(delay - 1); });
      expect(check).toHaveBeenCalledTimes(calls);
      await act(async () => { await vi.advanceTimersByTimeAsync(1); });
      expect(check).toHaveBeenCalledTimes(++calls);
    }
    unmount();
    await act(async () => { await vi.advanceTimersByTimeAsync(60000); });
    expect(check).toHaveBeenCalledTimes(calls);
  } finally { unmount(); vi.useRealTimers(); }
});

// S-SE-14
it("search status preserves the complete cadence on errors and cancels retries on opt-out", async () => {
  const api = new FakeApi();
  api.seed.settings.usage = { ...api.seed.settings.usage, session_search: true };
  const check = vi.spyOn(api, "sessionSearchStatus")
    .mockResolvedValueOnce({ enabled: true, searchable_sessions: 5, backfill_complete: true })
    .mockRejectedValue(new Error("offline"));
  vi.useFakeTimers();
  const { unmount } = renderWithApi(<SettingsPage initialSection="session-search" />, api);
  try {
    await act(async () => {});
    await act(async () => { await vi.advanceTimersByTimeAsync(10000); });
    expect(check).toHaveBeenCalledTimes(2);
    await act(async () => { await vi.advanceTimersByTimeAsync(9999); });
    expect(check).toHaveBeenCalledTimes(2);
    await act(async () => { await vi.advanceTimersByTimeAsync(1); });
    expect(check).toHaveBeenCalledTimes(3);
    act(() => useSettings.getState().set({ ...api.seed.settings, usage: { ...api.seed.settings.usage, session_search: false } }));
    await act(async () => { await vi.advanceTimersByTimeAsync(60000); });
    expect(check).toHaveBeenCalledTimes(3);
  } finally { unmount(); vi.useRealTimers(); }
});

// S-SE-14
it("search status does not mutate its live hint when visible text stays the same", async () => {
  const api = new FakeApi();
  api.seed.settings.usage = { ...api.seed.settings.usage, session_search: true };
  const check = vi.spyOn(api, "sessionSearchStatus")
    .mockResolvedValue({ enabled: true, searchable_sessions: 5, backfill_complete: false });
  vi.useFakeTimers();
  const { unmount } = renderWithApi(<SettingsPage initialSection="session-search" />, api);
  const mutations = vi.fn();
  const observer = new MutationObserver(mutations);
  try {
    await act(async () => {});
    const hint = screen.getByRole("status");
    observer.observe(hint, { subtree: true, characterData: true, childList: true });
    await act(async () => { await vi.advanceTimersByTimeAsync(2000); });
    expect(mutations).not.toHaveBeenCalled();
    check.mockResolvedValue({ enabled: true, searchable_sessions: 6, backfill_complete: false });
    await act(async () => { await vi.advanceTimersByTimeAsync(2000); });
    expect(hint).toHaveTextContent("6 sessions searchable");
    expect(mutations).toHaveBeenCalledTimes(1);
  } finally { observer.disconnect(); unmount(); vi.useRealTimers(); }
});

// S-SE-14
it("search status retries errors, polls until complete, and ignores a late response after opt-out", async () => {
  const api = new FakeApi();
  api.seed.settings.usage = { ...api.seed.settings.usage, session_search: true };
  let resolve!: (status: SessionSearchStatus) => void;
  const check = vi.spyOn(api, "sessionSearchStatus")
    .mockRejectedValueOnce(new Error("index unavailable"))
    .mockResolvedValueOnce({ enabled: true, searchable_sessions: 3, backfill_complete: false })
    .mockResolvedValueOnce({ enabled: true, searchable_sessions: 5, backfill_complete: true })
    .mockImplementation(() => new Promise(done => { resolve = done; }));
  vi.useFakeTimers();
  const { unmount } = renderWithApi(<SettingsPage initialSection="session-search" />, api);
  try {
    await act(async () => {});
    expect(screen.getByRole("status")).toHaveTextContent("Could not check search status. Retrying… Something went wrong");
    expect(screen.getByText("index unavailable")).not.toBeVisible();
    expect(screen.getByRole("status").querySelector("svg")).not.toBeNull();
    await act(async () => { await vi.advanceTimersByTimeAsync(2000); });
    expect(screen.getByRole("status")).toHaveTextContent("3 sessions searchable · Indexing in progress");
    await act(async () => { await vi.advanceTimersByTimeAsync(2000); });
    expect(screen.getByRole("status")).toHaveTextContent("5 sessions searchable · Indexing complete");
    await act(async () => { await vi.advanceTimersByTimeAsync(9999); });
    expect(check).toHaveBeenCalledTimes(3);
    await act(async () => { await vi.advanceTimersByTimeAsync(1); });
    expect(check).toHaveBeenCalledTimes(4);
    act(() => useSettings.getState().set({ ...api.seed.settings, usage: { ...api.seed.settings.usage, session_search: false } }));
    await act(async () => resolve({ enabled: true, searchable_sessions: 99, backfill_complete: true }));
    expect(screen.getByRole("status")).toHaveTextContent("Search is off");
    await act(async () => { await vi.advanceTimersByTimeAsync(10000); });
    expect(check).toHaveBeenCalledTimes(4);
  } finally { unmount(); vi.useRealTimers(); }
});

// S-SE-14
it("search status loads under the toggle and updates counts after opt-in and opt-out", async () => {
  const api = new FakeApi();
  let resolve!: (status: SessionSearchStatus) => void;
  vi.spyOn(api, "sessionSearchStatus").mockImplementation(() => new Promise(done => { resolve = done; }));
  const { user } = renderWithApi(<SettingsPage initialSection="session-search" />, api);
  const toggle = await screen.findByRole("switch");
  expect(screen.getByRole("status")).toHaveTextContent("Search is off");
  await user.click(toggle);
  const status = screen.getByRole("status");
  expect(toggle.closest("[data-settings-row]")).toContainElement(status);
  expect(status).toHaveTextContent("Checking search status…");
  await act(async () => resolve({ enabled: true, searchable_sessions: 1234, backfill_complete: false }));
  expect(status).toHaveTextContent("1,234 sessions searchable · Indexing in progress");
  await user.click(toggle);
  expect(status).toHaveTextContent("Search is off");
  expect(status).not.toHaveTextContent("1,234");
});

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
