import { afterEach, expect, test, vi } from "vitest";
import { FakeApi } from "./fake";
import * as seeds from "./seed";
import { mkSession } from "../test/factories";
import type { AgentEvent } from "../bindings/AgentEvent";
import type { Session } from "../bindings/Session";
import type { TeamView } from "../bindings/TeamView";
import type { SpawnRequest } from "../bindings/SpawnRequest";

afterEach(() => vi.useRealTimers());
const request: SpawnRequest = { request_id: "r1", lead_id: "lead", title: "Review", agent: "claude", edit: false, task: "Review the API" };
function setup() {
  const seed = seeds.defaultSeed();
  seed.sessions.push(mkSession({ id: "lead", team: { role: "lead" } }));
  for (const [i, state] of (["working", "starting", "needs_permission", "waiting_input", "error", "sleeping", "done"] as const).entries()) {
    seed.sessions.push(mkSession({ id: `w${i}`, title: "Worker", state, parent_id: null, team: { role: "worker", lead_id: "lead" } }));
  }
  seed.transcripts.w4 = [{ seq: 1, at: "2026-11-19T00:00:00Z", event: { type: "user_message", text: "Original task", attachments: [], steered: false } }];
  seed.teamRequests = [structuredClone(request), { ...request, request_id: "r2", edit: true }];
  seed.teamQueued = [{ queue_id: "q1", lead_id: "lead", handle: "w8", title: "Queued", agent: "codex", edit: false, position: 1, reason: "session_limit" }];
  return new FakeApi(seed);
}

// S-TEAM-4
test("spawn_answer_moves_request_to_worker", async () => {
  const api = setup();
  const sessions: Session[] = [], views: TeamView[] = [];
  api.on("session-changed", s => sessions.push(s));
  api.on("team-changed", v => views.push(v));
  await api.teamSpawnAnswer("r1", true);
  expect(sessions).toHaveLength(1);
  const worker = sessions[0]!;
  expect(worker).toMatchObject({ title: request.title, state: "working", team: { role: "worker", lead_id: "lead" } });
  expect(worker.parent_id).toBeNull();
  expect(api.seed.transcripts[worker.id]).toEqual(expect.arrayContaining([expect.objectContaining({ event: expect.objectContaining({ text: request.task }) })]));
  expect(views.at(-1)).toMatchObject({ running: 5, spawn_requests: [expect.objectContaining({ request_id: "r2" })] });
});

// S-TEAM-9
test("stop_all_counts", async () => {
  const api = setup();
  const sessions: Session[] = [], views: TeamView[] = [];
  api.on("session-changed", s => sessions.push(s)); api.on("team-changed", v => views.push(v));
  expect(await api.teamStopAll("lead")).toBe(4);
  expect(sessions.map(s => s.state)).toEqual(Array(4).fill("sleeping"));
  expect(views.at(-1)?.running).toBe(0);
  expect(api.sessions.find(s => s.id === "lead")?.state).toBe("waiting_input");
  expect(api.sessions.find(s => s.id === "w4")?.state).toBe("error");
});

// S-TEAM-11
test("retry_with_other_agent_replaces_worker", async () => {
  const api = setup();
  const sessions: Session[] = [], views: TeamView[] = [];
  api.on("session-changed", s => sessions.push(s)); api.on("team-changed", v => views.push(v));
  const worker = await api.teamWorkerRetry("w4", "codex");
  expect(worker.id).not.toBe("w4");
  expect(worker).toMatchObject({ title: "Worker", agent: "codex", state: "working", team: { role: "worker", lead_id: "lead" } });
  expect(worker.parent_id).toBeNull();
  expect(api.sessions.find(s => s.id === "w4")?.state).toBe("sleeping");
  expect(api.seed.transcripts[worker.id]?.[0]?.event).toMatchObject({ text: "Original task" });
  expect(sessions.map(s => s.state)).toEqual(["sleeping", "working"]);
  expect(views.at(-1)?.running).toBe(5);
  await expect(api.teamWorkerRetry("lead", null)).rejects.toThrow();
});

// S-TEAM-9
test("stop_all_drops_queue_and_denies_requests", async () => {
  const api = setup();
  api.seed.teamRequests!.push({ ...request, request_id: "other", lead_id: "s-wait" });
  await api.teamStopAll("lead");
  expect(await api.teamView("lead")).toMatchObject({ queued: [], spawn_requests: [], running: 0 });
  expect((await api.teamRequests()).map(r => r.request_id)).toEqual(["other"]);
  await expect(api.teamSpawnAnswer("r1", true)).rejects.toThrow();
});

