import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { Terminal } from "@xterm/xterm";
import { afterEach, expect, test, vi } from "vitest";
import App from "../../app/App";
import type { TabRef } from "../../bindings/TabRef";
import { FakeApi } from "../../ipc/fake";
import { useTabs } from "../../state/tabs";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";

// M27-T02: terminal tabs in the strip and the main area. xterm is the stand-in of test/setup.ts; its handlers are read from spies.

const tick = () => new Promise(resolve => setTimeout(resolve, 0));
afterEach(() => vi.restoreAllMocks());

/**
 * A fake core whose `s-a1` workspace (or `session`'s) holds the session's own tab and `n` terminal tabs ("Terminal 1"…): the
 * session's tab is the active one, or with `active: "terminal"` the last terminal tab.
 */
async function seeded(n: number, active: "session" | "terminal" = "session", session = "s-a1", api = new FakeApi()) {
  const own = () => api.tabsOpen({ session_id: session, kind: "session", target: null });
  if (active === "terminal") await own();
  const terminals: TabRef[] = [];
  for (let i = 0; i < n; i++) terminals.push((await api.tabsOpen({ session_id: session, kind: "terminal", target: null })).tabs.at(-1)!);
  if (active === "session") await own();
  api.calls.length = 0;
  return { api, terminals };
}

async function ready(api: FakeApi) {
  const spies = {
    open: vi.spyOn(Terminal.prototype, "open"),
    focus: vi.spyOn(Terminal.prototype, "focus"),
    dispose: vi.spyOn(Terminal.prototype, "dispose"),
    keys: vi.spyOn(Terminal.prototype, "attachCustomKeyEventHandler"),
    data: vi.spyOn(Terminal.prototype, "onData"),
  };
  renderWithApi(<App />, api);
  await screen.findByRole("navigation");
  await waitFor(() => expect(useTabs.getState().loadState).toBe("ready"));
  await act(tick);
  return spies;
}

const calls = (api: FakeApi, name: string) => api.calls.filter(call => call.name === name);
/** The terminal tabs asked of the core (the launch opens the workspace's active tab with `tabsOpen` too). */
const terminalOpens = (api: FakeApi) => calls(api, "tabsOpen").map(call => call.args[0] as { kind: string }).filter(target => target.kind === "terminal");
const terminalTab = (n: number) => screen.findByRole("tab", { name: `Terminal ${n}` });
const noTerminalTab = (n: number) => expect(screen.queryByRole("tab", { name: `Terminal ${n}` })).toBeNull();
const ctrlT = () => fireEvent.keyDown(window, { key: "t", code: "KeyT", ctrlKey: true });
const exitCard = () => screen.queryByText("Terminal đã thoát")?.closest<HTMLElement>("[role=alert]") ?? null;
/** Ctrl W pressed with the keyboard in the terminal on screen. */
function ctrlWInTerminal() {
  const event = new KeyboardEvent("keydown", { key: "w", code: "KeyW", ctrlKey: true, bubbles: true, cancelable: true });
  screen.getByTestId("terminal-slot").querySelector(".term-host")!.dispatchEvent(event);
  return event;
}
const stopDialog = () => screen.findByRole("alertdialog", { name: "Dừng lệnh đang chạy?" });
const noDialog = () => expect(screen.queryByRole("alertdialog")).toBeNull();
const closeX = async (n: number) => fireEvent.click((await terminalTab(n)).querySelector(".session-tab-close")!);
/** Past the pause a newly shown question ignores clicks for (a double click must not answer the next one unseen). */
const settle = () => act(() => new Promise(resolve => setTimeout(resolve, 400)));

/** Keys into the newest terminal view, as xterm passes them: its key handler first, then what it lets through as data. */
async function type(spies: Awaited<ReturnType<typeof ready>>, text: string) {
  const handler = spies.keys.mock.calls.at(-1)![0] as (event: KeyboardEvent) => boolean;
  const onData = spies.data.mock.calls.at(-1)![0] as unknown as (data: string) => void;
  for (const char of text) {
    if (handler(new KeyboardEvent("keydown", { key: char === "\r" ? "Enter" : char }))) onData(char);
  }
  await act(tick);
}

