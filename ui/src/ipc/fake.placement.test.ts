import { expect, it } from "vitest";
import { FakeApi } from "./fake";
import { defaultSeed } from "./seed";

// S-OPS-9
it("fake_placement_suggest", async () => {
  const seed = defaultSeed();
  const repoId = seed.projects[0]!.repos[0]!.id;
  seed.hosts.push({ id: "ssh:off", name: "off", kind: "ssh", target: "off", distro: null, enabled: false, work_root: "/work" });
  const api = new FakeApi(seed);
  const choices = await api.placementSuggest("claude", repoId);
  expect(choices.filter(c => c.suggested).map(c => c.hostId)).toEqual(["local"]);
  expect(choices.find(c => c.hostId === "ssh:off")).toMatchObject({ blocked: "disabled", suggested: false });
  expect(api.calls).toContainEqual({ name: "placementSuggest", args: ["claude", repoId] });
  await expect(api.placementSuggest("codex", "missing")).rejects.toThrow("[not_found]");
  seed.placement = [{ hostId: "wsl:Ubuntu", cpuPct: 5, freeRamMb: 1000, freeDiskGb: 9, blocked: null, suggested: true }];
  expect(await new FakeApi(seed).placementSuggest("claude", repoId)).toEqual(seed.placement);
});
