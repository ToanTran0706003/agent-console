import { expect, test } from "vitest";
import { statusVisual } from "../features/sidebar/status";
import { FakeApi } from "../ipc/fake";
import { defaultSeed } from "../ipc/seed";
import type { Session } from "../bindings/Session";
import { mkSession, mkWorktree } from "../test/factories";
import { needsYouCount, subscribeSessions, useSessions, visibleSessions } from "./sessions";

const prefs = { group_by: "project", sort_by: "activity", layout: "detailed", show_done: false, collapsed: false, hosts_collapsed: false } as const;

test("statusVisual maps states", () => {
  expect(statusVisual(mkSession({ state: "working" }))).toBe("work");
  expect(statusVisual(mkSession({ state: "needs_permission" }))).toBe("attention");
  expect(statusVisual(mkSession({ state: "waiting_input", unread: true }))).toBe("attention");
  expect(statusVisual(mkSession({ state: "waiting_input", unread: false }))).toBe("idle");
  expect(statusVisual(mkSession({ state: "error" }))).toBe("fail");
  expect(statusVisual(mkSession({ state: "done" }))).toBe("done");
});

test("statusVisual: starting, sleeping and exited are idle", () => {
  for (const state of ["starting", "sleeping", "exited"] as const) expect(statusVisual(mkSession({ state }))).toBe("idle");
});

test("needsYouCount counts attention and fail", () => {
  expect(needsYouCount([mkSession({ state: "error" }), mkSession({ state: "needs_permission" }), mkSession({ state: "working" })])).toBe(2);
});

test("visibleSessions hides done, filters host, pins first, activity order", () => {
  const a = mkSession({ id: "a", state: "working" }),
    b = mkSession({ id: "b", state: "needs_permission" }),
    c = mkSession({ id: "c", state: "sleeping", pinned: true }),
    d = mkSession({ id: "d", state: "done" }),
    e = mkSession({ id: "e", state: "error", host_id: "wsl-1" });
  expect(visibleSessions([a, b, c, d, e], prefs, null).map(s => s.id)).toEqual(["c", "b", "e", "a"]);
  expect(visibleSessions([a, b, c, d, e], { ...prefs, show_done: true }, "wsl-1").map(s => s.id)).toEqual(["e"]);
  expect(
    visibleSessions([mkSession({ id: "x", title: "Ă" }), mkSession({ id: "y", title: "A" })], { ...prefs, sort_by: "name" }, null).map(s => s.id),
  ).toEqual(["y", "x"]);
});

test("visibleSessions: activity ties go to the most recently updated; recent goes by creation, newest first", () => {
  const old = mkSession({ id: "old", state: "working", created_at: "2026-11-01T00:00:00Z", updated_at: "2026-11-01T00:00:00Z" });
  const fresh = mkSession({ id: "fresh", state: "working", created_at: "2026-11-02T00:00:00Z", updated_at: "2026-11-05T00:00:00Z" });
  const mid = mkSession({ id: "mid", state: "working", created_at: "2026-11-09T00:00:00Z", updated_at: "2026-11-03T00:00:00Z" });
  expect(visibleSessions([old, fresh, mid], prefs, null).map(s => s.id)).toEqual(["fresh", "mid", "old"]);
  expect(visibleSessions([old, fresh, mid], { ...prefs, sort_by: "recent" }, null).map(s => s.id)).toEqual(["mid", "fresh", "old"]);
});

test("visibleSessions: an unread waiting session ranks as needs-you, a read one after working", () => {
  const unread = mkSession({ id: "unread", state: "waiting_input", unread: true });
  const read = mkSession({ id: "read", state: "waiting_input" });
  const working = mkSession({ id: "working", state: "working" });
  expect(visibleSessions([read, working, unread], prefs, null).map(s => s.id)).toEqual(["unread", "working", "read"]);
});

test("store applies session-changed and session-removed", async () => {
  const api = new FakeApi(defaultSeed());
  await useSessions.getState().load(api);
  const off = subscribeSessions(api);
  const first = Object.values(useSessions.getState().byId)[0]!;
  api.emit("session-changed", { ...first, title: "renamed" });
  expect(useSessions.getState().byId[first.id]?.title).toBe("renamed");
  api.emit("session-removed", { id: first.id });
  expect(useSessions.getState().byId[first.id]).toBeUndefined();
  off();
  api.emit("session-changed", { ...first, title: "after unsubscribe" });
  expect(useSessions.getState().byId[first.id]).toBeUndefined();
});

