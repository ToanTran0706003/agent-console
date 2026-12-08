import { beforeEach, expect, test } from "vitest";
import { setCurrentApi } from "../ipc/context";
import { FakeApi } from "../ipc/fake";
import { flatten, useTabs } from "./tabs";
import { useUi } from "./ui";

let api: FakeApi;
/** The saves are serialised promises: let them all run. */
const settle = () => new Promise<void>(resolve => setTimeout(resolve, 0));
const tab = (session_id: string) => ({ session_id, pinned: false });
const open = (...ids: string[]) => { for (const id of ids) useUi.getState().openSession(id); };

beforeEach(() => {
  api = new FakeApi();
  setCurrentApi(api);
  useUi.getState().reset();
  useTabs.getState().reset();
});

// S-SH-4: every route is openSession, so it opens or selects the tab and saves the focus
test("open_session_adds_its_tab_and_saves_the_focus", async () => {
  open("s-a1", "s-run", "s-a1");
  expect(useTabs.getState().tabs).toEqual(["s-a1", "s-run"]);
  expect(useUi.getState().currentSessionId).toBe("s-a1");
  await settle();
  expect(flatten(await api.tabsGet())).toEqual({ tabs: [tab("s-a1"), tab("s-run")], focused: "s-a1" });
});

// S-SH-4: the right neighbour, else the left one
test("closing_the_current_tab_in_chat_selects_a_neighbour", async () => {
  open("s-a1", "s-run", "s-wait");
  useUi.getState().closeTab("s-wait");
  expect(useUi.getState()).toMatchObject({ view: "chat", currentSessionId: "s-run" });
  expect(useTabs.getState().tabs).toEqual(["s-a1", "s-run"]);
  await settle();
  expect(flatten(await api.tabsGet())).toEqual({ tabs: [tab("s-a1"), tab("s-run")], focused: "s-run" });
});

// S-SH-4: closing another tab changes nothing else
test("closing_another_tab_keeps_the_focus", async () => {
  open("s-a1", "s-run");
  useUi.getState().closeTab("s-a1");
  expect(useUi.getState().currentSessionId).toBe("s-run");
  await settle();
  expect(flatten(await api.tabsGet())).toEqual({ tabs: [tab("s-run")], focused: "s-run" });
});

// S-SH-4: the last tab leaves the home screen, and the core is told that no chat is on screen
test("closing_the_last_tab_shows_home_and_tells_the_core", async () => {
  open("s-run");
  api.calls.length = 0;
  useUi.getState().closeTab("s-run");
  expect(useUi.getState()).toMatchObject({ view: "chat", currentSessionId: null });
  expect(useTabs.getState().tabs).toEqual([]);
  expect(api.calls).toContainEqual({ name: "sessionFocus", args: [null] });
  await settle();
  expect(flatten(await api.tabsGet())).toEqual({ tabs: [], focused: null });
});

// S-SH-4: on the Split view or Database a closed tab never changes the screen
test("closing_the_current_tab_outside_chat_changes_no_view", async () => {
  open("s-a1", "s-run");
  useUi.getState().setView("grid");
  useUi.getState().closeTab("s-run");
  expect(useUi.getState()).toMatchObject({ view: "grid", currentSessionId: null });
  expect(useTabs.getState().tabs).toEqual(["s-a1"]);
  await settle();
  expect(flatten(await api.tabsGet())).toEqual({ tabs: [tab("s-a1")], focused: null });
});
