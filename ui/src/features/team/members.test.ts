import { expect, test } from "vitest";
import type { Session } from "../../bindings/Session";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { defaultSeed } from "../../ipc/seed";
import { mkQueued, mkSpawn, mkView } from "../../test/factories";

const base = defaultSeed().sessions.find(s => s.id === "s-wait")!;
const lead: Session = { ...base, id: "lead", title: "Main", unread: false, team: { role: "lead" } };
const worker = (id: string, state: Session["state"], time: string): Session => ({
  ...base, id, title: id, state, unread: false, created_at: time, team: { role: "worker", lead_id: lead.id },
});

test("build_members_order", async () => {
  const { buildMembers } = await import("./members");
  const items: TranscriptItem[] = [
    { seq: 1, at: "2026-11-19T10:00:01Z", event: { type: "task_started", id: "task", description: "Read code", agent_type: "Explore", background: true } },
    { seq: 2, at: "2026-11-19T10:00:02Z", event: { type: "task_finished", id: "task", status: "completed", summary: "Read" } },
  ];
  const sessions = [worker("done", "done", "2026-11-19T10:00:03Z"), worker("run", "working", "2026-11-19T10:00:02Z"),
    worker("ask", "needs_permission", "2026-11-19T10:00:04Z"),
    { ...worker("other", "working", "2026-11-19T10:00:00Z"), team: { role: "worker", lead_id: "other-lead" } } as Session];
  expect(buildMembers(lead, sessions, items, null).map(m => [m.key, m.kind, m.status])).toEqual([
    ["lead", "lead", "waiting"], ["ask", "worker", "needs"], ["run", "worker", "running"],
    ["task:task", "subagent", "done"], ["done", "worker", "done"],
  ]);
  expect(buildMembers(lead, sessions, items, null)[3]).toMatchObject({ taskId: "task", label: "Explore", title: "Read code", needsYou: false });
  expect(buildMembers(lead, sessions, items, null).filter(m => m.kind === "worker").map(m => [m.key, m.label, m.title])).toEqual([
    ["ask", "Worker 3", "ask"], ["run", "Worker 1", "run"], ["done", "Worker 2", "done"],
  ]);
  expect(buildMembers(lead, [...sessions].reverse(), items, null).filter(m => m.kind === "worker").map(m => [m.key, m.label])).toEqual([
    ["ask", "Worker 3"], ["run", "Worker 1"], ["done", "Worker 2"],
  ]);
});

test("maps_every_session_state_and_unread_without_mutating_inputs", async () => {
  const { buildMembers } = await import("./members");
  const table = { starting: "running", working: "running", needs_permission: "needs", error: "failed", waiting_input: "waiting", done: "done", sleeping: "stopped", exited: "stopped" } as const;
  for (const [state, status] of Object.entries(table)) {
    const session = worker("w", state as Session["state"], "2026-11-19T10:00:00Z");
    const before = structuredClone(session);
    expect(buildMembers(lead, [session], [], null)[1]).toMatchObject({ status, needsYou: state === "needs_permission" || state === "error" });
    expect(session).toEqual(before);
  }
  expect(buildMembers(lead, [{ ...worker("w", "waiting_input", ""), unread: true }], [], null)[1]).toMatchObject({ status: "needs", needsYou: true });
});

// T17-16: queued members follow every started member, in app-wide FIFO position order.
test("build_members_order_with_queued", async () => {
  const { buildMembers } = await import("./members");
  const sessions = [worker("run", "working", "2026-11-19T10:00:01Z"), worker("ask", "needs_permission", "2026-11-19T10:00:02Z")];
  const items: TranscriptItem[] = [{ seq: 1, at: "2026-11-19T10:00:00Z", event: {
    type: "task_started", id: "task", description: "Read code", agent_type: "Explore", background: true,
  } }];
  const view = mkView({ lead_id: lead.id, queued: [
    mkQueued({ queue_id: "q3", lead_id: lead.id, position: 3, title: "Third" }),
    mkQueued({ queue_id: "q1", lead_id: lead.id, position: 1, title: "First" }),
  ] });
  const before = structuredClone({ sessions, items, view });
  const members = buildMembers(lead, sessions, items, view);
  expect(members.map(m => m.key)).toEqual(["lead", "ask", "task:task", "run", "queued:q1", "queued:q3"]);
  expect(members.filter(m => m.kind === "worker").map(m => [m.key, m.ordinal])).toEqual([["ask", 2], ["run", 1]]);
  for (const [index, title] of ["First", "Third"].entries()) {
    expect(members[index + 4]).toMatchObject({ kind: "queued", status: "queued", needsYou: false, title });
    expect(members[index + 4]?.sessionId).toBeUndefined();
  }
  expect(buildMembers(lead, sessions, items, null)).toEqual(members.slice(0, 4));
  expect({ sessions, items, view }).toEqual(before);
});

// T17-17, G13: a blocked spawn request needs the lead's attention.
// S-TEAM-4
test("lead_tile_needs_you_while_a_spawn_request_waits", async () => {
  const { buildMembers } = await import("./members");
  const running = { ...lead, state: "working" as const };
  expect(buildMembers(running, [], [], mkView({ lead_id: lead.id, spawn_requests: [mkSpawn({ lead_id: lead.id })] }))[0])
    .toMatchObject({ key: lead.id, needsYou: true, status: "needs" });
  expect(buildMembers(running, [], [], mkView({ lead_id: lead.id, spawn_requests: [] }))[0])
    .toMatchObject({ needsYou: false, status: "running" });
});
