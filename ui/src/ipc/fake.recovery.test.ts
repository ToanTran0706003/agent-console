import { expect, it } from "vitest";
import { FakeApi } from "./fake";
import { teamSeed } from "./seed";

function recoveryApi() {
  const api = new FakeApi();
  api.seed.lostEntries.push({ sessionId: "s-exit", hostId: "wsl:Ubuntu", teamLeadId: null, reason: "wsl_stopped", foundAt: "2026-11-23T01:02:00Z", conversation: null });
  api.seed.monitorSnapshots.find(s => s.host_id === "wsl:Ubuntu")!.state = "stopped";
  return api;
}

// S-UB-5
it("fake_team_restore_report", async () => {
  const seed = teamSeed();
  seed.lostEntries.push(...["team-lead", "team-w1"].map(sessionId => ({ sessionId, hostId: "local", teamLeadId: "team-lead", reason: "app_stopped" as const, foundAt: "now", conversation: true })));
  const api = new FakeApi(seed);
  const report = await api.teamRestore("team-lead");
  expect(report.leadId).toBe("team-lead");
  expect(report.members.map(([id]) => id)).toEqual(expect.arrayContaining(["team-lead", ...[1, 2, 3, 4, 5].map(n => `team-w${n}`)]));
  expect(report.members).toContainEqual(["team-lead", { kind: "Restored" }]);
  expect(report.members).toContainEqual(["team-w4", { kind: "LeftStopped" }]);
  expect(report.queueTotal).toBe(1);
  expect(report.messagesTotal).toBe(0);
  expect((await api.teamRestore("team-lead")).queueTotal).toBe(0);
  expect((await api.lostList()).some(e => e.teamLeadId === "team-lead")).toBe(false);
  await api.sessionSend("team-w1", "turn", [], false);
  await api.sessionSend("team-w1", "saved", [], false);
  const messages = await api.sessionQueueList("team-w1");
  await api.sessionSleep("team-w1");
  const again = await api.teamRestore("team-lead");
  expect(again.members).toContainEqual(["team-w1", { kind: "LeftStopped" }]);
  expect(again.messagesDelivered).toBe(0);
  expect(await api.sessionQueueList("team-w1")).toEqual(messages);
  await api.teamPendingDiscard("team-lead", await api.teamPendingCount("team-lead"));
  expect((await api.teamView("team-lead")).queued).toEqual([]);
});

// S-UB-5
it("fake_team_pending_count_and_stale_discard", async () => {
  const seed = teamSeed();
  const api = new FakeApi(seed);
  await api.sessionSend("team-w1", "turn", [], false);
  await api.sessionSend("team-w1", "saved", [], false);
  const count = await api.teamPendingCount("team-lead");
  expect(count).toEqual({ tasks: (seed.teamQueued ?? []).filter(q => q.lead_id === "team-lead").length, messages: (await api.sessionQueueList("team-w1")).length });
  expect(count.tasks + count.messages).toBeGreaterThan(0);
  await expect(api.teamPendingDiscard("team-lead", { ...count, messages: count.messages + 1 })).rejects.toThrow("pending_changed");
  expect(await api.teamPendingCount("team-lead")).toEqual(count);
  await api.teamPendingDiscard("team-lead", count);
  expect(await api.teamPendingCount("team-lead")).toEqual({ tasks: 0, messages: 0 });
});

// S-UB-2
it("lost_list_can_include_dismissed", async () => {
  const api = new FakeApi();
  const id = (await api.lostList())[0]!.sessionId;
  await api.lostDismiss([id]);
  expect((await api.lostList()).some(e => e.sessionId === id)).toBe(false);
  expect((await api.lostList(true)).some(e => e.sessionId === id)).toBe(true);
});

// S-UB-3
it("dismissed_lost_stays_restorable", async () => {
  const api = new FakeApi();
  const id = (await api.lostList())[0]!.sessionId;
  await api.lostDismiss([id]);
  expect((await api.lostList()).some(e => e.sessionId === id)).toBe(false);
  expect((await api.lostRestore([id], true))[0]!.outcome).toEqual({ kind: "Restored" });
});

