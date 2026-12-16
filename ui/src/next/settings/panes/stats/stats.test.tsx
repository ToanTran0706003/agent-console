import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Session } from "../../../../bindings/Session";
import type { UsageStats } from "../../../../bindings/UsageStats";
import { setLanguage, t } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { previewFake } from "../../../../ipc/preview";
import { useSessions } from "../../../../state/sessions";
import { useUi } from "../../../../state/ui";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../../Settings";
import statsCss from "./stats.css?raw";
import usageCss from "../../../../features/usage/usage.css?raw";

beforeEach(() => setLanguage("en"));
afterEach(() => vi.useRealTimers());

const metadata = { providers: [], scanned_at: "", sessions_created: 0, tracking_since: "2026-11-18T00:00:00Z" };

/** The seed's first real session under another id and times: the cards read `agent`, `created_at` and `updated_at` only. */
const base = new FakeApi().seed.sessions.find(s => s.agent !== "blank")!;
const session = (id: string, created: string, updated: string, agent: Session["agent"] = "claude"): Session =>
  ({ ...structuredClone(base), id, agent, created_at: created, updated_at: updated });
/** The session store as the app fills it after a load; the pane reads it and never loads it. */
const fillStore = (list: Session[], state: { loaded?: boolean; error?: { cause: unknown } | null } = {}) =>
  act(() => useSessions.setState({ byId: Object.fromEntries(list.map(s => [s.id, s])), loaded: true, loading: false, error: null, ...state }));
const clock = (iso: string) => { vi.useFakeTimers({ toFake: ["Date"] }); vi.setSystemTime(new Date(iso)); };
const card = (name: string) => screen.getByRole("group", { name }).querySelector("strong");

// S-SE-14, M20-T18: the period cards come from the session store, so a range change moves them at once and a held or
// failed scan never touches them; only the token cards wait for the scan and show "-" instead of an unknown zero.
it("range loading and failure keep the period cards stable without presenting unknown usage as zero", async () => {
  clock("2026-12-01T10:00:00Z");
  const api = new FakeApi();
  api.seed.settings.usage = { ...api.seed.settings.usage, claude_enabled: true };
  let reject!: (error: Error) => void;
  const scan = vi.spyOn(api, "usageStats")
    .mockResolvedValueOnce({ ...metadata, sessions_created: 1234, days: [] })
    .mockImplementationOnce(() => new Promise((_resolve, fail) => { reject = fail; }));
  const { user } = renderWithApi(<SettingsPage initialSection="stats" />, api);
  fillStore([session("a", "2026-11-30T09:00:00Z", "2026-11-30T10:30:00Z")]);
  const agents = await screen.findByRole("group", { name: "Agents spawned" });
  expect(agents.querySelector("strong")).toHaveTextContent(/^1$/);
  await user.selectOptions(screen.getByRole("combobox", { name: "Range" }), "d7");
  expect(screen.getByRole("group", { name: "Agents spawned" })).toBe(agents);
  expect(agents.querySelector("strong")).toHaveTextContent(/^1$/);
  expect(card("Time agents worked")).toHaveTextContent(/^1h 30m$/);
  expect(card("Sessions")).toHaveTextContent(/^-$/);
  expect(screen.getByRole("button", { name: "Refresh usage" })).toBeDisabled();
  await act(async () => reject(new Error("Cannot scan local usage")));
  expect(screen.getByRole("alert")).toHaveTextContent("Cannot scan local usage");
  expect(screen.getByRole("alert").querySelector("svg")).not.toBeNull();
  expect(screen.getAllByText("Cannot scan local usage")).toHaveLength(1);
  expect(agents.querySelector("strong")).toHaveTextContent(/^1$/);
  expect(card("Sessions")).toHaveTextContent(/^-$/);
  scan.mockResolvedValue({ ...metadata, sessions_created: 1235, days: [] });
  await user.click(screen.getByRole("button", { name: "Refresh usage" }));
  await waitFor(() => expect(screen.getByText(/including deleted sessions/)).toHaveTextContent("1,235"));
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  expect(agents.querySelector("strong")).toHaveTextContent(/^1$/);
  expect(card("Sessions")).toHaveTextContent(/^0$/);
});

