import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { CleanupPreview } from "../../../../bindings/CleanupPreview";
import type { CleanupRun } from "../../../../bindings/CleanupRun";
import type { CleanupSettings } from "../../../../bindings/CleanupSettings";
import { en, formatDateTime, setLanguage, t } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../../../next/Settings";

beforeEach(() => setLanguage("en"));
afterEach(() => { vi.restoreAllMocks(); vi.useRealTimers(); });

// S-SE-13: wc.1 distinguishes the under-a-minute boundary and an absent schedule.
it.each([
  [30000, "Next run: in under a minute"],
  [60000, "Next run: in 1 minute"],
  [0, "Next run: due now"],
  [null, null],
] as const)("S-SE-13 next run boundary %s displays %s without inventing freed bytes", async (delay, expected) => {
  const { api, cleanupPreview } = setup();
  const now = Date.now();
  vi.spyOn(Date, "now").mockReturnValue(now);
  cleanupPreview.mockResolvedValue({ ...preview, next_run_at: delay === null ? null : new Date(now + delay).toISOString() });
  api.seed.settings.cleanup.runs = [{ ...run, freed_bytes: null }];
  const { container } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  const review = await screen.findByRole("button", { name: "Review worktrees" });
  await waitFor(() => expect(review).toBeEnabled());
  const status = within(container.querySelector('[data-row="cleanup.status"]')! as HTMLElement);
  if (expected) expect(status.getByText(text => text.startsWith(expected))).toBeVisible();
  else expect(status.queryByText(/Next run:/)).not.toBeInTheDocument();
  expect(status.queryByText(/Freed:/)).not.toBeInTheDocument();
});

it.each(["en", "vi"] as const)("S-SE-13 a run due now reads as due in %s", async language => {
  const { api, cleanupPreview } = setup();
  const now = Date.now();
  vi.spyOn(Date, "now").mockReturnValue(now);
  cleanupPreview.mockResolvedValue({ ...preview, next_run_at: new Date(now).toISOString() });
  const { container } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  await waitFor(() => expect(screen.getByRole("button", { name: "Review worktrees" })).toBeEnabled());
  act(() => setLanguage(language));
  const status = within(container.querySelector('[data-row="cleanup.status"]')! as HTMLElement);
  expect(status.getByText(language === "en" ? /Next run: due now/ : /Lần chạy tiếp theo: đến lượt chạy/)).toBeVisible();
});

it("S-SE-13 an open pane refreshes an expired schedule on ticks without rescanning in a loop", async () => {
  vi.useFakeTimers({ toFake: ["Date", "setInterval", "clearInterval"] });
  vi.setSystemTime(new Date("2026-11-19T00:00:00Z"));
  const { api, cleanupPreview } = setup();
  const due = "2026-11-19T00:00:30Z", next = "2026-11-19T01:00:30Z";
  cleanupPreview.mockResolvedValue({ ...preview, next_run_at: due });
  const { container } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  await waitFor(() => expect(screen.getByRole("button", { name: "Review worktrees" })).toBeEnabled());
  await act(async () => { await vi.advanceTimersByTimeAsync(30000); });
  expect(cleanupPreview).toHaveBeenCalledTimes(2);
  // The backend can still report the due schedule while its hourly run is finishing.
  cleanupPreview.mockResolvedValue({ ...preview, next_run_at: next });
  await act(async () => { await vi.advanceTimersByTimeAsync(30000); });
  expect(cleanupPreview).toHaveBeenCalledTimes(3);
  expect(container.querySelector('[data-row="cleanup.status"]')?.textContent).toContain(formatDateTime(next));
  await act(async () => { await vi.advanceTimersByTimeAsync(30000); });
  expect(cleanupPreview).toHaveBeenCalledTimes(3);
});

it("S-SE-13 settings-changed refreshes the next schedule when a run finishes", async () => {
  const { api, cleanupPreview } = setup();
  const next = new Date(Date.now() + 3600000).toISOString();
  const { container } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  await waitFor(() => expect(screen.getByRole("button", { name: "Review worktrees" })).toBeEnabled());
  act(() => api.emit("settings-changed", structuredClone(api.seed.settings)));
  expect(cleanupPreview).toHaveBeenCalledOnce();
  cleanupPreview.mockResolvedValue({ ...preview, next_run_at: next });
  api.seed.settings.cleanup.runs = [{ ...run, trigger: "hourly" }];
  await act(async () => api.emit("settings-changed", structuredClone(api.seed.settings)));
  expect(cleanupPreview).toHaveBeenCalledTimes(2);
  expect(container.querySelector('[data-row="cleanup.status"]')?.textContent).toContain(formatDateTime(next));
});

