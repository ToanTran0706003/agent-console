import { beforeEach, expect, test } from "vitest";
import type { TabTarget } from "../bindings/TabTarget";
import { setLanguage } from "../i18n";
import { setCurrentApi } from "../ipc/context";
import { FakeApi } from "../ipc/fake";
import { shareWorkspace } from "../test/factories";
import { useFlash } from "../ui/flash";
import { useTabs, type Workspace } from "./tabs";
import { useUi } from "./ui";

let api: FakeApi;
const store = () => useTabs.getState();
/** The strip: the open workspace's session tabs. */
const strip = () => useTabs.getState().tabs;
/** The calls run one after the other: let them all run. */
const settle = () => new Promise<void>(resolve => setTimeout(resolve, 0));
/** Opens the sessions one by one, each answered by the core before the next one, as clicks are. */
async function open(...ids: string[]) {
  for (const id of ids) {
    store().open(id);
    await settle();
  }
}
const target = (session_id: string): TabTarget => ({ session_id, kind: "session", target: null });
/** The core's tab calls (M28-T06), by name, in order. */
const writes = () => api.calls.map(call => call.name).filter(name => name !== "tabsGet" && name.startsWith("tabs"));
/** A tab id of a workspace, as its session. */
const sessionOf = (workspace: Workspace | undefined, id: string | null) => workspace?.tabs.find(tab => tab.id === id)?.session_id ?? null;
/** What the core keeps: each workspace's session tabs (`*` when pinned) and its active tab, and the open workspace. */
async function saved() {
  const state = await api.tabsGet();
  return {
    workspaces: state.workspaces.map(w => ({
      key: w.key,
      tabs: w.tabs.map(tab => `${tab.session_id}${tab.pinned ? "*" : ""}`),
      active: w.tabs.find(tab => tab.id === w.active)?.session_id ?? null,
    })),
    current: state.current,
  };
}

beforeEach(() => {
  api = new FakeApi();
  setCurrentApi(api);
  useTabs.getState().reset();
  useFlash.setState({ text: null, messages: [] });
});

// S-SH-4 (M28-T07): the strip shows the open workspace's tabs; the others stay, and come back with their workspace
test("the_strip_shows_only_the_open_workspace", async () => {
  shareWorkspace(api, ["s-a1", "s-a2"]);
  await open("s-a1", "s-a2");
  expect(strip()).toEqual(["s-a1", "s-a2"]);
  await open("s-run");
  expect(strip()).toEqual(["s-run"]);
  expect(store().current).toBe("wt:wt-s-run");
  expect(store().workspaces.map(w => w.key)).toEqual(["wt:wt-s-a1", "wt:wt-s-run"]);
  await open("s-a1");
  expect(strip()).toEqual(["s-a1", "s-a2"]);
  expect(store().current).toBe("wt:wt-s-a1");
});

// S-SH-4 (M28-T07): each workspace keeps its own active tab and order of use, here and in the core
test("each_workspace_keeps_its_active_tab_and_order_of_use", async () => {
  shareWorkspace(api, ["s-a1", "s-a2", "s-a3"]);
  await open("s-a1", "s-a3", "s-a2", "s-run");
  const [first, other] = store().workspaces;
  expect(sessionOf(first, first!.active)).toBe("s-a2");
  expect(first!.recent.map(id => sessionOf(first, id))).toEqual(["s-a2", "s-a3", "s-a1"]);
  expect(sessionOf(other, other!.active)).toBe("s-run");
  expect(await saved()).toEqual({
    workspaces: [
      { key: "wt:wt-s-a1", tabs: ["s-a1", "s-a3", "s-a2"], active: "s-a2" },
      { key: "wt:wt-s-run", tabs: ["s-run"], active: "s-run" },
    ],
    current: "wt:wt-s-run",
  });
  // back in the first workspace, Ctrl Tab's order is that workspace's own
  await open("s-a1");
  expect(store().recent).toEqual(["s-a1", "s-a2", "s-a3"]);
});

