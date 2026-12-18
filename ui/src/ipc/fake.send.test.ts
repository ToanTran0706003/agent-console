import { afterEach, expect, test, vi } from "vitest";
import type { AgentEvent } from "../bindings/AgentEvent";
import type { QueuedMessage } from "../bindings/QueuedMessage";
import { setLanguage } from "../i18n";
import { FakeApi } from "./fake";
import { defaultSeed } from "./seed";

afterEach(() => vi.useRealTimers());

/** Every transcript item the fake announces for `id`, as the event, in order. */
function watch(api: FakeApi, id: string): AgentEvent[] {
  const seen: AgentEvent[] = [];
  api.on("transcript-appended", e => {
    if (e.session_id === id) seen.push(e.item.event);
  });
  return seen;
}

const stateOf = (api: FakeApi, id: string) => api.sessions.find(s => s.id === id)!.state;

// S-VI-15, S-CH-12
test("plural_subagents_demo_starts_three_before_any_finishes_with_metadata", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const seen = watch(api, "s-wait");
  await api.sessionSend("s-wait", "Demo subagents", [], false);
  await vi.runAllTimersAsync();
  const starts = seen.filter(event => event.type === "task_started");
  expect(starts).toHaveLength(3);
  expect(new Set(starts.map(event => event.id)).size).toBe(3);
  expect(seen.indexOf(starts.at(-1)!)).toBeLessThan(seen.findIndex(event => event.type === "task_finished"));
  for (const start of starts) {
    expect(seen).toContainEqual(expect.objectContaining({ type: "task_progress", id: start.id, last_tool: expect.any(String), usage: expect.objectContaining({ total_tokens: expect.any(Number) }) }));
    expect(seen).toContainEqual(expect.objectContaining({ type: "task_step", task_id: start.id, model: "claude-haiku-5-5" }));
    expect(seen).toContainEqual(expect.objectContaining({ type: "task_finished", id: start.id, status: "completed", usage: expect.objectContaining({ total_tokens: expect.any(Number) }) }));
  }
  expect(stateOf(api, "s-wait")).toBe("waiting_input");
});

// S-VI-15, S-CH-12
test("plural_subagents_demo_stop_closes_every_started_task_and_cancels_timers", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const seen = watch(api, "s-wait");
  await api.sessionSend("s-wait", "Demo subagents", [], false);
  await vi.advanceTimersByTimeAsync(1800);
  const starts = seen.filter(event => event.type === "task_started");
  expect(starts).toHaveLength(3);
  expect(seen.some(event => event.type === "task_finished")).toBe(false);
  await api.sessionStop("s-wait");
  for (const start of starts) {
    expect(seen).toContainEqual(expect.objectContaining({ type: "task_finished", id: start.id, status: "stopped" }));
    expect(seen).toContainEqual(expect.objectContaining({ type: "tool_finished", id: start.id, ok: false }));
  }
  const count = seen.length;
  await vi.runAllTimersAsync();
  expect(seen).toHaveLength(count);
});

// S-VI-15
test("plural_subagents_demo_is_claude_only", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  api.sessions.find(session => session.id === "s-wait")!.agent = "codex";
  const seen = watch(api, "s-wait");
  await api.sessionSend("s-wait", "Demo subagents", [], false);
  await vi.runAllTimersAsync();
  expect(seen.some(event => event.type === "task_started")).toBe(false);
});

test("team demo creates two workers and a subagent only for a Claude chat lead", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const lead = api.sessions.find(s => s.id === "s-wait")!;
  lead.team = { role: "lead" };
  const changed: string[] = [];
  api.on("session-changed", s => changed.push(s.id));
  await api.sessionSend(lead.id, "Demo team", [], false);
  const workers = api.sessions.filter(s => s.team?.role === "worker" && s.team.lead_id === lead.id);
  expect(workers).toHaveLength(2);
  expect(workers.map(s => [s.title, s.state, s.project_id])).toEqual([
    ["Sửa API", "working", lead.project_id], ["Viết test", "needs_permission", lead.project_id],
  ]);
  expect(changed).toEqual(expect.arrayContaining(workers.map(s => s.id)));
  expect((await api.sessionPeek(workers[1]!.id)).pending_permission).toMatchObject({ tool: "Bash", input_summary: "npm test" });
  await vi.runAllTimersAsync();
  expect((await api.sessionOpen(lead.id)).items.some(i => i.event.type === "task_started")).toBe(true);
  for (const [agent, mode, team, text] of [
    ["claude", "chat", null, "team"], ["codex", "chat", { role: "lead" }, "team"],
    ["claude", "chat", { role: "lead" }, "teammate"],
  ] as const) {
    const other = new FakeApi();
    Object.assign(other.sessions.find(s => s.id === "s-wait")!, { agent, mode, team });
    await other.sessionSend("s-wait", text, [], false);
    await vi.runAllTimersAsync();
    expect(other.sessions.some(s => s.team?.role === "worker")).toBe(false);
  }
});

