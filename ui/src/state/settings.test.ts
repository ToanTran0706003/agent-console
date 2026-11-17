import { expect, test } from "vitest";
import { FakeApi } from "../ipc/fake";
import { useSettings } from "./settings";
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