test("view_of_any_lead_is_zeroed", async () => {
  const api = new FakeApi();
  api.seed.settings.team = { ...api.seed.settings.team, max_workers_per_session: 7, token_budget: 1234 };
  expect(await api.teamView("s-wait")).toEqual({ lead_id: "s-wait", roster_state: "current", running: 0, per_session_limit: 7, tokens_used: 0, token_budget: 1234, budget_custom: false, paused: false, queued: [], spawn_requests: [] });
  expect(api.calls.at(-1)).toEqual({ name: "teamView", args: ["s-wait"] });
  expect((await setup().teamView("lead")).running).toBe(4);
});

test("requests_fifo_and_empty_by_default", async () => {
  const empty = new FakeApi();
  expect(await empty.teamRequests()).toEqual([]);
  expect(empty.calls.at(-1)).toEqual({ name: "teamRequests", args: [] });
  const api = setup();
  const requests = await api.teamRequests();
  expect(requests.map(r => r.request_id)).toEqual(["r1", "r2"]);
  requests.pop();
  expect(await api.teamRequests()).toHaveLength(2);
});

test("deny_emits_team_changed_only", async () => {
  const api = setup(); const changed = vi.fn(), team = vi.fn();
  api.on("session-changed", changed); api.on("team-changed", team);
  await api.teamSpawnAnswer("r1", false);
  expect(changed).not.toHaveBeenCalled(); expect(team).toHaveBeenCalledOnce();
  expect((await api.teamRequests()).map(r => r.request_id)).toEqual(["r2"]);
});

test("unknown_request_rejects", async () => {
  await expect(setup().teamSpawnAnswer("missing", true)).rejects.toThrow();
});

// S-TEAM-11
test("retry_null_wakes_and_continues", async () => {
  vi.useFakeTimers(); const api = setup(); const states: string[] = [];
  api.on("session-changed", s => states.push(s.state));
  const worker = await api.teamWorkerRetry("w4", null);
  expect(worker).toMatchObject({ id: "w4", state: "starting" });
  expect(states).toEqual(["starting"]);
  expect(api.seed.transcripts.w4?.at(-1)?.event).toMatchObject({ type: "user_message", text: "Continue the task where you stopped." });
  await vi.advanceTimersByTimeAsync(300);
  expect(states).toEqual(["starting", "working"]);
  await api.teamWorkerRetry("w5", null);
  await api.teamStopAll("lead");
  await vi.advanceTimersByTimeAsync(300);
  expect((await api.teamView("lead")).running).toBe(0);
});

test("fail_next_works_for_team_methods", async () => {
  const api = setup();
  const calls = { teamView: () => api.teamView("lead"), teamRequests: () => api.teamRequests(), teamSpawnAnswer: () => api.teamSpawnAnswer("r1", true), teamStopAll: () => api.teamStopAll("lead"), teamWorkerRetry: () => api.teamWorkerRetry("w4", null) };
  for (const method of Object.keys(calls) as (keyof typeof calls)[]) {
    api.failNext(method, "Unavailable");
    await expect(calls[method]()).rejects.toThrow("Unavailable");
    expect(api.calls.at(-1)?.name).toBe(method);
  }
  expect(await api.teamRequests()).toHaveLength(2);
});

test("peek_last_notice", async () => {
  const api = new FakeApi();
  api.seed.transcripts["s-wait"] = [
    { seq: 1, at: "", event: { type: "notice", text: "old" } },
    { seq: 2, at: "", event: { type: "notice", text: "notice.team_app_closed" } },
    { seq: 3, at: "", event: { type: "user_message", text: "Hello", attachments: [], steered: false } },
  ];
  expect(await api.sessionPeek("s-wait")).toMatchObject({ last_notice: "notice.team_app_closed" });
  expect(await api.sessionPeek("s-start")).toMatchObject({ last_notice: null });
});