// S-CH-12
test("a Claude subagent demo streams task events and keeps the session working", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const id = "s-wait";
  const seen = watch(api, id);
  await api.sessionSend(id, "Demo subagent", [], false);
  await vi.advanceTimersByTimeAsync(600);
  expect(seen.map(e => e.type)).toEqual(["user_message", "tool_started", "task_started"]);
  expect(stateOf(api, id)).toBe("working");
  await vi.advanceTimersByTimeAsync(600);
  expect(seen.slice(-2).map(e => e.type)).toEqual(["task_progress", "task_step"]);
  expect(stateOf(api, id)).toBe("working");
  await vi.runAllTimersAsync();
  const lifecycle = seen.filter(e => e.type !== "task_step");
  expect(lifecycle.slice(5).map(e => e.type)).toEqual(["task_finished", "tool_finished", "assistant_text", "turn_completed"]);
  const tool = seen[1];
  expect(tool).toMatchObject({ type: "tool_started", name: "Agent" });
  if (tool?.type !== "tool_started") throw new Error("Expected an Agent tool");
  expect(lifecycle.slice(2, 7)).toEqual(Array.from({ length: 5 }, () => expect.objectContaining({ id: tool.id })));
  expect(lifecycle[5]).toMatchObject({ status: "completed", summary: expect.any(String) });
  const steps = seen.filter(e => e.type === "task_step");
  expect(steps).toHaveLength(5);
  expect(steps.every(e => e.task_id === tool.id)).toBe(true);
  expect(steps).toMatchObject([
    { id: `${tool.id}-read`, tool: "Read", ok: null },
    { id: `${tool.id}-read`, tool: null, ok: true },
    { id: `${tool.id}-missing`, tool: "Read", ok: null },
    { id: `${tool.id}-missing`, tool: null, ok: false },
    { id: `${tool.id}-tests`, tool: "Read", ok: true },
  ]);
  expect(stateOf(api, id)).toBe("waiting_input");
});

// S-CH-12
test.each([
  ["en", "vi", "Find where the orders query is called", "Looking for query files", "Reading the order tests", "Found the order list query and its related test.", "Received: Demo subagent"],
  ["vi", "en", "Tìm nơi gọi truy vấn đơn hàng", "Đang tìm các tệp truy vấn", "Đang đọc bài kiểm thử đơn hàng", "Đã tìm thấy truy vấn danh sách đơn hàng và bài kiểm thử liên quan.", "Đã nhận: Demo subagent"],
] as const)("a subagent demo captures the %s locale when creating events", async (lang, nextLang, description, searching, reading, summary, reply) => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const seen = watch(api, "s-wait");
  setLanguage(lang);
  await api.sessionSend("s-wait", "Demo subagent", [], false);
  setLanguage(nextLang);
  await vi.runAllTimersAsync();
  expect(seen.filter(e => e.type !== "task_step").slice(1, 8)).toMatchObject([
    { type: "tool_started", input: { description, prompt: description } },
    { type: "task_started", description },
    { type: "task_progress", description: searching },
    { type: "task_progress", description: reading },
    { type: "task_finished", summary },
    { type: "tool_finished", output_preview: summary },
    { type: "assistant_text", text: reply },
  ]);
});

test("fake send queues while working and drains after the echo", async () => {
  vi.useFakeTimers();
  const api = new FakeApi(defaultSeed());
  const id = "s-wait";
  expect((await api.sessionSend(id, "a", [], false)).type).toBe("sent");
  expect((await api.sessionSend(id, "b", [], false)).type).toBe("queued");
  expect(await api.sessionQueueList(id)).toHaveLength(1);
  await vi.advanceTimersByTimeAsync(800);
  expect(await api.sessionQueueList(id)).toHaveLength(0);
});

