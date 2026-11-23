import { expect, it } from "vitest";
import { FakeApi } from "./fake";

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
