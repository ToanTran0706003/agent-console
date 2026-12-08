import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import App from "../../app/App";
import type { Session } from "../../bindings/Session";
import type { TeamView } from "../../bindings/TeamView";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { defaultSeed } from "../../ipc/seed";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { mkSpawn, mkView } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import css from "./team.css?raw";

beforeEach(() => setLanguage("vi"));
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

const item = (event: TranscriptItem["event"], seq = 1): TranscriptItem => ({ seq, at: "2026-11-19T10:00:00Z", event });
const permission = (command: string) => item({ type: "permission_requested", request_id: "wreq-1", tool: "Bash",
  input: { command }, reason: null, deadline: new Date(Date.now() + 600_000).toISOString() });
type Worker = Partial<Session> & { state: Session["state"]; transcript?: TranscriptItem[] };

/** A lead with two workers by default: one running, one asking to run `npm test`. */
async function lead({ workers = [
  { state: "working", transcript: [item({ type: "assistant_text", id: "a1", text: "Đang đọc mã\nĐang chạy test" })] },
  { state: "needs_permission", transcript: [permission("npm test")] },
] as Worker[], view = mkView(), onWorker }: { workers?: Worker[]; view?: TeamView; onWorker?: string } = {}) {
  const seed = defaultSeed();
  const lead = seed.sessions.find(s => s.id === "s-wait")!;
  Object.assign(lead, { team: { role: "lead" }, unread: false });
  seed.transcripts[lead.id] = [];
  workers.forEach(({ transcript = [], ...worker }, i) => {
    const id = worker.id ?? `worker${i}`;
    seed.sessions.push({ ...lead, id, title: `Việc ${i}`, team: { role: "worker", lead_id: lead.id },
      created_at: new Date(Date.UTC(2026, 10, 19, 9, 0, i)).toISOString(), ...worker });
    seed.transcripts[id] = transcript;
  });
  const api = new FakeApi(seed);
  vi.spyOn(api, "teamView").mockResolvedValue(view);
  const rendered = renderWithApi(<App />, api);
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  act(() => useUi.getState().openSession(onWorker ?? lead.id));
  await screen.findByTestId("chat-body");
  return { ...rendered, lead };
}

const pill = () => document.querySelector<HTMLButtonElement>(".worker-dock-pill")!;
const panel = () => document.querySelector<HTMLElement>(".worker-dock-panel");
const rows = () => [...(panel()?.querySelectorAll<HTMLElement>("li") ?? [])];
const row = (key: string) => panel()!.querySelector<HTMLElement>(`[data-member-key="${key}"]`)!.closest("li")!;
const rule = (sheet: string, selector: string) => [...sheet.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)]
  .filter(match => match[1]!.split(",").some(s => s.trim() === selector)).map(match => match[2]).join("\n");

