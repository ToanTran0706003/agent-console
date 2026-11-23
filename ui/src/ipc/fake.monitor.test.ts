import { afterEach, expect, it, vi } from "vitest";
import type { HostSnapshot } from "../bindings/HostSnapshot";
import type { Sample } from "../bindings/Sample";
import type { HostInfo } from "../bindings/HostInfo";
import type { SessionUsage } from "../bindings/SessionUsage";
import { FakeApi } from "./fake";

afterEach(() => vi.useRealTimers());

it('fake_monitor_snapshot_shape', async () => {
  const api = new FakeApi();
  Object.assign(api.seed.monitorSnapshots.find(s => s.host_id === "wsl:Ubuntu")!, { state: "stopped", sample: null, per_core: [], disks: [] });
  const snapshots: HostSnapshot[] = await api.monitorSnapshot();
  const local = snapshots.find(s => s.host_id === "local")!;
  expect(local.state).toBe("running");
  expect(local.per_core).toHaveLength(12);
  expect(local.per_core.every(n => n >= 0 && n <= 100)).toBe(true);
  expect(local.disks.map(d => d.mount)).toEqual(["C:", "D:"]);
  expect(local.sample).toMatchObject({ cpu_pct: expect.any(Number), ram_total_mb: expect.any(Number) });
  expect(local.net_rx_bps).toEqual(expect.any(Number));
  expect(local.net_tx_bps).toEqual(expect.any(Number));
  expect(local.uptime_s).toBeGreaterThan(0);
  expect(local.alerts).toEqual([]);
  const stopped = snapshots.find(s => s.host_id === "wsl:Ubuntu")!;
  expect(stopped).toMatchObject({ state: "stopped", sample: null, per_core: [], disks: [] });
  const history: Sample[] = await api.monitorHistory("local");
  expect(history).toHaveLength(720);
  expect(history.at(-1)).toEqual(local.sample);
  expect(history.every(s => s.ram_used_mb <= s.ram_total_mb && s.swap_used_mb <= s.swap_total_mb)).toBe(true);
  for (let i = 1; i < history.length; i++) expect(history[i]!.at_ms - history[i - 1]!.at_ms).toBe(5000);
  expect(await api.monitorHistory(stopped.host_id)).toEqual([]);
  expect(await api.monitorHistory("missing")).toEqual([]);
  const info: HostInfo = await api.hostInfo("local");
  expect(info).toMatchObject({ cores: 12, virt: "bare_metal", ram_total_mb: local.sample!.ram_total_mb });
  await expect(api.hostInfo(stopped.host_id)).rejects.toThrow("host info is only available for this computer for now");
  await api.monitorWatch(stopped.host_id);
  expect(api.calls.at(-1)).toEqual({ name: "monitorWatch", args: [stopped.host_id] });
  local.per_core.length = 0;
  history.length = 0;
  info.cores = 0;
  expect((await api.monitorSnapshot())[0]!.per_core).toHaveLength(12);
  expect(await api.monitorHistory("local")).toHaveLength(720);
  expect((await api.hostInfo("local")).cores).toBe(12);
});

// S-VM-4
it("fake_monitor_sessions_shape", async () => {
  const api = new FakeApi();
  const usage: SessionUsage[] = await api.monitorSessions();
  expect(api.calls.at(-1)).toEqual({ name: "monitorSessions", args: [] });
  expect(usage.map(u => u.session_id)).toEqual(["s-a1", "s-run", "s-wait", "s-perm"]);
  const states = new Map(api.sessions.map(s => [s.id, s.state]));
  for (const u of usage) {
    // only a session with a live process has usage
    expect(["starting", "working", "waiting_input", "needs_permission"]).toContain(states.get(u.session_id));
    expect(u.cpu_pct).toBeGreaterThanOrEqual(0);
    expect(u.cpu_pct).toBeLessThanOrEqual(100);
    expect(u.ram_mb).toBeGreaterThan(0);
    expect(u.processes).toBeGreaterThanOrEqual(1);
  }
  // a sleeping, exited, failed or finished session has no usage
  for (const id of ["s-sleep", "s-exit", "s-a2", "s-a3"]) expect(usage.some(u => u.session_id === id)).toBe(false);
  usage.length = 0;
  expect(await api.monitorSessions()).toHaveLength(4);
});

it("records_and_renews_monitor_lease_without_starting_a_host", async () => {
  vi.useFakeTimers();
  vi.setSystemTime(0);
  const api = new FakeApi();
  api.seed.monitorSnapshots.find(s => s.host_id === "wsl:Ubuntu")!.state = "stopped";
  await api.monitorWatch("wsl:Ubuntu");
  expect(api.monitorLeases.get("wsl:Ubuntu")).toBe(30_000);
  vi.setSystemTime(29_000);
  await api.monitorWatch("wsl:Ubuntu");
  expect(api.monitorLeases.get("wsl:Ubuntu")).toBe(59_000);
  expect((await api.monitorSnapshot()).find(s => s.host_id === "wsl:Ubuntu")?.state).toBe("stopped");
});

it("monitor_methods_support_fail_next", async () => {
  const api = new FakeApi();
  const calls = {
    monitorSnapshot: () => api.monitorSnapshot(), monitorHistory: () => api.monitorHistory("local"),
    hostInfo: () => api.hostInfo("local"), monitorWatch: () => api.monitorWatch("local"),
    monitorSessions: () => api.monitorSessions(),
  };
  for (const method of Object.keys(calls) as (keyof typeof calls)[]) {
    api.failNext(method, "Unavailable");
    await expect(calls[method]()).rejects.toThrow("Unavailable");
    expect(api.calls.at(-1)?.name).toBe(method);
  }
  expect(api.monitorLeases.size).toBe(0);
});
