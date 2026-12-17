import { expect, test, vi } from "vitest";
import { setCurrentApi } from "../ipc/context";
import { FakeApi } from "../ipc/fake";
import { useSettings, withSettingsLoadGate } from "./settings";
import { useUi } from "./ui";
import { wireStores } from "./wire";

test("the store starts empty, holds what it is given, and follows settings-changed until wireStores is undone", async () => {
  const api = new FakeApi();
  useSettings.getState().reset();
  expect(useSettings.getState().settings).toBeNull();
  useSettings.getState().set(await api.settingsGet());
  expect(useSettings.getState().settings?.default_agent).toBe("claude");
  const off = wireStores(api);
  await api.settingsSet({ default_agent: "codex" });
  expect(useSettings.getState().settings?.default_agent).toBe("codex");
  off();
  await api.settingsSet({ default_agent: "blank" });
  expect(useSettings.getState().settings?.default_agent).toBe("codex");
});

test("a rejected settings read blocks preference writes", async () => {
  const api = new FakeApi();
  setCurrentApi(api);
  useSettings.getState().reset();
  const read = vi.spyOn(api, "settingsGet").mockRejectedValue(new Error("read failed"));
  await expect(useSettings.getState().load(api)).rejects.toThrow("read failed");
  useUi.getState().setTheme("dark");
  useUi.getState().setSidebarCollapsed(true);
  await new Promise(resolve => setTimeout(resolve, 0));
  expect(api.calls.filter(call => call.name === "settingsSet")).toEqual([]);
  expect(useUi.getState()).toMatchObject({ theme: "dark", sidebarCollapsed: true });

  read.mockRestore();
  api.seed.settings.sidebar.layout = "compact";
  await useSettings.getState().load(api);
  expect(api.seed.settings).toMatchObject({ theme: "dark", sidebar: { layout: "compact", collapsed: true } });
});

test("a pending settings load blocks replacement and replays leaf edits onto the saved settings", async () => {
  const api = new FakeApi();
  setCurrentApi(api);
  useSettings.getState().reset();
  const original = await api.settingsGet();
  let finish!: (settings: typeof original) => void;
  vi.spyOn(api, "settingsGet").mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  const gated = withSettingsLoadGate(api);
  const loading = useSettings.getState().load(gated);
  useUi.getState().setTheme("dark");
  await expect(gated.settingsSet({ sidebar: { ...original.sidebar, show_done: true } })).rejects.toThrow();
  expect(api.calls.filter(call => call.name === "settingsSet")).toEqual([]);
  finish(original);
  await loading;
  expect(api.calls.filter(call => call.name === "settingsSet")).toEqual([{ name: "settingsSet", args: [{ theme: "dark" }] }]);
});
