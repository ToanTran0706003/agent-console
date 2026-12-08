import { beforeEach, expect, test } from "vitest";
import { setCurrentApi } from "../ipc/context";
import { FakeApi } from "../ipc/fake";
import type { TabRef } from "../bindings/TabRef";
import { shareWorkspace } from "../test/factories";
import { useTabs } from "./tabs";
import { useUi } from "./ui";

let api: FakeApi;
/** The calls run one after the other: let them all run. */
const settle = () => new Promise<void>(resolve => setTimeout(resolve, 0));
/** Opens the sessions as clicks do: each one answered by the core before the next. */
async function open(...ids: string[]) {
  for (const id of ids) {
    useUi.getState().openSession(id);
    await settle();
  }
}
/** The open workspace and its active tab, as the core keeps them. */
async function saved() {
  const state = await api.tabsGet();
  const open = state.workspaces.find(w => w.key === state.current);
  const active = open?.tabs.find(tab => tab.id === open.active);
  return { current: state.current, active: active ? label(active) : null };
}
/** A tab as these tests name it: its session for a session tab, else `kind:target`. */
const label = (tab: TabRef) => (tab.kind === "session" ? tab.session_id : `${tab.kind}:${tab.target}`);
/** The open workspace's tabs of every kind, in the order of the strip. */
const strip = () => useTabs.getState().strip.map(label);
const README = { kind: "file", sessionId: "s-run", path: "README.md" } as const;
const REPORT = { kind: "diff", sessionId: "s-run", group: "changes", path: "src/queries/report.sql" } as const;
/** Opens a file or a diff as the tree and the Changes list do, answered by the core before the next action. */
async function view(viewer: typeof README | typeof REPORT) {
  useUi.getState().openViewer(viewer);
  await settle();
}

beforeEach(() => {
  api = new FakeApi();
  setCurrentApi(api);
  useUi.getState().reset();
  useTabs.getState().reset();
});

// S-SH-4 (M28-T07): every route is openSession: it opens the session's workspace at its tab, and nothing sleeps
test("open_session_opens_its_workspace_and_sleeps_nothing", async () => {
  shareWorkspace(api, ["s-a1", "s-a2"]);
  await open("s-a1", "s-run", "s-a2");
  expect(useTabs.getState().tabs).toEqual(["s-a1", "s-a2"]);
  expect(useUi.getState().currentSessionId).toBe("s-a2");
  expect(await saved()).toEqual({ current: "wt:wt-s-a1", active: "s-a2" });
  expect(api.calls.some(call => call.name === "sessionSleep")).toBe(false);
});

// S-SH-4 (M28-T07): closing the open session's tab shows the tab used before it
test("closing_the_current_tab_in_chat_shows_the_most_recent_one", async () => {
  shareWorkspace(api, ["s-a1", "s-a2", "s-a3"]);
  await open("s-a1", "s-a2", "s-a3", "s-a1");
  useUi.getState().closeTab("s-a1");
  expect(useUi.getState()).toMatchObject({ view: "chat", currentSessionId: "s-a3" });
  expect(useTabs.getState().tabs).toEqual(["s-a2", "s-a3"]);
  await settle();
  expect(await saved()).toEqual({ current: "wt:wt-s-a1", active: "s-a3" });
});

// S-SH-4: closing another tab changes nothing else
test("closing_another_tab_keeps_the_focus", async () => {
  shareWorkspace(api, ["s-a1", "s-a2"]);
  await open("s-a1", "s-a2");
  useUi.getState().closeTab("s-a1");
  expect(useUi.getState().currentSessionId).toBe("s-a2");
  await settle();
  expect(await saved()).toEqual({ current: "wt:wt-s-a1", active: "s-a2" });
});

// S-SH-4 (M28-T07): the workspace's last tab leaves the home screen, even with other workspaces open; the core is told no chat is on screen
test("closing_the_last_tab_shows_home_and_tells_the_core", async () => {
  await open("s-a1", "s-run");
  api.calls.length = 0;
  useUi.getState().closeTab("s-run");
  expect(useUi.getState()).toMatchObject({ view: "chat", currentSessionId: null });
  expect(useTabs.getState().tabs).toEqual([]);
  expect(useTabs.getState().current).toBeNull();
  expect(api.calls).toContainEqual({ name: "sessionFocus", args: [null] });
  await settle();
  expect(await saved()).toEqual({ current: null, active: null });
});

