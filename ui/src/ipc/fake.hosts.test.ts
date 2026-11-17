import { expect, test } from "vitest";
import { FakeApi } from "./fake";

// The seed hosts are what the sidebar tests rely on (M1-T06): this computer, and a WSL distro that is not set up.
test("seed hosts: this computer is enabled, Ubuntu is not; detect finds nothing new", async () => {
  const api = new FakeApi();
  expect((await api.hostsList()).map(h => [h.id, h.kind, h.name, h.enabled])).toEqual([
    ["local", "local", "DESKTOP-DEMO", true],
    ["wsl:Ubuntu", "wsl", "Ubuntu", false],
  ]);
  expect(await api.hostsDetect()).toEqual(await api.hostsList());
});
