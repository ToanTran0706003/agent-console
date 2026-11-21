import { expect, it } from "vitest";
import { FakeApi } from "./fake";

// S-UB-6
it("fake_snapshot_has_health", async () => {
  const api = new FakeApi();
  const snapshots = await api.monitorSnapshot();
  const ubuntu = snapshots.find(s => s.host_id.startsWith("ssh:"))!;
  expect(ubuntu).toBeDefined();
  expect(ubuntu).toMatchObject({ health: {
    os: "Ubuntu 24.04.1 LTS", rebootRequired: true, updates: 12, securityUpdates: 5,
    rebootPackages: ["linux-image-demo"], failedUnits: ["demo.service"],
  } });
  expect(snapshots.find(s => s.host_id === "wsl:Ubuntu")).toMatchObject({ health: null });
  // Nested health data returned to a caller must not mutate the seed.
  ubuntu.health!.rebootPackages.length = 0;
  expect((await api.monitorSnapshot()).find(s => s.host_id === ubuntu.host_id)!.health!.rebootPackages).toHaveLength(1);
});
