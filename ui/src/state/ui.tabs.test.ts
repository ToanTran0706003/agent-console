import { beforeEach, expect, test } from "vitest";
import { setCurrentApi } from "../ipc/context";
import { FakeApi } from "../ipc/fake";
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
  return { current: state.current, active: open?.tabs.find(tab => tab.id === open.active)?.session_id ?? null };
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
