import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import App from "../../app/App";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { FakeApi } from "../../ipc/fake";
import { defaultSeed } from "../../ipc/seed";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";

afterEach(() => vi.restoreAllMocks());

async function ready({ team = true, workers = 2, tasks = true, onWorker = false } = {}) {
  const seed = defaultSeed();
  const lead = seed.sessions.find(s => s.id === "s-wait")!;
  lead.team = team ? { role: "lead" } : null;
  lead.unread = false;
  const items: TranscriptItem[] = [{ seq: 1, at: "2026-11-19T10:00:00Z", event: { type: "task_started", id: "sub", description: "Inspect all files", agent_type: "Explore", background: true } },
    ...Array.from({ length: 5 }, (_, i): TranscriptItem => ({ seq: i + 2, at: `2026-11-19T10:00:0${i + 1}Z`, event: { type: "task_step", task_id: "sub", id: `step${i}`, tool: "Read", text: `file${i}.ts`, ok: true } })),
    { seq: 7, at: "2026-11-19T10:00:06Z", event: { type: "task_finished", id: "sub", status: "completed", summary: "All inspected" } }];
  seed.transcripts[lead.id] = tasks ? items : [];
  for (let i = 0; i < workers; i++) {
    const id = `worker${i}`;
    seed.sessions.push({ ...lead, id, title: `Worker ${i}`, team: { role: "worker", lead_id: lead.id }, state: i === 1 ? "needs_permission" : "working", created_at: `2026-11-19T09:00:0${i}Z` });
    seed.transcripts[id] = [];
  }
  const api = new FakeApi(seed);
  const rendered = renderWithApi(<App />, api);
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  act(() => {
    useUi.getState().openSession(onWorker ? "worker0" : lead.id);
  });
  await screen.findByTestId("chat-body");
  return { ...rendered, lead, api };
}

const pill = () => document.querySelector<HTMLButtonElement>(".worker-dock-pill");

// S-TEAM-3: sub-agents are not workers: they stay in the lead's transcript and are not rows of the worker list.
test("subagents_stay_in_the_lead_transcript_not_in_the_worker_list", async () => {
  await ready();
  expect(await within(screen.getByRole("log")).findByText("Inspect all files")).toBeInTheDocument();
  fireEvent.click(pill()!);
  const list = document.querySelector<HTMLElement>(".worker-dock-panel")!;
  expect([...list.querySelectorAll("[data-member-key]")].map(el => el.getAttribute("data-member-key"))).toEqual(["worker1", "worker0"]);
  expect(within(list).queryByText(/Explore|Inspect all files/)).toBeNull();
});

// Nothing of the lead is on screen while a worker is open, so opening a worker does not read (and mark read) the lead.
test("opening_a_worker_does_not_open_its_lead", async () => {
  const { api, lead } = await ready({ onWorker: true });
  expect(pill()).toHaveTextContent("2 worker · 1 cần bạn");
  expect(api.calls.filter(c => c.name === "sessionOpen" && c.args[0] === lead.id)).toHaveLength(0);
  expect(api.calls.filter(c => c.name === "sessionTaskTranscript")).toHaveLength(0);
});

test("esc_closes_details_overlay_before_going_back", async () => {
  const original = window.matchMedia;
  vi.spyOn(window, "matchMedia").mockImplementation(query =>
    query === "(max-width: 1099px)" ? { ...original(query), matches: true } : original(query));
  const { api, lead } = await ready({ onWorker: true });
  const stop = vi.spyOn(api, "sessionStop");
  act(() => useUi.getState().setDetailsOpen(true));
  expect(document.getElementById("session-details")).toBeInTheDocument();
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(useUi.getState().detailsOpen).toBe(false);
  expect(document.getElementById("session-details")).not.toBeInTheDocument();
  expect(useUi.getState().currentSessionId).toBe("worker0");
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(useUi.getState().currentSessionId).toBe(lead.id);
  expect(stop).not.toHaveBeenCalled();
});

test("esc_clears_sidebar_selection_before_going_back", async () => {
  const { api, lead } = await ready({ onWorker: true });
  const stop = vi.spyOn(api, "sessionStop");
  act(() => {
    useUi.getState().toggleSelected("worker0");
    useUi.getState().toggleSelected("worker1");
  });
  expect(useUi.getState().selectedSessions.size).toBe(2);
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(useUi.getState().selectedSessions.size).toBe(0);
  expect(useUi.getState().currentSessionId).toBe("worker0");
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(useUi.getState().currentSessionId).toBe(lead.id);
  expect(stop).not.toHaveBeenCalled();
});

test("esc_goes_back_after_viewer_reopens_composer", async () => {
  const { api, lead } = await ready({ onWorker: true });
  const stop = vi.spyOn(api, "sessionStop");
  const original = document.querySelector(".team-stage .composer");
  act(() => useUi.getState().openViewer({ kind: "file", sessionId: "worker0", path: "README.md" }));
  expect(document.querySelector(".team-stage .composer")).toBeNull();
  act(() => useUi.getState().closeViewer());
  expect(document.querySelector(".team-stage .composer")).not.toBe(original);
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(useUi.getState().currentSessionId).toBe(lead.id);
  expect(stop).not.toHaveBeenCalled();
});

test("esc_inside_empty_running_worker_composer_still_stops", async () => {
  const { api } = await ready({ onWorker: true });
  const stop = vi.spyOn(api, "sessionStop");
  // T17-13: the selected worker has its own private composer label.
  const box = screen.getByRole("textbox", { name: "Nhắn riêng cho Worker 1…" });
  box.focus();
  fireEvent.keyDown(box, { key: "Escape" });
  expect(stop).toHaveBeenCalledWith("worker0");
  expect(useUi.getState().currentSessionId).toBe("worker0");
});

// S-TEAM-13
test("no_pill_without_team", async () => {
  const { api } = await ready({ team: false, workers: 0, tasks: false });
  expect(pill()).toBeNull();
  expect(document.querySelector(".meeting-view")).toBeNull();
  expect(document.querySelector(".main > .chat")).not.toBeNull();
  expect(api.calls.filter(c => c.name === "sessionPeek")).toEqual([]);
});

test("orphan_worker_keeps_plain_chat", async () => {
  await ready({ workers: 0, tasks: false });
  act(() => {
    const lead = useSessions.getState().byId["s-wait"]!;
    useSessions.getState().upsert({ ...lead, team: { role: "worker", lead_id: "missing" } });
  });
  expect(document.querySelector(".meeting-view")).toBeNull();
  expect(document.querySelector(".main > .chat")).not.toBeNull();
});
