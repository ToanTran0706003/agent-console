import { expect, test, vi } from "vitest";
import { setCurrentApi } from "../ipc/context";
import { FakeApi } from "../ipc/fake";
import { useSettings } from "./settings";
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
  vi.spyOn(api, "settingsGet").mockRejectedValue(new Error("read failed"));
  await expect(api.settingsGet()).rejects.toThrow("read failed");
  useUi.getState().setTheme("dark");
  useUi.getState().setSidebarCollapsed(true);
  await new Promise(resolve => setTimeout(resolve, 0));
  expect(api.calls.filter(call => call.name === "settingsSet")).toEqual([]);
});
