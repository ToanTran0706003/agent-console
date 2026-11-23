import { expect, it } from "vitest";
import { FakeApi } from "./fake";

// S-OPS-3
it("fake_wsl_list_start_stop", async () => {
  const api = new FakeApi();
  const rows = await api.wslDistros();
  expect(rows).toHaveLength(2);
  const running = rows.find(d => d.state === "running")!;
  const stopped = rows.find(d => d.state === "stopped")!;
  await expect(api.wslStop(stopped.name, 0, null)).rejects.toThrow("distro_not_running");
  expect(running.sessions).toBe(2);
  await expect(api.wslStart("-x")).rejects.toThrow("distro_name");
  await expect(api.wslStart("missing")).rejects.toThrow("distro");
  await expect(api.wslStart(running.name)).rejects.toThrow("distro_not_stopped");
  await api.wslStart(stopped.name);
  expect((await api.wslDistros()).find(d => d.name === stopped.name)?.state).toBe("running");
  await expect(api.wslStop(running.name, 1, null)).rejects.toThrow("count_changed");
  await api.wslStop(running.name, 2, null);
  expect((await api.wslDistros()).find(d => d.name === running.name)?.state).toBe("stopped");
  await expect(api.wslStop(running.name, 2, null)).rejects.toThrow("distro_not_running");
  rows[0]!.sessions = 999;
  expect((await api.wslDistros())[0]!.sessions).toBe(2);
});
