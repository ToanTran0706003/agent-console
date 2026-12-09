import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { t } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { teamSeed } from "../../ipc/seed";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useTabs } from "../../state/tabs";
import { useUi } from "../../state/ui";
import { wireStores } from "../../state/wire";
import { shareWorkspace } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { useBulkSleep } from "../sidebar/bulkSleep";
import { Sidebar } from "../sidebar/Sidebar";
import { SessionTabs } from "./SessionTabs";

let off: (() => void) | undefined;
afterEach(() => { off?.(); off = undefined; vi.restoreAllMocks(); });

/** A session's card, or its row in a worktree card: these tests put every session in one worktree (M27-T06b). */
const shown = (id: string) => document.querySelector(`button[data-session-id="${id}"], button[data-agent-id="${id}"]`);

async function setup(api = new FakeApi(), sidebar = false) {
  shareWorkspace(api, api.sessions.map(session => session.id)); // one strip for every tab of these tests
  const result = renderWithApi(<><SessionTabs />{sidebar && <Sidebar />}</>, api);
  off = wireStores(api);
  await act(async () => {
    await Promise.all([useSessions.getState().load(api), useProjects.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
    useUi.setState({ language: "en" });
  });
  return result;
}

/** Opens the sessions as clicks do: each one answered by the core before the next. */
const open = async (...ids: string[]) => {
  for (const id of ids) await act(async () => { useUi.getState().openSession(id); await new Promise(resolve => setTimeout(resolve, 0)); });
};
const tab = (id: string) => document.querySelector<HTMLButtonElement>(`[data-tab-session="${id}"]`)!;
const item = (name: string) => screen.getByRole("menuitem", { name });
const choose = (id: string, name: string) => {
  fireEvent.contextMenu(tab(id), { clientX: 40, clientY: 20 });
  fireEvent.click(item(name));
};
const sleeping = (api: FakeApi) => api.calls.filter(call => call.name === "sessionSleep").map(call => call.args[0]);
const order = () => useTabs.getState().tabs;

// S-SH-7
test("context_menu_items_and_what_they_do", async () => {
  const { user } = await setup();
  await open("s-sleep", "s-exit", "s-a3");
  fireEvent.contextMenu(tab("s-exit"));
  expect(screen.getAllByRole("menuitem").map(row => row.textContent)).toEqual([
    "Close tab", "Close other tabs", "Close tabs to the right", "Close all tabs",
    "Pin tab", "Move tab left", "Move tab right", "Show in sidebar", "Copy path",
  ]);
  expect(screen.getAllByRole("separator")).toHaveLength(2);
  await user.click(item("Move tab left"));
  expect(order()).toEqual(["s-exit", "s-sleep", "s-a3"]);
  choose("s-exit", "Move tab right");
  expect(order()).toEqual(["s-sleep", "s-exit", "s-a3"]);
  const write = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue();
  choose("s-exit", "Copy path");
  expect(write).toHaveBeenCalledWith(useSessions.getState().byId["s-exit"]!.cwd);
  choose("s-exit", "Close tabs to the right");
  expect(order()).toEqual(["s-sleep", "s-exit"]);
  choose("s-sleep", "Close tab");
  expect(order()).toEqual(["s-exit"]);
});

// S-SH-7: a tab that goes while its menu is open (a background Sleep closed it) takes the menu with it.
test("a_menu_whose_tab_goes_does_not_come_back_with_the_tab", async () => {
  await setup();
  await open("s-sleep", "s-run");
  fireEvent.contextMenu(tab("s-run"));
  expect(screen.getByRole("menu")).toBeInTheDocument();
  act(() => useUi.getState().closeTab("s-run"));
  expect(screen.queryByRole("menu")).toBeNull();
  expect(tab("s-sleep")).toHaveFocus();
  await open("s-run");
  expect(screen.queryByRole("menu")).toBeNull();
});

// S-SH-7
test("opening_the_tab_closes_its_menu", async () => {
  const { user } = await setup();
  await open("s-sleep", "s-exit");
  fireEvent.contextMenu(tab("s-sleep"));
  expect(screen.getByRole("menu")).toBeInTheDocument();
  await user.click(tab("s-sleep"));
  expect(useUi.getState().currentSessionId).toBe("s-sleep");
  expect(screen.queryByRole("menu")).toBeNull();
});

// S-SH-7: the bulk closes wait for a bulk Sleep that is already running.
test("bulk_close_items_are_disabled_while_a_bulk_sleep_runs", async () => {
  await setup();
  await open("s-sleep", "s-exit", "s-a3");
  act(() => useBulkSleep.setState({ busy: true }));
  fireEvent.contextMenu(tab("s-exit"));
  for (const name of ["Close other tabs", "Close tabs to the right", "Close all tabs"]) expect(item(name)).toBeDisabled();
  expect(item("Close tab")).toBeEnabled();
});

// S-SH-7, S-SE-10
test("close_others_asks_once_with_the_running_count", async () => {
  const { api } = await setup();
  await open("s-sleep", "s-run", "s-perm");
  choose("s-sleep", "Close other tabs");
  expect(screen.getByRole("dialog")).toHaveTextContent("2 running agents");
  expect(sleeping(api)).toEqual([]);
  fireEvent.click(screen.getByRole("button", { name: t("session.sleepRunningConfirm") }));
  await waitFor(() => expect(order()).toEqual(["s-sleep"]));
  expect(sleeping(api)).toEqual(["s-run", "s-perm"]);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(tab("s-sleep")).toHaveAttribute("aria-selected", "true");
});

// S-SH-7 (M28-T09): close others, to the right and all cover the workspace's file and diff tabs too; a session tab sleeps its
// session first, a file tab only goes
test("bulk_closes_cover_file_and_diff_tabs", async () => {
  const { api } = await setup();
  await open("s-sleep", "s-a1", "s-exit");
  const kinds = () => useTabs.getState().strip.map(tab => (tab.kind === "session" ? tab.session_id : tab.target));
  await act(async () => {
    useUi.getState().openViewer({ kind: "file", sessionId: "s-exit", path: "README.md" });
    await new Promise(resolve => setTimeout(resolve, 0));
    useUi.getState().openViewer({ kind: "diff", sessionId: "s-a1", group: "changes", path: "src/app.ts" });
    await new Promise(resolve => setTimeout(resolve, 0));
  });
  expect(kinds()).toEqual(["s-sleep", "s-a1", "s-exit", "README.md", "changes:src/app.ts"]);
  choose("s-exit", "Close tabs to the right");
  await waitFor(() => expect(kinds()).toEqual(["s-sleep", "s-a1", "s-exit"]));
  expect(sleeping(api)).toEqual([]);
  await act(async () => {
    useUi.getState().openViewer({ kind: "file", sessionId: "s-exit", path: "README.md" });
    await new Promise(resolve => setTimeout(resolve, 0));
  });
  choose("s-sleep", "Close other tabs");
  // s-a1 waits for input: its tab goes once it sleeps; s-exit has nothing to end
  await waitFor(() => expect(kinds()).toEqual(["s-sleep"]));
  expect(sleeping(api)).toEqual(["s-a1"]);
  await act(async () => {
    useUi.getState().openViewer({ kind: "file", sessionId: "s-sleep", path: "README.md" });
    await new Promise(resolve => setTimeout(resolve, 0));
  });
  choose("s-sleep", "Close all tabs");
  await waitFor(() => expect(kinds()).toEqual([]));
  expect(sleeping(api)).toEqual(["s-a1"]);
});

// S-SH-7, S-TEAM-9
test("a_lead_with_workers_asks_one_question_in_a_bulk_close", async () => {
  const { api } = await setup(new FakeApi(teamSeed()));
  await open("team-lead", "s-sleep");
  choose("s-sleep", "Close all tabs");
  expect(screen.getAllByRole("dialog")).toHaveLength(1);
  expect(screen.getByRole("dialog")).toHaveTextContent(t("team.stopLead.title", { n: 2 }));
  expect(sleeping(api)).toEqual([]);
  fireEvent.click(screen.getByRole("button", { name: t("team.stopLead.no") }));
  await waitFor(() => expect(order()).toEqual([]));
  expect(sleeping(api)).toEqual(["team-lead"]);
  expect(screen.queryByRole("dialog")).toBeNull();
});

// S-SH-7
test("pinned_tabs_have_no_x_ignore_middle_click_and_survive_bulk_closes", async () => {
  const { api } = await setup();
  await open("s-sleep", "s-run", "s-exit");
  choose("s-run", "Pin tab");
  expect(order()).toEqual(["s-run", "s-sleep", "s-exit"]);
  expect(tab("s-run")).toHaveAccessibleName(/Tối ưu truy vấn/);
  expect(tab("s-run").querySelector(".session-tab-close")).toBeNull();
  fireEvent(tab("s-run"), new MouseEvent("auxclick", { button: 1, bubbles: true }));
  fireEvent.keyDown(tab("s-run"), { key: "Delete" });
  expect(screen.queryByRole("dialog")).toBeNull();
  choose("s-exit", "Close all tabs");
  expect(order()).toEqual(["s-run"]);
  expect(sleeping(api)).toEqual([]);
  await waitFor(async () => expect((await api.tabsGet()).workspaces.flatMap(w => w.tabs).map(({ session_id, pinned }) => ({ session_id, pinned })))
    .toEqual([{ session_id: "s-run", pinned: true }]));
  choose("s-run", "Unpin tab");
  expect(tab("s-run").querySelector(".session-tab-close")).toBeInTheDocument();
});

// S-SH-7
test("show_in_sidebar_selects_and_reveals_the_card", async () => {
  await setup(new FakeApi(), true);
  await open("s-run", "s-sleep");
  const scroll = vi.fn();
  const original = Object.getOwnPropertyDescriptor(Element.prototype, "scrollIntoView");
  Object.defineProperty(Element.prototype, "scrollIntoView", { configurable: true, value: scroll });
  try {
    act(() => useUi.setState({ sidebarCollapsed: true, openProjects: new Set() }));
    choose("s-run", "Show in sidebar");
    await waitFor(() => expect(shown("s-run")).toHaveAttribute("aria-current", "true"));
    expect(useUi.getState().openProjects.has("a")).toBe(true);
    expect(scroll.mock.contexts).toContain(shown("s-run"));
  } finally {
    if (original) Object.defineProperty(Element.prototype, "scrollIntoView", original);
    else Reflect.deleteProperty(Element.prototype, "scrollIntoView");
  }
});

// S-SH-7
test("the_menu_key_opens_the_tab_menu", async () => {
  const { user } = await setup();
  await open("s-exit");
  tab("s-exit").focus();
  for (const key of [{ key: "ContextMenu" }, { key: "F10", shiftKey: true }]) {
    fireEvent.keyDown(tab("s-exit"), key);
    expect(screen.getByRole("menu")).toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("menu")).toBeNull();
    expect(tab("s-exit")).toHaveFocus();
  }
});

// S-SH-7: one batch saves the successful closes and keeps the failed tab.
test("bulk_close_keeps_tabs_that_failed_to_sleep", async () => {
  const { api } = await setup();
  await open("s-a1", "s-sleep", "s-exit");
  api.failNext("sessionSleep", "sleep did not finish");
  choose("s-exit", "Close all tabs");
  await waitFor(() => expect(order()).toEqual(["s-a1"]));
  expect(useFlash.getState().messages.at(-1)?.text).toContain("1");
  expect(tab("s-a1")).toHaveAttribute("aria-selected", "true");
});

test("bulk_close_keeps_a_tab_that_wakes_during_the_confirmation", async () => {
  const { api } = await setup();
  await open("s-sleep", "s-run");
  choose("s-run", "Close all tabs");
  expect(screen.getByRole("dialog")).toBeVisible();
  act(() => {
    const session = useSessions.getState().byId["s-sleep"]!;
    useSessions.getState().upsert({ ...session, state: "working" });
  });
  fireEvent.click(screen.getByRole("button", { name: t("session.sleepRunningConfirm") }));
  await waitFor(() => expect(order()).toEqual(["s-sleep"]));
  expect(sleeping(api)).toEqual(["s-run"]);
});

test("show_in_sidebar_reveals_a_done_card_in_status_view", async () => {
  await setup(new FakeApi(), true);
  const settings = useSettings.getState().settings!;
  await open("s-a3");
  act(() => useSettings.getState().set({ ...settings, sidebar: { ...settings.sidebar, group_by: "status", show_done: false } }));
  const card = () => shown("s-a3");
  expect(card()).toBeNull();
  choose("s-a3", "Show in sidebar");
  await waitFor(() => expect(card()).toHaveAttribute("aria-current", "true"));
});

// S-SH-7: the flat lists show the one done session asked for, not every done session of its project.
test("show_in_sidebar_in_a_flat_list_reveals_only_the_chosen_done_card", async () => {
  await setup(new FakeApi(), true);
  const settings = useSettings.getState().settings!;
  act(() => {
    const done = useSessions.getState().byId["s-a3"]!;
    useSessions.getState().upsert({ ...done, id: "s-a3-twin", title: "Twin", parent_id: null });
  });
  await open("s-a3");
  const card = shown;
  for (const group_by of ["status", "none"] as const) {
    act(() => useSettings.getState().set({ ...settings, sidebar: { ...settings.sidebar, group_by, show_done: false } }));
    choose("s-a3", "Show in sidebar");
    await waitFor(() => expect(card("s-a3")).toHaveAttribute("aria-current", "true"));
    expect(card("s-a3-twin")).toBeNull();
  }
  expect(useUi.getState().showDoneProjects.has("a")).toBe(false);
});

// S-SH-4, S-SH-7: pinning does not keep a tab whose session was deleted.
test("deleting_the_selected_pinned_session_selects_the_neighbour", async () => {
  const { api } = await setup();
  await open("s-sleep", "s-exit");
  act(() => useTabs.getState().pin("s-exit", true));
  await act(async () => { await api.sessionDelete("s-exit", false); });
  expect(order()).toEqual(["s-sleep"]);
  expect(useTabs.getState().pinned.size).toBe(0);
  expect(tab("s-sleep")).toHaveAttribute("aria-selected", "true");
});