// S-TEAM-3; S-TEAM-14
test("pill_says_how_many_workers_and_how_many_need_you", async () => {
  await lead();
  expect(pill()).toHaveTextContent("2 worker · 1 cần bạn");
  expect(pill()).toHaveAccessibleName("Danh sách worker: 2 worker · 1 cần bạn");
  expect(pill()).toHaveAttribute("aria-expanded", "false");
  expect(panel()).toBeNull();
  // it floats at the end of the transcript, above the message box
  const box = document.querySelector(".chat-body .composer")!;
  expect(pill().compareDocumentPosition(box) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(document.querySelector(".chat-body [data-testid=transcript]")!.compareDocumentPosition(pill()) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  act(() => setLanguage("en"));
  expect(pill()).toHaveTextContent("2 workers · 1 awaiting you");
});

// S-TEAM-4: a spawn request waiting for an answer needs you as much as a worker's request does.
test("pill_counts_a_waiting_spawn_request", async () => {
  await lead({ workers: [{ state: "working" }], view: mkView({ spawn_requests: [mkSpawn()] }) });
  await waitFor(() => expect(pill()).toHaveTextContent("1 worker · 1 cần bạn"));
  expect(pill().querySelector(".state-glyph")).toHaveAttribute("data-visual", "attention");
});

// S-TEAM-3
test("pill_of_a_team_without_workers_says_zero_and_lists_nothing", async () => {
  await lead({ workers: [], view: mkView({ running: 0 }) });
  expect(pill()).toHaveTextContent("0 worker");
  fireEvent.click(pill());
  expect(within(panel()!).getByText("Chưa có worker. Phiên chính sẽ tạo worker và sub-agent khi chia việc.")).toBeInTheDocument();
});

// S-TEAM-3
test("the_strip_of_tiles_and_its_keys_are_gone", async () => {
  const { lead: session } = await lead();
  expect(document.querySelector(".team-strip, .team-tile, .team-chip-number")).toBeNull();
  // no band above the lead's chat either: its budget, limits and stop-all live in the list's footer
  expect(document.querySelector(".team-stage > .team-header")).toBeNull();
  for (const key of ["1", "2", "9"]) {
    fireEvent.keyDown(document.body, { key });
    expect(useUi.getState().currentSessionId).toBe(session.id);
  }
  expect(css).not.toMatch(/team-strip|team-tile|team-chip|max-height:\s*799px/);
});

// S-TEAM-3
test("list_has_one_row_per_worker_with_state_title_last_line_and_actions", async () => {
  const { user } = await lead();
  await user.click(pill());
  expect(pill()).toHaveAttribute("aria-expanded", "true");
  expect(pill()).toHaveAttribute("aria-controls", panel()!.id);
  expect(panel()).toHaveAccessibleName("Thành viên nhóm");
  expect(rows()).toHaveLength(2);
  // the worker that needs you comes first
  const asking = row("worker1");
  expect(rows()[0]).toBe(asking);
  expect(within(asking).getByText("Worker 2")).toBeInTheDocument();
  expect(within(asking).getByText("Việc 1")).toBeInTheDocument();
  expect(within(asking).getByText("Cần bạn")).toBeInTheDocument();
  expect(await within(asking).findByText("Bash npm test")).toBeInTheDocument();
  expect(within(asking).getByRole("button", { name: "Cho phép: Worker 2" })).toBeInTheDocument();
  expect(within(asking).getByRole("button", { name: "Từ chối: Worker 2" })).toBeInTheDocument();
  const running = row("worker0");
  expect(within(running).getByText("Đang chạy")).toBeInTheDocument();
  expect(await within(running).findByText("Đang chạy test")).toBeInTheDocument();
  expect(within(running).queryByText("Đang đọc mã")).toBeNull();
  expect(running.querySelector("time")?.textContent).toMatch(/^\d{2}:\d{2}$/);
  expect(running.querySelector(".state-glyph")).toHaveAttribute("data-visual", "work");
  expect(asking.querySelector(".state-glyph")).toHaveAttribute("data-visual", "attention");
});

// S-TEAM-3
test("a_row_opens_its_worker_and_back_or_esc_returns_to_the_lead", async () => {
  const { user, lead: session } = await lead();
  await user.click(pill());
  await user.click(within(row("worker0")).getByRole("button", { name: /^Worker 1 Việc 0/ }));
  expect(useUi.getState().currentSessionId).toBe("worker0");
  expect(panel()).toBeNull();
  expect(pill()).toHaveFocus();
  // the pill is there in a worker's chat too, and its row says which worker is open
  fireEvent.click(pill());
  expect(within(row("worker0")).getByRole("button", { name: /^Worker 1/ })).toHaveAttribute("aria-current", "true");
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(panel()).toBeNull();
  expect(useUi.getState().currentSessionId).toBe("worker0");
  await user.click(screen.getByRole("button", { name: "Về phiên chính" }));
  expect(useUi.getState().currentSessionId).toBe(session.id);
  act(() => useUi.getState().openSession("worker0"));
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(useUi.getState().currentSessionId).toBe(session.id);
});

// S-TEAM-4; S-TEAM-12
test("a_low_risk_request_is_answered_from_the_list_and_a_risky_one_never_is", async () => {
  const low = await lead();
  fireEvent.click(pill());
  await low.user.click(await within(row("worker1")).findByRole("button", { name: "Cho phép: Worker 2" }));
  expect(low.api.calls.filter(c => c.name === "sessionPermission").map(c => c.args)).toEqual([["worker1", "wreq-1", { type: "allow" }]]);
  low.unmount();

  const risky = await lead({ workers: [{ state: "working" }, { state: "needs_permission", transcript: [permission("git push origin team/w1")] }] });
  fireEvent.click(pill());
  await within(row("worker1")).findByText(/git push/);
  expect(within(panel()!).queryByRole("button", { name: /^Cho phép/ })).toBeNull();
  await risky.user.click(within(row("worker1")).getByRole("button", { name: "Mở để xác nhận: Worker 2" }));
  expect(useUi.getState().currentSessionId).toBe("worker1");
  expect(risky.api.calls.filter(c => c.name === "sessionPermission")).toHaveLength(0);
});

// S-TEAM-9
test("the_list_footer_holds_the_budget_the_limits_and_stop_all", async () => {
  const { api } = await lead({ view: mkView({ tokens_used: 400, token_budget: 1000 }) });
  fireEvent.click(pill());
  const footer = within(panel()!);
  expect(footer.getByText("2/4 worker")).toBeInTheDocument();
  expect(footer.getByText("Ngân sách: 400 / 1.000 token (40 %)")).toBeInTheDocument();
  expect(footer.getByRole("group", { name: "Giới hạn cả nhóm (trưởng nhóm và các worker)" })).toBeInTheDocument();
  const stop = footer.getByRole("button", { name: "Dừng cả nhóm" });
  fireEvent.click(stop);
  expect(api.calls.filter(c => c.name === "teamStopAll")).toHaveLength(0);
  expect(stop).toHaveAccessibleName("Bấm lần nữa để dừng");
  fireEvent.click(stop);
  await waitFor(() => expect(api.calls.filter(c => c.name === "teamStopAll").map(c => c.args)).toEqual([["s-wait"]]));
});

test("keyboard_opens_the_list_moves_between_rows_and_esc_closes_it", async () => {
  const { user } = await lead();
  act(() => pill().focus());
  await user.keyboard("{Enter}");
  expect(panel()).not.toBeNull();
  expect(pill()).toHaveFocus();
  await user.keyboard("{ArrowDown}");
  const opens = () => rows().map(li => li.querySelector<HTMLElement>("[data-member-key]")!);
  expect(opens()[0]).toHaveFocus();
  await user.keyboard("{ArrowDown}");
  expect(opens()[1]).toHaveFocus();
  await user.keyboard("{ArrowDown}");
  expect(opens()[1]).toHaveFocus();
  await user.keyboard("{ArrowUp}");
  expect(opens()[0]).toHaveFocus();
  await user.keyboard("{End}");
  expect(opens()[1]).toHaveFocus();
  await user.keyboard("{Escape}");
  expect(panel()).toBeNull();
  expect(pill()).toHaveFocus();
  expect(useUi.getState().currentSessionId).toBe("s-wait");
  await user.keyboard(" ");
  expect(panel()).not.toBeNull();
  await user.keyboard(" ");
  expect(panel()).toBeNull();
});

test("hover_opens_the_list_and_leaving_closes_it_unless_it_was_pressed", async () => {
  await lead();
  vi.useFakeTimers();
  const dock = pill().parentElement!;
  fireEvent.pointerEnter(pill());
  expect(panel()).toBeNull();
  await act(() => vi.advanceTimersByTimeAsync(150));
  expect(panel()).not.toBeNull();
  fireEvent.pointerLeave(dock);
  await act(() => vi.advanceTimersByTimeAsync(239));
  expect(panel()).not.toBeNull();
  await act(() => vi.advanceTimersByTimeAsync(1));
  expect(panel()).toBeNull();
  fireEvent.click(pill());
  fireEvent.pointerLeave(dock);
  await act(() => vi.advanceTimersByTimeAsync(1000));
  expect(panel()).not.toBeNull();
  fireEvent.pointerDown(document.querySelector(".chat-body .composer textarea")!);
  expect(panel()).toBeNull();
});

test("the_list_shows_six_rows_of_52px_then_scrolls", () => {
  expect(rule(css, ".worker-row")).toMatch(/min-height:\s*52px/);
  const list = rule(css, ".worker-dock-list");
  expect(list).toMatch(/max-height:\s*min\(312px/);
  expect(list).toMatch(/overflow-y:\s*auto/);
});
