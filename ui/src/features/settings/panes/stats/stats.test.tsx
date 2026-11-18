import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import type { UsageStats } from "../../../../bindings/UsageStats";
import { setLanguage, t } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { useSessions } from "../../../../state/sessions";
import { useUi } from "../../../../state/ui";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../SettingsPage";
import statsCss from "./stats.css?raw";
import usageCss from "../../../usage/usage.css?raw";

beforeEach(() => setLanguage("en"));

const metadata = { providers: [], scanned_at: "", sessions_created: 0, tracking_since: "2026-11-18T00:00:00Z" };

// S-SE-14
it("token cards sum the selected range and provider and show cache reuse", async () => {
  const api = new FakeApi();
  api.seed.settings.usage = { ...api.seed.settings.usage, claude_enabled: true, codex_enabled: true };
  const { user } = renderWithApi(<SettingsPage initialSection="stats" />, api);
  const check = async (range: "d30" | "d7", provider?: "claude") => {
    const { days } = await api.usageStats(range);
    const rows = days.filter(d => !provider || d.provider === provider);
    const sum = (key: "input" | "output" | "cache_read" | "cache_write") => rows.reduce((n, d) => n + d[key], 0);
    const number = new Intl.NumberFormat("en-US");
    for (const [label, value] of [["Input", sum("input")], ["Output", sum("output")], ["Cache read", sum("cache_read")], ["Cache write", sum("cache_write")]] as const) {
      await waitFor(() => expect(screen.getByRole("group", { name: label }).querySelector("strong")).toHaveTextContent(number.format(value)));
    }
    expect(screen.getByRole("group", { name: "Cache reuse" }).querySelector("strong")).toHaveTextContent(new Intl.NumberFormat("en-US", { style: "percent", maximumFractionDigits: 1 }).format(sum("cache_read") / (sum("input") + sum("cache_read"))));
  };
  await check("d30");
  await user.selectOptions(screen.getByRole("combobox", { name: "Range" }), "d7");
  await check("d7");
  await user.click(screen.getByRole("radio", { name: "Claude" }));
  await check("d7", "claude");
});

// S-SE-14
it("active days count unique dates with any tokens across models and providers", async () => {
  const api = new FakeApi();
  api.seed.settings.usage = { ...api.seed.settings.usage, claude_enabled: true, codex_enabled: true };
  const row = { date: "2026-11-18", provider: "claude" as const, model: "sonnet", input: 0, output: 0, cache_read: 0, cache_write: 0, reasoning: 0 };
  vi.spyOn(api, "usageStats").mockResolvedValue({ ...metadata, days: [
    { ...row, input: 100 }, { ...row, model: "opus", output: 20 },
    { ...row, provider: "codex", cache_read: 50 },
    { ...row, date: "2026-11-17", cache_write: 10 },
    { ...row, date: "2026-11-16" },
  ] });
  const { user } = renderWithApi(<SettingsPage initialSection="stats" />, api);
  await waitFor(() => expect(screen.getByRole("group", { name: "Active days" }).querySelector("strong")).toHaveTextContent("2"));
  await user.click(screen.getByRole("radio", { name: "Codex" }));
  expect(screen.getByRole("group", { name: "Active days" }).querySelector("strong")).toHaveTextContent("1");
});

// S-SE-14
it.each(["en", "vi"] as const)("cache reuse names missing data and keeps the loading fallback (%s)", async language => {
  setLanguage(language);
  const api = new FakeApi();
  api.seed.settings.usage = { ...api.seed.settings.usage, claude_enabled: true };
  let resolve!: (value: UsageStats) => void;
  vi.spyOn(api, "usageStats").mockImplementationOnce(() => new Promise(done => { resolve = done; }));
  const { user } = renderWithApi(<SettingsPage initialSection="stats" />, api);
  await screen.findByRole("status");
  const card = screen.getByRole("group", { name: t("settings.s.cacheReuse") });
  expect(card.querySelector("strong")).toHaveTextContent("-");
  expect(document.querySelectorAll(".usage-token-cards strong")).toHaveLength(6);
  for (const value of document.querySelectorAll(".usage-token-cards strong")) expect(value).toHaveTextContent("-");
  await act(async () => resolve({ ...metadata, days: [] }));
  expect(card.querySelector("strong")).toHaveTextContent(language === "en" ? "No cache data" : "Chưa có dữ liệu đệm");
  expect(screen.getByRole("group", { name: t("settings.s.activeDays") }).querySelector("strong")).toHaveTextContent("0");
  vi.spyOn(api, "usageStats").mockResolvedValue({ ...metadata, days: [{ date: "2026-11-18", provider: "claude", model: "sonnet", input: 0, output: 1, cache_read: 0, cache_write: 0, reasoning: 0 }] });
  await user.click(screen.getByRole("button", { name: t("settings.s.refresh") }));
  await screen.findByRole("table", { name: t("settings.s.models") });
  expect(card.querySelector("strong")).toHaveTextContent(language === "en" ? "No cache data" : "Chưa có dữ liệu đệm");
  expect(card).not.toHaveTextContent(/NaN|Infinity/);
});

