import { expect, test, vi } from "vitest";
import { FakeApi } from "../ipc/fake";
import { mkSession } from "../test/factories";
import { useProjects } from "./projects";
import { useSessions } from "./sessions";
import { useTranscript } from "./transcript";
import { wireStores } from "./wire";
import { useUnsent } from "./unsent";
import { useQueue } from "./queue";

// S-RS-22
test("ui_ping_is_answered_at_once", () => {
  const api = new FakeApi();
  const off = wireStores(api);
  try {
    api.emit("ui-ping", 7);
    expect(api.calls.at(-1)).toEqual({ name: "uiPong", args: [7] });
    off();
    const calls = api.calls.length;
    api.emit("ui-ping", 8);
    expect(api.calls).toHaveLength(calls);
  } finally { off(); }
});

// S-RS-22
test("ui_pong_rejection_does_not_stop_following_pings", async () => {
  const api = new FakeApi();
  const pong = vi.spyOn(api, "uiPong").mockRejectedValueOnce(new Error("gone")).mockResolvedValue(undefined);
  const off = wireStores(api);
  try {
    api.emit("ui-ping", 1);
    await Promise.resolve();
    api.emit("ui-ping", 2);
    await Promise.resolve();
    expect(pong.mock.calls).toEqual([[1], [2]]);
  } finally { off(); }
});

// S-RS-13
test("user_message_does_not_settle_a_send_before_confirmation", () => {
  const api = new FakeApi();
  const store = useUnsent.getState();
  store.reset();
  const draft = { text: "  own message  ", attachments: [] };
  store.beginSend("s", draft, false, 10, "transcript");
  const off = wireStores(api);
  try {
    const row = (seq: number, text: string) => api.emit("transcript-appended", { session_id: "s", item: { seq, at: "t", event: { type: "user_message", text, attachments: [], steered: false } } });
    row(10, "own message");
    row(9, "own message");
    row(11, "another message");
    expect(useUnsent.getState().sendingBySession.s?.draft).toBe(draft);
    row(12, "own message");
    expect(useUnsent.getState().sendingBySession.s?.draft).toBe(draft);
  } finally { off(); }
});

// S-RS-13
test("queued_item_settles_a_queued_send", () => {
  const api = new FakeApi();
  useUnsent.getState().reset();
  useQueue.getState().reset();
  useUnsent.getState().beginSend("s", { text: "queued", attachments: [] }, false, null, "queue");
  const off = wireStores(api);
  try {
    const item = { id: "new", session_id: "s", position: 0, text: "queued", attachments: [] };
    api.emit("queue-changed", { session_id: "s", items: [item] });
    expect(useUnsent.getState().sendingBySession.s).toBeUndefined();
    expect(useQueue.getState().bySession.s).toEqual([item]);
  } finally { off(); }
});

// S-RS-13
test("another_queued_message_does_not_settle_it", () => {
  const api = new FakeApi();
  const store = useUnsent.getState();
  store.reset();
  useQueue.getState().reset();
  const old = { id: "old", session_id: "s", position: 0, text: "same", attachments: [] };
  useQueue.getState().set("s", [old]);
  const draft = { text: "same", attachments: [] };
  store.beginSend("s", draft, false, null, "queue");
  const off = wireStores(api);
  try {
    api.emit("queue-changed", { session_id: "s", items: [old, { ...old, id: "different", text: "another" }] });
    expect(useUnsent.getState().sendingBySession.s?.draft).toBe(draft);
    const otherFile = { ...old, id: "other-file", attachments: ["other.txt"] };
    api.emit("queue-changed", { session_id: "s", items: [old, otherFile] });
    expect(useUnsent.getState().sendingBySession.s?.draft).toBe(draft);
    api.emit("queue-changed", { session_id: "s", items: [old, otherFile, { ...old, id: "own-new" }] });
    expect(useUnsent.getState().sendingBySession.s).toBeUndefined();
  } finally { off(); }
});

test("wireStores sends projects-changed to the projects store and session events to the sessions store, until it is undone", () => {
  const api = new FakeApi();
  useProjects.getState().reset();
  useSessions.getState().reset();
  const off = wireStores(api);
  api.emit("projects-changed", api.seed.projects);
  expect(useProjects.getState().projects.map(p => p.id)).toEqual(["a", "b", "c"]);
  api.emit("session-changed", mkSession({ id: "x", project_id: "a" }));
  expect(useSessions.getState().byId.x).toBeDefined();
  api.emit("session-removed", { id: "x" });
  expect(useSessions.getState().byId.x).toBeUndefined();
  off();
  api.emit("session-changed", mkSession({ id: "y", project_id: "a" }));
  api.emit("projects-changed", []);
  expect(useSessions.getState().byId.y).toBeUndefined();
  expect(useProjects.getState().projects).toHaveLength(3);
});

test("a project that disappears takes its sessions out of the store (the core drops them without session-removed)", async () => {
  const api = new FakeApi();
  useProjects.getState().reset();
  useSessions.getState().reset();
  await useSessions.getState().load(api);
  const off = wireStores(api);
  expect(Object.values(useSessions.getState().byId).some(s => s.project_id === "b")).toBe(true);
  await api.projectRemove("b", (await api.projectRemovePreview("b")).token);
  expect(Object.values(useSessions.getState().byId).some(s => s.project_id === "b")).toBe(false);
  expect(Object.values(useSessions.getState().byId).some(s => s.project_id === "a")).toBe(true);
  off();
});

