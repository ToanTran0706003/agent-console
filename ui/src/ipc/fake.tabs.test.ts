import { expect, test } from "vitest";
import type { TabTarget } from "../bindings/TabTarget";
import type { WorkspaceTabs } from "../bindings/WorkspaceTabs";
import { FakeApi } from "./fake";
import { defaultSeed } from "./seed";

/**
 * The default seed's worktree sessions (`s-a1`, `s-wait`, …), plus a folder project `f` with two sessions on this PC
 * (`f-1`, `f-2`) and one on WSL (`f-wsl`), and `s-orphan`, a repo session whose worktree row is gone.
 */
function workspaceApi(): FakeApi {
  const seed = defaultSeed();
  const base = seed.sessions[0]!;
  seed.projects.push({ ...structuredClone(seed.projects[1]!), id: "f", name: "Folder", kind: "folder", repos: [] });
  const add = (id: string, project_id: string, host_id = "local") =>
    seed.sessions.push({ ...structuredClone(base), id, project_id, host_id, worktree: null, cwd: "C:\\f" });
  add("f-1", "f");
  add("f-2", "f");
  add("f-wsl", "f", "wsl:Ubuntu");
  add("s-orphan", "b");
  return new FakeApi(seed);
}

const session = (session_id: string): TabTarget => ({ session_id, kind: "session", target: null });
const file = (session_id: string, path: string): TabTarget => ({ session_id, kind: "file", target: path });
const shape = (workspace: WorkspaceTabs) => workspace.tabs.map(tab => [tab.session_id, tab.target, tab.pinned]);

// S-SH-4: the FakeApi computes the workspace key as the core does (crates/ac-core/src/tabs.rs)
test("fake_workspace_keys_follow_the_worktree_the_folder_project_and_the_host", async () => {
  const api = workspaceApi();
  const key = async (id: string) => (await api.tabsOpen(session(id))).key;
  expect(await key("s-a1")).toBe("wt:wt-s-a1");
  expect(await key("s-wait")).toBe("wt:wt-s-wait");
  expect(await key("f-1")).toBe("dir:f@local");
  expect(await key("f-2")).toBe("dir:f@local");
  expect(await key("f-wsl")).toBe("dir:f@wsl:Ubuntu");
  expect(await key("s-orphan")).toBe("s:s-orphan");
});

// S-SH-4: open adds a tab once and opens its workspace; each workspace keeps its active tab
test("fake_tabs_open_once_and_each_workspace_keeps_its_active_tab", async () => {
  const api = workspaceApi();
  expect(await api.tabsGet()).toEqual({ workspaces: [], current: null });
  const a1 = (await api.tabsOpen(session("s-a1"))).tabs[0]!.id;
  const opened = await api.tabsOpen(file("s-a1", "src/main.rs"));
  expect(shape(opened)).toEqual([["s-a1", null, false], ["s-a1", "src/main.rs", false]]);
  expect(opened.active).toBe(opened.tabs[1]!.id);
  expect((await api.tabsOpen(session("s-a1"))).tabs).toHaveLength(2);
  await api.tabsOpen(session("f-1"));
  await api.tabsOpen(session("f-2"));
  const state = await api.tabsGet();
  expect(state.workspaces.map(w => w.key)).toEqual(["wt:wt-s-a1", "dir:f@local"]);
  expect(state.current).toBe("dir:f@local");
  expect(state.workspaces[0]!.active).toBe(a1);
  expect(state.workspaces.every(w => w.last_visit !== null)).toBe(true);
  // activate opens a tab's workspace; null leaves none open
  expect((await api.tabsActivate(a1))!.key).toBe("wt:wt-s-a1");
  expect((await api.tabsGet()).current).toBe("wt:wt-s-a1");
  expect(await api.tabsActivate(null)).toBeNull();
  expect((await api.tabsGet()).current).toBeNull();
});

