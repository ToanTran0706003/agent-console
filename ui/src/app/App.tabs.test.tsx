import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { expect, test } from "vitest";
import type { TabTarget } from "../bindings/TabTarget";
import { FakeApi } from "../ipc/fake";
import { defaultSeed } from "../ipc/seed";
import { useSessions } from "../state/sessions";
import { useTabs } from "../state/tabs";
import { useUi } from "../state/ui";
import { shareWorkspace } from "../test/factories";
import { renderWithApi } from "../test/render";
import App from "./App";

const target = (session_id: string): TabTarget => ({ session_id, kind: "session", target: null });
/** What the last run left: these session tabs, opened in this order (the last one is the open workspace's active tab). */
async function lastRun(api: FakeApi, ids: string[]) {
  for (const id of ids) await api.tabsOpen(target(id));
}
/** The strip as drawn: its tabs' sessions, and the selected one. */
const strip = () => screen.queryAllByRole("tab").map(tab => tab.getAttribute("data-tab-session"));
const selected = () => screen.queryAllByRole("tab").find(tab => tab.getAttribute("aria-selected") === "true")?.getAttribute("data-tab-session") ?? null;
const card = (id: string) => document.querySelector<HTMLButtonElement>(`nav.sidebar button[data-session-id="${id}"]`);
/** The calls that end or start a session's process. */
const processCalls = (api: FakeApi) => api.calls.filter(call => /^session(Sleep|Wake|Restart)$/.test(call.name)).map(call => call.name);

async function ready(api: FakeApi) {
  renderWithApi(<App />, api);
  await screen.findByRole("navigation");
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  await waitFor(() => expect(useTabs.getState().loadState).toBe("ready"));
}

// S-SH-4 (M28-T07): start-up reopens the workspace that was open, at its active tab, shows only its tabs, and wakes nothing
test("startup_reopens_the_open_workspace_and_wakes_nothing", async () => {
  const api = new FakeApi();
  shareWorkspace(api, ["s-sleep", "s-exit"]);
  await lastRun(api, ["s-run", "s-sleep", "s-exit", "s-sleep"]);
  await ready(api);
  await waitFor(() => expect(useUi.getState().currentSessionId).toBe("s-sleep"));
  expect(useUi.getState().view).toBe("chat");
  await waitFor(() => expect(strip()).toEqual(["s-sleep", "s-exit"]));
  expect(selected()).toBe("s-sleep");
  expect(useSessions.getState().byId["s-sleep"]!.state).toBe("sleeping");
  expect(processCalls(api)).toEqual([]);
  // the other workspace is kept, to come back to
  expect(useTabs.getState().workspaces.map(w => w.key)).toEqual(["wt:wt-s-run", "wt:wt-s-sleep"]);
});

// S-SH-4 (M28-T07): a workspace whose sessions are gone is not reopened: the home screen shows, and the others stay
test("a_workspace_that_no_longer_exists_is_not_reopened", async () => {
  const api = new FakeApi();
  await lastRun(api, ["s-a1", "s-run"]);
  await api.sessionDelete("s-run", false);
  await ready(api);
  expect(useUi.getState().currentSessionId).toBeNull();
  expect(await screen.findByTestId("shell-empty")).toBeInTheDocument();
  expect(strip()).toEqual([]);
  expect(useTabs.getState().workspaces.map(w => w.key)).toEqual(["wt:wt-s-a1"]);
});

// S-SH-4: no workspace was open, so the home screen stays
test("no_open_workspace_leaves_the_home_screen", async () => {
  const api = new FakeApi();
  await lastRun(api, ["s-a1"]);
  await api.tabsActivate(null);
  await ready(api);
  expect(useUi.getState().currentSessionId).toBeNull();
  expect(strip()).toEqual([]);
  expect(await screen.findByTestId("shell-empty")).toBeInTheDocument();
});

// S-SH-4 (M28-T07): a session the user opened while the read was still pending wins, and what the last run left is kept
test("a_session_opened_before_the_read_finishes_keeps_the_focus", async () => {
  const api = new FakeApi();
  await lastRun(api, ["s-a1"]);
  const read = api.tabsGet.bind(api);
  let release!: () => void;
  const gate = new Promise<void>(resolve => { release = resolve; });
  api.tabsGet = async () => { await gate; return read(); };
  renderWithApi(<App />, api);
  await screen.findByRole("navigation");
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  act(() => useUi.getState().openSession("s-run"));
  release();
  await waitFor(() => expect(useTabs.getState().loadState).toBe("ready"));
  await waitFor(() => expect(strip()).toEqual(["s-run"]));
  expect(useUi.getState().currentSessionId).toBe("s-run");
  expect(useTabs.getState().workspaces.map(w => w.key)).toEqual(["wt:wt-s-a1", "wt:wt-s-run"]);
  await waitFor(async () => expect((await read()).current).toBe("wt:wt-s-run"));
});

// S-SH-4: a failed read leaves the app usable with no tab, and says so
test("a_failed_read_leaves_the_app_usable_and_says_so", async () => {
  const api = new FakeApi();
  api.failNext("tabsGet", "the saved tabs are unreadable");
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("navigation");
  expect(useTabs.getState().loadState).toBe("error");
  expect(strip()).toEqual([]);
  expect(useUi.getState().currentSessionId).toBeNull();
  act(() => useUi.getState().openSession("s-a1"));
  expect(api.calls.some(call => call.name === "tabsOpen")).toBe(false);
  await user.click(await screen.findByRole("button", { name: "Thử đọc lại" }));
  await waitFor(() => expect(strip()).toEqual(["s-a1"]));
});

