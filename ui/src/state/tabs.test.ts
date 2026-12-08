import { beforeEach, expect, test } from "vitest";
import { setCurrentApi } from "../ipc/context";
import { FakeApi } from "../ipc/fake";
import { defaultSeed } from "../ipc/seed";
import { useFlash } from "../ui/flash";
import { flatten, useTabs } from "./tabs";

let api: FakeApi;
const ids = () => useTabs.getState().tabs;
/** The saves are serialised promises: let them all run. */
const settle = () => new Promise<void>(resolve => setTimeout(resolve, 0));
const tab = (session_id: string, pinned = false) => ({ session_id, pinned });
/** The core's write calls (M28-T06), by name, in order. */
const writes = () => api.calls.map(call => call.name).filter(name => name !== "tabsGet" && name.startsWith("tabs"));

/** What the last run left: these session tabs, in order, and `focused` (or none) with the focus. */
async function lastRun(ids: string[], focused: string | null) {
  const tabs = new Map<string, string>();
  for (const id of ids) tabs.set(id, (await api.tabsOpen({ session_id: id, kind: "session", target: null })).tabs.find(t => t.session_id === id)!.id);
  await api.tabsActivate(focused === null ? null : tabs.get(focused)!);
}

beforeEach(() => {
  api = new FakeApi();
  setCurrentApi(api);
  useTabs.getState().reset();
  useFlash.setState({ text: null, messages: [] });
});

// S-SH-7
test("pin_moves_the_tab_to_the_end_of_the_pinned_group_and_unpin_to_the_start_of_the_rest", async () => {
  const store = useTabs.getState();
  for (const id of ["s-a1", "s-wait", "s-run"]) store.open(id);
  store.pin("s-run", true);
  store.pin("s-wait", true);
  expect(ids()).toEqual(["s-run", "s-wait", "s-a1"]);
  store.pin("s-run", false);
  expect(ids()).toEqual(["s-wait", "s-run", "s-a1"]);
  store.save("s-run");
  await settle();
  expect(flatten(await api.tabsGet())).toEqual({ tabs: [tab("s-wait", true), tab("s-run"), tab("s-a1")], focused: "s-run" });
  store.reset();
  await store.load(api);
  expect(useTabs.getState().pinned).toEqual(new Set(["s-wait"]));
});

// S-SH-7
test("move_stays_inside_its_group", () => {
  const store = useTabs.getState();
  for (const id of ["a", "b", "c", "d"]) store.open(id);
  store.pin("a", true);
  store.pin("b", true);
  store.move("a", 3);
  expect(ids()).toEqual(["b", "a", "c", "d"]);
  store.move("d", 0);
  expect(ids()).toEqual(["b", "a", "d", "c"]);
});

// S-SH-7: skip all tabs that go away before looking for the right neighbour.
test("close_many_returns_the_next_tab_to_select", () => {
  const store = useTabs.getState();
  for (const id of ["a", "b", "c", "d", "e"]) store.open(id);
  store.pin("a", true);
  expect(store.closeMany(["c", "d"])).toBe("e");
  expect(ids()).toEqual(["a", "b", "e"]);
  expect(useTabs.getState().recent).toEqual(["e", "b", "a"]);
  expect(store.closeMany(["e"])).toBe("b");
});

// S-SH-4
test("tabs_open_at_the_end_and_never_twice", () => {
  const { open } = useTabs.getState();
  open("s-a1");
  open("s-wait");
  open("s-a1");
  expect(ids()).toEqual(["s-a1", "s-wait"]);
});

// S-SH-4: the right neighbour, else the left one, else none
test("closing_picks_the_right_neighbour_then_the_left_then_none", () => {
  const store = useTabs.getState();
  for (const id of ["s-a1", "s-wait", "s-run"]) store.open(id);
  expect(store.close("s-wait")).toBe("s-run");
  expect(ids()).toEqual(["s-a1", "s-run"]);
  expect(store.close("s-run")).toBe("s-a1");
  expect(store.close("s-a1")).toBeNull();
  expect(ids()).toEqual([]);
  // an id that is not a tab changes nothing and picks nothing
  expect(store.close("s-gone")).toBeNull();
});

