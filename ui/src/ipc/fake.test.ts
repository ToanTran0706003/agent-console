import { afterEach, expect, test, vi } from "vitest";
import { FakeApi } from "./fake";
import { previewFake } from "./preview";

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

test("S-SE-13 cleanup confirmation runs only the reviewed snapshot once and schedules enabled rules", async () => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date("2026-11-19T00:00:00Z"));
  const api = new FakeApi();
  await api.settingsSet({ cleanup: { ...api.seed.settings.cleanup, merged: false, unchanged: false, inactive: false } });
  expect((await api.cleanupPreview()).next_run_at).toBeNull();
  await api.settingsSet({ cleanup: { ...api.seed.settings.cleanup, unchanged: true } });
  // A worktree becoming eligible after review must survive automatic confirmation.
  const protectedSession = api.sessions.find(s => s.id === "s-a1")!;
  protectedSession.pinned = true;
  const reviewed = await api.cleanupPreview();
  expect(reviewed.next_run_at).toBe("2026-11-19T01:00:00.000Z");
  expect(reviewed.remove.length).toBeGreaterThan(0);
  protectedSession.pinned = false;
  await api.cleanupConfirmRules();
  for (let i = 0; i < 10; i++) await api.cleanupConfirmRules();
  const runs = api.seed.settings.cleanup.runs;
  expect(runs).toHaveLength(1);
  expect(runs[0]!.trigger).toBe("rule_change");
  expect(runs[0]!.removed.map(r => r.session_id)).toEqual(reviewed.remove.map(c => c.session_id));
  expect(api.sessions.some(s => s.id === protectedSession.id)).toBe(true);
});
