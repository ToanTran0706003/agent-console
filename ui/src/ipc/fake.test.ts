import { afterEach, expect, test, vi } from "vitest";
import { FakeApi } from "./fake";
import { previewFake } from "./preview";
import { teamSeed } from "./seed";

test("fake_emits_lost_changed_on_dismiss", async () => {
  const api = new FakeApi();
  const { sessionId } = (await api.lostList())[0]!;
  const listener = vi.fn();
  api.on("lost-changed", listener);
  await api.lostDismiss(["missing", sessionId, sessionId]);
  await api.lostDismiss([sessionId]);
  expect(listener).toHaveBeenCalledExactlyOnceWith(null);
});

function lostTeamApi() {
  const seed = teamSeed();
  seed.lostEntries = ["team-lead", "team-w1", "team-w4"].map(sessionId => ({
    sessionId, hostId: "local", teamLeadId: "team-lead", reason: "app_stopped",
    foundAt: "2026-11-25T00:00:00Z", conversation: null,
  }));
  seed.settings.team.max_workers_per_session = 5;
  seed.settings.team.max_workers_global = 10;
  return new FakeApi(seed);
}

// S-UB-2
test.each(["teamStopAll", "teamRestore"] as const)("fake_%s_emits_lost_changed_with_throwing_team_listener", async operation => {
  const api = lostTeamApi();
  const listener = vi.fn();
  api.on("lost-changed", listener);
  api.on("team-changed", () => { throw new Error("team listener failed"); });
  await expect(api[operation]("team-lead")).rejects.toThrow("team listener failed");
  expect(listener).toHaveBeenCalledExactlyOnceWith(null);
});

// S-UB-2
test("fake_team_restore_emits_lost_changed_once_at_batch_end", async () => {
  const api = lostTeamApi();
  const listener = vi.fn(() => api.lostList());
  api.on("lost-changed", listener);
  await api.teamRestore("team-lead");
  expect(listener).toHaveBeenCalledExactlyOnceWith(null);
  expect(await listener.mock.results[0]!.value).toEqual([]);
  await api.teamRestore("team-lead");
  expect(listener).toHaveBeenCalledTimes(1);
});

// S-UB-2
test("fake_team_stop_emits_lost_changed_once_for_lost_workers", async () => {
  const api = lostTeamApi();
  const snapshots: ReturnType<FakeApi["lostList"]>[] = [];
  const listener = vi.fn(() => { snapshots.push(api.lostList()); });
  api.on("lost-changed", listener);
  await api.teamStopAll("team-lead");
  expect(listener).toHaveBeenCalledExactlyOnceWith(null);
  expect((await snapshots[0]!).map(entry => entry.sessionId)).toEqual(["team-lead"]);
  await api.teamStopAll("team-lead");
  expect(listener).toHaveBeenCalledTimes(1);
});

// S-UB-2
test("fake_session_sleep_emits_lost_changed_only_for_stopped_team_worker", async () => {
  const api = lostTeamApi();
  const listener = vi.fn();
  api.on("lost-changed", listener);
  await api.sessionSleep("team-w4");
  expect(listener).toHaveBeenCalledExactlyOnceWith(null);
  expect((await api.lostList()).map(entry => entry.sessionId)).toEqual(["team-lead", "team-w1"]);
  await api.sessionSleep("team-w4");
  expect(listener).toHaveBeenCalledTimes(1);
});

// S-LG-3
test("fake_ledger_draft_reuses_pending", async () => {
  const api = new FakeApi();
  const original = await api.ledgerDraft("s-ticket", false);
  expect((await api.ledgerDraft("s-ticket", false)).draft).toEqual(original.draft);
  const fresh = await api.ledgerDraft("s-ticket", true);
  expect(fresh.draft.id).not.toBe(original.draft.id);
  expect((await api.ledgerDraft("s-ticket", false)).draft).toEqual(fresh.draft);
  await api.ledgerDiscard(fresh.draft.id);
  expect((await api.ledgerDraft("s-ticket", false)).draft.id).not.toBe(fresh.draft.id);
});

// S-GL-12
test("fake_app_restart", async () => {
  const api = new FakeApi();
  await expect(api.appRestart()).resolves.toBeUndefined();
  expect(api.calls).toEqual([{ name: "appRestart", args: [] }]);
});

test("default settings are isolated between FakeApi instances", () => {
  const first = new FakeApi();
  const second = new FakeApi();
  expect(first.seed.settings.worktree.default_model).not.toBe(second.seed.settings.worktree.default_model);
  expect(first.seed.settings.cleanup.pinned).not.toBe(second.seed.settings.cleanup.pinned);
  first.seed.settings.worktree.default_model.claude = "haiku";
  first.seed.settings.cleanup.pinned.push("fixture");
  expect(second.seed.settings.worktree.default_model.claude).toBeNull();
  expect(second.seed.settings.cleanup.pinned).toEqual([]);
});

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
