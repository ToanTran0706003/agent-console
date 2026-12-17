import { beforeEach, expect, test, vi } from "vitest";
import { setCurrentApi } from "../ipc/context";
import { FakeApi } from "../ipc/fake";
import { useSettings } from "./settings";
import { sidebarIsCollapsed, useUi } from "./ui";

let api: FakeApi;
beforeEach(() => {
  api = new FakeApi();
  setCurrentApi(api);
  useSettings.getState().reset();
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
  expect(useUi.getState().settingsSection).toBe("general");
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

test("setLanguage and setTheme change the store and save the choice", async () => {
  useUi.getState().setLanguage("en");
  useUi.getState().setTheme("dark");
  expect(useUi.getState()).toMatchObject({ language: "en", theme: "dark" });
  await vi.waitFor(() => expect(api.seed.settings).toMatchObject({ language: "en", theme: "dark" }));
});

test("sidebar reload preserves invalid bytes and applies only dirty sidebar choices to a valid read", () => {
  const widthKey = "ac.sidebar.width";
  const projectKey = "ac.sidebar.expandedProjects";
  localStorage.setItem(widthKey, "invalid");
  localStorage.setItem(projectKey, '{"unreadable": true}');
  try {
    useUi.getState().reset();
    useUi.getState().toggleProjectSessions("edited");
    useUi.getState().setSidebarWidth(330);
    useUi.getState().retrySidebarLoad();
    expect(localStorage.getItem(widthKey)).toBe("invalid");
    expect(localStorage.getItem(projectKey)).toBe('{"unreadable": true}');
    expect(useUi.getState()).toMatchObject({ sidebarWidthLoadState: "error", expandedProjectsLoadState: "error" });

    localStorage.setItem(widthKey, "290");
    localStorage.setItem(projectKey, '["saved"]');
    useUi.getState().retrySidebarLoad();
    expect(localStorage.getItem(widthKey)).toBe("330");
    expect(JSON.parse(localStorage.getItem(projectKey)!)).toEqual(["saved", "edited"]);
  } finally {
    localStorage.removeItem(widthKey);
    localStorage.removeItem(projectKey);
    useUi.getState().reset();
  }
});

test("setSidebarCollapsed saves collapsed without losing the other sidebar options", async () => {
  api.seed.settings.sidebar = { group_by: "status", sort_by: "name", layout: "compact", show_done: true, collapsed: false, hosts_collapsed: true };
  useUi.getState().setSidebarCollapsed(true);
  expect(useUi.getState().sidebarCollapsed).toBe(true);
  await vi.waitFor(() => expect(api.calls.some(c => c.name === "settingsSet")).toBe(true));
  expect(api.seed.settings.sidebar).toEqual({ group_by: "status", sort_by: "name", layout: "compact", show_done: true, collapsed: true, hosts_collapsed: true });
});

// S-DT-2
test("the Details pane defaults to Changes, and the chosen tab is kept while the pane is closed", () => {
  expect(useUi.getState()).toMatchObject({ detailsOpen: false, detailsTab: "changes" });
  useUi.getState().openDetails("changes");
  expect(useUi.getState()).toMatchObject({ detailsOpen: true, detailsTab: "changes" });
  useUi.getState().setDetailsOpen(false);
  expect(useUi.getState().detailsTab).toBe("changes");
  useUi.getState().setDetailsTab("details");
  expect(useUi.getState()).toMatchObject({ detailsOpen: false, detailsTab: "details" }); // picking a tab does not open the pane
  useUi.getState().openDetails("changes");
  useUi.getState().openDetails("changes"); // pressing the shortcut again keeps it open
  expect(useUi.getState()).toMatchObject({ detailsOpen: true, detailsTab: "changes" });
});

// S-DT-3 (M28-T08: the viewer is the diff tab on screen; opening a session shows its own tab instead)
test("a viewer takes the main area for one file's diff; any session opened shows its own tab instead, and a reset clears it", () => {
  const diff = { kind: "diff", sessionId: "s-a1", group: "changes", path: "a.txt" } as const;
  expect(useUi.getState().viewer).toBeNull();
  useUi.getState().openViewer(diff);
  expect(useUi.getState().viewer).toEqual(diff);
  useUi.getState().closeViewer();
  expect(useUi.getState().viewer).toBeNull();
  useUi.getState().openViewer(diff);
  useUi.getState().openSession("s-a1"); // the same session: the sidebar click means "show me the chat"
  expect(useUi.getState().viewer).toBeNull();
  useUi.getState().openViewer(diff);
  useUi.getState().openSession("s-run");
  expect(useUi.getState().viewer).toBeNull();
  useUi.getState().openViewer(diff);
  useUi.getState().reset();
  expect(useUi.getState().viewer).toBeNull();
});

test("the store has no chat tab any more: what a session shows follows its mode", () => {
  expect(useUi.getState()).not.toHaveProperty("chatTab");
  expect(useUi.getState()).not.toHaveProperty("setChatTab");
});

// S-VI-13, M20-T19: the database screen has one side panel, so the app sidebar is the rail while it is open unless the user pinned it open.
test("db_view_shows_app_sidebar_as_rail: the rule of sidebarIsCollapsed", () => {
  const base = { sidebarCollapsed: false, sidebarNarrow: false, sidebarPinnedOpen: false } as const;
  expect(sidebarIsCollapsed({ ...base, view: "chat" })).toBe(false);
  expect(sidebarIsCollapsed({ ...base, view: "grid" })).toBe(false);
  expect(sidebarIsCollapsed({ ...base, view: "settings" })).toBe(false);
  expect(sidebarIsCollapsed({ ...base, view: "db" })).toBe(true);
  // Pinned open (Ctrl+B in the view) keeps it open; an explicit collapse wins over the pin.
  expect(sidebarIsCollapsed({ ...base, view: "db", sidebarPinnedOpen: true })).toBe(false);
  expect(sidebarIsCollapsed({ ...base, view: "db", sidebarCollapsed: true, sidebarPinnedOpen: true })).toBe(true);
  // A narrow window keeps its own rule in every view.
  expect(sidebarIsCollapsed({ ...base, view: "chat", sidebarNarrow: true })).toBe(true);
  expect(sidebarIsCollapsed({ ...base, view: "chat", sidebarNarrow: true, sidebarPinnedOpen: true })).toBe(false);
});
