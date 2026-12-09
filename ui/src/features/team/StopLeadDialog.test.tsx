import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import App from "../../app/App";
import type { Session } from "../../bindings/Session";
import type { SessionState } from "../../bindings/SessionState";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { defaultSeed } from "../../ipc/seed";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { mkQueued, mkView } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";

afterEach(() => { vi.restoreAllMocks(); vi.useRealTimers(); });

// TA: the full App exercises all real Sleep routes, stores, overlay priority and focus return.
/** A clone's worktree of its own, as the core makes them: sessions that share one are one sidebar card (M27-T06b). */
const own = (like: Session, id: string) => like.worktree && { ...like.worktree, id: `wt-${id}` };

async function teamApp({ workers = ["working", "needs_permission"] as SessionState[], busy = false, queued = false, kind = "lead" } = {}) {
  const seed = defaultSeed();
  const lead = seed.sessions.find(s => s.id === "s-wait")!;
  lead.team = kind === "lead" ? { role: "lead" } : kind === "worker" ? { role: "worker", lead_id: "missing" } : null;
  lead.unread = false; lead.state = busy ? "working" : "waiting_input";
  seed.transcripts[lead.id] = [];
  for (const [i, state] of workers.entries()) {
    const id = `worker${i}`;
    seed.sessions.push({ ...lead, id, worktree: own(lead, id), title: `Worker ${i}`, state, team: { role: "worker", lead_id: lead.id }, created_at: `2026-11-19T09:00:0${i}Z` });
    seed.transcripts[id] = [];
  }
  const api = new FakeApi(seed);
  if (queued) vi.spyOn(api, "teamView").mockResolvedValue(mkView({ running: 0, queued: [mkQueued()] }));
  const view = renderWithApi(<App />, api);
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  act(() => {
    useUi.setState({ openProjects: new Set(seed.projects.map(p => p.id)) });
    useUi.getState().openSession(lead.id);
  });
  await screen.findByTestId("chat-body");
  return { ...view, lead };
}
type TeamApp = Awaited<ReturnType<typeof teamApp>>;
const calls = (api: FakeApi, name: string) => api.calls.filter(c => c.name === name);
// M22-T01n: the session header is gone; its Sleep is in the title bar's commands menu.
const commands = () => within(screen.getByRole("banner")).getByRole("button", { name: "Thêm lệnh và thao tác" });
async function commandsSleep(view: TeamApp) {
  await view.user.click(commands());
  await view.user.click(screen.getByRole("menuitem", { name: "Cho ngủ" }));
}
const card = () => document.querySelector<HTMLButtonElement>('button[data-session-id="s-wait"]')!;
const bulkSleep = () => within(document.querySelector<HTMLElement>(".session-bulk-actions")!).getByRole("button", { name: "Cho ngủ" });
const select = (...ids: string[]) => { for (const id of ids) fireEvent.click(document.querySelector(`button[data-session-id="${id}"]`)!, { ctrlKey: true }); };
async function openStop(view: TeamApp, route = "commands") {
  if (route === "commands") await commandsSleep(view);
  else if (route === "menu") {
    act(() => card().focus()); fireEvent.contextMenu(card());
    await view.user.click(screen.getByRole("menuitem", { name: "Cho ngủ" }));
  } else {
    fireEvent.click(card(), { ctrlKey: true });
    await view.user.click(within(document.querySelector<HTMLElement>(".session-bulk-actions")!).getByRole("button", { name: "Cho ngủ" }));
  }
  return screen.findByRole("dialog", { name: /Dừng luôn \d+ worker\?/ });
}
async function confirm(view: TeamApp) { await view.user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Dừng cả nhóm" })); }
function expectStopBeforeSleep(api: FakeApi, id = "s-wait") {
  const stop = api.calls.findIndex(c => c.name === "teamStopAll" && c.args[0] === id);
  const sleep = api.calls.findIndex(c => c.name === "sessionSleep" && c.args[0] === id);
  expect(stop).toBeGreaterThanOrEqual(0); expect(sleep).toBeGreaterThan(stop);
  expect(calls(api, "teamStopAll").map(c => c.args)).toEqual([[id]]);
  expect(calls(api, "sessionSleep").filter(c => c.args[0] === id)).toHaveLength(1);
}

// T18-02
// S-TEAM-9
test("stopping_lead_asks_to_stop_workers_default_yes", async () => {
  for (const route of ["commands", "menu"]) {
    const view = await teamApp({ workers: ["working", "needs_permission", "done"] });
    const dialog = await openStop(view, route);
    expect(dialog).toHaveAccessibleName("Dừng luôn 2 worker?");
    expect(dialog).toHaveAccessibleDescription("Các worker đang chạy sẽ dừng cùng phiên chính. Bạn cũng có thể chỉ dừng phiên chính.");
    expect(within(dialog).getByRole("button", { name: "Dừng cả nhóm" })).toHaveFocus();
    await view.user.keyboard("{Enter}");
    await waitFor(() => expectStopBeforeSleep(view.api));
    expect(screen.queryByRole("dialog")).toBeNull(); view.unmount();
  }
});

// T18-03: positive control prevents this guard passing before the feature exists.
test("no_dialog_when_no_running_workers", async () => {
  const positive = await teamApp({ workers: ["working"] });
  expect(await openStop(positive)).toHaveAccessibleName("Dừng luôn 1 worker?");
  await positive.user.keyboard("{Escape}"); positive.unmount();
  for (const options of [
    { workers: [] }, { workers: ["done", "sleeping", "error"] as SessionState[] },
    { workers: [], queued: true }, { workers: [], kind: "worker" }, { workers: [], kind: "plain" },
  ]) {
    const view = await teamApp(options); await commandsSleep(view);
    await waitFor(() => expect(calls(view.api, "sessionSleep").map(c => c.args)).toEqual([["s-wait"]]));
    expect(screen.queryByRole("dialog")).toBeNull(); expect(calls(view.api, "teamStopAll")).toEqual([]);
    view.unmount();
  }
});

// T18-17 / S-TEAM-9
test("stop_dialog_no_stops_the_lead_only", async () => {
  const view = await teamApp();
  const before = ["worker0", "worker1"].map(id => structuredClone(useSessions.getState().byId[id]));
  await openStop(view); await view.user.click(screen.getByRole("button", { name: "Chỉ dừng phiên chính" }));
  await waitFor(() => expect(calls(view.api, "sessionSleep").map(c => c.args)).toEqual([["s-wait"]]));
  expect(calls(view.api, "teamStopAll")).toEqual([]);
  expect(["worker0", "worker1"].map(id => useSessions.getState().byId[id])).toEqual(before);
  expect(screen.queryByRole("dialog")).toBeNull();
});

// T18-18 / S-TEAM-9
test.each(["commands", "menu"])("stop_dialog_escape_and_x_cancel_everything: %s", async route => {
  for (const action of ["escape", "x"]) {
    const view = await teamApp({ busy: true });
    const opener = route === "commands" ? commands() : card();
    const before = useSessions.getState().byId["s-wait"]!.state;
    await openStop(view, route);
    if (action === "escape") await view.user.keyboard("{Escape}");
    else await view.user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Đóng" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    for (const name of ["teamStopAll", "sessionSleep", "sessionStop"]) expect(calls(view.api, name)).toEqual([]);
    expect(useSessions.getState().byId["s-wait"]!.state).toBe(before);
    expect(useUi.getState().currentSessionId).toBe("s-wait"); expect(opener).toHaveFocus();
    view.unmount();
  }
});

// T18-19 / S-TEAM-9
test.each(["Enter", " "])("stop_dialog_default_is_yes_and_held_key_does_not_confirm: %s", async key => {
  const view = await teamApp();
  await view.user.click(commands()); act(() => screen.getByRole("menuitem", { name: "Cho ngủ" }).focus());
  await view.user.keyboard(key === "Enter" ? "{Enter}" : key);
  const dialog = screen.getByRole("dialog", { name: "Dừng luôn 2 worker?" });
  const yes = within(dialog).getByRole("button", { name: "Dừng cả nhóm" }); expect(yes).toHaveFocus();
  if (fireEvent.keyDown(yes, { key, repeat: true })) fireEvent.click(yes);
  expect(calls(view.api, "teamStopAll")).toEqual([]); expect(calls(view.api, "sessionSleep")).toEqual([]);
  fireEvent.keyUp(yes, { key });
  await view.user.tab(); expect(within(dialog).getByRole("button", { name: "Chỉ dừng phiên chính" })).toHaveFocus();
  await view.user.tab(); expect(within(dialog).getByRole("button", { name: "Đóng" })).toHaveFocus();
  await view.user.tab(); expect(yes).toHaveFocus();
  await view.user.tab({ shift: true }); expect(within(dialog).getByRole("button", { name: "Đóng" })).toHaveFocus();
  await view.user.tab(); expect(yes).toHaveFocus();
  await view.user.keyboard(key === "Enter" ? "{Enter}" : key);
  await waitFor(() => expectStopBeforeSleep(view.api));
});

// T18-20 / S-TEAM-9
test.each(["menu", "commands", "bulk"])("stop_dialog_routes: %s", async route => {
  const view = await teamApp();
  expect(await openStop(view, route)).toHaveAccessibleName("Dừng luôn 2 worker?");
  await confirm(view); await waitFor(() => expectStopBeforeSleep(view.api));
  view.unmount();
  if (route === "bulk") {
    const bulk = await teamApp();
    const second = { ...bulk.lead, id: "second-lead", worktree: own(bulk.lead, "second-lead"), title: "Second lead", team: { role: "lead" as const } };
    const worker = { ...bulk.lead, id: "second-worker", worktree: own(bulk.lead, "second-worker"), title: "Second worker", state: "working" as const, team: { role: "worker" as const, lead_id: second.id } };
    const plainSession = { ...bulk.lead, id: "plain-selected", worktree: own(bulk.lead, "plain-selected"), title: "Plain selected", team: null };
    bulk.api.sessions.push(second, worker, plainSession);
    act(() => {
      for (const session of [second, worker, plainSession]) bulk.api.emit("session-changed", session);
    });
    for (const id of ["s-wait", second.id, plainSession.id]) fireEvent.click(document.querySelector(`button[data-session-id="${id}"]`)!, { ctrlKey: true });
    await bulk.user.click(within(document.querySelector<HTMLElement>(".session-bulk-actions")!).getByRole("button", { name: "Cho ngủ" }));
    expect(screen.getByRole("dialog", { name: "Dừng luôn 3 worker?" })).toBeInTheDocument();
    await confirm(bulk);
    await waitFor(() => expect(calls(bulk.api, "sessionSleep").map(c => c.args[0])).toEqual(expect.arrayContaining(["s-wait", second.id, plainSession.id])));
    expect(calls(bulk.api, "teamStopAll").map(c => c.args[0]).sort()).toEqual(["s-wait", second.id].sort());
    for (const id of ["s-wait", second.id]) {
      const stopped = bulk.api.calls.findIndex(c => c.name === "teamStopAll" && c.args[0] === id);
      const slept = bulk.api.calls.findIndex(c => c.name === "sessionSleep" && c.args[0] === id);
      expect(slept).toBeGreaterThan(stopped);
    }
    bulk.unmount();
    // Bulk with a plain busy session retains the existing confirmation contract.
    const plain = await teamApp({ workers: [], kind: "plain", busy: true });
    fireEvent.click(card(), { ctrlKey: true });
    await plain.user.click(within(document.querySelector<HTMLElement>(".session-bulk-actions")!).getByRole("button", { name: "Cho ngủ" }));
    expect(screen.getByRole("dialog", { name: "Dừng agent đang chạy?" })).toBeInTheDocument();
    expect(calls(plain.api, "teamStopAll")).toEqual([]);
  }
});

// T18-21 / S-TEAM-9
test("busy_lead_with_workers_gets_one_dialog_not_two", async () => {
  const view = await teamApp({ busy: true }); await openStop(view);
  expect(screen.getAllByRole("dialog")).toHaveLength(1);
  expect(screen.queryByRole("dialog", { name: "Dừng agent đang chạy?" })).toBeNull();
  await confirm(view); await waitFor(() => expectStopBeforeSleep(view.api)); view.unmount();
  const alone = await teamApp({ busy: true, workers: [] }); await commandsSleep(alone);
  expect(screen.getByRole("dialog", { name: "Dừng agent đang chạy?" })).toBeInTheDocument();
  expect(calls(alone.api, "teamStopAll")).toEqual([]);
});

// T18-22 / S-TEAM-9: count comes from live sessions, without relying on async view.running.
test("stop_dialog_counts_running_workers_only", async () => {
  const view = await teamApp({ workers: ["working", "needs_permission", "waiting_input", "sleeping", "done", "error"] });
  const dialog = await openStop(view); expect(dialog).toHaveAccessibleName("Dừng luôn 3 worker?");
  act(() => view.api.emit("team-changed", mkView({ running: 99, queued: [mkQueued()] })));
  expect(dialog).toHaveAccessibleName("Dừng luôn 3 worker?");
  act(() => setLanguage("en")); expect(dialog).toHaveAccessibleName("Stop 3 workers too?");
  for (const id of ["worker0", "worker1"]) act(() => view.api.emit("session-changed", { ...useSessions.getState().byId[id]!, state: "done" }));
  expect(dialog).toHaveAccessibleName("Stop 1 worker too?");
  act(() => view.api.emit("session-changed", { ...useSessions.getState().byId["worker2"]!, state: "done" }));
  expect(dialog).toHaveAccessibleName("Stop 0 workers too?");
  await view.user.click(within(dialog).getByRole("button", { name: "Stop the whole team" }));
  await waitFor(() => expectStopBeforeSleep(view.api));
});

// T18-23 GUARD: ending a turn leaves the team alive; it is not a Sleep path.
test.each(["escape", "button"])("composer_stop_never_asks: %s", async action => {
  const view = await teamApp({ busy: true });
  const composer = document.querySelector<HTMLElement>(".team-stage .composer")!;
  if (action === "escape") {
    const box = within(composer).getByRole("textbox"); act(() => box.focus()); fireEvent.keyDown(box, { key: "Escape" });
  } else await view.user.click(within(composer).getByRole("button", { name: /Dừng/ }));
  expect(calls(view.api, "sessionStop").map(c => c.args)).toEqual([["s-wait"]]);
  expect(calls(view.api, "sessionSleep")).toEqual([]); expect(calls(view.api, "teamStopAll")).toEqual([]);
  expect(screen.queryByRole("dialog")).toBeNull();
});

// T18-24 / S-TEAM-9
test("stop_dialog_failure_keeps_lead_running", async () => {
  const view = await teamApp({ busy: true }); await openStop(view);
  const before = useSessions.getState().byId["s-wait"]!.state;
  view.api.failNext("teamStopAll", "boom"); await confirm(view);
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Đã xảy ra lỗi", detail: "boom" }));
  expect(calls(view.api, "sessionSleep")).toEqual([]);
  expect(useSessions.getState().byId["s-wait"]!.state).toBe(before);
  expect(screen.queryByRole("dialog")).toBeNull();
});

// T18-25
test("stop_dialog_a11y_and_english", async () => {
  const nativeConfirm = vi.spyOn(window, "confirm");
  const view = await teamApp(); const dialog = await openStop(view);
  expect(dialog).toHaveAttribute("aria-modal", "true");
  const title = document.getElementById(dialog.getAttribute("aria-labelledby")!)!;
  expect(title).toHaveTextContent("Dừng luôn 2 worker?");
  const description = document.getElementById(dialog.getAttribute("aria-describedby")!)!;
  expect(description).toHaveTextContent("Các worker đang chạy sẽ dừng cùng phiên chính. Bạn cũng có thể chỉ dừng phiên chính.");
  expect(dialog).toHaveAccessibleDescription(description.textContent!);
  for (const name of ["Dừng cả nhóm", "Chỉ dừng phiên chính", "Đóng"]) expect(within(dialog).getByRole("button", { name })).toBeInTheDocument();
  const ids = [...document.querySelectorAll("[id]")].map(el => el.id); expect(new Set(ids).size).toBe(ids.length);
  act(() => setLanguage("en")); expect(dialog).toHaveAccessibleName("Stop 2 workers too?");
  expect(dialog).toHaveAccessibleDescription("Running workers stop with the main session. You can also stop only the main session.");
  for (const name of ["Stop the whole team", "Stop only the main session", "Close"]) expect(within(dialog).getByRole("button", { name })).toBeInTheDocument();
  expect(nativeConfirm).not.toHaveBeenCalled();
});

// Review round 1 / S-SE-10 + S-TEAM-9: a lead's one question about its workers does not stand in for the confirmation of the other busy sessions of a bulk Sleep.
test("bulk_mixed_busy_session_still_confirms", async () => {
  const view = await teamApp({ busy: true });
  const plain = { ...view.lead, id: "plain-busy", worktree: own(view.lead, "plain-busy"), title: "Plain busy", state: "working" as const, team: null };
  view.api.sessions.push(plain); act(() => view.api.emit("session-changed", plain));
  select("s-wait", plain.id);
  const nothingCalled = () => { for (const name of ["teamStopAll", "sessionSleep", "sessionStop"]) expect(calls(view.api, name)).toEqual([]); };
  const busyConfirm = () => screen.findByRole("dialog", { name: "Dừng agent đang chạy?" });
  // cancel at the first step: the question about the workers never opens, nothing is called
  await view.user.click(bulkSleep());
  const first = await busyConfirm();
  expect(screen.getAllByRole("dialog")).toHaveLength(1);
  await view.user.click(within(first).getByRole("button", { name: "Huỷ" }));
  expect(screen.queryByRole("dialog")).toBeNull(); nothingCalled();
  // confirm the first, cancel the second: still nothing is called, not even for the plain session
  await view.user.click(bulkSleep());
  await view.user.click(within(await busyConfirm()).getByRole("button", { name: "Dừng và cho ngủ" }));
  expect(await screen.findByRole("dialog", { name: "Dừng luôn 2 worker?" })).toBeInTheDocument();
  expect(screen.getAllByRole("dialog")).toHaveLength(1); nothingCalled();
  await view.user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull(); nothingCalled();
  // confirm both: the lead's workers stop first, then every selected session sleeps
  await view.user.click(bulkSleep());
  await view.user.click(within(await busyConfirm()).getByRole("button", { name: "Dừng và cho ngủ" }));
  await view.user.click(await within(await screen.findByRole("dialog")).findByRole("button", { name: "Dừng cả nhóm" }));
  await waitFor(() => expect(calls(view.api, "sessionSleep").map(c => c.args[0]).sort()).toEqual(["plain-busy", "s-wait"]));
  expect(calls(view.api, "teamStopAll").map(c => c.args)).toEqual([["s-wait"]]);
  view.unmount();
  // a batch of only such a lead (busy or not) keeps its one dialog
  const lone = await teamApp({ busy: true });
  select("s-wait"); await lone.user.click(bulkSleep());
  expect(await screen.findByRole("dialog", { name: "Dừng luôn 2 worker?" })).toBeInTheDocument();
  expect(screen.getAllByRole("dialog")).toHaveLength(1);
});

// Review round 1 / S-TEAM-9: a worker selected with its lead is stopped by the lead's stop, not slept a second time.
test("bulk_worker_of_a_stopped_lead_is_not_slept_twice", async () => {
  const view = await teamApp({ workers: ["waiting_input", "working"] });
  select("s-wait", "worker0"); await view.user.click(bulkSleep());
  expect(await screen.findByRole("dialog", { name: "Dừng luôn 2 worker?" })).toBeInTheDocument();
  await confirm(view);
  await waitFor(() => expectStopBeforeSleep(view.api));
  expect(calls(view.api, "sessionSleep").map(c => c.args)).toEqual([["s-wait"]]);
  expect(["s-wait", "worker0", "worker1"].map(id => useSessions.getState().byId[id]!.state)).toEqual(["sleeping", "sleeping", "sleeping"]);
});

// Review round 1 / S-TEAM-9: the question goes with the Sleep it belongs to; once the lead can no longer sleep, it is gone.
test.each(["commands", "menu"])("stop_dialog_closes_when_the_lead_stops_running: %s", async route => {
  const view = await teamApp(); await openStop(view, route);
  act(() => view.api.emit("session-changed", { ...useSessions.getState().byId["s-wait"]!, state: "sleeping" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  for (const name of ["teamStopAll", "sessionSleep"]) expect(calls(view.api, name)).toEqual([]);
});