test("assistant-delta reaches the transcript store as a draft, until it is undone", async () => {
  const api = new FakeApi();
  useTranscript.getState().reset();
  useTranscript.getState().load("s-run", []);
  const off = wireStores(api);
  api.emit("assistant-delta", { session_id: "s-run", id: "msg_1", delta: "Hel" });
  api.emit("assistant-delta", { session_id: "s-run", id: "msg_1", delta: "lo" });
  await vi.waitFor(() => expect(useTranscript.getState().drafts["s-run"]).toEqual({ id: "msg_1", text: "Hello" }));
  off();
  api.emit("assistant-delta", { session_id: "s-run", id: "msg_1", delta: "!" });
  expect(useTranscript.getState().drafts["s-run"]?.text).toBe("Hello");
});

test("a final transcript item only flushes its own session and clears the draft before the frame", async () => {
  const api = new FakeApi();
  const store = useTranscript.getState();
  store.reset();
  store.load("a", []);
  store.load("b", []);
  const off = wireStores(api);
  try {
    api.emit("assistant-delta", { session_id: "a", id: "msg", delta: "A" });
    api.emit("assistant-delta", { session_id: "b", id: "msg", delta: "B" });
    api.emit("transcript-appended", { session_id: "a", item: { seq: 1, at: "t", event: { type: "assistant_text", id: "msg", text: "All" } } });
    expect(useTranscript.getState().drafts.a).toBeUndefined();
    await vi.waitFor(() => expect(useTranscript.getState().drafts.b?.text).toBe("B"));
    expect(useTranscript.getState().drafts.a).toBeUndefined();
  } finally {
    off();
  }
});

// S-GL-14
test("a_stalled_frame_uses_the_fallback_timer_once", () => {
  vi.useFakeTimers();
  const frame = vi.spyOn(window, "requestAnimationFrame").mockReturnValue(9);
  const cancel = vi.spyOn(window, "cancelAnimationFrame").mockImplementation(() => {});
  const api = new FakeApi();
  const store = useTranscript.getState;
  store().reset();
  store().load("a", []);
  const off = wireStores(api);
  try {
    api.emit("assistant-delta", { session_id: "a", id: "msg", delta: "saved" });
    expect(store().drafts.a).toBeUndefined();
    vi.advanceTimersByTime(50);
    expect(store().drafts.a?.text, "timer publishes when rAF stalls").toBe("saved");
    expect(cancel).toHaveBeenCalledWith(9);
    frame.mock.calls[0]![0](60);
    expect(store().drafts.a?.text).toBe("saved");
  } finally {
    off();
    frame.mockRestore();
    cancel.mockRestore();
    vi.useRealTimers();
  }
});

// S-CH-17
test("a_draft_survives_eviction_and_listener_teardown", async () => {
  const api = new FakeApi();
  const store = useTranscript.getState;
  store().reset();
  const id = "s-run";
  const off = wireStores(api);
  await store().fetch(api, id);
  api.emit("assistant-delta", { session_id: id, id: "msg", delta: "first " });
  for (const { id: other } of api.seed.sessions.filter(s => s.id !== id).slice(0, 4)) await store().fetch(api, other);
  expect(store().bySession[id]).toBeUndefined();
  api.emit("assistant-delta", { session_id: id, id: "msg", delta: "second" });
  off();
  await store().fetch(api, id);
  expect(store().drafts[id]?.text, "reopened draft includes all received chunks").toBe("first second");
});

// S-GL-14
test("interleaved_events_publish_only_at_the_frame_and_keep_delta_order", () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const store = useTranscript.getState;
  store().reset();
  store().load("a", []);
  store().delta("a", "A", "previous");
  const off = wireStores(api);
  const delta = (id: string, text: string) => api.emit("assistant-delta", { session_id: "a", id, delta: text });
  const append = (seq: number, event: import("../bindings/AgentEvent").AgentEvent) =>
    api.emit("transcript-appended", { session_id: "a", item: { seq, at: "t", event } });
  try {
    delta("A", "first");
    api.emit("session-changed", mkSession({ id: "a", project_id: "a" }));
    append(1, { type: "permission_requested", request_id: "p", tool: "Read", input: null, reason: null, deadline: "t" });
    delta("B", "second");
    append(2, { type: "question_asked", request_id: "q", questions: [], deadline: "t" });
    delta("A", "third");
    expect(store().drafts.a?.text, "interleaved events must not publish deltas").toBe("previous");
    vi.advanceTimersToNextFrame();
    expect(store().drafts.a?.text).toBe("third");
    delta("A", "discard");
    append(3, { type: "assistant_text", id: "A:0", text: "final" });
    delta("B", "also discard");
    append(4, { type: "turn_completed", duration_ms: null, input_tokens: null, output_tokens: null, cost_usd: null });
    vi.advanceTimersToNextFrame();
    expect(store().drafts.a).toBeUndefined();
  } finally {
    off();
    vi.useRealTimers();
  }
});