// S-SH-4: on the Split view or Database a closed tab never changes the screen
test("closing_the_current_tab_outside_chat_changes_no_view", async () => {
  shareWorkspace(api, ["s-a1", "s-a2"]);
  await open("s-a1", "s-a2");
  useUi.getState().setView("grid");
  useUi.getState().closeTab("s-a2");
  expect(useUi.getState()).toMatchObject({ view: "grid", currentSessionId: null });
  expect(useTabs.getState().tabs).toEqual(["s-a1"]);
  await settle();
  expect(await saved()).toEqual({ current: "wt:wt-s-a1", active: "s-a1" });
});

// S-DT-7, S-DT-3 (M28-T08): a file and a diff open as tabs of their session's workspace, once each, and show in the main area.
// A diff's target is `<group>:<path>`, the Changes group it came from.
test("a_file_and_a_diff_open_as_tabs_of_their_workspace", async () => {
  await open("s-run");
  await view(README);
  await view(REPORT);
  await view(README);
  expect(strip()).toEqual(["s-run", "file:README.md", "diff:changes:src/queries/report.sql"]);
  expect(useTabs.getState().tabs).toEqual(["s-run"]);
  expect(useUi.getState()).toMatchObject({ view: "chat", currentSessionId: "s-run", viewer: README });
  expect(await saved()).toEqual({ current: "wt:wt-s-run", active: "file:README.md" });
});

// S-SH-4, S-DT-3 (M28-T08): opening a session shows its own tab and keeps the file tabs; they survive a workspace switch
test("opening_a_session_keeps_its_file_tabs_across_a_workspace_switch", async () => {
  await open("s-run");
  await view(README);
  await open("s-a1");
  expect(strip()).toEqual(["s-a1"]);
  await open("s-run");
  expect(strip()).toEqual(["s-run", "file:README.md"]);
  expect(useUi.getState()).toMatchObject({ currentSessionId: "s-run", viewer: null });
  useUi.getState().openTab(useTabs.getState().strip[1]!);
  expect(useUi.getState()).toMatchObject({ currentSessionId: "s-run", viewer: README });
  await settle();
  expect(await saved()).toEqual({ current: "wt:wt-s-run", active: "file:README.md" });
});

// S-SH-4, S-GL-4 (M28-T08): closing the file tab on screen (Ctrl W) shows the tab used before it; no session sleeps
test("closing_a_file_tab_shows_the_tab_used_before_it_and_sleeps_nothing", async () => {
  await open("s-run");
  await view(REPORT);
  await view(README);
  useUi.getState().closeViewer();
  expect(strip()).toEqual(["s-run", "diff:changes:src/queries/report.sql"]);
  expect(useUi.getState().viewer).toEqual(REPORT);
  useUi.getState().closeViewer();
  expect(strip()).toEqual(["s-run"]);
  expect(useUi.getState()).toMatchObject({ currentSessionId: "s-run", viewer: null });
  await settle();
  expect(await saved()).toEqual({ current: "wt:wt-s-run", active: "s-run" });
  expect(api.calls.some(call => call.name === "sessionSleep")).toBe(false);
});

// S-SH-4 (M28-T08): a session tab closed under a file tab leaves the file on screen; a closed session tab can hand over to a file tab
test("closing_a_session_tab_keeps_its_file_tabs", async () => {
  await open("s-run");
  await view(README);
  useUi.getState().closeTab("s-run");
  expect(strip()).toEqual(["file:README.md"]);
  expect(useUi.getState()).toMatchObject({ currentSessionId: "s-run", viewer: README });
  await open("s-run");
  useUi.getState().closeTab("s-run");
  expect(useUi.getState()).toMatchObject({ currentSessionId: "s-run", viewer: README });
});