test("a send to an idle session logs the message, starts working, and answers 800 ms later", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const seen = watch(api, "s-wait");
  const states: string[] = [];
  api.on("session-changed", s => states.push(s.state));
  expect(await api.sessionSend("s-wait", "hello", ["C:\\w\\a.png"], false)).toEqual({ type: "sent" });
  expect(seen).toEqual([{ type: "user_message", text: "hello", attachments: ["C:\\w\\a.png"], steered: false }]);
  expect(stateOf(api, "s-wait")).toBe("working");
  await vi.advanceTimersByTimeAsync(799);
  expect(seen).toHaveLength(1);
  await vi.advanceTimersByTimeAsync(1);
  expect(seen.map(e => e.type)).toEqual(["user_message", "assistant_text", "turn_completed"]);
  expect(seen[1]).toMatchObject({ type: "assistant_text", text: "Received: hello" });
  expect(stateOf(api, "s-wait")).toBe("waiting_input");
  expect(states).toEqual(["working", "waiting_input"]);
  // the seqs run on from what the session already had, and the transcript `sessionOpen` returns holds the new items
  const seqs = (await api.sessionOpen("s-wait")).items.map(i => i.seq);
  expect(seqs).toEqual([...seqs].sort((a, b) => a - b));
  expect(new Set(seqs).size).toBe(seqs.length);
  expect(api.calls.filter(c => c.name === "sessionSend")).toEqual([{ name: "sessionSend", args: ["s-wait", "hello", ["C:\\w\\a.png"], false] }]);
});

test("Enter on a working or waiting-for-permission session queues, in order, and says so", async () => {
  const api = new FakeApi();
  const announced: QueuedMessage[][] = [];
  api.on("queue-changed", e => announced.push(e.items));
  const first = await api.sessionSend("s-run", "one", [], false);
  const second = await api.sessionSend("s-run", "two", ["C:\\w\\b.md"], false);
  expect(first).toMatchObject({ type: "queued", queued: { session_id: "s-run", text: "one", position: 0, attachments: [] } });
  expect(second).toMatchObject({ type: "queued", queued: { text: "two", position: 1, attachments: ["C:\\w\\b.md"] } });
  expect(announced.map(items => items.map(m => m.text))).toEqual([["one"], ["one", "two"]]);
  expect((await api.sessionQueueList("s-run")).map(m => m.text)).toEqual(["one", "two"]);
  expect(await api.sessionSend("s-perm", "later", [], false)).toMatchObject({ type: "queued" });
  expect(stateOf(api, "s-run")).toBe("working");
  expect(api.seed.transcripts["s-run"]?.some(i => i.event.type === "user_message" && i.event.text === "one")).toBeFalsy();
});

test("Ctrl+Enter on a working session steers: a notice, then the message, and the turn goes on", async () => {
  const api = new FakeApi();
  const seen = watch(api, "s-run");
  expect(await api.sessionSend("s-run", "now", [], true)).toEqual({ type: "sent" });
  expect(seen).toEqual([
    { type: "notice", text: "notice.steered" },
    { type: "user_message", text: "now", attachments: [], steered: true },
  ]);
  expect(stateOf(api, "s-run")).toBe("working");
  expect(await api.sessionQueueList("s-run")).toEqual([]);
});

// S-CH-20
test("sessionStop ends the turn and holds queued messages until explicit Resume", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const seen = watch(api, "s-wait");
  await api.sessionSend("s-wait", "first", [], false);
  await api.sessionSend("s-wait", "second", [], false);
  await api.sessionStop("s-wait");
  expect(api.calls.at(-1)).toEqual({ name: "sessionStop", args: ["s-wait"] });
  expect(seen.map(e => e.type)).toEqual(["user_message", "notice", "turn_completed"]);
  expect(seen[1]).toEqual({ type: "notice", text: "notice.stopped" });
  expect((await api.sessionQueueList("s-wait")).map(m => m.text)).toEqual(["second"]);
  expect(api.sessions.find(s => s.id === "s-wait")!.queue_hold).toBe("stopped");
  expect(stateOf(api, "s-wait")).toBe("waiting_input");
  await vi.advanceTimersByTimeAsync(800);
  expect(seen.filter(e => e.type === "assistant_text")).toEqual([]);
  expect(await api.sessionQueueResume("s-wait")).toEqual([]);
  expect(seen[3]).toMatchObject({ type: "user_message", text: "second", steered: true });
  expect(stateOf(api, "s-wait")).toBe("working");
  await vi.advanceTimersByTimeAsync(800);
  // only the second message's echo: the first turn's timer was cancelled by the stop
  expect(seen.filter(e => e.type === "assistant_text")).toEqual([expect.objectContaining({ text: "Received: second" })]);
  expect(stateOf(api, "s-wait")).toBe("waiting_input");
});