test("load fills the store; a session-changed for an unknown id adds it; prune drops sessions of removed projects", async () => {
  const api = new FakeApi(defaultSeed());
  useSessions.getState().reset();
  expect(useSessions.getState().loaded).toBe(false);
  await useSessions.getState().load(api);
  expect(useSessions.getState().loaded).toBe(true);
  expect(Object.keys(useSessions.getState().byId).sort()).toEqual(api.sessions.map(s => s.id).sort());
  useSessions.getState().upsert(mkSession({ id: "brand-new", project_id: "a" }));
  expect(useSessions.getState().byId["brand-new"]).toBeDefined();
  useSessions.getState().prune(["a", "c"]);
  const left = Object.values(useSessions.getState().byId);
  expect(left.length).toBeGreaterThan(0);
  expect(left.every(s => s.project_id === "a" || s.project_id === "c")).toBe(true);
});

// S-RS-11
test("an identical session-changed leaves the store untouched", () => {
  useSessions.getState().reset();
  const s = mkSession({ id: "same", worktree: mkWorktree(), context_usage: { used_tokens: 10, max_tokens: 100, percent: 10 } });
  useSessions.getState().upsert(s);
  const before = useSessions.getState().byId;
  let woken = 0;
  const off = useSessions.subscribe(() => woken++);
  // A copy, as it arrives from IPC: equal in every field, not the same object.
  useSessions.getState().upsert(structuredClone(s));
  off();
  expect(useSessions.getState().byId).toBe(before);
  expect(woken).toBe(0);
});

// S-RS-11
test("any changed field still replaces the session", () => {
  const base = mkSession({ id: "diff", worktree: mkWorktree(), context_usage: { used_tokens: 10, max_tokens: 100, percent: 10 }, last_seen_seq: 3 });
  const changes: Partial<Session>[] = [
    { state: "working" },
    { updated_at: "2026-11-16T09:00:01Z" },
    { last_seen_seq: 4 },
    { title: "renamed" },
    { context_usage: { used_tokens: 10, max_tokens: 100, percent: 11 } },
    { worktree: mkWorktree({ branch: "me/other" }) },
  ];
  for (const change of changes) {
    useSessions.getState().reset();
    useSessions.getState().upsert(base);
    const before = useSessions.getState().byId;
    useSessions.getState().upsert({ ...structuredClone(base), ...change });
    const field = Object.keys(change)[0] as keyof Session;
    expect(useSessions.getState().byId).not.toBe(before);
    expect(useSessions.getState().byId["diff"]?.[field]).toEqual(change[field]);
  }
});

// S-RS-11
test("an identical session-changed while a load is in flight does not change what the load ends with", async () => {
  useSessions.getState().reset();
  const held = mkSession({ id: "held", updated_at: "2026-11-16T09:00:05Z" });
  const snapshot = { ...held, updated_at: "2026-11-16T09:00:00Z" };
  useSessions.getState().upsert(held);
  let resolve!: (list: Session[]) => void;
  const api = new FakeApi(defaultSeed());
  api.sessionsList = () => new Promise<Session[]>(r => (resolve = r));
  const loading = useSessions.getState().load(api);
  // Identical to the stored record, and newer than the snapshot: replayed today, skipped after the change.
  useSessions.getState().upsert(structuredClone(held));
  resolve([snapshot]);
  await loading;
  expect(useSessions.getState().byId["held"]).toEqual(snapshot);
});

// S-RS-11
test("a changed session-changed while a load is in flight is still replayed over the snapshot", async () => {
  useSessions.getState().reset();
  const held = mkSession({ id: "held", updated_at: "2026-11-16T09:00:05Z" });
  const snapshot = { ...held, updated_at: "2026-11-16T09:00:00Z" };
  useSessions.getState().upsert(held);
  let resolve!: (list: Session[]) => void;
  const api = new FakeApi(defaultSeed());
  api.sessionsList = () => new Promise<Session[]>(r => (resolve = r));
  const loading = useSessions.getState().load(api);
  const changed = { ...held, title: "renamed", updated_at: "2026-11-16T09:00:06Z" };
  useSessions.getState().upsert(changed);
  resolve([snapshot]);
  await loading;
  expect(useSessions.getState().byId["held"]).toEqual(changed);
});
