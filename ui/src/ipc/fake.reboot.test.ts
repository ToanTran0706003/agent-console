import { expect, it, vi } from "vitest";
import { FakeApi } from "./fake";

// S-GL-13
it.each(["local", "ssh:demo"])("fake_reboot_rejects_ineligible_host_before_check (%s)", async hostId => {
  const api = new FakeApi();
  const ssh = await api.hostsAddSsh("demo");
  await api.hostUpdate(ssh.id, { enabled: false });
  const host = (await api.hostsList()).find(host => host.id === hostId)!;
  const check = vi.spyOn(api, "rebootCheck");
  await expect(api.rebootStart(hostId, host.name, { Now: { confirmed_cut: 0 } }))
    .rejects.toThrow(/^\[invalid\] reboot_name_or_host_invalid$/);
  expect(check).not.toHaveBeenCalled();
});

// S-UB-7, S-UB-8
it("fake_reboot_cancel_during_check_schedules_nothing", async () => {
  const api = new FakeApi();
  await api.hostsAddSsh("demo");
  const check = await api.rebootCheck("ssh:demo");
  let release!: () => void;
  vi.spyOn(api, "rebootCheck").mockImplementation(async () => {
    await new Promise<void>(resolve => { release = resolve; });
    return check;
  });
  const start = api.rebootStart("ssh:demo", "demo", { Now: { confirmed_cut: 0 } });
  await api.rebootCancel("ssh:demo");
  release();
  expect((await start).phase).toBe("cancelled");
  expect((await api.rebootStatus("ssh:demo"))?.phase).toBe("cancelled");
});

// S-UB-7, S-UB-8
it("fake_reboot_cancel_wins_over_late_check_error", async () => {
  const api = new FakeApi();
  await api.hostsAddSsh("demo");
  let reject!: (error: Error) => void;
  vi.spyOn(api, "rebootCheck").mockImplementation(() => new Promise((_, fail) => { reject = fail; }));
  const start = api.rebootStart("ssh:demo", "demo", { Now: { confirmed_cut: 0 } });
  await api.rebootCancel("ssh:demo");
  reject(new Error("check failed"));
  expect((await start).phase).toBe("cancelled");
  expect((await api.rebootStatus("ssh:demo"))?.phase).toBe("cancelled");
});

// S-UB-7, S-UB-8
it("fake_reboot_cancel_after_sent_keeps_sent_until_run_ends", async () => {
  const api = new FakeApi();
  await api.hostsAddSsh("demo");
  await api.rebootStart("ssh:demo", "demo", { Now: { confirmed_cut: 0 } });
  expect((await api.rebootStatus("ssh:demo"))?.phase).toBe("following");
  await api.rebootCancel("ssh:demo");
  await expect(api.rebootStart("ssh:demo", "demo", { Now: { confirmed_cut: 0 } })).rejects.toThrow("reboot_running");
  expect(await api.rebootStatus("ssh:demo")).toMatchObject({ phase: "following", error: "reboot_already_sent", sinceSendS: 0 });
  await api.rebootStart("ssh:demo", "demo", { Now: { confirmed_cut: 0 } });
});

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