it.each(["2026-11-19T00:00:30Z", "2026-11-19T00:30:00Z"])("S-SE-13 background ticks and finished runs preserve a candidate snapshot until review closes (schedule %s)", async due => {
  vi.useFakeTimers({ toFake: ["Date", "setInterval", "clearInterval"] });
  vi.setSystemTime(new Date("2026-11-19T00:00:00Z"));
  const { api, cleanupPreview } = setup();
  const next = "2026-11-19T01:00:30Z";
  cleanupPreview.mockResolvedValue({ ...preview, next_run_at: due });
  const { user, container } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  await waitFor(() => expect(screen.getByRole("button", { name: "Review worktrees" })).toBeEnabled());
  await user.click(screen.getByRole("button", { name: "Review worktrees" }));
  const dialog = screen.getByRole("dialog");
  cleanupPreview.mockResolvedValue({ ...preview, remove: [], next_run_at: next });
  api.seed.settings.cleanup.runs = [{ ...run, trigger: "hourly" }];
  await act(async () => {
    api.emit("settings-changed", structuredClone(api.seed.settings));
    await vi.advanceTimersByTimeAsync(60000);
  });
  expect(cleanupPreview).toHaveBeenCalledTimes(2);
  expect(within(dialog).getByText("feature/orders")).toBeVisible();
  await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
  await act(async () => { await vi.advanceTimersByTimeAsync(30000); });
  expect(cleanupPreview).toHaveBeenCalledTimes(3);
  expect(container.querySelector('[data-row="cleanup.status"]')?.textContent).toContain(formatDateTime(next));
});

// S-SE-13: wc.1 scheduled time and disk savings are visible in the status row.
it.each(["en", "vi"] as const)("S-SE-13 status shows relative and absolute next run and last freed size in %s", async language => {
  const { api, cleanupPreview } = setup();
  const now = Date.now();
  vi.spyOn(Date, "now").mockReturnValue(now);
  const next = new Date(now + 30 * 60000).toISOString();
  cleanupPreview.mockResolvedValue({ ...preview, next_run_at: next });
  api.seed.settings.cleanup.runs = [{ ...run, freed_bytes: 1536 }];
  const { container } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  await screen.findByRole("switch", { name: "Delete merged worktrees" });
  act(() => setLanguage(language));
  const status = within(container.querySelector('[data-row="cleanup.status"]')! as HTMLElement);
  expect(await status.findByText(language === "en" ? /Next run: in 30 minutes/ : /Lần chạy tiếp theo: sau 30 phút/)).toHaveTextContent(formatDateTime(next));
  expect(status.getByText(language === "en" ? /Freed: 1.5 KB/ : /Đã giải phóng: 1,5 KB/)).toHaveTextContent(formatDateTime(run.at));
});

// S-GL-13
it.each([
  ["internal", "Repository is unavailable", null],
  ["worktree_dirty", "Worktree has changes", "The worktree has uncommitted changes"],
] as const)("copies the displayed cleanup status title for %s", async (code, detail, specificTitle) => {
  const { api } = setup();
  api.seed.settings.cleanup.runs = [{ ...run, freed_bytes: null, error: `[${code}] ${detail}` }];
  const { container, user } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  await screen.findByRole("switch", { name: "Delete merged worktrees" });
  const row = within(container.querySelector<HTMLElement>('[data-row="cleanup.status"]')!);
  const status = await row.findByRole("status");
  const title = specificTitle ?? `Run ${formatDateTime(run.at)} couldn't finish`;
  if (specificTitle) expect(status).not.toHaveTextContent("couldn't finish");
  await user.click(row.getByRole("button", { name: "Copy details" }));
  expect(await navigator.clipboard.readText()).toBe(`${title}\n\n[${code}] ${detail}`);
  expect(status).toHaveTextContent(title);
  expect(status).toHaveTextContent(formatDateTime(run.at));
  expect(status).not.toHaveTextContent("Something went wrong");
});