// S-SH-4 (M28-T07): closing the active tab goes back to the tab used before it, not to its neighbour
test("closing_the_active_tab_picks_the_most_recent_one", async () => {
  shareWorkspace(api, ["s-a1", "s-a2", "s-a3"]);
  await open("s-a1", "s-a2", "s-a3", "s-a1");
  expect(store().closeMany(["s-a1"])?.session_id).toBe("s-a3");
  expect(strip()).toEqual(["s-a2", "s-a3"]);
  await settle();
  expect((await saved()).workspaces).toEqual([{ key: "wt:wt-s-a1", tabs: ["s-a2", "s-a3"], active: "s-a3" }]);
  // closing a tab that is not the active one picks nothing
  expect(store().closeMany(["s-a2"])).toBeNull();
  expect(strip()).toEqual(["s-a3"]);
});

// S-SH-4 (M28-T07): the open workspace's last tab leaves no workspace open, the home screen; the others stay
test("closing_the_last_tab_leaves_no_workspace_open", async () => {
  await open("s-a1", "s-run");
  expect(store().closeMany(["s-run"])).toBeNull();
  expect(store().current).toBeNull();
  expect(strip()).toEqual([]);
  expect(store().workspaces.map(w => w.key)).toEqual(["wt:wt-s-a1"]);
  await settle();
  expect(await saved()).toEqual({ workspaces: [{ key: "wt:wt-s-a1", tabs: ["s-a1"], active: "s-a1" }], current: null });
});

// S-SH-4 (M28-T07): start-up reads every workspace and reopens the open one at its active tab; reading writes nothing
test("a rejected tabs read blocks tab mutations", async () => {
  await api.tabsOpen(target("s-a1"));
  const before = writes();
  const read = api.tabsGet.bind(api);
  api.tabsGet = async () => { throw new Error("read failed"); };
  await store().load(api);
  store().open("s-run");
  await settle();
  expect(writes()).toEqual(before);
  expect(store().loadState).toBe("error");

  api.tabsGet = read;
  await store().load(api);
  await settle();
  expect(writes()).toEqual([...before, "tabsOpen"]);
  expect((await saved()).workspaces.flatMap(w => w.tabs)).toEqual(["s-a1", "s-run"]);
});

test("load_reopens_the_open_workspace_at_its_active_tab", async () => {
  shareWorkspace(api, ["s-a1", "s-a2", "s-a3"]);
  for (const id of ["s-run", "s-a1", "s-a2", "s-a3", "s-a2"]) await api.tabsOpen(target(id));
  const before = writes().length;
  expect((await store().load(api))?.session_id).toBe("s-a2");
  expect(store().loadState).toBe("ready");
  expect(store().current).toBe("wt:wt-s-a1");
  expect(strip()).toEqual(["s-a1", "s-a2", "s-a3"]);
  expect(store().workspaces.map(w => w.key)).toEqual(["wt:wt-s-run", "wt:wt-s-a1"]);
  expect(writes()).toHaveLength(before);
  // nothing says which tab was used before the restart, so closing the active one picks its right neighbour
  expect(store().closeMany(["s-a2"])?.session_id).toBe("s-a3");
});

// S-SH-4 (M28-T07): an open workspace whose active tab went opens at its first tab; with none open, the home screen stays
test("load_opens_the_first_tab_when_the_active_one_is_gone_and_nothing_when_no_workspace_was_open", async () => {
  shareWorkspace(api, ["s-a1", "s-a2"]);
  await api.tabsOpen(target("s-a1"));
  const gone = await api.tabsOpen(target("s-a2"));
  await api.tabsClose([gone.active!]);
  expect((await store().load(api))?.session_id).toBe("s-a1");
  store().reset();
  await api.tabsActivate(null);
  expect(await store().load(api)).toBeNull();
  expect(store().current).toBeNull();
  expect(strip()).toEqual([]);
});

