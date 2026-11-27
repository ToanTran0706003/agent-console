import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, test, vi } from "vitest";
import App from "../../app/App";
import type { QueueReason } from "../../bindings/QueueReason";
import type { Session } from "../../bindings/Session";
import type { SessionPeek } from "../../bindings/SessionPeek";
import type { TeamView } from "../../bindings/TeamView";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage, t, vi as viLocale } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { defaultSeed, teamSeed } from "../../ipc/seed";
import { resetters } from "../../state/registry";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { mkQueued, mkSpawn, mkView } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import css from "./team.css?raw";

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

// TR: real transcript events let FakeApi derive risk, errors and the last notice.
const item = (event: TranscriptItem["event"], seq = 1): TranscriptItem => ({ seq, at: "2026-11-19T10:00:00Z", event });
const permission = (command: string) => item({ type: "permission_requested", request_id: "wreq-1", tool: "Bash",
  input: { command }, reason: null, deadline: new Date(Date.now() + 600_000).toISOString() });
const error = () => item({ type: "error", message: "API Error: quota exceeded" });
const notice = (text: string) => item({ type: "notice", text });
type Worker = Partial<Session> & { state: Session["state"]; transcript?: TranscriptItem[] };

// TA / VIEW: only T16's API and factories are used; no feature implementation is mocked.
async function teamApp({ workers = [{ state: "working" }, { state: "needs_permission" }], view,
  lead: leadOverrides, onWorker, peeks }: {
    workers?: Worker[]; view?: TeamView | null; lead?: Partial<Session>; onWorker?: string;
    peeks?: (api: FakeApi) => void;
  } = {}) {
  const seed = defaultSeed();
  const lead = seed.sessions.find(s => s.id === "s-wait")!;
  Object.assign(lead, { team: { role: "lead" }, unread: false }, leadOverrides);
  seed.transcripts[lead.id] = [];
  workers.forEach(({ transcript = [], ...worker }, i) => {
    const id = worker.id ?? `worker${i}`;
    seed.sessions.push({ ...lead, id, title: `Worker ${i}`, team: { role: "worker", lead_id: lead.id },
      created_at: new Date(Date.UTC(2026, 10, 19, 9, 0, i)).toISOString(), ...worker });
    seed.transcripts[id] = transcript;
  });
  let current = view ?? mkView({ lead_id: lead.id });
  const api = new FakeApi(seed);
  const read = api.teamView.bind(api);
  const readView = vi.spyOn(api, "teamView").mockImplementation(async id => {
    await read(id); // retain FakeApi's call log
    return current;
  });
  peeks?.(api);
  const rendered = renderWithApi(<App />, api);
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  act(() => useUi.getState().openSession(onWorker ?? lead.id));
  await screen.findByTestId("chat-body");
  const setView = (next: TeamView) => {
    current = next;
    act(() => api.emit("team-changed", next));
  };
  return { ...rendered, lead, readView, setView };
}

const strip = () => document.querySelector<HTMLElement>(".team-strip")!;
const stage = () => document.querySelector<HTMLElement>(".team-stage")!;
const tiles = () => [...strip().querySelectorAll<HTMLElement>("[data-member-key]")];
const select = (key: string) => {
  const button = tiles().find(el => el.dataset.memberKey === key);
  expect(button, `member select button ${key}`).toBeDefined();
  return button!;
};
const tile = (key: string) => {
  const group = select(key).closest<HTMLElement>('div[role="group"]');
  expect(group, `member group ${key}`).not.toBeNull();
  return group!;
};
const action = (key: string, name: RegExp) => within(tile(key)).getByRole("button", { name });
const stop = () => within(stage()).getByRole("button", { name: "Dừng cả nhóm" });
const armed = () => within(stage()).getByRole("button", { name: "Bấm lần nữa để dừng" });
const calls = (api: FakeApi, name: string) => api.calls.filter(c => c.name === name);
const failedWorkers = (): Worker[] => [{ state: "error", transcript: [error()] }, { state: "working" }]; // fresh per test: FakeApi appends to the transcript it is given
function shortWindow() {
  const original = window.matchMedia;
  vi.spyOn(window, "matchMedia").mockImplementation(query => query === "(max-height: 799px)"
    ? { ...original(query), matches: true } : original(query));
}
const rule = (sheet: string, selector: string) => [...sheet.matchAll(/([^{}]+)\{([^{}]*)\}/g)]
  .filter(match => match[1]!.split(",").some(s => s.trim() === selector)).map(match => match[2]).join("\n");

// T17-01
// S-TEAM-9
test("limit_line_and_stop_all_two_step", async () => {
  const { api, setView } = await teamApp({ view: mkView({ tokens_used: 400, token_budget: 1000 }) });
  expect(within(stage()).getByText("2/4 worker")).toBeInTheDocument();
  expect(within(stage()).getByText("Ngân sách: 400 / 1.000 token (40 %)")).toBeInTheDocument();
  const button = stop();
  fireEvent.click(button);
  expect(calls(api, "teamStopAll")).toHaveLength(0);
  expect(armed()).toBe(button);
  expect(button).toHaveClass("team-stop-armed");
  const live = stage().querySelector('[aria-live="polite"].sr-only');
  expect(live).toHaveTextContent("Bấm lần nữa để dừng");
  fireEvent.click(button);
  await waitFor(() => expect(calls(api, "teamStopAll").map(c => c.args)).toEqual([["s-wait"]]));
  setView(mkView({ running: 0, tokens_used: 400, token_budget: 1000 }));
  expect(within(stage()).getByText("0/4 worker")).toBeInTheDocument();
  expect(within(stage()).getByText("Ngân sách: 400 / 1.000 token (40 %)")).toBeInTheDocument();
});