// S-SH-4, S-GL-4 (M27-T02): Ctrl T opens "Terminal N", N the lowest free number, in the open workspace, for the session of its
// active tab, and shows it with the keyboard in it
test("ctrl_t_opens_terminal_2_in_the_open_workspace_and_focuses_it", async () => {
  const { api } = await seeded(1);
  const spies = await ready(api);
  expect(useUi.getState().currentSessionId).toBe("s-a1");
  ctrlT();
  const tab = await terminalTab(2);
  await waitFor(() => expect(tab).toHaveAttribute("aria-selected", "true"));
  expect(terminalOpens(api)).toEqual([{ session_id: "s-a1", kind: "terminal", target: null }]);
  await waitFor(() => expect(calls(api, "termOpen").map(call => call.args[0])).toEqual([tab.getAttribute("data-tab-id")]));
  expect(screen.getByTestId("terminal-slot")).toBeVisible();
  expect(spies.focus.mock.contexts).toContain(spies.open.mock.contexts.at(-1));
  expect(calls(api, "sessionSleep")).toEqual([]);
});

// S-SH-4 (M27-T02): a terminal tab is the terminal glyph and "Terminal n", never an agent state; so is its row in the Ctrl Tab list
test("a_terminal_tab_shows_its_glyph_and_terminal_n", async () => {
  const { api } = await seeded(1);
  await ready(api);
  const tab = await terminalTab(1);
  expect(tab).toHaveTextContent("Terminal 1");
  expect(tab.querySelector("svg.i")!.innerHTML).toContain("m4 17 6-6-6-6");
  expect(tab.querySelector(".state-glyph")).toBeNull();
  // a tab that is not shown runs no shell
  expect(calls(api, "termOpen")).toEqual([]);
  fireEvent.keyDown(window, { key: "Tab", code: "Tab", ctrlKey: true });
  const row = within(screen.getByRole("listbox", { name: "Chuyển tab" })).getByRole("option", { name: "Terminal 1" });
  expect(row.querySelector("svg.i")!.innerHTML).toContain("m4 17 6-6-6-6");
  fireEvent.keyUp(window, { key: "Control", code: "ControlLeft" });
});

// S-SH-4 (M27-T02, the owner's decision 4): × closes a terminal tab with no Sleep; a shell that runs no command closes with no
// question (the core is asked), and the core ends it (`tabsClose`); the tab used before it shows again
test("closing_a_terminal_tab_never_sleeps_its_session", async () => {
  const { api, terminals } = await seeded(1);
  api.sessions.find(session => session.id === "s-a1")!.state = "working";
  await ready(api);
  fireEvent.click(await terminalTab(1));
  await waitFor(() => expect(calls(api, "termOpen")).toHaveLength(1));
  fireEvent.click((await terminalTab(1)).querySelector(".session-tab-close")!);
  await waitFor(() => noTerminalTab(1));
  await act(tick);
  expect(calls(api, "tabsClose").map(call => call.args[0])).toEqual([[terminals[0]!.id]]);
  expect(calls(api, "termRunningWork").map(call => call.args[0])).toEqual([terminals[0]!.id]);
  expect(calls(api, "sessionSleep")).toEqual([]);
  expect(screen.queryByRole("alertdialog")).toBeNull();
  expect(useUi.getState()).toMatchObject({ currentSessionId: "s-a1", viewer: null });
});

// S-SH-4 (M27-T02): a terminal view stays mounted across a workspace switch: coming back attaches nothing again
test("switching_workspace_and_back_keeps_the_terminal_attached", async () => {
  const { api } = await seeded(1);
  const spies = await ready(api);
  fireEvent.click(await terminalTab(1));
  await waitFor(() => expect(calls(api, "termOpen")).toHaveLength(1));
  await act(async () => { useUi.getState().openSession("s-run"); await tick(); });
  noTerminalTab(1);
  await act(async () => { useUi.getState().openSession("s-a1"); await tick(); });
  fireEvent.click(await terminalTab(1));
  await act(tick);
  expect(screen.getByTestId("terminal-slot")).toBeVisible();
  expect(calls(api, "termOpen")).toHaveLength(1);
  expect(calls(api, "termDetach")).toEqual([]);
  expect(spies.open).toHaveBeenCalledTimes(1);
});