// S-SH-4 (M28-T07): a session opened while the read was pending wins, and the read keeps what it opened
test("load_keeps_a_session_opened_before_the_read_finished", async () => {
  await api.tabsOpen(target("s-a1"));
  store().open("s-run");
  await store().load(api);
  await settle();
  expect(store().current).toBe("wt:wt-s-run");
  expect(strip()).toEqual(["s-run"]);
  expect(store().workspaces.map(w => w.key)).toEqual(["wt:wt-s-a1", "wt:wt-s-run"]);
  expect((await saved()).current).toBe("wt:wt-s-run");
});

// S-SH-4 (M28-T07): the core answers in order, and an answer for an earlier open does not take the strip back
test("an_answer_for_an_earlier_open_does_not_take_the_strip", async () => {
  await open("s-a1");
  store().open("s-run"); // its workspace is not known until the core answers
  store().open("s-a1"); // the user went back first
  await settle();
  expect(store().current).toBe("wt:wt-s-a1");
  expect(store().workspaces.map(w => w.key)).toEqual(["wt:wt-s-a1", "wt:wt-s-run"]);
  expect((await saved()).current).toBe("wt:wt-s-a1");
});

// S-SH-4, S-SH-7 (M28-T07): every action is one call to the core, in the order of the actions
test("each_action_is_one_core_call_in_order", async () => {
  shareWorkspace(api, ["s-a1", "s-a2", "s-a3"]);
  await open("s-a1", "s-a2", "s-a3");
  api.calls.length = 0;
  store().pin("s-a3", true);
  store().move("s-a2", 1);
  expect(strip()).toEqual(["s-a3", "s-a2", "s-a1"]);
  store().closeMany(["s-a1"]);
  store().closeMany(["s-a3"]);
  store().open("s-a1");
  await settle();
  expect(writes()).toEqual(["tabsPin", "tabsMove", "tabsClose", "tabsClose", "tabsActivate", "tabsOpen"]);
  expect(strip()).toEqual(["s-a2", "s-a1"]);
  expect(await saved()).toEqual({ workspaces: [{ key: "wt:wt-s-a1", tabs: ["s-a2", "s-a1"], active: "s-a1" }], current: "wt:wt-s-a1" });
});
test("m33_partial_close_keeps_only_the_failed_terminal_and_offers_a_retry", async () => {
  const terminal: TabTarget = { session_id: "s-a1", kind: "terminal", target: null };
  const a = (await api.tabsOpen(terminal)).active!;
  const b = (await api.tabsOpen(terminal)).active!;
  await store().load(api);
  const close = api.tabsClose.bind(api);
  api.tabsClose = async ids => {
    await close(ids.filter(id => id !== b));
    throw `[io] m33.closeFailed ${JSON.stringify([b])}`;
  };
  const get = api.tabsGet.bind(api);
  api.tabsGet = async () => { throw new Error("tabs could not be read"); };
  const language = useUi.getState().languageSetting;
  setLanguage("en");
  try {
    store().close([a, b]);
    expect(store().strip).toEqual([]);
    await settle();
    expect(store().strip.map(tab => tab.id)).toEqual([b]);
    expect(store().closed.map(entry => entry.tab.id)).toEqual([a]);
    expect(useFlash.getState().messages.at(-1)).toMatchObject({
      text: "Could not stop this terminal. It is kept open so you can retry.",
      kind: "error",
    });
    api.tabsClose = close;
    api.tabsGet = get;
    store().close([b]);
    await settle();
    expect(store().strip).toEqual([]);
    expect((await api.tabsGet()).workspaces).toEqual([]);
  } finally {
    setLanguage(language);
  }
});