// T17-02
// S-TEAM-11
test.each(["retry", "switch", "skip"])("failed_worker_card_retry_switch_skip: %s", async path => {
  const { api, user, unmount } = await teamApp({ workers: failedWorkers() });
  expect(within(tile("worker0")).getByText("Lỗi")).toBeInTheDocument();
  expect(await within(tile("worker0")).findByText("API Error: quota exceeded")).toBeInTheDocument();
  for (const name of [/^Chạy lại:/, /^Đổi sang Codex:/, /^Bỏ qua:/]) {
    expect(action("worker0", name)).toBeInTheDocument();
    expect(within(tile("worker1")).queryByRole("button", { name })).toBeNull();
  }
  await user.click(action("worker0", path === "retry" ? /^Chạy lại:/ : path === "switch" ? /^Đổi sang Codex:/ : /^Bỏ qua:/));
  if (path === "skip") {
    expect(calls(api, "sessionSleep").map(c => c.args)).toEqual([["worker0"]]);
    expect(calls(api, "teamWorkerRetry")).toHaveLength(0);
    await waitFor(() => expect(select("worker0")).toHaveAccessibleName(/Đã dừng/));
  } else {
    expect(calls(api, "teamWorkerRetry").map(c => c.args)).toEqual([["worker0", path === "retry" ? null : "codex"]]);
    await waitFor(() => expect(useSessions.getState().byId.worker0?.state).not.toBe("error"));
  }
  expect(strip().querySelector(".team-decision")).toBeNull();
  if (path === "switch") {
    unmount();
    const other = await teamApp({ workers: [{ state: "error", agent: "codex", transcript: [error()] }] });
    await other.user.click(action("worker0", /^Đổi sang Claude Code:/));
    expect(calls(other.api, "teamWorkerRetry").map(c => c.args)).toEqual([["worker0", "claude"]]);
  }
});

// S-TEAM-11
test("seeded_failed_worker_card_is_translated", async () => {
  renderWithApi(<App />, new FakeApi(teamSeed()));
  await screen.findByRole("navigation");
  await act(async () => useUi.getState().openSession("team-lead"));

  const failed = within(tile("team-w3"));
  const row = await failed.findByText(/Worker could not start|Không khởi chạy được w3/);
  expect.soft(row).toHaveTextContent("Không khởi chạy được w3");
  act(() => setLanguage("en"));
  expect(tile("team-w3")).toHaveTextContent("Could not start w3");
});

// T17-03
// S-TEAM-10
test("stopped_by_app_close_tile_offers_resume", async () => {
  const { api, user } = await teamApp({ workers: [
    { id: "worker2", state: "sleeping", transcript: [notice("notice.team_app_closed")] },
    { id: "worker3", state: "sleeping", transcript: [notice("notice.stopped")] },
  ] });
  expect(await within(tile("worker2")).findByText("Đã dừng vì ứng dụng tắt")).toBeInTheDocument();
  expect(select("worker3")).toHaveAccessibleName(/Đã dừng/);
  expect(within(tile("worker3")).queryByRole("button", { name: /^Chạy tiếp:/ })).toBeNull();
  await user.click(action("worker2", /^Chạy tiếp:/));
  expect(calls(api, "teamWorkerRetry").map(c => c.args)).toEqual([["worker2", null]]);
  expect(calls(api, "sessionWake")).toHaveLength(0);
  await waitFor(() => expect(within(tile("worker2")).queryByRole("button", { name: /^Chạy tiếp:/ })).toBeNull());
  expect(select("worker2")).toHaveFocus();
});

// T17-04
// S-TEAM-8
test("queued_tile_shows_position", async () => {
  const view = mkView({ queued: [mkQueued({ queue_id: "q1", handle: "w3", title: "Viết tài liệu", position: 2, reason: "session_limit" })] });
  const first = await teamApp({ view });
  const queued = select("queued:q1");
  expect(queued).toHaveAccessibleName(/Viết tài liệu/);
  expect(queued).toHaveAccessibleName(/Đang xếp hàng \(thứ 2\)/);
  expect(queued.closest("[data-status]")).toHaveAttribute("data-status", "queued");
  expect(queued).not.toHaveAttribute("data-session-id");
  expect(within(tile("queued:q1")).getByText("Nhóm đã đủ số worker chạy cùng lúc")).toBeInTheDocument();
  expect(tiles().map(el => el.dataset.memberKey)).toEqual(["worker1", "worker0", "queued:q1"]);
  first.unmount();
  shortWindow();
  await teamApp({ view });
  expect(strip()).toHaveClass("team-strip-chips");
  expect(select("queued:q1").querySelector(".team-chip-number")).toHaveTextContent("3");
});