// S-SH-4, S-GL-4 (M27-T02): Ctrl Shift T brings a closed terminal tab back as a new tab of its workspace, with a fresh shell
test("ctrl_shift_t_reopens_a_closed_terminal_as_a_new_shell_in_its_workspace", async () => {
  const { api, terminals } = await seeded(2);
  await ready(api);
  fireEvent.click(await terminalTab(2));
  await waitFor(() => expect(calls(api, "termOpen")).toHaveLength(1));
  fireEvent.click((await terminalTab(2)).querySelector(".session-tab-close")!);
  await waitFor(() => noTerminalTab(2));
  fireEvent.keyDown(window, { key: "T", code: "KeyT", ctrlKey: true, shiftKey: true });
  const back = await terminalTab(2);
  await waitFor(() => expect(back).toHaveAttribute("aria-selected", "true"));
  const id = back.getAttribute("data-tab-id");
  expect(id).not.toBe(terminals[1]!.id);
  expect(terminalOpens(api)).toEqual([{ session_id: "s-a1", kind: "terminal", target: null }]);
  await waitFor(() => expect(calls(api, "termOpen").map(call => call.args[0])).toEqual([terminals[1]!.id, id]));
});

// S-SH-4 (M27-T02): at launch the terminal tabs are back; a shell starts only when its tab is shown
test("at_launch_a_terminal_tab_is_back_and_its_shell_starts_when_shown", async () => {
  const { api, terminals } = await seeded(2, "terminal");
  await ready(api);
  await terminalTab(1);
  // the workspace opens at its active tab, Terminal 2: its shell starts, Terminal 1's does not
  await waitFor(() => expect(screen.getByRole("tab", { name: "Terminal 2" })).toHaveAttribute("aria-selected", "true"));
  await waitFor(() => expect(calls(api, "termOpen").map(call => call.args[0])).toEqual([terminals[1]!.id]));
  fireEvent.click(await terminalTab(1));
  await waitFor(() => expect(calls(api, "termOpen").map(call => call.args[0])).toEqual([terminals[1]!.id, terminals[0]!.id]));
  expect(terminalOpens(api)).toEqual([]);
});

// S-SH-4 (M27-T02): deleting a session takes its terminal tabs and their views with it
test("a_terminal_tab_goes_when_its_session_is_deleted", async () => {
  const { api } = await seeded(1, "terminal");
  const spies = await ready(api);
  await terminalTab(1);
  await waitFor(() => expect(calls(api, "termOpen")).toHaveLength(1));
  await act(async () => { await api.sessionDelete("s-a1", false); await tick(); });
  noTerminalTab(1);
  expect(spies.dispose).toHaveBeenCalled();
  expect(screen.queryByTestId("terminal-slot")).toBeNull();
  expect(useUi.getState().viewer).toBeNull();
});

// S-SH-4 (M27-T02): when a shell someone typed into ends (`exit`), its tab closes and the tab used before it shows
test("typing_exit_closes_the_terminal_tab", async () => {
  const { api } = await seeded(1, "terminal");
  const spies = await ready(api);
  await waitFor(() => expect(calls(api, "termOpen")).toHaveLength(1));
  await type(spies, "exit\r");
  await waitFor(() => noTerminalTab(1));
  expect(exitCard()).toBeNull();
  expect(useUi.getState()).toMatchObject({ currentSessionId: "s-a1", viewer: null });
  expect(calls(api, "sessionSleep")).toEqual([]);
});

