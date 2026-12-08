import { expect, test } from "vitest";
import type { Session } from "../../bindings/Session";
import { defaultSeed } from "../../ipc/seed";
import { mkQueued, mkView } from "../../test/factories";
import { buildMembers } from "./members";

const base = defaultSeed().sessions.find(s => s.id === "s-wait")!;
const lead: Session = { ...base, id: "lead", title: "Main", unread: false, team: { role: "lead" } };
const worker = (id: string, state: Session["state"], time: string): Session => ({
  ...base, id, title: id, state, unread: false, created_at: time, team: { role: "worker", lead_id: lead.id },
});

test("build_members_order", () => {
  const sessions = [worker("done", "done", "2026-11-19T10:00:03Z"), worker("run", "working", "2026-11-19T10:00:02Z"),
    worker("ask", "needs_permission", "2026-11-19T10:00:04Z"),
    { ...worker("other", "working", "2026-11-19T10:00:00Z"), team: { role: "worker", lead_id: "other-lead" } } as Session];
  // the lead and its sub-agents are not rows of the worker list: the lead's chat is the board, sub-agents stay in it
  expect(buildMembers(lead, sessions, null).map(m => [m.key, m.kind, m.status])).toEqual([
    ["ask", "worker", "needs"], ["run", "worker", "running"], ["done", "worker", "done"],
  ]);
  expect(buildMembers(lead, sessions, null).map(m => [m.key, m.label, m.title])).toEqual([
    ["ask", "Worker 3", "ask"], ["run", "Worker 1", "run"], ["done", "Worker 2", "done"],
  ]);
  expect(buildMembers(lead, [...sessions].reverse(), null).map(m => [m.key, m.label])).toEqual([
    ["ask", "Worker 3"], ["run", "Worker 1"], ["done", "Worker 2"],
  ]);
});

test("maps_every_session_state_and_unread_without_mutating_inputs", () => {
  const table = { starting: "running", working: "running", needs_permission: "needs", error: "failed", waiting_input: "waiting", done: "done", sleeping: "stopped", exited: "stopped" } as const;
  for (const [state, status] of Object.entries(table)) {
    const session = worker("w", state as Session["state"], "2026-11-19T10:00:00Z");
    const before = structuredClone(session);
    expect(buildMembers(lead, [session], null)[0]).toMatchObject({ status, needsYou: state === "needs_permission" || state === "error" });
    expect(session).toEqual(before);
  }
  expect(buildMembers(lead, [{ ...worker("w", "waiting_input", ""), unread: true }], null)[0]).toMatchObject({ status: "needs", needsYou: true });
});

// T17-16: queued members follow every started member, in app-wide FIFO position order.
test("build_members_order_with_queued", () => {
  const sessions = [worker("run", "working", "2026-11-19T10:00:01Z"), worker("ask", "needs_permission", "2026-11-19T10:00:02Z")];
  const view = mkView({ lead_id: lead.id, queued: [
    mkQueued({ queue_id: "q3", lead_id: lead.id, position: 3, title: "Third" }),
    mkQueued({ queue_id: "q1", lead_id: lead.id, position: 1, title: "First" }),
  ] });
  const before = structuredClone({ sessions, view });
  const members = buildMembers(lead, sessions, view);
  expect(members.map(m => m.key)).toEqual(["ask", "run", "queued:q1", "queued:q3"]);
  expect(members.filter(m => m.kind === "worker").map(m => [m.key, m.ordinal])).toEqual([["ask", 2], ["run", 1]]);
  for (const [index, title] of ["First", "Third"].entries()) {
    expect(members[index + 2]).toMatchObject({ kind: "queued", status: "queued", needsYou: false, title, label: `Worker ${index + 3}` });
    expect(members[index + 2]?.sessionId).toBeUndefined();
  }
  expect(buildMembers(lead, sessions, null)).toEqual(members.slice(0, 2));
  expect({ sessions, view }).toEqual(before);
});