// T17-05
// S-TEAM-4
test("risky_tile_has_no_allow", async () => {
  const { api, user } = await teamApp({ workers: [{ state: "working" }, { state: "needs_permission", transcript: [permission("git push origin team/w1")] }] });
  await within(tile("worker1")).findByText(/git push/);
  expect(within(strip()).queryByRole("button", { name: /^Cho phép/ })).toBeNull();
  expect(action("worker1", /^Từ chối:/)).toBeInTheDocument();
  await user.click(action("worker1", /^Mở để xác nhận:/));
  expect(useUi.getState().currentSessionId).toBe("worker1");
  expect(calls(api, "sessionPermission")).toHaveLength(0);
});

// T17-06
// S-TEAM-9
test("limit_line_without_budget_has_no_pct", async () => {
  await teamApp({ view: mkView({ running: 3, per_session_limit: 4, token_budget: 0, tokens_used: 5000 }) });
  expect(within(stage()).getByText("3/4 worker", { exact: true })).toBeInTheDocument();
  expect(within(stage()).queryByText(/token/i)).toBeNull();
  act(() => setLanguage("en"));
  expect(within(stage()).getByText("3/4 workers", { exact: true })).toBeInTheDocument();
  expect(within(stage()).queryByText(/token/i)).toBeNull();
});

// T17-07
// S-TEAM-9
test("limit_pct_floors_and_follows_team_changed", async () => {
  const { setView } = await teamApp({ view: mkView({ token_budget: 1000 }) });
  setView(mkView({ token_budget: 1000, tokens_used: 999 }));
  expect(within(stage()).getByText("2/4 worker")).toBeInTheDocument();
  expect(within(stage()).getByText("Ngân sách: 999 / 1.000 token (99 %)")).toBeInTheDocument();
  setView(mkView({ token_budget: 1000, tokens_used: 1000, paused: true }));
  expect(within(stage()).getByText("2/4 worker")).toBeInTheDocument();
  expect(within(stage()).getByText("Ngân sách: 1.000 / 1.000 token (100 %)")).toBeInTheDocument();
  const paused = within(stage()).getByText("Nhóm tạm dừng: hết ngân sách token");
  const candidates = [paused, ...stage().querySelectorAll<HTMLElement>("*")].filter(el => el.contains(paused));
  expect(candidates.some(el => [...el.classList].some(c => /color:\s*var\(--destructive-text\)/.test(rule(css, `.${c}`))))).toBe(true);
  setView(mkView({ token_budget: 1000, tokens_used: 0 }));
  expect(within(stage()).getByText("2/4 worker")).toBeInTheDocument();
  expect(within(stage()).getByText("Ngân sách: 0 / 1.000 token (0 %)")).toBeInTheDocument();
});

// S-TEAM-15
test("team_changed_keeps_the_draft_and_enter_then_click_saves_once", async () => {
  const initial = mkView({ token_budget: 1000, budget_custom: true });
  const { api, user, setView } = await teamApp({ view: initial });
  let finish!: (view: TeamView) => void;
  const pending = new Promise<TeamView>(resolve => { finish = resolve; });
  const setBudget = vi.spyOn(api, "teamBudgetSet").mockReturnValue(pending);
  await user.click(await screen.findByRole("button", { name: "Sửa" }));
  const field = screen.getByLabelText("Ngân sách token");
  const save = screen.getByRole("button", { name: "Lưu" });
  fireEvent.change(field, { target: { value: "2400" } });
  setView({ ...initial, token_budget: 1200, tokens_used: 600 });
  const typedValue = (field as HTMLInputElement).value;
  fireEvent.keyDown(field, { key: "Enter" });
  await user.click(save);
  const callsWhilePending = [...setBudget.mock.calls];
  await act(async () => finish({ ...initial, token_budget: 2400, tokens_used: 600 }));
  expect(typedValue).toBe("2400");
  expect(callsWhilePending).toEqual([["s-wait", 2400]]);
  expect(screen.getByText("Ngân sách: 600 / 2.400 token (25 %)")).toBeInTheDocument();
});

// S-TEAM-15
test.each(["sidebar", "details"] as const)("budget_escape_takes_priority_over_%s", async surface => {
  if (surface === "details") {
    const matchMedia = window.matchMedia;
    vi.spyOn(window, "matchMedia").mockImplementation(query =>
      query === "(max-width: 1099px)" ? { ...matchMedia(query), matches: true } : matchMedia(query));
  }
  const { lead, user } = await teamApp({ view: mkView({ budget_custom: true }) });
  const edit = () => screen.queryByRole("button", { name: "Sửa" });
  await user.click(await screen.findByRole("button", { name: "Sửa" }));
  act(() => {
    const ui = useUi.getState();
    if (surface === "sidebar") ui.toggleSelected(lead.id);
    else ui.setDetailsOpen(true);
  });
  await user.keyboard("{Escape}");
  expect(edit()).toHaveFocus();
  if (surface === "sidebar") expect(useUi.getState().selectedSessions.has(lead.id)).toBe(true);
  else expect(useUi.getState().detailsOpen).toBe(true);
});