// S-SH-4 (M27-T02, as the reference app keeps a failed fresh shell): a shell this view started that ends before any key stays,
// with "Terminal exited", its code, Close and Restart
test("a_shell_that_dies_before_any_key_stays_with_terminal_exited_close_and_restart", async () => {
  const { api, terminals } = await seeded(1, "terminal");
  await ready(api);
  const id = terminals[0]!.id;
  await waitFor(() => expect(calls(api, "termOpen")).toHaveLength(1));
  act(() => api.emit("term-ended", { tab_id: id, code: 1 }));
  await waitFor(() => expect(exitCard()).not.toBeNull());
  expect(exitCard()).toHaveTextContent("Shell đã kết thúc với mã 1. Nội dung vẫn được giữ.");
  expect(screen.getByRole("tab", { name: "Terminal 1" })).toBeInTheDocument();
  // Restart: a fresh shell in the same tab
  fireEvent.click(within(exitCard()!).getByRole("button", { name: "Khởi động lại" }));
  await waitFor(() => expect(calls(api, "termOpen").map(call => call.args[0])).toEqual([id, id]));
  expect(exitCard()).toBeNull();
  // that one ends untouched too; Close takes the tab and sleeps nothing
  act(() => api.emit("term-ended", { tab_id: id, code: 0 }));
  await waitFor(() => expect(exitCard()).not.toBeNull());
  fireEvent.click(within(exitCard()!).getByRole("button", { name: "Đóng" }));
  await waitFor(() => noTerminalTab(1));
  expect(calls(api, "tabsClose").map(call => call.args[0])).toEqual([[id]]);
  expect(calls(api, "sessionSleep")).toEqual([]);
  // the end of a shell whose tab is gone changes nothing
  act(() => api.emit("term-ended", { tab_id: id, code: 0 }));
  expect(useUi.getState()).toMatchObject({ currentSessionId: "s-a1", viewer: null });
});

// S-SH-7 (M27-T02): a terminal tab's menu has its own items, like a file tab's, and its close sleeps nothing
test("a_terminal_tab_menu_closes_it_without_sleeping", async () => {
  const { api, terminals } = await seeded(1);
  await ready(api);
  fireEvent.contextMenu(await terminalTab(1));
  expect(screen.getAllByRole("menuitem").map(row => row.textContent)).toEqual(["Đóng tab", "Ghim tab", "Chuyển sang trái", "Chuyển sang phải", "Sao chép đường dẫn"]);
  fireEvent.click(screen.getByRole("menuitem", { name: "Đóng tab" }));
  await waitFor(() => noTerminalTab(1));
  expect(calls(api, "tabsClose").map(call => call.args[0])).toEqual([[terminals[0]!.id]]);
  expect(calls(api, "sessionSleep")).toEqual([]);
});

// S-SH-4, S-GL-4 (M27-T02, the reference app's Mod+W): Ctrl W closes the terminal tab on screen, from inside its terminal too; the
// shell never gets the key
test("ctrl_w_inside_a_terminal_closes_its_tab", async () => {
  const { api, terminals } = await seeded(1, "terminal");
  await ready(api);
  await waitFor(() => expect(calls(api, "termOpen")).toHaveLength(1));
  expect(ctrlWInTerminal().defaultPrevented).toBe(true);
  await waitFor(() => noTerminalTab(1));
  expect(calls(api, "tabsClose").map(call => call.args[0])).toEqual([[terminals[0]!.id]]);
  expect(calls(api, "termWrite")).toEqual([]);
  noDialog();
  expect(useUi.getState()).toMatchObject({ currentSessionId: "s-a1", viewer: null });
});

// S-SH-4 (M27-T02, the reference app's running-terminal close guard): closing a terminal whose shell runs a command asks first,
// with the keyboard on Huỷ; Huỷ keeps the tab and its shell
test("a_busy_terminal_asks_before_closing_and_cancel_keeps_it", async () => {
  const { api } = await seeded(1, "terminal");
  const spies = await ready(api);
  await waitFor(() => expect(calls(api, "termOpen")).toHaveLength(1));
  await type(spies, "ping 127.0.0.1\r");
  ctrlWInTerminal();
  const dialog = await stopDialog();
  expect(within(dialog).getByRole("checkbox", { name: "Không hỏi lại" })).not.toBeChecked();
  expect(within(dialog).getAllByRole("button").map(button => button.textContent)).toEqual(["Huỷ", "Dừng và đóng"]);
  expect(within(dialog).getByRole("button", { name: "Huỷ" })).toHaveFocus();
  fireEvent.click(within(dialog).getByRole("button", { name: "Huỷ" }));
  await waitFor(noDialog);
  expect(screen.getByRole("tab", { name: "Terminal 1" })).toBeInTheDocument();
  expect(calls(api, "tabsClose")).toEqual([]);
});