// S-SE-14, M20-T18: one period rules every card. The window is the one the token days use: today and the days before
// it in UTC, so a session counts only if it was created on or after that midnight; "all" has no lower bound.
it("stats_cards_share_one_period: both top cards follow the one selected period, to the millisecond", async () => {
  clock("2026-12-01T10:00:00Z");
  const api = new FakeApi();
  const { user } = renderWithApi(<SettingsPage initialSection="stats" />, api);
  fillStore([
    session("exact", "2026-11-25T00:00:00.000Z", "2026-11-25T01:00:00.000Z"),   // the first millisecond of d7: inside, 1h
    session("before", "2026-11-24T23:59:59.999Z", "2026-11-25T00:29:59.999Z"),  // one millisecond earlier: d30, 30m
    session("crossing", "2026-11-24T20:00:00Z", "2026-11-25T02:00:00Z"),        // created before d7, active inside it: d30, 6h
    session("recent", "2026-11-30T09:00:00Z", "2026-11-30T10:30:00Z"),          // inside, 1h30m
    session("blank", "2026-11-29T00:00:00Z", "2026-11-29T10:00:00Z", "blank"),  // never counted
    session("mid", "2026-11-10T00:00:00Z", "2026-11-10T02:00:00Z"),             // d30, 2h
    session("old", "2026-09-10T00:00:00Z", "2026-09-10T03:00:00Z"),             // d90, 3h
    session("older", "2026-08-01T00:00:00Z", "2026-08-01T04:00:00Z"),           // all, 4h
  ]);
  const range = await screen.findByRole("combobox", { name: "Range" });
  // The opt-in is off and the period still shows, named by the select, over the cards it rules.
  expect(range).toHaveValue("d30");
  expect(screen.queryByRole("group", { name: "Input" })).not.toBeInTheDocument();
  const expected = { d7: ["2", "2h 30m"], d30: ["5", "11h 0m"], d90: ["6", "14h 0m"], all: ["7", "18h 0m"] } as const;
  const shown = () => [card("Agents spawned")?.textContent, card("Time agents worked")?.textContent];
  await waitFor(() => expect(shown()).toEqual(expected.d30));
  for (const value of ["d7", "d90", "all", "d30"] as const) {
    await user.selectOptions(range, value);
    await waitFor(() => expect(shown()).toEqual(expected[value]));
  }
  expect(api.seed.settings.usage.range).toBe("d30");
  // The hint says what the time is: sessions started in the period, idle time included.
  expect(screen.getByLabelText("Time agents worked")).toHaveTextContent(/started in (this|the selected) period/i);
  expect(screen.getByLabelText("Time agents worked")).toHaveTextContent(/idle/i);
});

// S-SE-14, M20-T18: the same card in every state the store and the opt-in can be in.
it("stats_cards_share_one_period: unknown is a dash, an empty store is zero, and the opt-in does not change the period", async () => {
  clock("2026-12-01T10:00:00Z");
  const api = new FakeApi();
  vi.spyOn(api, "usageStats").mockResolvedValue({ ...metadata, sessions_created: 1234, days: [] });
  const { user } = renderWithApi(<SettingsPage initialSection="stats" />, api);
  // Not loaded yet, then failed: a dash, never a zero.
  act(() => useSessions.setState({ byId: {}, loaded: false, loading: true, error: null }));
  await screen.findByRole("group", { name: "Agents spawned" });
  expect(card("Agents spawned")).toHaveTextContent(/^-$/);
  expect(card("Time agents worked")).toHaveTextContent(/^-$/);
  act(() => useSessions.setState({ loading: false, error: { cause: new Error("offline") } }));
  expect(card("Agents spawned")).toHaveTextContent(/^-$/);
  // Loaded and empty, with sessions created in the past: zero in the period, and the lifetime line outside it.
  fillStore([]);
  expect(card("Agents spawned")).toHaveTextContent(/^0$/);
  expect(card("Time agents worked")).toHaveTextContent(/^0h 0m$/);
  expect(screen.queryByText("No agent sessions yet")).not.toBeInTheDocument();
  // The opt-in adds the token cards and a title that names the same period; the top cards stay as they were.
  fillStore([session("recent", "2026-11-30T09:00:00Z", "2026-11-30T10:30:00Z")]);
  await user.click(screen.getByRole("switch", { name: "Enable Claude usage analytics" }));
  await screen.findByRole("group", { name: "Input" });
  expect(card("Agents spawned")).toHaveTextContent(/^1$/);
  expect(screen.getByRole("heading", { name: /Total tokens.*Last 30 days/ })).toBeInTheDocument();
  await user.selectOptions(screen.getByRole("combobox", { name: "Range" }), "d7");
  await waitFor(() => expect(screen.getByRole("heading", { name: /Total tokens.*Last 7 days/ })).toBeInTheDocument());
});

