import { expect, it } from "vitest";
import { FakeApi } from "./fake";
import { defaultSeed } from "./seed";

// S-OPS-12
it("fake_disk_scan_report", async () => {
  const seed = defaultSeed();
  seed.hosts.push({ id: "ssh:bare", name: "bare", kind: "ssh", target: "bare", distro: null, enabled: true, work_root: null });
  const api = new FakeApi(seed);
  // Nothing is scanned until the user asks.
  expect(await api.diskReport("wsl:Ubuntu")).toBeNull();
  const job = await api.diskScan("wsl:Ubuntu");
  expect(job).toMatchObject({ kind: "disk_scan", hostId: "wsl:Ubuntu", phase: "done", error: null });
  expect(await api.opsJobs()).toContainEqual(job);
  expect(api.calls).toContainEqual({ name: "diskScan", args: ["wsl:Ubuntu"] });
  const report = (await api.diskReport("wsl:Ubuntu"))!;
  expect(report).toMatchObject({ hostId: "wsl:Ubuntu", ok: true, complete: true });
  expect(report.scannedAt).not.toBe("");
  expect(report.cleanableKb).toBe(report.cleanable.reduce((sum, item) => sum + item.kb, 0));
  expect(report.cleanable.every(item => item.category !== null)).toBe(true);
  // A live session's build folder is among the biggest, never cleanable.
  expect(report.top.some(item => item.sessionId === "s-wait")).toBe(true);
  expect(report.cleanable.some(item => item.sessionId === "s-wait")).toBe(false);
  report.cleanable.length = 0;
  expect((await api.diskReport("wsl:Ubuntu"))!.cleanable.length).toBeGreaterThan(0);
  // This computer and a host without a work folder are refused and leave no report.
  await expect(api.diskScan("local")).rejects.toThrow("[invalid] disk_scan_host");
  await expect(api.diskScan("ssh:bare")).rejects.toThrow("[invalid] disk_scan_work_root");
  expect(await api.diskReport("ssh:bare")).toBeNull();
});