// S-SH-4 (M27-T02): "Dừng và đóng" closes the busy terminal, and the switch stays on
test("stop_and_close_closes_a_busy_terminal", async () => {
  const { api, terminals } = await seeded(1, "terminal");
  const spies = await ready(api);
  await waitFor(() => expect(calls(api, "termOpen")).toHaveLength(1));
  await type(spies, "ping 127.0.0.1\r");
  await closeX(1);
  fireEvent.click(within(await stopDialog()).getByRole("button", { name: "Dừng và đóng" }));
  await waitFor(() => noTerminalTab(1));
  noDialog();
  expect(calls(api, "tabsClose").map(call => call.args[0])).toEqual([[terminals[0]!.id]]);
  expect(calls(api, "settingsSet")).toEqual([]);
  expect(calls(api, "sessionSleep")).toEqual([]);
});

// S-SH-4 (M27-T02): "Không hỏi lại" turns off the Settings › Chung switch the agent tabs use, and the next busy close does not ask
test("dont_ask_again_turns_the_switch_off_and_the_next_busy_close_does_not_ask", async () => {
  const { api } = await seeded(2, "terminal");
  const spies = await ready(api);
  await waitFor(() => expect(calls(api, "termOpen")).toHaveLength(1));
  await type(spies, "ping 127.0.0.1\r");
  await closeX(2);
  const dialog = await stopDialog();
  fireEvent.click(within(dialog).getByRole("checkbox", { name: "Không hỏi lại" }));
  fireEvent.click(within(dialog).getByRole("button", { name: "Dừng và đóng" }));
  await waitFor(() => noTerminalTab(2));
  await waitFor(() => expect(api.seed.settings.general.confirm_close_running).toBe(false));
  fireEvent.click(await terminalTab(1));
  await waitFor(() => expect(calls(api, "termOpen")).toHaveLength(2));
  await type(spies, "ping 127.0.0.1\r");
  const asked = calls(api, "termRunningWork").length;
  await closeX(1);
  await waitFor(() => noTerminalTab(1));
  noDialog();
  expect(calls(api, "termRunningWork")).toHaveLength(asked);
});

// S-SH-4 (M27-T02): with the switch off, a busy terminal closes at once and the core is not asked
test("with_the_switch_off_a_busy_terminal_closes_at_once", async () => {
  const { api } = await seeded(1, "terminal");
  api.seed.settings.general.confirm_close_running = false;
  const spies = await ready(api);
  await waitFor(() => expect(calls(api, "termOpen")).toHaveLength(1));
  await type(spies, "ping 127.0.0.1\r");
  await closeX(1);
  await waitFor(() => noTerminalTab(1));
  noDialog();
  expect(calls(api, "termRunningWork")).toEqual([]);
});