// S-SE-14
it("scan errors show compact provider warnings with icon and text even with no tokens, then clear on refresh", async () => {
  const api = new FakeApi();
  api.seed.settings.usage = { ...api.seed.settings.usage, claude_enabled: true, codex_enabled: true };
  const stats: UsageStats = { ...metadata, days: [], providers: [
    { provider: "claude", sessions: 0, turns: 0, zero_cache_turns: 0, projects: [], errors: [{ file: "C:\\logs\\bad.jsonl", reason: "Invalid JSON" }] },
    { provider: "codex", sessions: 0, turns: 0, zero_cache_turns: 0, projects: [], errors: [{ file: "C:\\logs\\denied.jsonl", reason: "Permission denied" }] },
  ] };
  const scan = vi.spyOn(api, "usageStats").mockResolvedValue(stats);
  const { user } = renderWithApi(<SettingsPage initialSection="stats" />, api);
  const warning = await screen.findByRole("status", { name: "Claude scan warnings" });
  expect(warning).toHaveClass("usage-scan-warning");
  expect(warning.querySelector("svg")).not.toBeNull();
  expect(warning).toHaveTextContent("Some Claude usage could not be read");
  expect(within(warning).getByRole("listitem")).toHaveTextContent("C:\\logs\\bad.jsonl: Invalid JSON");
  expect(screen.getByRole("status", { name: "Codex scan warnings" })).toHaveTextContent("Permission denied");
  await user.click(screen.getByRole("radio", { name: "Codex" }));
  expect(screen.queryByRole("status", { name: "Claude scan warnings" })).not.toBeInTheDocument();
  scan.mockResolvedValue({ ...stats, providers: stats.providers.map(p => ({ ...p, errors: [] })) });
  await user.click(screen.getByRole("button", { name: "Refresh usage" }));
  await waitFor(() => expect(screen.queryByRole("status", { name: "Codex scan warnings" })).not.toBeInTheDocument());
  expect(statsCss).toMatch(/\.usage-scan-warning\s*\{[^}]*color:\s*var\(--status-warning-text\)/);
});

// S-SE-14
it("project breakdown retains provider totals and Other without treating the bucket as one project", async () => {
  const api = new FakeApi();
  api.seed.settings.usage = { ...api.seed.settings.usage, claude_enabled: true, codex_enabled: true };
  const project = { cwd: "C:\\work\\shared", input: 100, output: 20, cache_read: 30, cache_write: 5, reasoning: 0 };
  vi.spyOn(api, "usageStats").mockResolvedValue({ ...metadata, days: [], providers: [
    { provider: "claude", sessions: 2, turns: 3, zero_cache_turns: 1, errors: [], projects: [
      { ...project, cwd: null, input: 900 }, project, { ...project, cwd: "C:\\work\\small", input: 10 },
    ] },
    { provider: "codex", sessions: 1, turns: 2, zero_cache_turns: 0, errors: [], projects: [{ ...project, reasoning: 7 }] },
  ] });
  const { user } = renderWithApi(<SettingsPage initialSection="stats" />, api);
  const table = await screen.findByRole("table", { name: "Tokens by project" });
  const rows = within(table).getAllByRole("row").slice(1);
  expect(rows).toHaveLength(4);
  expect(rows[0]).toHaveTextContent("C:\\work\\shared");
  expect(rows[1]).toHaveTextContent("C:\\work\\small");
  expect(rows[2]).toHaveTextContent("Other");
  expect(within(rows[2]!).getByRole("cell", { name: "900" })).toBeInTheDocument();
  expect(within(rows[3]!).getByRole("cell", { name: "7" })).toBeInTheDocument();
  const pane = within(screen.getByRole("region", { name: "Stats & usage" }));
  expect(pane.getByRole("group", { name: "Projects" }).querySelector("strong")).toHaveTextContent(/^2\+$/);
  expect(screen.getByText("Up to 50 projects per provider; additional projects are grouped as Other.")).toBeInTheDocument();
  await user.click(screen.getByRole("radio", { name: "Codex" }));
  expect(within(table).getAllByRole("row")).toHaveLength(2);
  expect(within(table).queryByText("Other")).not.toBeInTheDocument();
  expect(pane.getByRole("group", { name: "Projects" }).querySelector("strong")).toHaveTextContent(/^1$/);
});

