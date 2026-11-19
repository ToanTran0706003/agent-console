import { expect, test } from "vitest";
import { FakeApi } from "../../ipc/fake";
import { needsQueue } from "./needs";

// S-TEAM-4
test("queue_gathers_all_projects", async () => {
  const api = new FakeApi();
  const permission = api.sessions.find(s => s.id === "s-perm")!;
  const error = api.sessions.find(s => s.id === "s-a2")!;
  const done = api.sessions.find(s => s.state === "done")!;
  const unread = api.sessions.find(s => s.state === "waiting_input" && s.unread)!;
  const sessions = [
    { ...permission, project_id: "b", updated_at: "2026-11-16T10:01:00Z" },
    { ...error, project_id: "a", updated_at: "2026-11-16T10:00:00Z" },
    { ...done, project_id: "c" }, { ...unread, project_id: "c", updated_at: "2026-11-16T10:02:00Z" },
  ];
  const peek = await api.sessionPeek(permission.id);
  expect(needsQueue(sessions, { [permission.id]: peek })).toEqual([
    { sessionId: error.id, projectId: "a", kind: "error" },
    { sessionId: permission.id, projectId: "b", kind: "permission", requestId: "req-1", risky: true },
    { sessionId: unread.id, projectId: "c", kind: "reply" },
  ]);
});

test("unread_finished_turn_is_a_reply_item", () => {
  const session = new FakeApi().sessions.find(s => s.id === "s-wait")!;
  expect(needsQueue([session], {})).toEqual([{ sessionId: session.id, projectId: session.project_id, kind: "reply" }]);
  expect(needsQueue([{ ...session, unread: false }], {})).toEqual([]);
  expect(needsQueue([{ ...session, state: "done" }], {})).toEqual([]);
});

test("question_without_pending_permission", () => {
  const session = new FakeApi().sessions.find(s => s.id === "s-perm")!;
  const expected = [{ sessionId: session.id, projectId: session.project_id, kind: "question" }];
  expect(needsQueue([session], {})).toEqual(expected);
  expect(needsQueue([session], { [session.id]: { session_id: session.id, pending_permission: null, last_agent_text: null, last_error: null, last_notice: null } })).toEqual(expected);
});

test("equal_timestamps_sort_by_id_without_mutating_sessions", () => {
  const session = new FakeApi().sessions.find(s => s.id === "s-perm")!;
  const sessions = [{ ...session, id: "z" }, { ...session, id: "a" }];
  expect(needsQueue(sessions, {}).map(s => s.sessionId)).toEqual(["a", "z"]);
  expect(sessions.map(s => s.id)).toEqual(["z", "a"]);
});