// S-SE-14: screenshot audit regressions, independent of label length and locale.
it("chart CSS targets only its direct SVG, never a nested disclosure icon", () => {
  const selectors = [...usageCss.matchAll(/([^{}]+)\{[^{}]*\}/g)].map(match => match[1]!.trim()).filter(selector => selector.includes("svg"));
  expect(selectors.length).toBeGreaterThan(0);
  for (const selector of selectors) expect(selector).toMatch(/^\.usage-chart\s*>\s*svg(?:\s|$)/);
});

it("token card values align at the bottom even when a label wraps", () => {
  expect(usageCss).toMatch(/\.usage-card\s*\{[^}]*display:\s*flex;[^}]*flex-direction:\s*column/);
  expect(statsCss).toMatch(/\.usage-token-cards \.usage-card strong\s*\{[^}]*margin-top:\s*auto/);
});

it("token grid has the same vertical inset as the group content's horizontal inset", () => {
  expect(statsCss).toMatch(/\.usage-token-cards\s*\{[^}]*padding:\s*(?:20px|var\(--space-5\)) 0/);
});

it("rendered chart CSS does not select the disclosure chevron", async () => {
  const api = new FakeApi();
  api.seed.settings.usage = { ...api.seed.settings.usage, claude_enabled: true };
  renderWithApi(<SettingsPage initialSection="stats" />, api);
  const chart = await screen.findByRole("img", { name: "Daily tokens" });
  const toggle = screen.getByRole("button", { name: "Show as table" });
  const chevron = toggle.querySelector("svg")!;
  const selector = [...usageCss.matchAll(/([^{}]+)\{([^{}]*)\}/g)].find(match => match[1]!.includes("svg") && match[2]!.includes("width: 100%"))![1]!.trim();
  expect(chart.matches(selector)).toBe(true);
  expect(chevron.matches(selector)).toBe(false);
  expect(chevron).toHaveAttribute("width", "14");
});

// S-SE-14
it("S-SE-14 zero sessions shows one outline action that opens agent creation", async () => {
  const { user } = renderWithApi(<SettingsPage initialSection="stats" />);
  expect(await screen.findByText("No agent sessions yet")).toBeInTheDocument();
  expect(screen.queryByRole("group", { name: "Agents spawned" })).not.toBeInTheDocument();
  expect(screen.queryByRole("group", { name: "Time agents worked" })).not.toBeInTheDocument();
  const button = screen.getByRole("button", { name: "Start your first agent" });
  expect(button).toHaveClass("btn", "btn-outline", "btn-sm");
  const empty = button.parentElement!;
  expect(empty).toHaveClass("settings-empty", "usage-session-empty");
  expect(empty.parentElement).toHaveClass("settings-group-card");
  expect(empty.parentElement?.parentElement).toHaveClass("settings-group");
  expect(within(empty).getByText("No agent sessions yet")).toHaveClass("settings-description");
  await user.click(button);
  expect(useUi.getState().createDialog.open).toBe(true);
});

// S-SE-14: use the card's shared content inset, with scale spacing between message and action.
it("session empty card spaces its content on the scale without oversized token cards", () => {
  expect(statsCss).toMatch(/\.usage-session-empty\s*\{[^}]*display:\s*flex;[^}]*flex-direction:\s*column;[^}]*align-items:\s*flex-start;[^}]*gap:\s*var\(--space-3\);/);
  expect(statsCss).not.toMatch(/min-height\s*:/);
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