// S-UB-3
it("restore_distinguishes_missing_session_from_not_lost", async () => {
  const api = new FakeApi();
  const lost = new Set((await api.lostList()).map(e => e.sessionId));
  const session = (await api.sessionsList()).find(s => !lost.has(s.id))!;
  expect((await api.lostRestore([session.id, "missing"], true)).map(r => r.outcome)).toEqual([
    { kind: "Failed", reason: "session_not_lost" },
    { kind: "Failed", reason: "session_not_found" },
  ]);
});

// S-UB-3
it("fake_lost_restore_results", async () => {
  const api = recoveryApi();
  const entries = await api.lostList();
  const ids = entries.map(e => e.sessionId);
  const first = await api.lostRestore(ids, false);
  expect(first).toEqual(ids.map(sessionId => ({ sessionId, outcome: { kind: "NoConversation" } })));
  expect(await api.lostList()).toHaveLength(2);
  const restored = await api.lostRestore(ids, true);
  expect(restored).toEqual(ids.map(sessionId => ({ sessionId, outcome: { kind: "Restored" } })));
  expect(await api.lostList()).toEqual([]);
  expect(await api.lostRestore(ids, true)).toEqual(ids.map(sessionId => ({ sessionId, outcome: { kind: "AlreadyRunning" } })));
  expect((await api.lostRestore(["missing"], true))[0]!.outcome.kind).toBe("Failed");
});

it("started_not_recorded_keeps_the_lost_row_until_a_running_restore_can_record_it", async () => {
  const api = recoveryApi();
  const entry = (await api.lostList())[0]!;
  const id = entry.sessionId;
  const started = { kind: "StartedNotRecorded", reason: "ledger_write_failed" } as const;
  api.seed.restoreOutcomes[id] = started;

  expect(await api.lostRestore([id], true)).toEqual([{ sessionId: id, outcome: started }]);
  expect(await api.lostList()).toContainEqual(entry);
  expect(await api.lostRestore([id], true)).toEqual([{ sessionId: id, outcome: { kind: "AlreadyRunning" } }]);
  expect(await api.lostList()).toContainEqual(entry);

  delete api.seed.restoreOutcomes[id];
  expect(await api.lostRestore([id], true)).toEqual([{ sessionId: id, outcome: { kind: "AlreadyRunning" } }]);
  expect(await api.lostList()).not.toContainEqual(entry);
});

// S-UB-2
it("fake_lost_list_and_dismiss", async () => {
  const api = recoveryApi();
  const entries = await api.lostList();
  expect(entries).toHaveLength(2);
  expect(new Set(entries.map(e => e.hostId)).size).toBe(2);
  expect(entries.some(e => e.teamLeadId !== null)).toBe(true);
  expect(entries).toEqual([...entries].sort((a, b) => a.hostId.localeCompare(b.hostId) || a.foundAt.localeCompare(b.foundAt)));
  entries[0]!.reason = "app_stopped";
  expect((await api.lostList())[0]!.reason).not.toBe("app_stopped");
  await api.lostDismiss([entries[0]!.sessionId, "missing"]);
  await api.lostDismiss([entries[0]!.sessionId]);
  expect((await api.lostList()).map(e => e.sessionId)).toEqual([entries[1]!.sessionId]);
});

// S-UB-3
it("lost_entries_are_real_sessions_and_a_deleted_one_is_not_found", async () => {
  const api = recoveryApi();
  const real = new Set((await api.sessionsList()).map(s => s.id));
  const entries = await api.lostList();
  expect(entries.length).toBeGreaterThan(0);
  for (const e of entries) expect(real.has(e.sessionId), e.sessionId).toBe(true);
  const [gone, restored] = [entries[0]!.sessionId, entries[1]!.sessionId];
  // Like Rust: the session is looked up first, so a deleted one is never "not lost" nor "already running".
  await api.sessionDelete(gone, false);
  expect((await api.lostRestore([gone], true))[0]!.outcome).toEqual({ kind: "Failed", reason: "session_not_found" });
  expect((await api.lostList()).map(e => e.sessionId)).not.toContain(gone);
  expect((await api.lostRestore([restored], true))[0]!.outcome).toEqual({ kind: "Restored" });
  await api.sessionDelete(restored, false);
  expect((await api.lostRestore([restored], true))[0]!.outcome).toEqual({ kind: "Failed", reason: "session_not_found" });
});
