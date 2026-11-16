import { expect, test, vi } from "vitest";
import { FakeApi } from "./fake";

test("settingsSet merges, logs the call and emits settings-changed", async () => {
  const api = new FakeApi();
  const seen = vi.fn();
  const off = api.on("settings-changed", seen);
  const s = await api.settingsSet({ theme: "dark" });
  expect(s.theme).toBe("dark");
  expect(s.language).toBe("vi");
  expect(seen).toHaveBeenCalledWith(expect.objectContaining({ theme: "dark" }));
  expect(api.calls.map(c => c.name)).toContain("settingsSet");
  off();
  await api.settingsSet({ theme: "light" });
  expect(seen).toHaveBeenCalledTimes(1);
});

test("settingsSet keeps absent keys and clears a path with null, like the Rust side", async () => {
  const api = new FakeApi();
  await api.settingsSet({ claude_path: "C:\\x\\claude.exe", theme: "dark" });
  const s = await api.settingsSet({ claude_path: null, language: undefined });
  expect(s.claude_path).toBeNull();
  expect(s.theme).toBe("dark");
  expect(s.language).toBe("vi");
});

test("pickFolder returns the configured folder", async () => {
  const api = new FakeApi();
  api.nextFolder = "C:\\code\\demo";
  expect(await api.pickFolder()).toBe("C:\\code\\demo");
});
