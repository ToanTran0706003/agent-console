import { afterEach, expect, test, vi } from "vitest";
import type { AgentEvent } from "../bindings/AgentEvent";
import { FakeApi } from "./fake";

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

test("sessionPermission logs the answer on the transcript and the session goes back to work", async () => {
  const api = new FakeApi();
  const seen = watch(api, "s-perm");
  const states: string[] = [];
  api.on("session-changed", s => states.push(s.state));
  expect(stateOf(api, "s-perm")).toBe("needs_permission");
  await api.sessionPermission("s-perm", "req-1", { type: "allow" });
  expect(api.calls.at(-1)).toEqual({ name: "sessionPermission", args: ["s-perm", "req-1", { type: "allow" }] });
  expect(seen).toEqual([{ type: "permission_resolved", request_id: "req-1", decision: { type: "allow" }, auto: false, app_closed: false }]);
  expect(stateOf(api, "s-perm")).toBe("working");
  expect(states).toEqual(["working"]);
});

test("a deny carries its reason, or none", async () => {
  const withReason = new FakeApi();
  const seen = watch(withReason, "s-perm");
  await withReason.sessionPermission("s-perm", "req-1", { type: "deny", reason: "chỉ đọc" });
  expect(seen).toEqual([{ type: "permission_resolved", request_id: "req-1", decision: { type: "deny", reason: "chỉ đọc" }, auto: false, app_closed: false }]);
  const without = new FakeApi();
  await without.sessionPermission("s-perm", "req-1", { type: "deny", reason: null });
  expect(without.seed.transcripts["s-perm"]?.at(-1)?.event).toMatchObject({ decision: { type: "deny", reason: null } });
});

test("the agent carries on after the answer: 800 ms later it says so and waits for input", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const seen = watch(api, "s-perm");
  await api.sessionPermission("s-perm", "req-1", { type: "allow" });
  await vi.advanceTimersByTimeAsync(799);
  expect(seen).toHaveLength(1);
  await vi.advanceTimersByTimeAsync(1);
  expect(seen.map(e => e.type)).toEqual(["permission_resolved", "assistant_text", "turn_completed"]);
  expect(stateOf(api, "s-perm")).toBe("waiting_input");
});

test("a request is answered once: a second answer, or one for a request nobody made, rejects like the core", async () => {
  const api = new FakeApi();
  await api.sessionPermission("s-perm", "req-1", { type: "allow" });
  const before = api.seed.transcripts["s-perm"]!.length;
  await expect(api.sessionPermission("s-perm", "req-1", { type: "deny", reason: null })).rejects.toThrow("This request was already answered");
  await expect(api.sessionPermission("s-perm", "req-9", { type: "allow" })).rejects.toThrow("This request was already answered");
  await expect(api.sessionPermission("nope", "req-1", { type: "allow" })).rejects.toThrow("not found: session nope");
  expect(api.seed.transcripts["s-perm"]).toHaveLength(before);
});

test("stopping a session that waits for permission resolves the request as auto-denied \"stopped\", like the core", async () => {
  const api = new FakeApi();
  const seen = watch(api, "s-perm");
  await api.sessionStop("s-perm");
  expect(seen.map(e => e.type)).toEqual(["permission_resolved", "notice", "turn_completed"]);
  expect(seen[0]).toEqual({ type: "permission_resolved", request_id: "req-1", decision: { type: "deny", reason: "stopped" }, auto: true, app_closed: false });
  expect(stateOf(api, "s-perm")).toBe("waiting_input");
  await expect(api.sessionPermission("s-perm", "req-1", { type: "allow" })).rejects.toThrow("already answered");
});

test("a call can be made to fail and leaves the request open", async () => {
  const api = new FakeApi();
  api.failNext("sessionPermission", "agent exited");
  await expect(api.sessionPermission("s-perm", "req-1", { type: "allow" })).rejects.toThrow("agent exited");
  expect(stateOf(api, "s-perm")).toBe("needs_permission");
  await api.sessionPermission("s-perm", "req-1", { type: "allow" });
  expect(stateOf(api, "s-perm")).toBe("working");
});
