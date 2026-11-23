import { expect, it } from "vitest";
import { FakeApi } from "./fake";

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
  expect((await api.watchdogReport("local")).ok).toBe(false);
  await expect(api.watchdogReport("ssh:missing")).rejects.toThrow(/not found/);
});
