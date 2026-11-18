import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { setLanguage } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { useSessions } from "../../../../state/sessions";
import { useUi } from "../../../../state/ui";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../SettingsPage";

beforeEach(() => setLanguage("en"));

const metadata = { providers: [], scanned_at: "", sessions_created: 0, tracking_since: "2026-11-18T00:00:00Z" };

// S-SE-14
it("S-SE-14 zero sessions shows one outline action that opens agent creation", async () => {
  const { user } = renderWithApi(<SettingsPage initialSection="stats" />);
  expect(await screen.findByText("No agent sessions yet")).toBeInTheDocument();
  expect(screen.queryByRole("group", { name: "Agents spawned" })).not.toBeInTheDocument();
  expect(screen.queryByRole("group", { name: "Time agents worked" })).not.toBeInTheDocument();
  const button = screen.getByRole("button", { name: "Start your first agent" });
  expect(button).toHaveClass("btn", "btn-outline", "btn-sm");
  await user.click(button);
  expect(useUi.getState().createDialog.open).toBe(true);
});

it("S-SE-14 off never requests analytics and shows the opt-in empty state", async () => {
  const api = new FakeApi();
  const spy = vi.spyOn(api, "usageStats");
  renderWithApi(<SettingsPage initialSection="stats" />, api);
  // the opt-in empty state is the totals card's own empty line; the switches above are the only way in
  expect(await screen.findByText("Turn on Claude or Codex above to see tokens from local transcripts.")).toHaveClass("settings-empty");
  expect(screen.getByRole("switch", { name: "Enable Claude usage analytics" })).not.toBeChecked();
  expect(screen.queryByRole("combobox", { name: "Range" })).toBeNull(); // no consumer while both are off (UI review 02:27)
  expect(spy).not.toHaveBeenCalled();
});

it("S-SE-14 opt-in renders localized tokens, daily fallback and model breakdown; range and scope refetch", async () => {
  const api = new FakeApi();
  const spy = vi.spyOn(api, "usageStats").mockResolvedValue({ ...metadata, days: [
    { date: new Date().toISOString().slice(0, 10), provider: "claude", model: "sonnet", input: 12345, output: 678, cache_read: 9012, cache_write: 345, reasoning: 0 },
  ] });
  const { user } = renderWithApi(<SettingsPage initialSection="stats" />, api);
  await user.click(await screen.findByRole("switch", { name: "Enable Claude usage analytics" }));
  const models = await screen.findByRole("table", { name: "Tokens by model" });
  expect(within(models).getByRole("cell", { name: "12,345" })).toBeInTheDocument();
  expect(within(models).getByRole("cell", { name: "9,012" })).toBeInTheDocument();
  expect(screen.getByRole("img", { name: "Daily tokens" })).toBeInTheDocument();
  expect(screen.queryByRole("table", { name: "Daily tokens" })).toBeNull(); // closed under "Show as table" (UI review 02:27)
  await user.click(screen.getByRole("button", { name: "Show as table" }));
  expect(screen.getByRole("table", { name: "Daily tokens" })).toBeInTheDocument();
  expect(spy).toHaveBeenLastCalledWith("d30");
  await user.selectOptions(screen.getByRole("combobox", { name: "Range" }), "d7");
  await waitFor(() => expect(spy).toHaveBeenLastCalledWith("d7"));
  const before = spy.mock.calls.length;
  await user.selectOptions(screen.getByRole("combobox", { name: "Scope" }), "all");
  await waitFor(() => expect(spy.mock.calls.length).toBeGreaterThan(before));
  await user.click(screen.getByRole("radio", { name: "Codex" }));
  expect(screen.queryByRole("table", { name: "Tokens by model" })).not.toBeInTheDocument();
  expect(screen.getByText("No tokens found for this provider, range and scope.")).toBeInTheDocument();
});

it("S-SE-14 session cards use the sessions store without an analytics request", async () => {
  const api = new FakeApi();
  renderWithApi(<SettingsPage initialSection="stats" />, api);
  await screen.findByText("Turn on Claude or Codex above to see tokens from local transcripts.");
  const base = api.seed.sessions.find(s => s.agent !== "blank")!;
  act(() => useSessions.getState().upsert({ ...base, created_at: "2026-01-01T00:00:00Z", updated_at: "2026-01-01T01:30:00Z" }));
  expect(screen.getByLabelText("Agents spawned")).toHaveTextContent("1");
  expect(screen.getByLabelText("Time agents worked")).toHaveTextContent("1h 30m");
  expect(screen.queryByText("No agent sessions yet")).not.toBeInTheDocument();
  expect(api.calls.some(c => c.name === "usageStats")).toBe(false);
});

it("S-SE-14 fake analytics respects opt-ins and UTC date ranges", async () => {
  const api = new FakeApi();
  expect(await api.usageStats("all")).toMatchObject({ days: [], providers: [], sessions_created: 0, scanned_at: "" });
  api.seed.settings.usage = { ...api.seed.settings.usage, claude_enabled: true };
  const week = await api.usageStats("d7");
  expect(week.days.length).toBeGreaterThan(0);
  expect(week.days.every(d => d.provider === "claude")).toBe(true);
  expect(week.providers).toEqual([expect.objectContaining({ provider: "claude", sessions: 1, turns: 7, zero_cache_turns: 0, errors: [] })]);
  expect(week.providers[0]!.projects[0]!.input).toBe(week.days.reduce((sum, day) => sum + day.input, 0));
  expect(Number.isFinite(Date.parse(week.scanned_at))).toBe(true);
  const today = Date.parse(new Date().toISOString().slice(0, 10));
  expect(week.days.every(d => today - Date.parse(d.date) < 7 * 86400000)).toBe(true);
  expect((await api.usageStats("all")).days.length).toBeGreaterThan(week.days.length);
});

it("S-SE-14 formats token counts in Vietnamese without showing money", async () => {
  setLanguage("vi");
  const api = new FakeApi();
  api.seed.settings.usage = { ...api.seed.settings.usage, claude_enabled: true };
  vi.spyOn(api, "usageStats").mockResolvedValue({ ...metadata, days: [{ date: "2026-11-18", provider: "claude", model: "sonnet", input: 12345, output: 678, cache_read: 9012, cache_write: 345, reasoning: 0 }] });
  const { container } = renderWithApi(<SettingsPage initialSection="stats" />, api);
  const table = await screen.findByRole("table", { name: "Token theo mô hình" });
  expect(within(table).getByRole("cell", { name: "12.345" })).toBeInTheDocument();
  expect(screen.getByRole("heading", { name: "Thống kê và sử dụng", level: 2 })).toBeInTheDocument();
  expect(container).not.toHaveTextContent(/Orca|USD|\$/);
});

it("S-SE-14 a failed opt-in keeps analytics off and reports the save error", async () => {
  const api = new FakeApi();
  const spy = vi.spyOn(api, "usageStats");
  const { user } = renderWithApi(<SettingsPage initialSection="stats" />, api);
  const toggle = await screen.findByRole("switch", { name: "Enable Claude usage analytics" });
  api.failNext("settingsSet", "disk full");
  await user.click(toggle);
  expect(await screen.findByRole("alert")).toHaveTextContent("disk full");
  expect(toggle).not.toBeChecked();
  expect(spy).not.toHaveBeenCalled();
});