// S-SH-7 (M27-T02, the reference app's queued close questions): a bulk close shuts the idle terminals at once and asks for each
// busy one in turn; a probe that fails cannot tell, so it asks too; "Không hỏi lại" closes the rest of the queue
test("a_bulk_close_asks_for_each_busy_terminal_in_turn", async () => {
  const { api, terminals } = await seeded(4);
  const [, two, three, four] = terminals.map(tab => tab.id);
  vi.spyOn(api, "termRunningWork").mockImplementation(async id => {
    if (id === three) throw new Error("[io] the job cannot be read");
    return id !== two;
  });
  await ready(api);
  const own = screen.getAllByRole("tab").find(tab => tab.getAttribute("data-tab-kind") !== "terminal")!;
  fireEvent.contextMenu(own);
  fireEvent.click(screen.getByRole("menuitem", { name: "Đóng các tab khác" }));
  await stopDialog();
  await waitFor(() => noTerminalTab(2));
  expect(calls(api, "tabsClose").map(call => call.args[0])).toEqual([[two]]);
  // Terminal 1 asks first: Huỷ keeps it, and Terminal 3's question follows
  fireEvent.click(screen.getByRole("button", { name: "Huỷ" }));
  await settle();
  const dialog = await stopDialog();
  fireEvent.click(within(dialog).getByRole("checkbox", { name: "Không hỏi lại" }));
  fireEvent.click(within(dialog).getByRole("button", { name: "Dừng và đóng" }));
  await waitFor(() => { noTerminalTab(3); noTerminalTab(4); });
  noDialog();
  expect(screen.getByRole("tab", { name: "Terminal 1" })).toBeInTheDocument();
  expect(calls(api, "tabsClose").map(call => call.args[0]).flat().sort()).toEqual([two, three, four].sort());
  await waitFor(() => expect(api.seed.settings.general.confirm_close_running).toBe(false));
});

// M27-T08b: terminal tabs in a WSL worktree. The seed's `s-wait` runs on the WSL host `wsl:Ubuntu` (distro Ubuntu, running).

// S-SH-4, S-GL-4 (M27-T08b, as the reference app): a WSL worktree gets terminal tabs like a local one; Ctrl T opens "Terminal 1"
// for the session of the active tab and its shell starts (in the session's folder on the distro, the core's part)
test("ctrl_t_in_a_wsl_workspace_opens_a_terminal_tab", async () => {
  const { api } = await seeded(0, "session", "s-wait");
  const spies = await ready(api);
  expect(useUi.getState().currentSessionId).toBe("s-wait");
  ctrlT();
  const tab = await terminalTab(1);
  await waitFor(() => expect(tab).toHaveAttribute("aria-selected", "true"));
  expect(tab.querySelector("svg.i")!.innerHTML).toContain("m4 17 6-6-6-6");
  expect(terminalOpens(api)).toEqual([{ session_id: "s-wait", kind: "terminal", target: null }]);
  await waitFor(() => expect(calls(api, "termOpen").map(call => call.args[0])).toEqual([tab.getAttribute("data-tab-id")]));
  expect(screen.getByTestId("terminal-slot")).toBeVisible();
  expect(spies.focus.mock.contexts).toContain(spies.open.mock.contexts.at(-1));
});

// S-SH-4 (M27-T08b, Termplex's own: the app never boots a distro unasked): when the distro is stopped the tab's view starts no shell
// and says so, with "Khởi động distro"; that starts the distro and attaches again
test("a_stopped_distro_shows_the_start_panel_and_start_attaches", async () => {
  const api = new FakeApi();
  api.seed.wslDistros!.find(distro => distro.name === "Ubuntu")!.state = "stopped";
  const { terminals } = await seeded(1, "terminal", "s-wait", api);
  const id = terminals[0]!.id;
  await ready(api);
  const text = "Distro Ubuntu đang tắt, nên Termplex chưa mở terminal này.";
  const panel = (await screen.findByText(text)).closest<HTMLElement>("[role=status]")!;
  expect(calls(api, "termOpen").map(call => call.args[0])).toEqual([id]);
  expect(calls(api, "wslStart")).toEqual([]);
  // the panel says it: no error toast on top
  expect(useFlash.getState().messages).toEqual([]);
  fireEvent.click(within(panel).getByRole("button", { name: "Khởi động distro" }));
  await waitFor(() => expect(calls(api, "termOpen").map(call => call.args[0])).toEqual([id, id]));
  expect(calls(api, "wslStart").map(call => call.args[0])).toEqual(["Ubuntu"]);
  await waitFor(() => expect(screen.queryByText(text)).toBeNull());
  expect(screen.getByRole("tab", { name: "Terminal 1" })).toBeInTheDocument();
  expect(useFlash.getState().messages).toEqual([]);
});