test("sessionStop on a session that is not running a turn does nothing; a working one with no timer (the seed's) just ends", async () => {
  const api = new FakeApi();
  const idle = watch(api, "s-wait");
  const running = watch(api, "s-run");
  await api.sessionStop("s-wait");
  expect(idle).toEqual([]);
  expect(stateOf(api, "s-wait")).toBe("waiting_input");
  await api.sessionStop("s-run");
  expect(running.map(e => e.type)).toEqual(["notice", "turn_completed"]);
  expect(stateOf(api, "s-run")).toBe("waiting_input");
});

test("queue commands answer with the queue and announce it: remove, send now (into the running turn), clear", async () => {
  const api = new FakeApi();
  const announced: number[] = [];
  api.on("queue-changed", e => announced.push(e.items.length));
  const seen = watch(api, "s-run");
  const ids: string[] = [];
  for (const text of ["a", "b", "c"]) {
    const out = await api.sessionSend("s-run", text, [], false);
    if (out.type === "queued") ids.push(out.queued.id);
  }
  expect(new Set(ids).size).toBe(3);
  expect((await api.sessionQueueRemove("s-run", ids[0]!)).map(m => m.text)).toEqual(["b", "c"]);
  expect((await api.sessionQueueSendNow("s-run", ids[2]!)).map(m => m.text)).toEqual(["b"]);
  expect(seen.slice(-2)).toEqual([
    { type: "notice", text: "notice.steered" },
    { type: "user_message", text: "c", attachments: [], steered: true },
  ]);
  expect(await api.sessionQueueClear("s-run")).toEqual([]);
  expect(announced).toEqual([1, 2, 3, 2, 1, 0]);
  expect(api.calls.map(c => c.name).filter(n => n.startsWith("sessionQueue"))).toEqual(["sessionQueueRemove", "sessionQueueSendNow", "sessionQueueClear"]);
  expect(api.calls.find(c => c.name === "sessionQueueSendNow")?.args).toEqual(["s-run", ids[2]]);
});

test("a queue command for a message that is not there: remove is a no-op, send now rejects", async () => {
  const api = new FakeApi();
  await api.sessionSend("s-run", "a", [], false);
  expect(await api.sessionQueueRemove("s-run", "nope")).toHaveLength(1);
  await expect(api.sessionQueueSendNow("s-run", "nope")).rejects.toThrow("not found: queued message nope");
  expect(await api.sessionQueueList("s-run")).toHaveLength(1);
});

test("a message needs text or an attachment, an agent to talk to, and a session; a call can be made to fail", async () => {
  const api = new FakeApi();
  await expect(api.sessionSend("s-wait", "  \n", [], false)).rejects.toThrow("empty message");
  expect(await api.sessionSend("s-wait", "", ["C:\\w\\a.png"], false)).toEqual({ type: "sent" });
  await expect(api.sessionSend("s-exit", "hi", [], false)).rejects.toThrow("blank sessions have no agent");
  await expect(api.sessionSend("nope", "hi", [], false)).rejects.toThrow("not found: session nope");
  api.failNext("sessionSend", "agent exited");
  await expect(api.sessionSend("s-a1", "hi", [], false)).rejects.toThrow("agent exited");
  api.failNext("sessionStop", "no agent");
  await expect(api.sessionStop("s-run")).rejects.toThrow("no agent");
  expect(stateOf(api, "s-run")).toBe("working");
});

test("a sleeping session is woken by a send: the message goes out and the turn runs", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  await api.sessionSleep("s-wait");
  expect(await api.sessionSend("s-wait", "wake up", [], false)).toEqual({ type: "sent" });
  expect(stateOf(api, "s-wait")).toBe("working");
  await vi.advanceTimersByTimeAsync(800);
  expect(stateOf(api, "s-wait")).toBe("waiting_input");
});