// S-SH-4: Ctrl Tab goes by use, not by place
test("recent_order_follows_use", () => {
  const store = useTabs.getState();
  for (const id of ["a", "b", "c"]) store.open(id);
  store.open("a");
  expect(useTabs.getState().recent).toEqual(["a", "c", "b"]);
  store.close("c");
  expect(useTabs.getState().recent).toEqual(["a", "b"]);
});

// S-SH-4
test("load_restores_tabs_and_returns_the_focused_one", async () => {
  await lastRun(["s-a1", "s-wait"], "s-wait");
  const before = writes().length;
  const focused = await useTabs.getState().load(api);
  expect(ids()).toEqual(["s-a1", "s-wait"]);
  expect(focused).toBe("s-wait");
  expect(useTabs.getState().loaded).toBe(true);
  // nothing saved yet: the read is not a change
  expect(writes()).toHaveLength(before);
});

// S-SH-4: a tab opened while the read was pending stays, after the restored ones
test("load_keeps_tabs_opened_before_the_read_finished", async () => {
  useTabs.getState().open("s-run");
  await lastRun(["s-a1", "s-wait"], "s-a1");
  await useTabs.getState().load(api);
  expect(ids()).toEqual(["s-a1", "s-wait", "s-run"]);
  expect(useTabs.getState().recent[0]).toBe("s-run");
});

// S-SH-4: every save sends the core what changed, in the order the actions happened
test("every_change_is_saved_in_order", async () => {
  const store = useTabs.getState();
  store.open("s-a1");
  store.save("s-a1");
  store.open("s-wait");
  store.save("s-wait");
  store.close("s-a1");
  store.save("s-wait");
  await settle();
  expect(writes()).toEqual(["tabsOpen", "tabsOpen", "tabsClose"]);
  expect(flatten(await api.tabsGet())).toEqual({ tabs: [tab("s-wait")], focused: "s-wait" });
});

// S-SH-4: a failed save is toasted, and the next action's save sends what is still missing
test("a_failed_save_is_toasted_and_the_next_one_still_runs", async () => {
  const store = useTabs.getState();
  store.open("s-a1");
  api.failNext("tabsOpen", "disk is full");
  store.save("s-a1");
  await settle();
  expect(useFlash.getState().messages.some(message => message.text.includes("disk is full") || message.detail?.includes("disk is full"))).toBe(true);
  store.open("s-wait");
  store.save("s-wait");
  await settle();
  expect(flatten(await api.tabsGet())).toEqual({ tabs: [tab("s-a1"), tab("s-wait")], focused: "s-wait" });
});

// S-SH-7: a move inside one workspace reaches the core (M28-T06: the core keeps the order per workspace)
test("a_move_inside_a_workspace_reaches_the_core", async () => {
  const seed = defaultSeed();
  const [a1, a2] = ["s-a1", "s-a2"].map(id => seed.sessions.find(session => session.id === id)!);
  a2!.worktree = a1!.worktree; // two sessions of one worktree share its workspace
  api = new FakeApi(seed);
  setCurrentApi(api);
  const store = useTabs.getState();
  for (const id of ["s-a1", "s-a2", "s-run"]) store.open(id);
  store.save("s-run");
  store.move("s-a2", 0);
  store.save("s-run");
  await settle();
  expect(writes()).toContain("tabsMove");
  expect(flatten(await api.tabsGet())).toEqual({ tabs: [tab("s-a2"), tab("s-a1"), tab("s-run")], focused: "s-run" });
});

// S-SH-4: a deleted session leaves the strip at once
test("remove_drops_a_deleted_session", () => {
  const store = useTabs.getState();
  for (const id of ["s-a1", "s-wait"]) store.open(id);
  store.remove("s-a1");
  expect(ids()).toEqual(["s-wait"]);
  expect(useTabs.getState().recent).toEqual(["s-wait"]);
});
