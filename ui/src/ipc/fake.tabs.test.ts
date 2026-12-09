import { expect, test } from "vitest";
import type { TabTarget } from "../bindings/TabTarget";
import type { WorkspaceTabs } from "../bindings/WorkspaceTabs";
import { FakeApi } from "./fake";
import { defaultSeed } from "./seed";

/**
 * The default seed's worktree sessions (`s-a1`, `s-wait`, …), plus a folder project `f` with two sessions on this PC
 * (`f-1`, `f-2`), one on WSL (`f-wsl`), one on SSH (`f-ssh`) and one in a container (`f-docker`), and `s-orphan`, a repo
 * session whose worktree row is gone.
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
  add("f-ssh", "f", "ssh:box");
  add("f-docker", "f", "docker:ctr");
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

const terminal = (session_id: string, shell?: string): TabTarget =>
  ({ session_id, kind: "terminal", target: null, ...(shell === undefined ? {} : { shell }) });
const numbers = (workspace: WorkspaceTabs) => workspace.tabs.filter(tab => tab.kind === "terminal").map(tab => tab.target);

// S-SH-4 (M27-T01): "Terminal n" takes the lowest number free in its workspace, as the core does (crates/ac-core/src/tabs.rs)
test("fake_terminal_tab_numbers_like_the_core", async () => {
  const api = workspaceApi();
  const ids: string[] = [];
  for (let n = 0; n < 3; n++) ids.push((await api.tabsOpen(terminal("s-a1"))).tabs.at(-1)!.id);
  // another workspace counts on its own
  expect(numbers(await api.tabsOpen(terminal("s-a2")))).toEqual(["1"]);
  await api.tabsClose([ids[1]!]);
  const reopened = await api.tabsOpen(terminal("s-a1"));
  expect(numbers(reopened)).toEqual(["1", "3", "2"]);
  expect(reopened.active).toBe(reopened.tabs.at(-1)!.id);
  // the sessions of a folder workspace share the numbers
  await api.tabsOpen(terminal("f-1"));
  expect(shape(await api.tabsOpen(terminal("f-2")))).toEqual([["f-1", "1", false], ["f-2", "2", false]]);
  // what the core refuses: a target, a session on an SSH host or in a container, an unknown or missing shell, a shell on another
  // kind; a WSL session gets terminal tabs (M27-T08b)
  await expect(api.tabsOpen({ ...terminal("s-a1"), target: "7" })).rejects.toThrow("[invalid]");
  expect(numbers(await api.tabsOpen(terminal("f-wsl")))).toEqual(["1"]);
  await expect(api.tabsOpen(terminal("f-ssh"))).rejects.toThrow("[local_host_required]");
  await expect(api.tabsOpen(terminal("f-docker"))).rejects.toThrow("[local_host_required]");
  await expect(api.tabsOpen(terminal("s-a1", "fish"))).rejects.toThrow("[invalid]");
  api.availableShells = { ...api.availableShells, git_bash: false };
  await expect(api.tabsOpen(terminal("s-a1", "git-bash"))).rejects.toThrow("[invalid]");
  await expect(api.tabsOpen({ ...file("s-a1", "x.rs"), shell: "cmd" })).rejects.toThrow("[invalid]");
  // the shell a tab names is kept with it
  const cmd = (await api.tabsOpen(terminal("s-a1", "cmd"))).tabs.at(-1)!;
  expect([cmd.target, cmd.shell]).toEqual(["4", "cmd"]);
  expect((await api.tabsGet()).workspaces[0]!.tabs.at(-1)!.shell).toBe("cmd");
});

// S-SH-4 (M27-T01): a terminal tab's shell starts when its view asks and ends with its tab or its session
test("fake_terminal_tab_shell_starts_on_open_and_ends_with_its_tab", async () => {
  const api = workspaceApi();
  const running = async () => (await api.ptyList()).map(pty => pty.id).filter(id => id.startsWith("tab:"));
  const closed = (await api.tabsOpen(terminal("s-a1"))).tabs.at(-1)!.id;
  const gone = (await api.tabsOpen(terminal("f-1"))).tabs.at(-1)!.id;
  expect(await running()).toEqual([]);
  let seen = "";
  const attached = await api.termOpen(closed, 80, 24, data => { seen += data; });
  expect(attached.subscription).not.toBeNull();
  await api.termWrite(closed, "dir\r");
  expect(seen).toContain("dir");
  await api.termResize(closed, 100, 30);
  await api.termAck(closed, attached.subscription!, 10);
  await api.termDetach(closed, attached.subscription!);
  await api.termOpen(gone, 80, 24, () => {});
  expect(await running()).toEqual([`tab:${closed}`, `tab:${gone}`]);
  await api.tabsClose([closed]);
  expect(await running()).toEqual([`tab:${gone}`]);
  await api.sessionDelete("f-1", false);
  expect(await running()).toEqual([]);
  await expect(api.termOpen("ghost", 80, 24, () => {})).rejects.toThrow("[not_found]");
  const own = (await api.tabsOpen(session("s-a1"))).tabs.find(tab => tab.kind === "session")!.id;
  await expect(api.termOpen(own, 80, 24, () => {})).rejects.toThrow("[invalid]");
});

test.each([
  { input: "one write", chunks: ["exit\r"] },
  { input: "separate keystrokes", chunks: ["e", "x", "i", "t", "\r"] },
])("fake_exit_in_a_terminal_tab_emits_term_ended ($input)", async ({ chunks }) => {
  const api = workspaceApi();
  const tab = (await api.tabsOpen(terminal("s-a1"))).tabs.at(-1)!;
  const ended: unknown[] = [];
  api.on("term-ended", event => ended.push(event));
  await api.termOpen(tab.id, 80, 24, () => {});
  for (const chunk of chunks) await api.termWrite(tab.id, chunk);
  expect(ended).toEqual([{ tab_id: tab.id, code: 0 }]);
  expect(await api.ptyList()).toEqual([]);
  await expect(api.termWrite(tab.id, "exit\r")).rejects.toThrow("[pty_not_attached]");
  expect(ended).toHaveLength(1);
});