// T17-08
// S-TEAM-9
test("stop_all_arm_expires_after_five_seconds", async () => {
  const { api } = await teamApp();
  vi.useFakeTimers();
  fireEvent.click(stop());
  await act(() => vi.advanceTimersByTimeAsync(4999));
  expect(armed()).toBeInTheDocument();
  await act(() => vi.advanceTimersByTimeAsync(1));
  fireEvent.click(stop());
  expect(armed()).toBeInTheDocument();
  expect(calls(api, "teamStopAll")).toHaveLength(0);
});

// T17-09: Escape must beat the running lead composer's window-level Stop hotkey.
// S-TEAM-9
test.each(["button-blur", "window-blur", "escape"])("stop_all_disarms_on_blur: %s", async path => {
  const { api, lead } = await teamApp({ lead: { state: "working" } });
  const button = stop();
  act(() => button.focus());
  fireEvent.click(button);
  expect(armed()).toBe(button);
  if (path === "button-blur") act(() => screen.getByRole("textbox", { name: "Nhắn cho Claude Code…" }).focus());
  else if (path === "window-blur") fireEvent(window, new Event("blur"));
  else fireEvent.keyDown(button, { key: "Escape" });
  expect(stop()).toBe(button);
  expect(calls(api, "sessionStop")).toHaveLength(0);
  expect(useUi.getState().currentSessionId).toBe(lead.id);
  fireEvent.click(button);
  expect(armed()).toBe(button);
  expect(calls(api, "teamStopAll")).toHaveLength(0);
});

// T17-10
// S-TEAM-9
test.each(["Enter", " "])("holding_enter_or_space_on_stop_all_never_confirms: %s", async key => {
  const { api, user } = await teamApp();
  const answer = vi.spyOn(api, "teamStopAll").mockResolvedValue(2);
  const button = stop();
  act(() => button.focus());
  const press = () => user.keyboard(key === "Enter" ? "{Enter}" : " ");
  await press();
  expect(armed()).toBe(button);
  if (fireEvent.keyDown(button, { key, repeat: true })) fireEvent.click(button);
  expect(answer).not.toHaveBeenCalled();
  fireEvent.keyUp(button, { key });
  await press();
  expect(answer).toHaveBeenCalledExactlyOnceWith("s-wait");
  await user.dblClick(stop());
  expect(answer).toHaveBeenCalledTimes(2);
});

// T17-11
// S-TEAM-9
test("stop_all_reports_count_and_failure", async () => {
  const { api } = await teamApp();
  let finish!: (n: number) => void;
  const answer = vi.spyOn(api, "teamStopAll").mockImplementationOnce(() => new Promise(done => { finish = done; }));
  const button = stop();
  act(() => button.focus());
  fireEvent.click(button);
  fireEvent.click(button);
  expect(button).toHaveAttribute("aria-disabled", "true");
  expect(button).not.toBeDisabled();
  fireEvent.click(button);
  expect(answer).toHaveBeenCalledTimes(1);
  await act(async () => finish(2));
  expect(useFlash.getState().text).toBe("Đã dừng 2 worker");
  expect(button).not.toHaveAttribute("aria-disabled", "true");
  api.failNext("teamStopAll", "boom");
  fireEvent.click(stop());
  fireEvent.click(armed());
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Đã xảy ra lỗi", detail: "boom" }));
  expect(stop()).toBe(button);
  expect(button).not.toHaveClass("team-stop-armed");
});

// T17-12
// S-TEAM-9
test("stop_all_needs_something_to_stop", async () => {
  const { api, setView } = await teamApp({ workers: [], view: mkView({ running: 0 }) });
  const button = stop();
  expect(button).toHaveAttribute("aria-disabled", "true");
  expect(button).not.toBeDisabled();
  fireEvent.click(button);
  expect(stop()).toBe(button);
  expect(calls(api, "teamStopAll")).toHaveLength(0);
  for (const view of [mkView({ running: 0, queued: [mkQueued()] }), mkView({ running: 0, spawn_requests: [mkSpawn()] })]) {
    setView(view);
    expect(button).not.toHaveAttribute("aria-disabled", "true");
    fireEvent.click(button);
    expect(armed()).toBe(button);
    fireEvent(window, new Event("blur"));
  }
});

// T17-13
// S-TEAM-3
test("header_only_on_the_lead_tile_and_worker_composer_is_private", async () => {
  const { api, user, lead } = await teamApp();
  expect(stage().querySelector(".team-header")).not.toBeNull();
  expect(screen.getByRole("textbox", { name: "Nhắn cho Claude Code…" })).toBeInTheDocument();
  await user.click(select("worker0"));
  expect(stage().querySelector(".team-header")).toBeNull();
  const box = screen.getByRole("textbox", { name: "Nhắn riêng cho Worker 1…" });
  await user.type(box, "hello{Enter}");
  expect(calls(api, "sessionSend").map(c => c.args)).toContainEqual(["worker0", "hello", [], false, expect.stringMatching(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i)]);
  await user.click(screen.getByRole("button", { name: "Về phiên chính" }));
  expect(useUi.getState().currentSessionId).toBe(lead.id);
  expect(stage().querySelector(".team-header")).not.toBeNull();
  expect(screen.getByRole("textbox", { name: "Nhắn cho Claude Code…" })).toBeInTheDocument();
  api.sessions.find(s => s.id === "worker0")!.team = { role: "worker", lead_id: "missing" }; // sessionOpen emits the fake's own copy
  act(() => {
    const worker = useSessions.getState().byId.worker0!;
    useSessions.getState().upsert({ ...worker, team: { role: "worker", lead_id: "missing" } });
    useUi.getState().openSession(worker.id);
  });
  expect(await screen.findByRole("textbox", { name: "Nhắn cho Claude Code…" })).toBeInTheDocument();
});