// S-SH-4: a card restores its workspace's active tab; a Split view pane opens its own session. Nothing sleeps.
test("a_sidebar_pick_opens_its_workspace_and_sleeps_nothing", async () => {
  const api = new FakeApi();
  shareWorkspace(api, ["s-a1", "s-a2"]);
  await ready(api);
  act(() => useUi.getState().openSession("s-a2"));
  await waitFor(() => expect(strip()).toEqual(["s-a2"]));
  fireEvent.click(card("s-a1")!);
  expect(strip()).toEqual(["s-a2"]);
  expect(selected()).toBe("s-a2");
  act(() => useUi.getState().openSession("s-a1"));
  await waitFor(() => expect(strip()).toEqual(["s-a2", "s-a1"]));
  fireEvent.click(card("s-run")!);
  await waitFor(() => expect(strip()).toEqual(["s-run"]));
  expect(card("s-run")).toHaveAttribute("aria-current", "true");
  // Split view's "o" opens its selected pane's session (the first one) and so its workspace
  act(() => useUi.getState().setView("grid"));
  await screen.findAllByRole("group");
  fireEvent.keyDown(window, { key: "o", code: "KeyO" });
  await waitFor(() => expect(strip()).toEqual(["s-perm"]));
  expect(useUi.getState()).toMatchObject({ view: "chat", currentSessionId: "s-perm" });
  fireEvent.click(card("s-a2")!);
  await waitFor(() => expect(strip()).toEqual(["s-a2", "s-a1"]));
  expect(selected()).toBe("s-a1");
  expect(card("s-a1")).toHaveAttribute("aria-current", "true");
  expect(card("s-run")).not.toHaveAttribute("aria-current");
  expect(processCalls(api)).toEqual([]);
});

// S-SH-4: a folder project's sessions on one host share one workspace but keep one card each, so a session's card shows
// that session, not the workspace's last tab when that tab is another session's (the owner, 09/12/2026: a click on a card
// seemed to do nothing). A file tab of the same session is still where its card goes back to.
test("a_session_card_of_a_folder_project_shows_its_own_session", async () => {
  const seed = defaultSeed();
  seed.projects.push({ ...structuredClone(seed.projects[1]!), id: "f", name: "Folder", kind: "folder", repos: [] });
  for (const id of ["f-1", "f-2"]) seed.sessions.push({ ...structuredClone(seed.sessions[0]!), id, title: id, project_id: "f", host_id: "wsl:Ubuntu", worktree: null, cwd: "/home/u/f" });
  const api = new FakeApi(seed);
  await ready(api);
  act(() => useUi.getState().openSession("f-1"));
  await waitFor(() => expect(selected()).toBe("f-1"));
  act(() => useUi.getState().openSession("f-2"));
  await waitFor(() => expect(strip()).toEqual(["f-1", "f-2"]));
  fireEvent.click(card("f-1")!);
  await waitFor(() => expect(useUi.getState().currentSessionId).toBe("f-1"));
  expect(selected()).toBe("f-1");
  expect(card("f-1")).toHaveAttribute("aria-current", "true");
  fireEvent.click(card("f-2")!);
  await waitFor(() => expect(selected()).toBe("f-2"));
  expect(processCalls(api)).toEqual([]);
});

// S-SH-4 (M28-T07): × on the active tab goes back to the tab used before it, not to its neighbour, and its card is the selected one
test("closing_the_active_tab_opens_the_one_used_before_it", async () => {
  const api = new FakeApi();
  shareWorkspace(api, ["s-a1", "s-a2", "s-run"]);
  await ready(api);
  for (const id of ["s-a1", "s-a2", "s-run", "s-a1"]) {
    act(() => useUi.getState().openSession(id));
    await waitFor(() => expect(selected()).toBe(id));
  }
  const tab = screen.getAllByRole("tab").find(item => item.getAttribute("data-tab-session") === "s-a1")!;
  fireEvent.click(tab.querySelector(".session-tab-close")!); // s-a1 waits for input: it sleeps without a question
  await waitFor(() => expect(strip()).toEqual(["s-a2", "s-run"]));
  expect(useUi.getState().currentSessionId).toBe("s-run");
  expect(selected()).toBe("s-run");
  // s-a2 and s-run share a worktree: one card, s-a2's, with s-run as an agent row (M27-T06b)
  expect(card("s-a2")).toHaveAttribute("aria-current", "true");
});

// S-SH-4 (M28-T07): closing the workspace's last tab shows the home screen; the other workspaces stay
test("closing_the_last_tab_shows_the_home_screen", async () => {
  const api = new FakeApi();
  await ready(api);
  act(() => useUi.getState().openSession("s-run"));
  act(() => useUi.getState().openSession("s-a1"));
  await waitFor(() => expect(strip()).toEqual(["s-a1"]));
  fireEvent.click(screen.getByRole("tab").querySelector(".session-tab-close")!);
  expect(await screen.findByTestId("shell-empty")).toBeInTheDocument();
  expect(strip()).toEqual([]);
  expect(useUi.getState().currentSessionId).toBeNull();
  expect(useTabs.getState().workspaces.map(w => w.key)).toEqual(["wt:wt-s-run"]);
});
