import { expect, it } from "vitest";
import { FakeApi } from "./fake";
import { defaultSeed } from "./seed";

// S-OPS-4
// S-OPS-5
it("fake_wsl_jobs", async () => {
  const api = new FakeApi();
  const name = (await api.wslDistros())[0]!.name;
  const exported = await api.wslExport(name, null);
  expect(exported.phase).toBe("running");
  await new Promise(resolve => setTimeout(resolve, 0));
  expect((await api.opsJobs()).find(j => j.id === exported.id)?.phase).toBe("done");
  expect((await api.backupList()).some(b => b.kind === "distro" && b.complete)).toBe(true);
  await expect(api.wslImport(name.toUpperCase(), "C:/demo/file.tar", null)).rejects.toThrow("distro_exists");
  const imported = await api.wslImport("new-demo", "C:/demo/file.tar", null);
  await new Promise(resolve => setTimeout(resolve, 0));
  expect((await api.opsJobs()).find(j => j.id === imported.id)?.phase).toBe("done");
  const cloned = await api.wslClone(name, "clone-demo");
  await new Promise(resolve => setTimeout(resolve, 0));
  expect((await api.opsJobs()).find(j => j.id === cloned.id)?.phase).toBe("done");
  expect((await api.wslDistros()).some(d => d.name === "clone-demo")).toBe(true);
});

// S-OPS-3
it("fake_wsl_list_start_stop", async () => {
  const api = new FakeApi();
  const rows = await api.wslDistros();
  expect(rows).toHaveLength(2);
  const running = rows.find(d => d.state === "running")!;
  const stopped = rows.find(d => d.state === "stopped")!;
  await expect(api.wslStop(stopped.name, 0, null)).rejects.toThrow("distro_not_running");
  expect(running.sessions).toBe(0);
  await expect(api.wslStart("-x")).rejects.toThrow("distro_name");
  await expect(api.wslStart("missing")).rejects.toThrow("distro");
  await expect(api.wslStart(running.name)).rejects.toThrow("distro_not_stopped");
  await api.wslStart(stopped.name);
  expect((await api.wslDistros()).find(d => d.name === stopped.name)?.state).toBe("running");
  await expect(api.wslStop(running.name, 1, null)).rejects.toThrow("count_changed");
  await api.wslStop(running.name, 0, null);
  expect((await api.wslDistros()).find(d => d.name === running.name)?.state).toBe("stopped");
  await expect(api.wslStop(running.name, 2, null)).rejects.toThrow("distro_not_running");
  rows[0]!.sessions = 999;
  expect((await api.wslDistros())[0]!.sessions).toBe(0);
});

// S-OPS-7
it("fake_backup_with_skipped_worktree_not_usable", async () => {
  const seed = defaultSeed();
  const api = new FakeApi(seed);
  const running = (await api.wslDistros()).find(d => d.state === "running")!;
  seed.backups!.push({
    id: "b-skipped", hostId: running.hostId ?? `wsl:${running.name}`, hostName: running.name, kind: "work", reason: "before_stop",
    path: "C:/demo/b", bytes: 1, complete: true, createdAt: new Date().toISOString(),
    worktrees: [{ path: "/work/a", sessionId: null, patchBytes: 0, untrackedFiles: 0, skippedFiles: [], bundleCommits: 0, statusSkipped: "git_config" }],
  });
  await expect(api.wslStop(running.name, running.sessions, "b-skipped")).rejects.toThrow("backup_has_skipped");
});