// S-SH-4: close removes tabs; a workspace left with none is no longer open
test("fake_tabs_close_and_an_emptied_workspace_goes", async () => {
  const api = workspaceApi();
  const a1 = (await api.tabsOpen(session("s-a1"))).tabs[0]!.id;
  const readme = (await api.tabsOpen(file("s-a1", "README.md"))).tabs[1]!.id;
  const f1 = (await api.tabsOpen(session("f-1"))).tabs[0]!.id;
  await api.tabsClose([readme, "ghost"]);
  let state = await api.tabsGet();
  expect(state.workspaces[0]!.tabs.map(tab => tab.id)).toEqual([a1]);
  expect(state.workspaces[0]!.active).toBeNull();
  await api.tabsClose([f1]);
  state = await api.tabsGet();
  expect(state.workspaces.map(w => w.key)).toEqual(["wt:wt-s-a1"]);
  expect(state.current).toBeNull();
});

// S-SH-7: pinned tabs first, moves inside their group, only the tab's workspace changes
test("fake_tabs_pin_and_move_inside_their_workspace", async () => {
  const api = workspaceApi();
  const ids: string[] = [];
  for (const path of ["1", "2", "3", "4"]) ids.push((await api.tabsOpen(file("s-a1", path))).tabs.at(-1)!.id);
  await api.tabsOpen(session("f-1"));
  await api.tabsOpen(session("f-2"));
  const targets = (workspace: WorkspaceTabs) => workspace.tabs.map(tab => tab.target);
  expect(targets(await api.tabsPin(ids[2]!, true))).toEqual(["3", "1", "2", "4"]);
  await api.tabsPin(ids[1]!, true);
  expect(targets(await api.tabsPin(ids[2]!, false))).toEqual(["2", "3", "1", "4"]);
  expect(targets(await api.tabsMove(ids[1]!, 3))).toEqual(["2", "3", "1", "4"]);
  expect(targets(await api.tabsMove(ids[3]!, 0))).toEqual(["2", "4", "3", "1"]);
  const state = await api.tabsGet();
  expect(targets(state.workspaces[0]!)).toEqual(["2", "4", "3", "1"]);
  expect(shape(state.workspaces[1]!)).toEqual([["f-1", null, false], ["f-2", null, false]]);
});

// S-SH-4: what the core refuses, and a failed call changes nothing
test("fake_tabs_refuse_what_the_core_refuses", async () => {
  const api = workspaceApi();
  await expect(api.tabsOpen(session("ghost"))).rejects.toThrow("[not_found]");
  await expect(api.tabsOpen({ session_id: "s-a1", kind: "session", target: "x" })).rejects.toThrow("[invalid]");
  await expect(api.tabsOpen({ session_id: "s-a1", kind: "diff", target: null })).rejects.toThrow("[invalid]");
  await expect(api.tabsOpen(file("s-a1", ""))).rejects.toThrow("[invalid]");
  await expect(api.tabsPin("ghost", true)).rejects.toThrow("[not_found]");
  await expect(api.tabsMove("ghost", 0)).rejects.toThrow("[not_found]");
  await expect(api.tabsActivate("ghost")).rejects.toThrow("[not_found]");
  api.failNext("tabsOpen", "disk is full");
  await expect(api.tabsOpen(session("s-a1"))).rejects.toThrow("disk is full");
  expect(await api.tabsGet()).toEqual({ workspaces: [], current: null });
});

// S-SH-4: a tab never outlives its session
test("fake_deleting_a_session_removes_its_tabs", async () => {
  const api = workspaceApi();
  await api.tabsOpen(session("s-a1"));
  await api.tabsOpen(file("s-a1", "x.rs"));
  await api.tabsOpen(session("f-1"));
  await api.sessionDelete("s-a1", false);
  const state = await api.tabsGet();
  expect(state.workspaces.map(w => w.key)).toEqual(["dir:f@local"]);
  expect(state.current).toBe("dir:f@local");
});
