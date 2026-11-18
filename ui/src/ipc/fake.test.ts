import { afterEach, expect, test, vi } from "vitest";
import { FakeApi } from "./fake";
import { previewFake } from "./preview";

// S-SE-5, S-MD-1
test("agentModels offers offline defaults and merges each agent's reported models once", async () => {
  const api = new FakeApi();
  api.seed.modelsBySession = {};
  expect((await api.agentModels("claude")).map(m => m.value)).toEqual(["default", "sonnet", "opus", "haiku"]);
  expect((await api.agentModels("codex")).map(m => m.value)).toEqual(["gpt-6-luna", "gpt-6.1-sol"]);
  expect(await api.agentModels("blank")).toEqual([]);
  const reported = { value: "new-model", display_name: "New model", supported_efforts: ["high"], default_effort: "high", is_default: false };
  const claude = api.sessions.filter(s => s.agent === "claude");
  expect(claude.length).toBeGreaterThan(1);
  for (const session of claude) api.seed.modelsBySession[session.id] = [reported, reported];
  const models = await api.agentModels("claude");
  expect(models.map(m => m.value)).toEqual(["default", "sonnet", "opus", "haiku", "new-model"]);
  expect(models.at(-1)).toEqual(reported);
  expect((await api.agentModels("codex")).some(m => m.value === "new-model")).toBe(false);
  models[0]!.value = "mutated";
  expect((await api.agentModels("claude"))[0]!.value).toBe("default");
});

afterEach(() => vi.useRealTimers());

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
