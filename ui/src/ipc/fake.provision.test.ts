import { expect, it } from "vitest";
import { FakeApi } from "./fake";
import { defaultSeed } from "./seed";

// S-OPS-1
it("fake_provision_check", async () => {
  const seed = defaultSeed();
  Object.assign(seed.hosts.find(h => h.id === "wsl:Ubuntu")!, { enabled: true, work_root: "/work" });
  const api = new FakeApi(seed);
  const report = await api.provisionCheck("wsl:Ubuntu");
  expect(report.hostId).toBe("wsl:Ubuntu");
  expect(report.ready).toBe(false);
  expect(report.items.find((item: { key: string }) => item.key === "tmux")).toMatchObject({ state: "missing", fixable: true });
  report.items[0]!.state = "unknown";
  expect((await api.provisionCheck("wsl:Ubuntu")).items[0]!.state).toBe("ready");
  await expect(api.provisionCheck("local")).rejects.toThrow("provision_host");
});

// S-OPS-2
it("fake_provision_terminal", async () => {
  const seed = defaultSeed();
  Object.assign(seed.hosts.find(h => h.id === "wsl:Ubuntu")!, { enabled: true, work_root: "/work" });
  const api = new FakeApi(seed);
  for (const items of [[], ["claude"], ["sudo"]] as import("../bindings/ProvisionKey").ProvisionKey[][]) {
    await expect(api.provisionTerminal("wsl:Ubuntu", items, 80, 24, () => {})).rejects.toThrow("provision_key");
  }
  let output = "";
  const key = await api.provisionTerminal("wsl:Ubuntu", ["tmux"], 80, 24, data => { output += data; });
  expect(key).toMatch(/^host-provision:/);
  expect(output).toBe("provision ready\r\n");
  await api.ptyWrite(key, "fake-provision-password");
  expect(output).toBe("provision ready\r\n");
  expect(JSON.stringify(api.calls)).not.toContain("fake-provision-password");
  await expect(api.provisionTerminal("wsl:Ubuntu", ["git"], 80, 24, () => {})).rejects.toThrow("ops_busy:");
  await api.ptyKill(key);
  const next = await api.provisionTerminal("wsl:Ubuntu", ["work_root"], 80, 24, () => {});
  expect(next).not.toBe(key);
  await api.ptyKillAll();
});

// S-OPS-2
it("fake provision terminal finishes without retaining typed input", async () => {
  const api = new FakeApi();
  const key = await api.provisionTerminal("wsl:Ubuntu", ["tmux"], 80, 24, () => {});
  await api.ptyWrite(key, "pretend-password\r");
  expect((await api.ptyList()).some(pty => pty.id === key)).toBe(false);
  expect((await api.provisionCheck("wsl:Ubuntu")).items.find(item => item.key === "tmux")!.state).toBe("ready");
  expect(JSON.stringify(api.calls)).not.toContain("pretend-password");
});

// S-OPS-2
it("fake provision refuses a stopped distro", async () => {
  const api = new FakeApi();
  api.seed.wslDistros!.find(d => d.name === "Ubuntu")!.state = "stopped";
  await expect(api.provisionTerminal("wsl:Ubuntu", ["tmux"], 80, 24, () => {})).rejects.toThrow("provision_host");
  expect(await api.ptyList()).toHaveLength(0);
});
