import { expect, it } from "vitest";
import { FakeApi } from "./fake";
import { defaultSeed } from "./seed";

// S-OPS-11
it("fake_dev_servers", async () => {
  const seed = defaultSeed();
  const api = new FakeApi(seed);
  const local = await api.devServers("local");
  expect(local.map(s => s.port)).toEqual([5173, 5432]);
  expect(local.find(s => s.port === 5173)?.sessionId).toBe("s-run");
  expect(local.find(s => s.port === 5432)?.sessionId).toBeNull();
  expect((await api.devServers("wsl:Ubuntu")).map(s => s.port)).toEqual([3000]);
  expect(api.calls).toContainEqual({ name: "devServers", args: ["local"] });
  await expect(api.devServers("ssh:missing")).rejects.toThrow("[not_found]");
  local[0]!.port = 1;
  expect((await api.devServers("local"))[0]!.port).toBe(5173);
});