// S-SE-14
it("Codex reasoning is separate from output and total tokens and follows the provider", async () => {
  const api = new FakeApi();
  api.seed.settings.usage = { ...api.seed.settings.usage, claude_enabled: true, codex_enabled: true };
  vi.spyOn(api, "usageStats").mockResolvedValue({ ...metadata, days: [
    { date: "2026-11-18", provider: "codex", model: "codex-model", input: 100, output: 80, cache_read: 20, cache_write: 0, reasoning: 30 },
    { date: "2026-11-18", provider: "codex", model: "codex-model", input: 0, output: 10, cache_read: 0, cache_write: 0, reasoning: 5 },
    { date: "2026-11-18", provider: "claude", model: "claude-model", input: 50, output: 10, cache_read: 0, cache_write: 0, reasoning: 0 },
  ] });
  const { user, container } = renderWithApi(<SettingsPage initialSection="stats" />, api);
  const card = await screen.findByRole("group", { name: "Codex reasoning tokens" });
  expect(card.querySelector("strong")).toHaveTextContent(/^35$/);
  expect(screen.getByRole("group", { name: "Output" }).querySelector("strong")).toHaveTextContent(/^100$/);
  expect(container.querySelector(".usage-total")).toHaveTextContent(/^270$/);
  const table = screen.getByRole("table", { name: "Tokens by model" });
  expect(within(table).getByRole("columnheader", { name: "Codex reasoning tokens" })).toBeInTheDocument();
  const row = within(table).getByRole("row", { name: /codex-model/ });
  expect(within(row).getByRole("cell", { name: "35" })).toBeInTheDocument();
  expect(within(row).getByRole("cell", { name: "90" })).toBeInTheDocument();
  await user.click(screen.getByRole("radio", { name: "Claude" }));
  expect(screen.queryByRole("group", { name: "Codex reasoning tokens" })).not.toBeInTheDocument();
  expect(container.querySelector(".usage-total")).toHaveTextContent(/^60$/);
});

// S-SE-14
it("session, turn, zero-cache and unique project cards follow provider, range and opt-ins", async () => {
  const api = new FakeApi();
  api.seed.settings.usage = { ...api.seed.settings.usage, claude_enabled: true, codex_enabled: true };
  const project = { cwd: "C:\\work\\shared", input: 10, output: 2, cache_read: 0, cache_write: 0, reasoning: 0 };
  const stats: UsageStats = { ...metadata, days: [], providers: [
    { provider: "claude", sessions: 2, turns: 7, zero_cache_turns: 1, projects: [project], errors: [] },
    { provider: "codex", sessions: 3, turns: 8, zero_cache_turns: 2, projects: [project, { ...project, cwd: "C:\\work\\second" }], errors: [] },
  ] };
  const scan = vi.spyOn(api, "usageStats").mockResolvedValue(stats);
  const { user } = renderWithApi(<SettingsPage initialSection="stats" />, api);
  const value = (label: string) => within(screen.getByRole("region", { name: "Stats & usage" })).getByRole("group", { name: label }).querySelector("strong");
  await waitFor(() => expect(value("Sessions")).toHaveTextContent(/^5$/));
  expect(value("Turns")).toHaveTextContent(/^15$/);
  expect(value("Zero-cache-read turns")).toHaveTextContent(/^3$/);
  expect(value("Projects")).toHaveTextContent(/^2$/);
  await user.click(screen.getByRole("radio", { name: "Codex" }));
  expect(value("Sessions")).toHaveTextContent(/^3$/);
  expect(value("Turns")).toHaveTextContent(/^8$/);
  expect(value("Zero-cache-read turns")).toHaveTextContent(/^2$/);
  scan.mockResolvedValue({ ...stats, providers: [{ ...stats.providers[1]!, turns: 99 }] });
  await user.selectOptions(screen.getByRole("combobox", { name: "Range" }), "d7");
  await waitFor(() => expect(value("Turns")).toHaveTextContent(/^99$/));
  await user.click(screen.getByRole("switch", { name: "Enable Codex usage analytics" }));
  await waitFor(() => expect(value("Turns")).toHaveTextContent(/^0$/));
  expect(value("Sessions")).toHaveTextContent(/^0$/);
});