const reasons: Record<QueueReason, string> = {
  session_limit: "Nhóm đã đủ số worker chạy cùng lúc", global_limit: "Ứng dụng đã đủ số worker chạy cùng lúc",
  terminal_limit: "Đã đủ số terminal tối đa", low_memory: "Máy còn ít RAM trống", low_disk: "Ổ đĩa còn ít dung lượng trống",
  high_cpu: "Máy đang bận CPU", // S-OPS-10
};
// T17-14: Record exhaustiveness makes a new Rust QueueReason a typecheck failure.
// S-TEAM-8; S-OPS-10 (high_cpu)
test.each(Object.entries(reasons) as [QueueReason, string][])("queued_tile_reason_line_for_every_reason: %s", async (reason, text) => {
  await teamApp({ view: mkView({ queued: [mkQueued({ queue_id: `q-${reason}`, reason })] }) });
  const group = tile(`queued:q-${reason}`);
  expect(within(group).getByText(text)).toHaveClass("team-queue-reason");
  expect(select(`queued:q-${reason}`)).toHaveAccessibleDescription(text);
  expect(Object.keys(viLocale).filter(key => key.startsWith("team.queue.")).sort()).toEqual(Object.keys(reasons).map(key => `team.queue.${key}`).sort());
});

// T17-15
// S-TEAM-3
test("queued_tile_cannot_be_picked", async () => {
  const { user, lead } = await teamApp({ workers: [{ state: "working" }], view: mkView({ queued: [mkQueued({ queue_id: "q1" })] }) });
  const queued = select("queued:q1");
  expect(queued).toHaveAttribute("aria-disabled", "true");
  expect(queued).not.toBeDisabled();
  expect(queued.querySelector(".team-chip-number")).toHaveTextContent("2");
  const unchanged = () => {
    expect(useUi.getState().currentSessionId).toBe(lead.id);
    expect(stage().querySelector(".team-header")).not.toBeNull();
    expect(screen.getByRole("textbox", { name: "Nhắn cho Claude Code…" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Về phiên chính" })).toBeNull();
  };
  await user.click(queued);
  unchanged();
  act(() => document.activeElement instanceof HTMLElement && document.activeElement.blur());
  fireEvent.keyDown(document.body, { key: "2" });
  unchanged();
  act(() => select("worker0").focus());
  await user.tab();
  expect(queued).toHaveFocus();
  await user.keyboard("{Enter}");
  unchanged();
  await user.keyboard(" ");
  unchanged();
});

describe("worker tile permission risk", () => {
  // T17-18
  // S-TEAM-4
  test("tile_allow_deny_inline_when_not_risky", async () => {
    const first = await teamApp({ workers: [{ state: "working" }, { state: "needs_permission", transcript: [permission("npm test")] }] });
    const allow = await within(tile("worker1")).findByRole("button", { name: /^Cho phép:/ });
    let finish!: () => void;
    const answer = vi.spyOn(first.api, "sessionPermission").mockImplementationOnce(() => new Promise<void>(done => { finish = done; }));
    fireEvent.click(allow);
    fireEvent.click(allow);
    expect(answer).toHaveBeenCalledExactlyOnceWith("worker1", "wreq-1", { type: "allow" });
    expect(useUi.getState().currentSessionId).toBe(first.lead.id);
    await act(async () => finish());
    first.unmount();
    const second = await teamApp({ workers: [{ state: "working" }, { state: "needs_permission", transcript: [permission("npm test")] }] });
    await second.user.click(await within(tile("worker1")).findByRole("button", { name: /^Từ chối:/ }));
    expect(calls(second.api, "sessionPermission").map(c => c.args)).toEqual([["worker1", "wreq-1", { type: "deny", reason: null }]]);
    expect(useUi.getState().currentSessionId).toBe(second.lead.id);
  });

  // T17-19: positive delayed peek control paired with unknown/rejected peek guards.
  // S-TEAM-4
  test.each(["pending", "reject"])("tile_without_peek_offers_no_allow: %s", async path => {
    let resolve!: (peek: SessionPeek) => void;
    let peek!: SessionPeek;
    const workers: Worker[] = [{ state: "working" }, { state: "needs_permission", transcript: [permission("npm test")] }];
    const control = await teamApp({ workers, peeks: api => {
      const read = api.sessionPeek.bind(api);
      vi.spyOn(api, "sessionPeek").mockImplementation(async id => {
        if (id !== "worker1") return read(id);
        peek = await read(id);
        return new Promise(done => { resolve = done; });
      });
    } });
    await waitFor(() => expect(resolve).toBeTypeOf("function"));
    expect(within(tile("worker1")).queryByRole("button", { name: /^Cho phép:/ })).toBeNull();
    await act(async () => resolve(peek));
    expect(await within(tile("worker1")).findByRole("button", { name: /^Cho phép:/ })).toBeInTheDocument();
    control.unmount();
    const unknown = await teamApp({ workers, peeks: api => {
      const read = api.sessionPeek.bind(api);
      vi.spyOn(api, "sessionPeek").mockImplementation(id => id !== "worker1" ? read(id)
        : path === "pending" ? new Promise(() => {}) : Promise.reject(new Error("peek unavailable")));
    } });
    expect(within(tile("worker1")).queryByRole("button", { name: /^Cho phép:/ })).toBeNull();
    expect(action("worker1", /^Mở để xác nhận:/)).toBeInTheDocument();
    await unknown.user.click(select("worker1"));
    expect(useUi.getState().currentSessionId).toBe("worker1");
    expect(calls(unknown.api, "sessionPermission")).toHaveLength(0);
  });
});

// T17-20
// S-TEAM-11
test("failed_card_actions_survive_double_click_and_errors", async () => {
  const { api, user } = await teamApp({ workers: failedWorkers() });
  let finish!: (session: Session) => void;
  const retry = vi.spyOn(api, "teamWorkerRetry").mockImplementationOnce(() => new Promise(done => { finish = done; }));
  await user.dblClick(action("worker0", /^Chạy lại:/));
  expect(retry).toHaveBeenCalledExactlyOnceWith("worker0", null);
  for (const name of [/^Đổi sang Codex:/, /^Bỏ qua:/]) expect(action("worker0", name)).toHaveAttribute("aria-disabled", "true");
  await act(async () => finish(useSessions.getState().byId.worker0!));
  api.failNext("teamWorkerRetry", "retry failed");
  await user.click(action("worker0", /^Đổi sang Codex:/));
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Đã xảy ra lỗi", detail: "retry failed" }));
  expect(tile("worker0").querySelector(".team-decision")).not.toBeNull();
  for (const name of [/^Chạy lại:/, /^Đổi sang Codex:/, /^Bỏ qua:/]) {
    expect(action("worker0", name)).not.toHaveAttribute("aria-disabled", "true");
    expect(action("worker0", name)).not.toBeDisabled();
  }
});

// T17-21
// S-TEAM-11
test("failed_controls_stay_when_the_worker_is_selected", async () => {
  const { api, user } = await teamApp({ workers: failedWorkers() });
  await user.click(select("worker0"));
  for (const name of [/^Chạy lại/, /^Đổi sang Codex/, /^Bỏ qua/]) {
    expect(within(stage()).getAllByRole("button", { name })).toHaveLength(1);
    expect(within(strip()).queryByRole("button", { name })).toBeNull();
  }
  const decision = stage().querySelector(".team-decision")!;
  expect(decision.compareDocumentPosition(stage().querySelector(".chat")!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  await user.click(within(stage()).getByRole("button", { name: /^Chạy lại/ }));
  expect(calls(api, "teamWorkerRetry").map(c => c.args)).toEqual([["worker0", null]]);
});

// T17-22
test("tiles_have_no_nested_controls_and_every_action_is_named", async () => {
  await teamApp({ workers: [
    { state: "error", transcript: [error()] }, { state: "needs_permission", transcript: [permission("git push origin team/w1")] },
    { state: "needs_permission", transcript: [permission("npm test")] },
    { state: "sleeping", transcript: [notice("notice.team_app_closed")] },
  ], view: mkView({ queued: [mkQueued()] }) });
  await within(tile("worker2")).findByRole("button", { name: /^Cho phép:/ });
  expect(strip().querySelectorAll("button button, [role=button] button, a button")).toHaveLength(0);
  expect(tiles()).toHaveLength(5);
  for (const button of within(strip()).getAllByRole("button")) expect(button).toHaveAccessibleName();
  const actions = [...strip().querySelectorAll<HTMLButtonElement>(".team-tile-actions button")];
  expect(actions.length).toBeGreaterThan(0);
  const names = actions.map(button => button.getAttribute("aria-label") ?? button.textContent);
  expect(new Set(names).size).toBe(names.length);
  expect(action("worker0", /^Chạy lại:/)).toHaveAccessibleName("Chạy lại: Worker 1");
  const ids = [...strip().querySelectorAll("[id]")].map(el => el.id);
  expect(new Set(ids).size).toBe(ids.length);
  for (const el of strip().querySelectorAll("[aria-describedby]")) {
    for (const id of el.getAttribute("aria-describedby")!.split(/\s+/)) expect(document.getElementById(id)).not.toBeNull();
  }
  for (const button of tiles()) {
    const group = button.closest('div[role="group"]')!;
    expect(group).not.toBeNull();
    expect(group.querySelectorAll("button[data-member-key]")).toHaveLength(1);
    const actions = group.querySelector(".team-tile-actions");
    if (actions) expect(actions.parentElement).toBe(button.parentElement);
  }
});

// T17-23: paired positive control makes the U7 guard meaningful before T17.
// S-TEAM-13
test("no_team_traffic_without_a_team", async () => {
  const plain = await teamApp({ workers: [], lead: { team: null }, view: null });
  expect(calls(plain.api, "teamView")).toHaveLength(0);
  expect(calls(plain.api, "teamRequests")).toHaveLength(0);
  expect(document.querySelector(".team-header")).toBeNull();
  expect(strip()).toBeNull();
  plain.unmount();
  const lead = await teamApp({ workers: [], view: null });
  await waitFor(() => expect(lead.readView).toHaveBeenCalledExactlyOnceWith(lead.lead.id));
  await waitFor(() => expect(calls(lead.api, "teamRequests")).toHaveLength(1));
});

// T17-24: existing T07 visual guard, deliberately green before T17.
// S-TEAM-9
test("done_worker_tile_is_dimmed", async () => {
  await teamApp({ workers: [{ state: "done" }] });
  const button = select("worker0");
  expect(button.closest("[data-status]")).toHaveAttribute("data-status", "done");
  expect(button.closest(".team-tile")!.querySelectorAll(".team-tile-actions button")).toHaveLength(0);
  expect(within(strip()).queryByRole("button", { name: /^Chạy tiếp:/ })).toBeNull();
  const opacity = Number(rule(css, '.team-tile[data-status="done"]').match(/opacity:\s*([.\d]+)/)?.[1]);
  expect(opacity).toBeGreaterThanOrEqual(0.4);
  expect(opacity).toBeLessThanOrEqual(0.7);
  expect(Number(rule(css, '.team-tile[data-status="done"]:hover').match(/opacity:\s*([.\d]+)/)?.[1])).toBeGreaterThan(opacity);
});

// T17-25: glob defers the absent T17 store so every test can still be collected on main.
test("team_view_is_read_on_open_and_follows_events", async () => {
  const { api, user, lead, readView, setView, unmount } = await teamApp();
  await waitFor(() => expect(readView).toHaveBeenCalledExactlyOnceWith(lead.id));
  await waitFor(() => expect(calls(api, "teamRequests")).toHaveLength(1));
  vi.useFakeTimers();
  await act(() => vi.advanceTimersByTimeAsync(60_000));
  expect(readView).toHaveBeenCalledTimes(1);
  expect(calls(api, "teamRequests")).toHaveLength(1);
  setView(mkView({ running: 3 }));
  expect(within(stage()).getByText("3/4 worker")).toBeInTheDocument();
  act(() => api.emit("team-changed", mkView({ lead_id: "other-lead", running: 9 })));
  expect(within(stage()).getByText("3/4 worker")).toBeInTheDocument();
  vi.useRealTimers();
  await user.click(select("worker0"));
  expect(readView).toHaveBeenCalledTimes(1);
  const stores = import.meta.glob<typeof import("../../state/team")>("../../state/team.ts");
  const loadTeam = stores["../../state/team.ts"];
  expect(loadTeam).toBeTypeOf("function");
  const { useTeam } = await loadTeam!();
  expect(useTeam.getState().byLead[lead.id]).toMatchObject({ running: 3 });
  act(() => api.emit("session-removed", { id: lead.id }));
  expect(useTeam.getState().byLead[lead.id]).toBeUndefined();
  unmount();
  act(() => useTeam.getState().set(mkView({ lead_id: "reset-me" })));
  renderWithApi(<div />);
  expect(useTeam.getState().byLead).toEqual({});
  act(() => {
    useTeam.getState().set(mkView({ lead_id: "reset-again" }));
    for (const reset of resetters) reset();
  });
  expect(useTeam.getState().byLead).toEqual({});
});

// T17-26: CSS-only layout evidence; screenshots are owned by the lead (no browser in this job).
// S-TEAM-3
test("compact_window_hides_tile_actions_and_header_wraps", async () => {
  shortWindow();
  await teamApp({ workers: failedWorkers() });
  expect(strip()).toHaveClass("team-strip-chips");
  expect(tile("worker0").querySelector(".team-tile-actions")).not.toBeNull();
  expect(rule(css, ".team-strip-chips .team-tile-actions")).toMatch(/display:\s*none/);
  const media = css.slice(css.indexOf("@media (max-height: 799px)"));
  expect(rule(media, ".team-tile-actions")).toMatch(/display:\s*none/);
  expect(rule(css, ".team-header-content")).toMatch(/flex-wrap:\s*wrap/);
  expect(rule(css, ".team-paused")).toMatch(/flex:\s*none/);
  expect(rule(css, ".team-stop")).toMatch(/margin-inline-start:\s*auto/);
  const limit = rule(css, ".team-limit");
  for (const declaration of [/overflow-x:\s*clip/, /min-width:\s*0/, /text-overflow:\s*ellipsis/, /white-space:\s*nowrap/]) expect(limit).toMatch(declaration);
  expect(rule(css, ".team-stop")).toMatch(/flex:\s*none/);
});

// T17-27
test.each(["skip", "resume", "retry", "deny", "stop"])("focus_returns_after_actions: %s", async path => {
  const worker: Worker = path === "resume" ? { state: "sleeping", transcript: [notice("notice.team_app_closed")] }
    : path === "deny" ? { state: "needs_permission", transcript: [permission("npm test")] }
    : { state: "error", transcript: [error()] };
  const { user } = await teamApp({ workers: [worker], view: mkView({ running: 1 }) });
  let target: HTMLElement;
  if (path === "stop") {
    target = stop();
    await user.click(target);
    await user.click(target);
  } else {
    const name = path === "skip" ? /^Bỏ qua:/ : path === "resume" ? /^Chạy tiếp:/ : path === "deny" ? /^Từ chối:/ : /^Chạy lại:/;
    await user.click(await within(tile("worker0")).findByRole("button", { name }));
    target = select("worker0");
  }
  await waitFor(() => expect(target).toHaveFocus());
  expect(document.activeElement).not.toBe(document.body);
});

// T17-29: the focus goes back to the tile only when it is still where the press left it; it is never taken from the composer.
test("focus_is_not_stolen_from_the_composer_when_a_tile_action_finishes", async () => {
  const { api, user } = await teamApp({ workers: failedWorkers() });
  let finish!: (session: Session) => void;
  vi.spyOn(api, "teamWorkerRetry").mockImplementationOnce(() => new Promise(done => { finish = done; }));
  await user.click(action("worker0", /^Chạy lại:/));
  const box = screen.getByRole("textbox", { name: "Nhắn cho Claude Code…" });
  act(() => box.focus());
  await act(async () => finish(useSessions.getState().byId.worker0!));
  expect(box).toHaveFocus();
});

// T17-30: the same for the decision card above a selected worker's chat; there the focus goes home to the message box.
test.each(["stays", "moved"])("stage_card_refocuses_only_while_the_focus_is_on_the_card: %s", async path => {
  const { api, user } = await teamApp({ workers: failedWorkers() });
  await user.click(select("worker0"));
  let finish!: (session: Session) => void;
  vi.spyOn(api, "teamWorkerRetry").mockImplementationOnce(() => new Promise(done => { finish = done; }));
  await user.click(within(stage()).getByRole("button", { name: /^Chạy lại/ }));
  const back = screen.getByRole("button", { name: "Về phiên chính" });
  if (path === "moved") act(() => back.focus());
  await act(async () => finish(useSessions.getState().byId.worker0!));
  if (path === "moved") expect(back).toHaveFocus();
  else expect(screen.getByRole("textbox", { name: "Nhắn riêng cho Worker 1…" })).toHaveFocus();
});

// T17-31: CSS-only evidence; a decision button never loses its label (it took "Chạy …", "Bỏ q…" in a 220 px tile).
test("tile_action_row_wraps_and_its_buttons_never_shrink_or_ellipsize", () => {
  expect(rule(css, ".team-tile-actions")).toMatch(/flex-wrap:\s*wrap/);
  const button = rule(css, ".team-tile-actions .btn");
  expect(button).toMatch(/flex:\s*none/);
  expect(button).toMatch(/white-space:\s*nowrap/);
  expect(css.split("\n").filter(line => line.includes(".team-tile-actions") && /text-overflow|overflow-x:\s*clip/.test(line))).toEqual([]);
});

// T17-28, G31: English queued position copy uses the binding ruling.
test("english_labels", async () => {
  const { api, user, setView } = await teamApp({ workers: [
    { state: "error", transcript: [error()] }, { state: "sleeping", transcript: [notice("notice.team_app_closed")] },
    { state: "needs_permission", transcript: [permission("git push origin team/w1")] },
  ], view: mkView({ tokens_used: 400, token_budget: 1000, queued: [mkQueued({ queue_id: "q1", position: 2, reason: "session_limit" })] }) });
  act(() => setLanguage("en"));
  expect(within(stage()).getByText("2/4 workers")).toBeInTheDocument();
  expect(within(stage()).getByText("Budget: 400 / 1,000 tokens (40%)")).toBeInTheDocument();
  const button = screen.getByRole("button", { name: "Stop the whole team" });
  await user.click(button);
  expect(button).toHaveAccessibleName("Press again to stop");
  fireEvent(window, new Event("blur"));
  for (const name of [/^Retry:/, /^Switch to Codex:/, /^Skip:/]) expect(action("worker0", name)).toBeInTheDocument();
  expect(await within(tile("worker1")).findByText("Stopped because the app closed")).toBeInTheDocument();
  expect(action("worker1", /^Resume:/)).toBeInTheDocument();
  expect(action("worker2", /^Open to confirm:/)).toBeInTheDocument();
  expect(select("queued:q1")).toHaveAccessibleName(/Queued \(position 2\)/);
  expect(within(tile("queued:q1")).getByText("This team is at its worker limit")).toBeInTheDocument();
  await user.click(select("worker0"));
  expect(screen.getByRole("textbox", { name: "Message Worker 1 directly…" })).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Back to main session" }));
  vi.spyOn(api, "teamStopAll").mockResolvedValue(1);
  setView(mkView({ running: 1 }));
  await user.click(screen.getByRole("button", { name: "Stop the whole team" }));
  await user.click(screen.getByRole("button", { name: "Press again to stop" }));
  expect(useFlash.getState().text).toBe("Stopped 1 worker");
  expect(t("team.stoppedAll", { n: 2 })).toBe("Stopped 2 workers");
});