// S-SH-7: pin moves the tab to the end of the pinned group, unpin to the start of the rest
test("pin_moves_the_tab_to_the_end_of_the_pinned_group_and_unpin_to_the_start_of_the_rest", async () => {
  shareWorkspace(api, ["s-a1", "s-a2", "s-a3"]);
  await open("s-a1", "s-a2", "s-a3");
  store().pin("s-a3", true);
  store().pin("s-a2", true);
  expect(strip()).toEqual(["s-a3", "s-a2", "s-a1"]);
  store().pin("s-a3", false);
  expect(strip()).toEqual(["s-a2", "s-a3", "s-a1"]);
  expect(store().pinned).toEqual(new Set(["s-a2"]));
  await settle();
  expect((await saved()).workspaces[0]!.tabs).toEqual(["s-a2*", "s-a3", "s-a1"]);
});

// S-SH-7: a move stays inside its group (pinned or not)
test("move_stays_inside_its_group", async () => {
  shareWorkspace(api, ["s-a1", "s-a2", "s-a3", "s-run"]);
  await open("s-a1", "s-a2", "s-a3", "s-run");
  store().pin("s-a1", true);
  store().pin("s-a2", true);
  store().move("s-a1", 3);
  expect(strip()).toEqual(["s-a2", "s-a1", "s-a3", "s-run"]);
  store().move("s-run", 0);
  expect(strip()).toEqual(["s-a2", "s-a1", "s-run", "s-a3"]);
  await settle();
  expect((await saved()).workspaces[0]!.tabs).toEqual(["s-a2*", "s-a1*", "s-run", "s-a3"]);
});

// S-SH-4 (M28-T07): a failed call is shown, and the window reads the core again
test("a_failed_call_is_shown_and_the_core_is_read_again", async () => {
  await open("s-a1");
  api.failNext("tabsPin", "disk is full");
  store().pin("s-a1", true);
  expect(store().pinned).toEqual(new Set(["s-a1"]));
  await settle();
  expect(useFlash.getState().messages.some(message => `${message.text} ${message.detail ?? ""}`.includes("disk is full"))).toBe(true);
  expect(store().pinned).toEqual(new Set());
  expect(strip()).toEqual(["s-a1"]);
});

// S-SH-4: a deleted session leaves its workspace at once; an emptied open workspace is no longer open
test("remove_drops_a_deleted_session", async () => {
  shareWorkspace(api, ["s-a1", "s-a2"]);
  await open("s-a1", "s-a2");
  store().remove("s-a2");
  expect(strip()).toEqual(["s-a1"]);
  expect(store().recent).toEqual(["s-a1"]);
  store().remove("s-a1");
  expect(store().current).toBeNull();
  expect(store().workspaces).toEqual([]);
});

// S-SH-4 (M28-T08): start-up reopens the file tab that was active: `load` resolves with that tab, not only its session
test("load_reopens_a_file_tab", async () => {
  await api.tabsOpen(target("s-run"));
  await api.tabsOpen({ session_id: "s-run", kind: "file", target: "README.md" });
  expect(await store().load(api)).toMatchObject({ kind: "file", session_id: "s-run", target: "README.md" });
  expect(store().strip.map(tab => tab.kind)).toEqual(["session", "file"]);
});

// S-SH-7 (M28-T08): a file tab is moved and pinned by its id inside its group, as a session tab is
test("a_file_tab_moves_and_pins_by_its_id", async () => {
  await open("s-run");
  store().open("s-run", { kind: "file", target: "README.md" });
  await settle();
  const file = store().strip[1]!;
  expect(file).toMatchObject({ kind: "file", target: "README.md" });
  store().move(file.id, 0);
  expect(store().strip.map(tab => tab.kind)).toEqual(["file", "session"]);
  store().pin("s-run", true);
  expect(store().strip.map(tab => tab.kind)).toEqual(["session", "file"]);
  store().pin(file.id, true);
  expect(store().strip.map(tab => `${tab.kind}${tab.pinned ? "*" : ""}`)).toEqual(["session*", "file*"]);
  await settle();
  expect((await api.tabsGet()).workspaces[0]!.tabs.map(tab => `${tab.kind}${tab.pinned ? "*" : ""}`)).toEqual(["session*", "file*"]);
});
