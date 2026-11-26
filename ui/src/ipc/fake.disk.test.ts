import { expect, it } from "vitest";
import { FakeApi } from "./fake";
import { defaultSeed } from "./seed";
import type { CleanupCategory } from "../bindings/CleanupCategory";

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

// S-OPS-13
it("fake_disk_cleanup", async () => {
  const api = new FakeApi(defaultSeed());
  const item = (path: string, category: CleanupCategory) => ({ path, category });
  // Nothing scanned yet.
  await expect(api.diskCleanup("wsl:Ubuntu", [item("/home/demo/.cache", "user_cache")], 2202009, null)).rejects.toThrow("[conflict] cleanup_scan_stale");
  await api.diskScan("wsl:Ubuntu");
  const scan = (await api.diskReport("wsl:Ubuntu"))!;
  const items = scan.cleanable.map(c => item(c.path, c.category!));
  await expect(api.diskCleanup("wsl:Ubuntu", items, scan.cleanableKb + 1, null)).rejects.toThrow("[conflict] cleanup_total_changed");
  await expect(api.diskCleanup("wsl:Ubuntu", [item("/home/demo/work/uat-95/node_modules", "node_modules")], 1468006, null)).rejects.toThrow("[conflict] cleanup_not_scanned");
  await expect(api.diskCleanup("wsl:Ubuntu", [items[0]!, items[0]!], 0, null)).rejects.toThrow("[invalid] cleanup_items");
  const report = await api.diskCleanup("wsl:Ubuntu", items, scan.cleanableKb, null);
  expect(report).toMatchObject({ hostId: "wsl:Ubuntu", complete: true, skipped: [], freedKb: scan.cleanableKb });
  expect(report.deleted.map(i => i.path)).toEqual(scan.cleanable.map(i => i.path));
  expect(api.calls).toContainEqual({ name: "diskCleanup", args: ["wsl:Ubuntu", items, scan.cleanableKb, null] });
  // The scan is used up: the next cleanup needs a new one.
  expect(await api.diskReport("wsl:Ubuntu")).toBeNull();
  await expect(api.diskCleanup("wsl:Ubuntu", items, scan.cleanableKb, null)).rejects.toThrow("[conflict] cleanup_scan_stale");
});