// S-SE-14, M20-T18: the lifetime count is one muted line outside the period, and it keeps the pane from reading as a first run.
it("the lifetime count and the tracking date are one line outside the period, with analytics off", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "usageStats").mockResolvedValue({ ...metadata, sessions_created: 1234, days: [] });
  renderWithApi(<SettingsPage initialSection="stats" />, api);
  fillStore([]);
  const card = await screen.findByRole("group", { name: "Agents spawned" });
  expect(card.querySelector("strong")).toHaveTextContent(/^0$/);
  expect(card).not.toHaveTextContent(/1,234|Tracking since/);
  const line = await screen.findByText(/including deleted sessions/);
  expect(line).toHaveTextContent("1,234");
  expect(line).toHaveTextContent(/18\/11\/2026/);
  expect(line).toHaveClass("settings-description");
  expect(line.closest('[role="group"]')).toBeNull();
  expect(screen.queryByText("No agent sessions yet")).not.toBeInTheDocument();
  expect(screen.queryByRole("group", { name: "Input" })).not.toBeInTheDocument();
});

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
  expect(document.querySelectorAll(".usage-token-cards strong")).toHaveLength(10);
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
  expect(statsCss).not.toMatch(/\.usage-card\s*\{[^}]*min-height\s*:/);
  expect(statsCss).toMatch(/\.usage-token-cards \.usage-card strong\s*\{[^}]*margin-top:\s*auto;[^}]*min-height:\s*28px;/);
});

it("S-SE-14 off loads lifetime metadata and shows the opt-in empty state without token cards", async () => {
  const api = new FakeApi();
  const spy = vi.spyOn(api, "usageStats");
  renderWithApi(<SettingsPage initialSection="stats" />, api);
  // the opt-in empty state is the totals card's own empty line; the switches above are the only way in
  expect(await screen.findByText("Turn on Claude or Codex above to see tokens from local transcripts.")).toHaveClass("settings-empty");
  expect(screen.getByRole("switch", { name: "Enable Claude usage analytics" })).not.toBeChecked();
  // M20-T18 (CEO ruling Q2): the period rules the two session cards, so its select shows with both switches off
  // (it was hidden "while no consumer" in the UI review of 02:27, before those cards followed it).
  expect(screen.getByRole("combobox", { name: "Range" })).toBeInTheDocument();
  await waitFor(() => expect(spy).toHaveBeenCalledTimes(1));
  expect(screen.queryByRole("group", { name: "Input" })).not.toBeInTheDocument();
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

it("S-SE-14 session time stays an estimate from the session store, and a session that arrives joins its period", async () => {
  clock("2026-12-01T10:00:00Z");
  const api = new FakeApi();
  vi.spyOn(api, "usageStats").mockResolvedValue({ ...metadata, sessions_created: 8, days: [] });
  renderWithApi(<SettingsPage initialSection="stats" />, api);
  fillStore([]);
  await screen.findByRole("group", { name: "Agents spawned" });
  act(() => useSessions.getState().upsert(session("late", "2026-11-30T00:00:00Z", "2026-11-30T01:30:00Z")));
  expect(card("Agents spawned")).toHaveTextContent(/^1$/);
  expect(card("Time agents worked")).toHaveTextContent(/^1h 30m$/);
  expect(screen.getByLabelText("Time agents worked")).toHaveTextContent(/idle/i);
  // The lifetime counter still counts its own way, outside the period.
  expect(await screen.findByText(/including deleted sessions/)).toHaveTextContent("8");
  expect(screen.queryByText("No agent sessions yet")).not.toBeInTheDocument();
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
  const table = await screen.findByRole("table", { name: "Token theo model" });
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
  expect(spy).toHaveBeenCalledTimes(1); // lifetime metadata only; failed opt-in does not start a scan
});

// M20-T18: the browser preview can hold or refuse the usage scan, so the pane's loading and error states can be pictured.
it("the preview scenarios stats-loading and stats-error hold or refuse the scan with the Claude switch on", async () => {
  const loading = previewFake("stats-loading");
  expect(loading.seed.settings.usage.claude_enabled).toBe(true);
  let answered = false;
  void loading.usageStats().then(() => { answered = true; }, () => { answered = true; });
  await act(async () => { await new Promise(resolve => setTimeout(resolve, 40)); });
  expect(answered).toBe(false);
  const failing = previewFake("stats-error");
  expect(failing.seed.settings.usage.claude_enabled).toBe(true);
  await expect(failing.usageStats()).rejects.toThrow("access is denied");
});
