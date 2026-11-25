import { afterEach, expect, it, vi } from "vitest";
import type { WatchTarget } from "../bindings/WatchTarget";
import { FakeApi } from "./fake";

afterEach(() => vi.useRealTimers());

// S-UB-11
it("fake_set_limits", async () => {
  const api = new FakeApi();
  const session = (await api.sessionsList())[0]!;
  const limits = { ram_mb: 512, cpu_pct: 75 };
  const changed: unknown[] = [];
  api.on("session-changed", value => changed.push(value));
  const saved = await api.sessionSetLimits(session.id, limits);
  expect(saved.limits).toEqual(limits);
  limits.ram_mb = 1;
  expect((await api.sessionsList()).find(s => s.id === session.id)?.limits?.ram_mb).toBe(512);
  saved.limits!.ram_mb = 2;
  expect((await api.sessionsList()).find(s => s.id === session.id)?.limits?.ram_mb).toBe(512);
  await expect(api.teamSetLimits(session.id, { ram_mb: 1, cpu_pct: null })).rejects.toThrow(/lead/i);
  await expect(api.sessionSetLimits("missing", { ram_mb: null, cpu_pct: null })).rejects.toThrow(/not found/i);
  expect(changed).toHaveLength(1);
  expect((await api.sessionSetLimits(session.id, { ram_mb: 0, cpu_pct: 0 })).limits).toEqual({ ram_mb: null, cpu_pct: null });
  api.seed.sessions.find(s => s.id === session.id)!.team = { role: "lead" };
  const team = await api.teamSetLimits(session.id, { ram_mb: 1024, cpu_pct: 100 });
  expect(team.team_limits).toEqual({ ram_mb: 1024, cpu_pct: 100 });
  expect(team.limits).toEqual({ ram_mb: null, cpu_pct: null });
  await expect(api.sessionSetLimits(session.id, { ram_mb: -1, cpu_pct: 0 })).rejects.toThrow(/invalid/i);
});

// S-UB-9
it("fake_watchdog_report", async () => {
  const api = new FakeApi();
  await api.hostsAddSsh("demo");
  const r = await api.watchdogReport("ssh:demo");
  expect(r).toMatchObject({ hostId: "ssh:demo", ok: true, procs: [], owner: [], findings: [] });
  r.owner.push([42, "demo-session"]);
  expect((await api.watchdogReport("ssh:demo")).owner).toEqual([]);
  // the core keeps an ok report for this computer: limit findings only, no process scan (watchdog.rs compute_limits)
  expect(await api.watchdogReport("local")).toMatchObject({ hostId: "local", ok: true, procs: [], owner: [] });
  await expect(api.watchdogReport("ssh:missing")).rejects.toThrow(/not found/);
});

// S-UB-10
it("fake_watchdog_act", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  await api.hostsAddSsh("demo");
  const identity = { pid: 42, start_ticks: 123, fingerprint: "a".repeat(64) };
  const process = { kind: "process", ...identity } as const;
  await expect(api.watchdogAct("ssh:demo", process, "freeze")).rejects.toThrow(/watchdog_processes_changed/);
  await expect(api.watchdogAct("local", process, "stop"))
    .rejects.toThrow(/watchdog_local_unsupported/);
  const session = (await api.sessionsList()).find(s => s.host_id === "local")!;
  await api.watchdogAct("local", { kind: "session", session_id: session.id, procs: [] }, "stop");
  expect((await api.sessionsList()).find(s => s.id === session.id)?.state).toBe("sleeping");

  api.seed.sessions.find(s => s.id === session.id)!.host_id = "ssh:demo";
  api.seed.watchdogReport.procs = [
    { pid: 42, ppid: 2, uid: 1000, startTicks: 123, rssMb: 1, cpuPct: 0, elapsedS: 5, comm: "demo", args: "", fingerprint: identity.fingerprint },
  ];
  api.seed.watchdogReport.owner = [[42, session.id]];
  const target = { kind: "session", session_id: session.id, procs: [identity] } satisfies WatchTarget;
  expect((await api.watchdogAct("ssh:demo", target, "force_stop")).refused).toEqual([42]);
  expect((await api.watchdogAct("ssh:demo", target, "freeze")).signalled).toEqual([42]);
  expect((await api.sessionsList()).find(s => s.id === session.id)?.watchdog_frozen).toBe(true);
  api.seed.watchdogStopSurvivors = [42];
  expect((await api.watchdogAct("ssh:demo", target, "stop")).still_alive_after_stop).toBe(true);
  vi.advanceTimersByTime(9_999);
  expect((await api.watchdogAct("ssh:demo", target, "force_stop")).refused).toEqual([42]);
  vi.advanceTimersByTime(1);
  expect((await api.watchdogAct("ssh:demo", target, "force_stop")).signalled).toEqual([42]);
  expect((await api.sessionsList()).find(s => s.id === session.id)?.watchdog_frozen).toBeUndefined();
});

// S-UB-10
it("fake_force_stop_refuses_changed_identity", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  await api.hostsAddSsh("demo");
  const session = (await api.sessionsList()).find(s => s.host_id === "local")!;
  const proc = { pid: 42, ppid: 2, uid: 1000, startTicks: 123, rssMb: 1, cpuPct: 0, elapsedS: 5, comm: "demo", args: "", fingerprint: "a".repeat(64) };
  api.seed.watchdogReport.procs = [proc];
  api.seed.watchdogReport.owner = [[42, session.id]];
  api.seed.watchdogStopSurvivors = [42];
  const target = { kind: "process", pid: 42, start_ticks: 123, fingerprint: proc.fingerprint } as const;
  expect((await api.watchdogAct("ssh:demo", target, "stop")).still_alive_after_stop).toBe(true);
  vi.advanceTimersByTime(10_000);
  proc.fingerprint = "b".repeat(64);
  expect(await api.watchdogAct("ssh:demo", target, "force_stop")).toMatchObject({
    signalled: [],
    skipped_changed: [42],
  });
});
