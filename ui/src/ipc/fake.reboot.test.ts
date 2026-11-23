import { expect, it } from "vitest";
import { FakeApi } from "./fake";

// S-UB-7
it("fake_reboot_concurrent_start_reserves_host", async () => {
  const api = new FakeApi();
  await api.hostsAddSsh("demo");
  const results = await Promise.allSettled([
    api.rebootStart("ssh:demo", "demo", { Now: { confirmed_cut: 0 } }),
    api.rebootStart("ssh:demo", "demo", { Now: { confirmed_cut: 0 } }),
  ]);
  expect(results.filter(r => r.status === "fulfilled")).toHaveLength(1);
  expect(results.filter(r => r.status === "rejected")).toHaveLength(1);
});

// S-UB-7, S-UB-8
it("fake_reboot_flow", async () => {
  const api = new FakeApi();
  await api.hostsAddSsh("demo");
  await expect(api.rebootStart("ssh:demo", "wrong", { AfterTurns: { max_wait_min: 30 } })).rejects.toThrow();
  expect(await api.rebootStatus("ssh:demo")).toBeNull();
  expect((await api.rebootStart("ssh:demo", " demo ", { AfterTurns: { max_wait_min: 30 } })).phase).toBe("waiting");
  await expect(api.rebootStart("ssh:demo", "demo", { Now: { confirmed_cut: 0 } })).rejects.toThrow();
  expect((await api.rebootStatus("ssh:demo"))?.phase).toBe("following");
  expect((await api.rebootStatus("ssh:demo"))?.phase).toBe("back");
  await api.rebootStart("ssh:demo", "demo", { Now: { confirmed_cut: 0 } });
  await api.rebootCancel("ssh:demo");
  expect((await api.rebootStatus("ssh:demo"))?.phase).toBe("cancelled");
});

// S-UB-7
it("fake_reboot_check_shape", async () => {
  const api = new FakeApi();
  await api.hostsAddDocker("demo");
  for (const id of ["local", "wsl:Ubuntu", "docker:demo"]) {
    expect(await api.rebootCheck(id)).toMatchObject({ hostId: id, allowed: false, reason: "ssh_only", permission: "unknown" });
  }
  await api.hostsAddSsh("demo");
  const c = await api.rebootCheck("ssh:demo");
  expect(Object.keys(c).sort()).toEqual(["hostId", "allowed", "reason", "permission", "sudoersHint", "sessions", "working", "liveTmux", "dirty", "rebootRequired", "updates", "securityUpdates", "checkedAtMs"].sort());
  expect(c).toMatchObject({ allowed: true, permission: "sudo", reason: null, sessions: [], working: [], liveTmux: 0, dirty: [] });
  expect(c.checkedAtMs).toBeGreaterThanOrEqual(0);
  c.sessions.push("mutated");
  expect((await api.rebootCheck("ssh:demo")).sessions).toEqual([]);
  await api.hostUpdate("ssh:demo", { enabled: false });
  expect(await api.rebootCheck("ssh:demo")).toMatchObject({ allowed: false, reason: "host_disabled" });
  await expect(api.rebootCheck("ssh:missing")).rejects.toThrow(/not found/);
});