// S-SH-4 (M27-T08b, as the reference app, which never calls a WSL terminal idle): the job of a WSL shell cannot see the work in
// the distro, so closing a live one always asks, with nothing typed
test("closing_a_live_wsl_terminal_asks", async () => {
  const { api, terminals } = await seeded(1, "terminal", "s-wait");
  await ready(api);
  await waitFor(() => expect(calls(api, "termOpen")).toHaveLength(1));
  await closeX(1);
  fireEvent.click(within(await stopDialog()).getByRole("button", { name: "Dừng và đóng" }));
  await waitFor(() => noTerminalTab(1));
  expect(calls(api, "tabsClose").map(call => call.args[0])).toEqual([[terminals[0]!.id]]);
  expect(calls(api, "sessionSleep")).toEqual([]);
});

// S-SH-4 (M27-T08b): a session on an SSH host still gets no terminal tab: Ctrl T says why and opens nothing; nor does a container
test("a_terminal_tab_of_an_ssh_session_is_still_refused", async () => {
  const api = new FakeApi();
  api.seed.hosts.push({ id: "ssh:build-box", kind: "ssh", name: "build-box", distro: null, enabled: true, target: "build-box", work_root: "/srv/work" });
  const session = api.sessions.find(item => item.id === "s-run")!;
  session.host_id = "ssh:build-box";
  await seeded(0, "session", "s-run", api);
  await ready(api);
  ctrlT();
  await waitFor(() => expect(useFlash.getState().messages.map(message => message.text)).toContain("Chỉ thực hiện được thao tác này trên máy hiện tại"));
  noTerminalTab(1);
  expect(calls(api, "termOpen")).toEqual([]);
  session.host_id = "docker:web";
  await expect(api.tabsOpen({ session_id: "s-run", kind: "terminal", target: null })).rejects.toThrow("[local_host_required]");
});

// S-SH-4 (M27-T08b): a WSL terminal tab is "Terminal n" like a local one (the reference app has no distro badge); its tooltip adds
// the host's name, as the sidebar card shows it
test("the_tooltip_names_the_host", async () => {
  const { api } = await seeded(1, "session", "s-wait");
  await ready(api);
  const tab = await terminalTab(1);
  expect(tab).toHaveTextContent("Terminal 1");
  fireEvent.pointerEnter(tab.parentElement!, { pointerType: "mouse" });
  // the pointer's tooltip waits 500 ms; a loaded machine gets more than the default second
  expect((await screen.findByRole("tooltip", {}, { timeout: 5000 })).textContent).toBe("Terminal 1 · Ubuntu");
});
test("m33_unknown_busy_close_requires_confirmation", async () => {
  const { api } = await seeded(2, "terminal");
  expect(api.seed.settings.general.confirm_close_running).toBe(true);
  vi.spyOn(api, "termRunningWork").mockRejectedValueOnce(new Error("probe failed"))
    .mockImplementationOnce(() => new Promise<boolean>(() => {}));
  await ready(api);
  const retained = () => {
    for (const n of [1, 2]) expect(screen.getByRole("tab", { name: `Terminal ${n}` })).toBeInTheDocument();
    const closeCalls = calls(api, "tabsClose");
    expect(closeCalls).toHaveLength(0);
    expect(calls(api, "ptyKill")).toHaveLength(0);
  };
  await closeX(1);
  const dialog = await stopDialog();
  retained();
  fireEvent.click(within(dialog).getByRole("button", { name: "Huỷ" }));
  await waitFor(noDialog);
  retained();
  const tab = await terminalTab(2);
  vi.useFakeTimers();
  try {
    fireEvent.click(tab.querySelector(".session-tab-close")!);
    await act(() => vi.advanceTimersByTimeAsync(3999));
    noDialog();
    retained();
    await act(() => vi.advanceTimersByTimeAsync(1));
    expect(screen.getByRole("alertdialog", { name: "Dừng lệnh đang chạy?" })).toBeVisible();
    retained();
    fireEvent.keyDown(document, { key: "Escape" });
    await act(() => vi.advanceTimersByTimeAsync(400));
    noDialog();
    retained();
  } finally {
    vi.useRealTimers();
  }
});