// S-SE-13: wc.12a keeps failed empty runs visible in both status and history.
it.each(["en", "vi"] as const)("S-SE-13 run-level errors have time, danger icon and status semantics in %s", async language => {
  const { api } = setup();
  api.seed.settings.cleanup.runs = [{ ...run, trigger: "rule_change", removed: [], errors: [], error: "Repository is unavailable" }];
  const { container } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  await screen.findByRole("switch", { name: "Delete merged worktrees" });
  act(() => setLanguage(language));
  const row = within(container.querySelector('[data-row="cleanup.status"]')! as HTMLElement);
  const activity = within(container.querySelector('[data-row="cleanup.activity"]')! as HTMLElement);
  for (const area of [row, activity]) {
    const failure = area.getByRole("status");
    expect(failure).toBeVisible();
    expect(failure).toHaveClass("settings-error");
    expect(failure).toHaveTextContent(area === row
      ? t("settings.wc.runFailed", { when: formatDateTime(run.at) })
      : language === "en" ? "Something went wrong" : "Đã xảy ra lỗi");
    expect(area.getByText("Repository is unavailable")).not.toBeVisible();
    expect(failure).toHaveTextContent(formatDateTime(run.at));
    expect(failure.querySelector('svg[aria-hidden="true"]')).not.toBeNull();
  }
  expect(activity.getByRole("button", { name: language === "en" ? /After a rule change.*Couldn't finish/ : /Sau khi đổi quy tắc.*Không thể hoàn tất/ })).toHaveAttribute("aria-expanded", "true");
});

// S-SE-13: wc.12b receipts must survive removal from the live session store.
it.each(["en", "vi"] as const)("S-SE-13 removed receipts retain title, project, every reason and freed size in %s", async language => {
  const { api } = setup();
  api.seed.settings.cleanup.runs = [{ ...run, errors: [], removed: [
    { ...run.removed[0]!, title: "Saved receipt title", project: "Receipt project", reasons: ["merged", "unchanged", "inactive"], freed_bytes: 1536 },
    { session_id: "gone-branch", title: "", branch: "fallback/branch", project: "Other project", reasons: [], freed_bytes: 0 },
    { session_id: "gone-id", title: "", branch: "", project: "Final project", reasons: [], freed_bytes: null },
  ] }];
  const { container } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  await screen.findByRole("switch", { name: "Delete merged worktrees" });
  act(() => setLanguage(language));
  const activity = within(container.querySelector('[data-row="cleanup.activity"]')! as HTMLElement);
  const receipt = within(activity.getByText("Saved receipt title").closest("li")!);
  for (const text of ["Receipt project", "feature/orders", ...(language === "en" ? ["Merged", "Unchanged", "Inactive", "Freed: 1.5 KB"] : ["Đã merge", "Không thay đổi", "Không hoạt động", "Đã giải phóng: 1,5 KB"])]) expect(receipt.getByText(text)).toBeVisible();
  const branch = within(activity.getByText("fallback/branch").closest("li")!);
  expect(branch.getByText("Other project")).toBeVisible();
  expect(branch.getByText(language === "en" ? "Freed: 0 B" : "Đã giải phóng: 0 B")).toBeVisible();
  const id = within(activity.getByText("gone-id").closest("li")!);
  expect(id.getByText("Final project")).toBeVisible();
  expect(id.getByText(language === "en" ? "Freed size unavailable" : "Chưa có dung lượng đã giải phóng")).toBeVisible();
});
// S-SE-13: confirming a rule change can run cleanup in the backend; repeated clicks stay one run.
it("S-SE-13 pending confirmation is disabled and busy and repeated clicks produce one receipt", async () => {
  const api = new FakeApi();
  api.seed.settings.cleanup = { ...api.seed.settings.cleanup, unchanged: true };
  expect((await api.cleanupPreview()).remove.length).toBeGreaterThan(0);
  const original = api.cleanupConfirmRules.bind(api);
  let finish!: () => void;
  const pending = new Promise<void>(resolve => { finish = resolve; });
  const confirm = vi.spyOn(api, "cleanupConfirmRules").mockImplementation(async () => { await pending; await original(); });
  const manual = vi.spyOn(api, "cleanupRun");
  const { user } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  const review = await screen.findByRole("button", { name: "Review worktrees" });
  await waitFor(() => expect(review).toBeEnabled());
  await user.click(review);
  const dialog = await screen.findByRole("dialog");
  const button = within(dialog).getByRole("button", { name: "Confirm rules" });
  await user.click(button);
  await waitFor(() => expect(confirm).toHaveBeenCalledOnce());
  expect(button).toBeDisabled();
  expect(button).toHaveAttribute("aria-busy", "true");
  expect(within(dialog).getByRole("button", { name: "Clean up now" })).toBeDisabled();
  await user.dblClick(button);
  expect(confirm).toHaveBeenCalledOnce();
  await act(async () => finish());
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(api.seed.settings.cleanup.runs).toHaveLength(1);
  expect(api.seed.settings.cleanup.runs[0]?.trigger).toBe("rule_change");
  expect(manual).not.toHaveBeenCalled();
});

const preview: CleanupPreview = {
  next_run_at: null,
  remove: [
    { session_id: "s-a1", branch: "feature/orders", worktree_path: "C:\\trees\\orders", reasons: ["merged", "unchanged"] },
    { session_id: "s-a2", branch: "feature/reports", worktree_path: "C:\\trees\\reports", reasons: ["inactive"] },
  ],
  kept: [{ session_id: "s-run", cause: "running", title: "Query performance" }, { session_id: "s-wait", cause: "unpushed_commits", title: "Waiting" }],
};
const run: CleanupRun = { at: "2026-11-18T01:00:00Z", trigger: "manual", removed: [{ session_id: "s-a1", branch: "feature/orders", title: "Order totals", project: "Project", reasons: ["merged"], freed_bytes: null }], kept_count: 3, errors: [{ session_id: "s-a2", error: "Git refused removal" }], freed_bytes: null, kept: [], error: null };
function setup() {
  const api = new FakeApi();
  api.seed.settings.cleanup = structuredClone(api.seed.settings.cleanup);
  api.seed.settings.cleanup.merged = true;
  for (const session of api.sessions) {
    if (session.id === "s-a1") session.title = "Order totals";
    if (session.id === "s-a2") session.title = "Report filters";
    if (session.id === "s-run") session.title = "Query performance";
  }
  const cleanupPreview = vi.fn(async () => structuredClone(preview));
  const cleanupRun = vi.fn(async (_ids: string[]) => {
    api.seed.settings.cleanup.runs.unshift(structuredClone(run));
    return structuredClone(run);
  });
  const cleanupConfirmRules = vi.fn(async () => {
    api.seed.settings.cleanup.confirmed_rules_hash = "confirmed-by-backend";
    api.seed.settings.cleanup.confirmed_session_ids = preview.remove.map(c => c.session_id);
  });
  Object.assign(api, { cleanupPreview, cleanupRun, cleanupConfirmRules });
  return { api, cleanupPreview, cleanupRun, cleanupConfirmRules };
}
const lastBlock = (api: FakeApi) => (api.calls.filter(c => c.name === "settingsSet" && "cleanup" in (c.args[0] as object)).at(-1)?.args[0] as { cleanup: CleanupSettings }).cleanup;

it("S-SE-13 match counts provide the English singular key and format counts in both languages", () => {
  expect(en["settings.wc.matches.one"]).toBe("Matches {count} now");
  expect(t("settings.wc.matches", { count: 0 })).toBe("Matches 0 now");
  expect(t("settings.wc.matches", { count: 1 })).toBe("Matches 1 now");
  expect(t("settings.wc.matches", { count: 2 })).toBe("Matches 2 now");
  expect(t("settings.wc.matches", { count: 1000 })).toBe("Matches 1,000 now");
  setLanguage("vi");
  expect(t("settings.wc.matches", { count: 1 })).toBe("Khớp 1 lúc này");
  expect(t("settings.wc.matches", { count: 1000 })).toBe("Khớp 1.000 lúc này");
});

// S-SE-13
it("S-SE-13 enabled rules show their own match counts and hide them when switched off", async () => {
  const { api, cleanupPreview } = setup();
  Object.assign(api.seed.settings.cleanup, { merged: true, unchanged: true, inactive: true });
  cleanupPreview.mockResolvedValue({ remove: [
    { ...preview.remove[0]!, reasons: ["merged"] },
    { ...preview.remove[0]!, session_id: "another", reasons: ["merged"] },
    preview.remove[1]!,
  ], kept: [], next_run_at: null });
  const { user, container } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  await screen.findByRole("switch", { name: "Delete merged worktrees" });
  const row = (rule: string) => within(container.querySelector(`[data-row="cleanup.${rule}"]`)! as HTMLElement);
  expect(await row("merged").findByText(/Matches 2 now/)).toBeInTheDocument();
  expect(row("unchanged").getByText(/Matches 0 now/)).toBeInTheDocument();
  expect(row("inactive").getByText(/Matches 1 now/)).toBeInTheDocument();
  for (const rule of ["merged", "unchanged", "inactive"]) {
    const hint = row(rule).getByText(/Matches \d+ now/);
    expect(hint.closest("p")).not.toHaveTextContent(/default branch|session activity/);
    expect(row(rule).getByRole("switch")).toHaveAccessibleDescription(/Matches \d+ now/);
    expect(row(rule).getByRole("switch").getAttribute("aria-describedby")?.split(/\s+/)).toContain(hint.id);
    expect(hint).toHaveClass("cleanup-match");
  }
  await user.click(row("merged").getByRole("switch"));
  await waitFor(() => expect(row("merged").queryByText(/Matches \d+ now/)).not.toBeInTheDocument());
  expect(row("merged").getByRole("switch")).not.toHaveAttribute("aria-describedby");
  expect(row("inactive").getByText(/Matches 1 now/)).toBeInTheDocument();
});

// S-SE-13
it("S-SE-13 enabled rule hints show checking while the preview loads", async () => {
  const { api, cleanupPreview } = setup();
  let resolve!: (value: CleanupPreview) => void;
  cleanupPreview.mockImplementationOnce(() => new Promise(done => { resolve = done; }));
  const { container } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  const toggle = await screen.findByRole("switch", { name: "Delete merged worktrees" });
  const row = within(container.querySelector('[data-row="cleanup.merged"]')! as HTMLElement);
  const hint = row.getByText(/Checking/);
  expect(hint.closest("p")).not.toHaveTextContent("The branch is merged");
  expect(toggle).toHaveAccessibleDescription(/Checking/);
  const offRow = within(container.querySelector('[data-row="cleanup.unchanged"]')! as HTMLElement);
  expect(offRow.queryByText(/Checking|Matches/)).not.toBeInTheDocument();
  await act(async () => resolve(preview));
  await waitFor(() => expect(toggle).toBeEnabled());
  expect(row.queryByText(/Checking/)).not.toBeInTheDocument();
});

it("S-SE-13 rule switch saves the whole block and preserves backend confirmation fields", async () => {
  const { api } = setup();
  api.seed.settings.cleanup.confirmed_rules_hash = "old-confirmation";
  api.seed.settings.cleanup.confirmed_session_ids = ["s-a1"];
  const before = structuredClone(api.seed.settings.cleanup);
  const { user } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  const toggle = await screen.findByRole("switch", { name: "Delete unchanged worktrees" });
  await waitFor(() => expect(toggle).toBeEnabled());
  await user.click(toggle);
  await waitFor(() => expect(lastBlock(api)).toEqual({ ...before, unchanged: true }));
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
});

it("S-SE-13 Review lists candidates with titles, branches, reasons and kept causes", async () => {
  const { api, cleanupRun, cleanupConfirmRules } = setup();
  const { user } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  await user.click(await screen.findByRole("button", { name: "Review worktrees" }));
  const dialog = await screen.findByRole("dialog", { name: "Review worktrees" });
  for (const text of ["Order totals", "feature/orders", "Merged", "Unchanged", "Inactive", "Query performance", "Agent or terminal running", "Unpushed commits"]) expect(within(dialog).getByText(text)).toBeInTheDocument();
  expect(within(dialog).queryByText("s-a1")).not.toBeInTheDocument();
  await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
  expect(cleanupRun).not.toHaveBeenCalled();
  expect(cleanupConfirmRules).not.toHaveBeenCalled();
});

it("S-SE-13 Keep pins a candidate and Clean up now sends exactly the remaining shown ids", async () => {
  const { api, cleanupPreview, cleanupRun } = setup();
  const { user } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  await user.click(await screen.findByRole("button", { name: "Review worktrees" }));
  const dialog = await screen.findByRole("dialog");
  cleanupPreview.mockResolvedValue({ ...preview, remove: [preview.remove[1]!], kept: [...preview.kept, { session_id: "s-a1", cause: "pinned", title: "Order totals" }] });
  await user.click(within(dialog).getByRole("button", { name: "Keep Order totals" }));
  await waitFor(() => expect(lastBlock(api).pinned).toEqual(["s-a1"]));
  await waitFor(() => expect(within(dialog).queryByRole("button", { name: "Keep Order totals" })).not.toBeInTheDocument());
  expect(within(dialog).getByText("Pinned")).toBeInTheDocument();
  await user.click(within(dialog).getByRole("button", { name: "Clean up now" }));
  await waitFor(() => expect(cleanupRun).toHaveBeenCalledExactlyOnceWith(["s-a2"]));
  await waitFor(() => expect(api.calls.filter(c => c.name === "settingsGet").length).toBeGreaterThan(1));
});

it("S-SE-13 rule-change notice reviews then confirms through the dedicated command", async () => {
  const { api, cleanupConfirmRules, cleanupRun } = setup();
  const { user } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  const toggle = await screen.findByRole("switch", { name: "Delete unchanged worktrees" });
  await waitFor(() => expect(toggle).toBeEnabled());
  await user.click(toggle);
  // One status row: the notice becomes its description and its single action turns primary (UI review 02:21).
  expect(await screen.findByText("Rules changed — review before automatic cleanup resumes.")).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("button", { name: "Review worktrees" })).toHaveClass("btn-default"));
  await user.click(screen.getByRole("button", { name: "Review worktrees" }));
  await user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Confirm rules" }));
  await waitFor(() => expect(cleanupConfirmRules).toHaveBeenCalledOnce());
  await waitFor(() => expect(screen.queryByText("Rules changed — review before automatic cleanup resumes.")).not.toBeInTheDocument());
  expect(cleanupRun).not.toHaveBeenCalled();
});

it("S-SE-13 activity opens only the newest run and shows branches and errors", async () => {
  const { api } = setup();
  api.seed.settings.cleanup.runs = [run, { ...run, at: "2026-11-17T01:00:00Z", trigger: "hourly", removed: [{ session_id: "gone", branch: "older/branch", title: "Older worktree", reasons: ["merged"], project: "Project", freed_bytes: null }], errors: [] }];
  renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  expect(await screen.findByRole("button", { name: /Clean up now.*1 removed.*3 kept.*1 failed/ })).toHaveAttribute("aria-expanded", "true");
  expect(screen.getByRole("button", { name: /Hourly/ })).toHaveAttribute("aria-expanded", "false");
  expect(screen.getByText("feature/orders")).toBeVisible();
  expect(screen.getByText("Something went wrong")).toBeVisible();
  expect(screen.getByText("Git refused removal")).not.toBeVisible();
  expect(screen.getByText("older/branch")).not.toBeVisible();
});

it("S-SE-13 days clamp to 1–3650 and protection choice saves without altering confirmation fields", async () => {
  const { api } = setup();
  api.seed.settings.cleanup.inactive = true;
  const { user } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  const days = await screen.findByRole("spinbutton", { name: "Inactive for" });
  await waitFor(() => expect(days).toBeEnabled());
  await user.clear(days); await user.type(days, "4000"); await user.tab();
  await waitFor(() => expect(lastBlock(api).inactive_days).toBe(3650));
  await waitFor(() => expect(days).toBeEnabled());
  await user.click(screen.getByRole("radio", { name: "Uncommitted" }));
  await waitFor(() => expect(lastBlock(api).keep_when).toBe("uncommitted"));
});

it("S-SE-13 preview errors are visible and retry succeeds; an empty preview cannot run", async () => {
  const { api, cleanupPreview, cleanupRun } = setup();
  cleanupPreview.mockRejectedValueOnce(new Error("Cannot read Git status"));
  const { user } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  expect(await screen.findByRole("alert")).toHaveTextContent("Cannot read Git status");
  cleanupPreview.mockResolvedValue({ remove: [], kept: [], next_run_at: null });
  await user.click(screen.getByRole("button", { name: "Review worktrees" }));
  const dialog = await screen.findByRole("dialog");
  expect(within(dialog).getByText("No worktrees match the current rules.")).toBeInTheDocument();
  expect(within(dialog).getByRole("button", { name: "Clean up now" })).toBeDisabled();
  expect(cleanupRun).not.toHaveBeenCalled();
});

it("S-SE-13 disables rules and cleanup actions during a pending preview", async () => {
  const { api, cleanupPreview } = setup();
  let resolve!: (value: CleanupPreview) => void;
  cleanupPreview.mockImplementationOnce(() => new Promise<CleanupPreview>(done => { resolve = done; }));
  renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  const toggle = await screen.findByRole("switch", { name: "Delete merged worktrees" });
  expect(toggle).toBeDisabled();
  expect(screen.getByRole("button", { name: "Review worktrees" })).toBeDisabled();
  await act(async () => resolve(preview));
  await waitFor(() => expect(toggle).toBeEnabled());
});

it("S-SE-13 manual cleanup sends all shown ids, retains errors, and does not confirm automatic rules", async () => {
  const { api, cleanupRun, cleanupConfirmRules } = setup();
  const { user } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  await user.click(await screen.findByRole("button", { name: "Review worktrees" }));
  const dialog = await screen.findByRole("dialog");
  cleanupRun.mockRejectedValueOnce(new Error("Worktree is locked"));
  await user.click(within(dialog).getByRole("button", { name: "Clean up now" }));
  expect(await within(dialog).findByRole("alert")).toHaveTextContent("Worktree is locked");
  expect(cleanupRun).toHaveBeenCalledExactlyOnceWith(["s-a1", "s-a2"]);
  expect(cleanupConfirmRules).not.toHaveBeenCalled();
});

it("S-SE-13 newly eligible worktrees require reviewing the enlarged list before confirming", async () => {
  const { api, cleanupPreview, cleanupConfirmRules } = setup();
  const { user } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  await user.click(await screen.findByRole("button", { name: "Review worktrees" }));
  const dialog = await screen.findByRole("dialog");
  cleanupPreview.mockResolvedValue({ ...preview, remove: [...preview.remove, { session_id: "s-a3", branch: "new/candidate", worktree_path: "C:\\trees\\new", reasons: ["merged"] }] });
  await user.click(within(dialog).getByRole("button", { name: "Confirm rules" }));
  expect(await within(dialog).findByText("new/candidate")).toBeVisible();
  expect(cleanupConfirmRules).not.toHaveBeenCalled();
  await user.click(within(dialog).getByRole("button", { name: "Confirm rules" }));
  await waitFor(() => expect(cleanupConfirmRules).toHaveBeenCalledOnce());
});

it("S-SE-13 FakeApi previews protected worktrees and only removes requested current candidates", async () => {
  const api = new FakeApi();
  await api.settingsSet({ cleanup: { ...api.seed.settings.cleanup, unchanged: true } });
  const candidates = await api.cleanupPreview();
  expect(candidates.kept).toContainEqual(expect.objectContaining({ session_id: "s-a1", cause: "pinned" }));
  expect(candidates.kept).toContainEqual(expect.objectContaining({ session_id: "s-run", cause: "running" }));
  const first = candidates.remove[0]!;
  expect(first).toBeDefined();
  const receipt = await api.cleanupRun([first.session_id, "s-a1", "s-run", "unknown"]);
  expect(receipt.removed).toEqual([expect.objectContaining({ session_id: first.session_id, branch: first.branch, reasons: first.reasons, freed_bytes: null })]);
  expect(api.seed.settings.cleanup.runs[0]).toEqual(receipt);
  expect(api.sessions.some(s => s.id === "s-a1")).toBe(true);
});

it("S-SE-13 FakeApi invalidates confirmation on a rule change and caps activity at 20", async () => {
  const api = new FakeApi();
  await expect(api.cleanupConfirmRules()).rejects.toThrow("preview cleanup rules again");
  await api.cleanupPreview();
  await api.cleanupConfirmRules();
  expect(api.seed.settings.cleanup.confirmed_rules_hash).not.toBeNull();
  await api.settingsSet({ cleanup: { ...api.seed.settings.cleanup, inactive_days: 31 } });
  expect(api.seed.settings.cleanup.confirmed_rules_hash).toBeNull();
  await expect(api.cleanupConfirmRules()).rejects.toThrow("preview cleanup rules again");
  for (let i = 0; i < 22; i++) await api.cleanupRun([]);
  expect(api.seed.settings.cleanup.runs).toHaveLength(20);
});

// S-GL-13
it("FakeApi stores the cleanup failure detail in the receipt", async () => {
  const api = new FakeApi();
  await api.settingsSet({ cleanup: { ...api.seed.settings.cleanup, unchanged: true } });
  const { remove: [candidate] } = await api.cleanupPreview();
  api.failNext("sessionDelete", "[worktree_dirty] Worktree is dirty");
  const receipt = await api.cleanupRun([candidate!.session_id]);
  expect(receipt.errors).toEqual([{ session_id: candidate!.session_id, error: "Worktree is dirty" }]);
  expect(api.seed.settings.cleanup.runs[0]).toEqual(receipt);
});

const statusRow = (container: HTMLElement) => within(container.querySelector('[data-row="cleanup.status"]') as HTMLElement);

// S-SE-13, S-SE-1 (M20-T18): the master switch reads an old block as before and pauses without losing a rule.
it("cleanup_master_switch_keeps_old_behaviour: an old block keeps its meaning and the switch pauses it", async () => {
  const { api } = setup();
  api.seed.settings.cleanup.confirmed_rules_hash = "confirmed-by-backend";
  api.seed.settings.cleanup.confirmed_session_ids = ["s-a1"];
  const before = structuredClone(api.seed.settings.cleanup);
  expect(before.enabled ?? null).toBeNull();
  const { user, container } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  const master = await screen.findByRole("switch", { name: "Clean up worktrees automatically" });
  await waitFor(() => expect(master).toBeEnabled());
  // merged is on, so the old meaning (any rule on) says on.
  expect(master).toBeChecked();
  expect(statusRow(container).getByText("Automatic cleanup is on")).toBeVisible();
  // Off writes the whole block with enabled false; every rule and the server's confirmation fields stay.
  await user.click(master);
  await waitFor(() => expect(lastBlock(api)).toEqual({ ...before, enabled: false }));
  await waitFor(() => expect(statusRow(container).getByText("Automatic cleanup is off")).toBeVisible());
  expect(master).not.toBeChecked();
  expect(screen.getByRole("switch", { name: "Delete merged worktrees" })).toBeChecked();
  expect(screen.queryByText(t("settings.wc.notice"))).toBeNull();
  expect(screen.getByText("The rules you chose are paused.")).toBeVisible();
  expect(screen.getByRole("button", { name: "Review worktrees" })).toBeEnabled();
  // On again: the review that was valid stays valid, so there is nothing to confirm.
  await user.click(master);
  await waitFor(() => expect(lastBlock(api)).toEqual({ ...before, enabled: true }));
  await waitFor(() => expect(statusRow(container).getByText("Automatic cleanup is on")).toBeVisible());
  expect(screen.queryByText(t("settings.wc.notice"))).toBeNull();
  expect(screen.queryByText("The rules you chose are paused.")).toBeNull();
});

// S-SE-13 (M20-T18): without a stored switch the first rule still turns cleanup on, and the switch is not written.
it("an old block with no rule reads as off, and its first rule makes it on without writing the switch", async () => {
  const { api } = setup();
  api.seed.settings.cleanup.merged = false;
  const before = structuredClone(api.seed.settings.cleanup);
  const { user } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  const master = await screen.findByRole("switch", { name: "Clean up worktrees automatically" });
  await waitFor(() => expect(master).toBeEnabled());
  expect(master).not.toBeChecked();
  await user.click(screen.getByRole("switch", { name: "Delete unchanged worktrees" }));
  await waitFor(() => expect(lastBlock(api)).toEqual({ ...before, unchanged: true }));
  expect(lastBlock(api).enabled ?? null).toBeNull();
  await waitFor(() => expect(master).toBeChecked());
});

// S-SE-13 (M20-T18): turning the switch on never skips the review.
it("turning the switch on with rules nobody reviewed waits for the review and removes nothing", async () => {
  const { api, cleanupRun } = setup();
  Object.assign(api.seed.settings.cleanup, { enabled: false, merged: true, confirmed_rules_hash: null, confirmed_session_ids: [] });
  const { user, container } = renderWithApi(<SettingsPage initialSection="cleanup" />, api);
  const master = await screen.findByRole("switch", { name: "Clean up worktrees automatically" });
  await waitFor(() => expect(master).toBeEnabled());
  expect(master).not.toBeChecked();
  expect(statusRow(container).getByText("Automatic cleanup is off")).toBeVisible();
  await user.click(master);
  await waitFor(() => expect(statusRow(container).getByText("Automatic cleanup is waiting for review")).toBeVisible());
  expect(statusRow(container).getByRole("button", { name: "Review worktrees" })).toHaveClass("btn-default");
  expect(lastBlock(api).enabled).toBe(true);
  expect(lastBlock(api).confirmed_rules_hash).toBeNull();
  expect(cleanupRun).not.toHaveBeenCalled();
});

// S-SE-13 (M20-T18): the fake keeps the core's meaning of "on".
it("FakeApi mirrors the core: a next run exists only while automatic cleanup is on", async () => {
  const api = new FakeApi();
  await api.settingsSet({ cleanup: { ...api.seed.settings.cleanup, merged: true } });
  expect((await api.cleanupPreview()).next_run_at).not.toBeNull();
  await api.settingsSet({ cleanup: { ...api.seed.settings.cleanup, enabled: false } });
  expect((await api.cleanupPreview()).next_run_at).toBeNull();
  expect(api.seed.settings.cleanup.merged).toBe(true);
  await api.settingsSet({ cleanup: { ...api.seed.settings.cleanup, enabled: true } });
  expect((await api.cleanupPreview()).next_run_at).not.toBeNull();
  await api.settingsSet({ cleanup: { ...api.seed.settings.cleanup, enabled: null, merged: false } });
  expect((await api.cleanupPreview()).next_run_at).toBeNull();
});
