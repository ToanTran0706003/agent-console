import { expect, it } from "vitest";
import { FakeApi } from "./fake";
import { defaultSeed } from "./seed";

// S-OPS-8
it("fake_ops_jobs_and_cancel", async () => {
  const seed = defaultSeed();
  const job = { id: "job", kind: "backup", hostId: "local", distro: null, phase: "running", bytesDone: null, elapsedS: 0, error: null, backupId: null } as const;
  Object.assign(seed, { opsJobs: [job, { ...job, id: "done", phase: "done" }] });
  const api = new FakeApi(seed);
  const jobs = await api.opsJobs();
  expect(jobs).toHaveLength(2);
  jobs[0]!.phase = "failed";
  expect((await api.opsJobs())[0]!.phase).toBe("running");
  await api.opsJobCancel("job");
  await api.opsJobCancel("job");
  await api.opsJobCancel("missing");
  await api.opsJobCancel("done");
  expect((await api.opsJobs()).map(j => j.phase)).toEqual(["cancelled", "done"]);
});
