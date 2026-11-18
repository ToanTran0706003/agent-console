import { afterEach, expect, test, vi } from "vitest";
import { FakeApi } from "./fake";
import { previewFake } from "./preview";

afterEach(() => vi.useRealTimers());

// S-SE-6
test("keybindings fake offers a generic path, configurable diagnostics and failures", async () => {
  const api = new FakeApi();
  expect(await api.keybindingsPath()).toBe("C:\\Users\\you\\AppData\\Roaming\\com.agentconsole.app\\keybindings.json");
  expect(await api.keybindingsReload()).toEqual({ applied: 0, invalid: [] });
  api.keybindingsReloadResult = { applied: 2, invalid: [{ action: null, binding: null, reason: "bindings must be an object" }] };
  const result = await api.keybindingsReload();
  expect(result).toEqual(api.keybindingsReloadResult);
  result.invalid.length = 0;
  expect(api.keybindingsReloadResult.invalid).toHaveLength(1);
  api.failNext("keybindingsReload", "could not read keybindings file: missing");
  await expect(api.keybindingsReload()).rejects.toThrow("could not read keybindings file: missing");
  api.failNext("keybindingsPath", "path unavailable");
  await expect(api.keybindingsPath()).rejects.toThrow("path unavailable");
  expect(api.calls.filter(call => call.name === "keybindingsReload")).toHaveLength(3);
});

test("slow preview settles fake calls after 800 ms while emitting events immediately", async () => {
  vi.useFakeTimers();
  const api = previewFake("slow");
  const seen = vi.fn();
  api.on("settings-changed", seen);
  api.failNext("settingsGet", "settings failed");
  const resolved = vi.fn();
  const rejected = vi.fn();
  const saved = api.settingsSet({ theme: "dark" }).then(resolved);
  const failed = api.settingsGet().catch(rejected);
  expect(seen).toHaveBeenCalledWith(expect.objectContaining({ theme: "dark" }));
  await vi.advanceTimersByTimeAsync(700);
  expect(resolved).not.toHaveBeenCalled();
  expect(rejected).not.toHaveBeenCalled();
  await vi.advanceTimersByTimeAsync(100);
  expect(resolved).toHaveBeenCalledWith(expect.objectContaining({ theme: "dark" }));
  expect(rejected).toHaveBeenCalledWith(new Error("settings failed"));
  await Promise.all([saved, failed]);
});

test("slow preview combines with the language query parameter", async () => {
  vi.useFakeTimers();
  const original = location.href;
  history.replaceState(null, "", "?scenario=slow&lang=en");
  try {
    const result = previewFake().settingsGet();
    await vi.advanceTimersByTimeAsync(800);
    await expect(result).resolves.toMatchObject({ language: "en" });
  } finally {
    history.replaceState(null, "", original);
  }
});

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
