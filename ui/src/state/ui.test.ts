import { beforeEach, expect, test, vi } from "vitest";
import { setCurrentApi } from "../ipc/context";
import { FakeApi } from "../ipc/fake";
import { useUi } from "./ui";

let api: FakeApi;
beforeEach(() => {
  api = new FakeApi();
  setCurrentApi(api);
  useUi.setState({ theme: "system", language: "vi" });
  useUi.getState().reset();
});

test("openCreate carries the prefill and closeCreate clears it", () => {
  expect(useUi.getState().createDialog).toEqual({ open: false });
  useUi.getState().openCreate({ projectId: "a", parentId: "s-a1" });
  expect(useUi.getState().createDialog).toEqual({ open: true, projectId: "a", parentId: "s-a1" });
  useUi.getState().closeCreate();
  expect(useUi.getState().createDialog).toEqual({ open: false });
});

test("openSettings switches the view and names the section", () => {
  useUi.getState().openSettings("projects");
  expect(useUi.getState()).toMatchObject({ view: "settings", settingsSection: "projects" });
  useUi.getState().openSettings();
  expect(useUi.getState().settingsSection).toBeNull();
});

test("openDialog and closeDialog, openSession shows the chat", () => {
  useUi.getState().openDialog({ kind: "addProject", returnTo: "createWorktree" });
  expect(useUi.getState().dialog).toEqual({ kind: "addProject", returnTo: "createWorktree" });
  useUi.getState().closeDialog();
  expect(useUi.getState().dialog).toBeNull();
  useUi.getState().setView("grid");
  useUi.getState().openSession("s-a1");
  expect(useUi.getState()).toMatchObject({ view: "chat", currentSessionId: "s-a1" });
});

test("reset clears the ui state but keeps the language and theme", () => {
  useUi.setState({ language: "en", theme: "dark", view: "grid", paletteOpen: true, hostFilter: "local" });
  useUi.getState().reset();
  expect(useUi.getState()).toMatchObject({ language: "en", theme: "dark", view: "chat", paletteOpen: false, hostFilter: null });
});

test("setLanguage and setTheme change the store and save the choice", () => {
  useUi.getState().setLanguage("en");
  useUi.getState().setTheme("dark");
  expect(useUi.getState()).toMatchObject({ language: "en", theme: "dark" });
  expect(api.calls).toEqual([
    { name: "settingsSet", args: [{ language: "en" }] },
    { name: "settingsSet", args: [{ theme: "dark" }] },
  ]);
});

test("setSidebarCollapsed saves collapsed without losing the other sidebar options", async () => {
  api.seed.settings.sidebar = { group_by: "status", sort_by: "name", layout: "compact", show_done: true, collapsed: false };
  useUi.getState().setSidebarCollapsed(true);
  expect(useUi.getState().sidebarCollapsed).toBe(true);
  await vi.waitFor(() => expect(api.calls.some(c => c.name === "settingsSet")).toBe(true));
  expect(api.seed.settings.sidebar).toEqual({ group_by: "status", sort_by: "name", layout: "compact", show_done: true, collapsed: true });
});
