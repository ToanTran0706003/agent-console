import { expect, it } from "vitest";
import { FakeApi } from "./fake";
import { defaultSeed } from "./seed";

// S-OPS-6
it("fake_backup_create_list_delete", async () => {
  const seed = defaultSeed();
  seed.backups = [];
  seed.hosts.push({ id: "ssh:demo", name: "demo", kind: "ssh", target: "demo", distro: null, enabled: true, work_root: "/work" });
  Object.assign(seed, { dirtyBackupHosts: ["ssh:demo"] });
  const api = new FakeApi(seed);
  expect(await api.backupNeed("ssh:demo", "reboot")).toBe("offered");
  expect(await api.backupNeed("local", "cleanup")).toBe("none");
  expect(await api.backupList()).toEqual([]);
  const job = await api.backupCreate("ssh:demo", "manual");
  expect(job.kind).toBe("backup");
  const jobs = await api.opsJobs();
  expect(jobs.find(j => j.id === job.id)?.phase).toBe("done");
  const backups = await api.backupList();
  expect(backups).toHaveLength(1);
  expect(backups[0]).toMatchObject({ id: job.backupId, complete: true, hostId: "ssh:demo", reason: "manual", kind: "work" });
  backups[0]!.complete = false;
  expect((await api.backupList())[0]!.complete).toBe(true);
  await api.backupDelete(job.backupId!);
  expect(await api.backupList()).toEqual([]);
});