// The core's rule (sessions/peek.rs, peek_drops_trust_notice_after_newer_request): a notice that the worker waits for the user
// (trust, open terminal) is stale once a permission request or a message of the user comes after it, and an older notice
// then shows as it would without it.
test("peek_drops_a_stale_trust_notice", async () => {
  const api = new FakeApi();
  const notice = (text: string): AgentEvent => ({ type: "notice", text });
  const user: AgentEvent = { type: "user_message", text: "the task", attachments: [], steered: false };
  const ask: AgentEvent = { type: "permission_requested", request_id: "r", tool: "Bash", input: { command: "ls" }, reason: null, deadline: "2026-11-17T10:00:00Z" };
  const resolved: AgentEvent = { type: "permission_resolved", request_id: "r", decision: { type: "allow" }, auto: false, app_closed: false };
  const words: AgentEvent[] = [{ type: "assistant_text", id: "m", text: "hi" }, { type: "error", message: "boom" }];
  const last = async (...events: AgentEvent[]) => {
    api.seed.transcripts["s-start"] = events.map((event, index) => ({ seq: index + 1, at: "t", event }));
    return (await api.sessionPeek("s-start")).last_notice;
  };
  for (const key of ["notice.team_trust", "notice.team_open_terminal"]) {
    expect(await last(notice(key), ask), `${key}: a newer open request`).toBeNull();
    expect(await last(notice(key), ask, resolved), `${key}: a newer request that was answered`).toBeNull();
    expect(await last(notice(key), user), `${key}: a newer message of the user`).toBeNull();
    expect(await last(ask, notice(key)), `${key}: the request came first`).toBe(key);
    expect(await last(user, notice(key)), `${key}: the message came first`).toBe(key);
    expect(await last(notice(key), ...words), `${key}: only text and an error after it`).toBe(key);
  }
  for (const other of ["notice.team_codex_own_server", "notice.team_app_closed", "notice.team_worker_start_failed|w3"]) {
    expect(await last(notice(other), ask), `${other}: a request follows`).toBe(other);
    expect(await last(notice(other), user), `${other}: a message follows`).toBe(other);
  }
  // a stale one is skipped, not replaced by nothing: an older notice of another kind shows
  expect(await last(notice("notice.team_codex_own_server"), notice("notice.team_trust"), user)).toBe("notice.team_codex_own_server");
  // the request itself is still reported
  await last(notice("notice.team_trust"), ask);
  expect((await api.sessionPeek("s-start")).pending_permission?.request_id).toBe("r");
});

test("team_seed_is_opt_in", async () => {
  const plain = seeds.defaultSeed();
  expect(plain.sessions.some(s => s.team)).toBe(false);
  const seed = seeds.teamSeed(plain); const api = new FakeApi(seed);
  expect(seed.sessions.filter(s => s.id.startsWith("team-")).map(s => s.id)).toEqual(["team-lead", "team-w1", "team-w2", "team-w3", "team-w4", "team-w5"]);
  const lead = seed.sessions.find(s => s.id === "team-lead")!;
  const workers = seed.sessions.filter(s => s.team?.role === "worker");
  for (const worker of workers) {
    expect(worker.parent_id).toBeNull();
    expect(worker.team).toEqual({ role: "worker", lead_id: lead.id });
  }
  const created = [lead, ...workers].map(s => Date.parse(s.created_at));
  for (let index = 1; index < created.length; index++) {
    expect(created[index]).toBeGreaterThan(created[index - 1]!);
  }
  expect(await api.teamView("team-lead")).toMatchObject({ running: 2, queued: [expect.objectContaining({ queue_id: "team-q1", position: 1, reason: "session_limit" })] });
  expect((await api.teamRequests()).map(r => [r.request_id, r.edit])).toEqual([["team-r1", true], ["team-r2", false]]);
  expect((await api.sessionPeek("team-w1")).pending_permission?.risky).toBe(false);
  expect((await api.sessionPeek("team-w2")).pending_permission?.risky).toBe(true);
  expect(await api.sessionPeek("team-w3")).toMatchObject({ last_error: expect.any(String) });
  expect(await api.sessionPeek("team-w4")).toMatchObject({ last_notice: "notice.team_app_closed" });
  expect(seed.sessions.find(s => s.id === "team-w5")?.state).toBe("done");
  expect(seed.settings.team.token_budget).toBeGreaterThan(0);
  expect(seeds.defaultSeed().sessions.some(s => s.team)).toBe(false);
});

test("demo_team_matches_team_view", async () => {
  vi.useFakeTimers();
  for (const skip of [false, true]) {
    const api = new FakeApi();
    api.sessions.find(s => s.id === "s-wait")!.team = { role: "lead" };
    api.seed.projects.find(p => p.id === "b")!.config.workflow.team_skip_spawn_confirm = skip;
    await api.sessionSend("s-wait", "Start a team", [], false);
    expect((await api.teamView("s-wait")).running).toBe(2);
    const workers = api.sessions.filter(s => s.team?.role === "worker");
    expect(workers).toHaveLength(2);
    for (const worker of workers) {
      expect(worker.parent_id).toBeNull();
      expect(worker.team).toEqual({ role: "worker", lead_id: "s-wait" });
    }
    expect(await api.teamRequests()).toHaveLength(skip ? 0 : 1);
  }
});
