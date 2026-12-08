import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, test } from "vitest";
import App from "../../app/App";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { useTabs } from "../../state/tabs";
import { useUi } from "../../state/ui";
import { shareWorkspace } from "../../test/factories";
import { renderWithApi } from "../../test/render";

async function ready(configure?: (api: FakeApi) => void, shared = true) {
  const api = new FakeApi();
  if (shared) shareWorkspace(api, api.sessions.map(session => session.id)); // one strip for every tab of these tests
  configure?.(api);
  const result = renderWithApi(<App />, api);
  await screen.findByRole("navigation");
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  return { ...result, api };
}
const tick = () => new Promise(resolve => setTimeout(resolve, 0));
/** Opens the sessions as clicks do: each one answered by the core before the next. */
const open = async (...ids: string[]) => {
  for (const id of ids) await act(async () => { useUi.getState().openSession(id); await tick(); });
};
const README = { kind: "file", sessionId: "s-run", path: "README.md" } as const;
const openReadme = () => act(async () => { useUi.getState().openViewer(README); await tick(); });
const current = () => useUi.getState().currentSessionId;
const viewer = () => useUi.getState().viewer;
const next = (target: Element | Window = window) => fireEvent.keyDown(target, { key: "}", code: "BracketRight", ctrlKey: true, shiftKey: true });
const previous = (target: Element | Window = window) => fireEvent.keyDown(target, { key: "{", code: "BracketLeft", ctrlKey: true, shiftKey: true });
const alt = (n: number) => fireEvent.keyDown(window, { key: String(n), code: `Digit${n}`, altKey: true });
const ctrl = (n: number) => fireEvent.keyDown(window, { key: String(n), code: `Digit${n}`, ctrlKey: true });
const ctrlTab = (shiftKey = false, target: Element | Window = window) => fireEvent.keyDown(target, { key: "Tab", code: "Tab", ctrlKey: true, shiftKey });
const releaseCtrl = () => fireEvent.keyUp(window, { key: "Control", code: "ControlLeft" });
const reopen = () => fireEvent.keyDown(window, { key: "T", code: "KeyT", ctrlKey: true, shiftKey: true });
const switcher = () => screen.queryByRole("listbox", { name: "Chuyển tab" });
const chosen = () => within(switcher()!).getAllByRole("option").find(option => option.getAttribute("aria-selected") === "true")?.textContent;

// S-GL-4, S-SH-4: Ctrl Shift ] and [ go through the strip, in its order and across every kind of tab, and wrap
test("ctrl_shift_brackets_cycle_tabs_in_strip_order_and_wrap", async () => {
  await ready();
  await open("s-a1", "s-run", "s-perm");
  next();
  expect(current()).toBe("s-a1");
  next();
  expect(current()).toBe("s-run");
  previous();
  expect(current()).toBe("s-a1");
  previous();
  expect(current()).toBe("s-perm");
  // opened by a key, a tab is also the most recent one
  expect(useTabs.getState().recent[0]).toBe("s-perm");
  // M28-T09: a file tab is a stop of the cycle too
  await open("s-run");
  await openReadme();
  expect(viewer()).toEqual(README);
  next();
  expect(viewer()).toBeNull();
  expect(current()).toBe("s-a1");
  previous();
  expect(viewer()).toEqual(README);
});

// S-GL-4, S-SH-4 (M28-T09): holding Ctrl, Tab shows the workspace's tabs by recent use; Tab and Shift Tab step through it,
// releasing Ctrl opens the chosen tab, and Esc closes the list and changes nothing
test("ctrl_tab_shows_a_switcher_that_steps_and_opens_on_release", async () => {
  await ready();
  await open("s-a1", "s-run");
  await openReadme();
  ctrlTab();
  expect(switcher()).not.toBeNull();
  const options = within(switcher()!).getAllByRole("option");
  expect(options.map(option => option.textContent)).toEqual(["README.md", "Tối ưu truy vấn", "Sửa lỗi đơn hàng"]);
  // glyph + title: a file tab shows its glyph, a session tab its state
  expect(options[0]!.querySelector(".i")).not.toBeNull();
  expect(options[1]!.querySelector(".state-glyph")).not.toBeNull();
  expect(chosen()).toBe("Tối ưu truy vấn");
  // nothing opens while Ctrl is held
  expect(viewer()).toEqual(README);
  ctrlTab();
  expect(chosen()).toBe("Sửa lỗi đơn hàng");
  ctrlTab(true);
  expect(chosen()).toBe("Tối ưu truy vấn");
  act(() => { releaseCtrl(); });
  expect(switcher()).toBeNull();
  expect(current()).toBe("s-run");
  expect(viewer()).toBeNull();
  // Esc closes the list and leaves the tab on screen
  ctrlTab();
  expect(chosen()).toBe("README.md");
  fireEvent.keyDown(window, { key: "Escape", code: "Escape", ctrlKey: true });
  expect(switcher()).toBeNull();
  releaseCtrl();
  expect(viewer()).toBeNull();
  expect(current()).toBe("s-run");
});

// S-SH-4 (M28-T10): in the Ctrl Tab list too, a diff row carries its file's status letter after the name; the file's own row does not
test("ctrl_tab_list_marks_a_diff_row_with_its_status_letter", async () => {
  await ready();
  await open("s-run");
  await act(async () => { useUi.getState().openViewer({ kind: "file", sessionId: "s-run", path: "src/queries/report.sql" }); await tick(); });
  await act(async () => { useUi.getState().openViewer({ kind: "diff", sessionId: "s-run", group: "changes", path: "src/queries/report.sql" }); await tick(); });
  ctrlTab();
  const [diff, file] = within(switcher()!).getAllByRole("option");
  await waitFor(() => expect(diff!.querySelector(".tab-letter")).toHaveTextContent("M"));
  expect(diff!.querySelector(".tab-letter")).toHaveClass("chg-st", "mod");
  expect(diff!.querySelector(".tab-letter")?.previousElementSibling).toHaveClass("tab-switcher-title");
  expect(file).toHaveTextContent("report.sql");
  expect(file!.querySelector(".tab-letter")).toBeNull();
  fireEvent.keyDown(window, { key: "Escape", code: "Escape", ctrlKey: true });
  releaseCtrl();
});

// S-GL-4, S-SH-4: a quick Ctrl Tab is the previous recent tab, and Ctrl Shift Tab the other end of that list
test("ctrl_tab_goes_to_the_previous_recent_tab_outside_a_terminal", async () => {
  await ready();
  await open("s-a1", "s-run", "s-perm");
  ctrlTab();
  releaseCtrl();
  expect(current()).toBe("s-run");
  ctrlTab();
  releaseCtrl();
  expect(current()).toBe("s-perm");
  ctrlTab(true);
  releaseCtrl();
  expect(current()).toBe("s-a1");
});

// S-GL-6: inside a terminal Ctrl Tab is still the way out; the bracket chords still switch tabs from there
test("ctrl_tab_still_leaves_a_terminal", async () => {
  const { api, container } = await ready();
  await open("s-a1");
  const session = api.sessions.find(item => item.id === "s-wait")!;
  Object.assign(session, { mode: "terminal", host_id: "wsl:Ubuntu", team: null });
  act(() => useSessions.getState().upsert({ ...session }));
  await open("s-wait");
  const terminal = await waitFor(() => {
    const element = container.querySelector(".term-host");
    expect(element).not.toBeNull();
    return element!;
  });
  ctrlTab(false, terminal);
  ctrlTab(true, terminal);
  expect(switcher()).toBeNull();
  releaseCtrl();
  expect(current()).toBe("s-wait");
  expect(useTabs.getState().tabs).toEqual(["s-a1", "s-wait"]);
  next(terminal);
  expect(current()).toBe("s-a1");
});

// S-GL-4 (M28-T09): Alt 1–9 picks tab n of the open workspace, file and diff tabs included; a missing slot does nothing
test("alt_digits_pick_tab_n_of_the_open_workspace", async () => {
  await ready();
  await open("s-a1", "s-run");
  await openReadme();
  alt(1);
  expect(current()).toBe("s-a1");
  expect(viewer()).toBeNull();
  alt(3);
  expect(viewer()).toEqual(README);
  alt(2);
  expect(current()).toBe("s-run");
  expect(viewer()).toBeNull();
  alt(9);
  expect(current()).toBe("s-run");
  // the sidebar order is the Ctrl Shift arrows' (and Ctrl 1–9's)
  const first = document.querySelector<HTMLElement>("nav.sidebar button[data-session-id]")!.dataset.sessionId!;
  fireEvent.keyDown(window, { key: "ArrowDown", ctrlKey: true, shiftKey: true });
  expect(current()).not.toBe("s-run");
  act(() => useUi.setState({ currentSessionId: null }));
  fireEvent.keyDown(window, { key: "ArrowDown", ctrlKey: true, shiftKey: true });
  expect(current()).toBe(first);
});

// S-GL-4 (M28-T09): Ctrl 1–9 opens the workspace of the n-th session in sidebar order at the tab it showed last
test("ctrl_digits_open_workspace_n_in_sidebar_order_at_its_active_tab", async () => {
  const { api } = await ready(undefined, false);
  act(() => useUi.setState({ openProjects: new Set(api.seed.projects.map(project => project.id)) }));
  const ids = [...new Set([...document.querySelectorAll<HTMLElement>("nav.sidebar button[data-session-id]")].map(card => card.dataset.sessionId!))];
  const slot = ids.indexOf("s-run") + 1;
  const other = ids.find(id => id !== "s-run")!;
  await open("s-run");
  await openReadme();
  await open(other);
  expect(useTabs.getState().strip.map(tab => tab.session_id)).toEqual([other]);
  ctrl(slot);
  // the workspace comes back at its file tab, not at the session's own tab
  expect(viewer()).toEqual(README);
  expect(current()).toBe("s-run");
  // a session with no tab yet opens its own
  const fresh = ids.find(id => id !== "s-run" && id !== other)!;
  ctrl(ids.indexOf(fresh) + 1);
  expect(current()).toBe(fresh);
  expect(viewer()).toBeNull();
});

// S-GL-4, S-SH-4 (M28-T09): Ctrl Shift T reopens the last closed tab of the open workspace; a session tab comes back with
// its session as it is (asleep) and nothing wakes; with no workspace open, the last closed tab of all comes back
test("ctrl_shift_t_reopens_the_last_closed_tab_and_wakes_nothing", async () => {
  const { api } = await ready();
  await open("s-a1", "s-run");
  await openReadme();
  act(() => useUi.getState().closeViewer());
  // s-a1 waits for input: closing its tab puts it to sleep
  await act(async () => { useUi.getState().openSession("s-a1"); await tick(); });
  fireEvent.click(document.querySelector<HTMLElement>('[data-tab-session="s-a1"] .session-tab-close')!);
  await waitFor(() => expect(useTabs.getState().tabs).toEqual(["s-run"]));
  expect(useSessions.getState().byId["s-a1"]!.state).toBe("sleeping");
  reopen();
  await waitFor(() => expect(useTabs.getState().tabs).toEqual(["s-run", "s-a1"]));
  expect(current()).toBe("s-a1");
  expect(useSessions.getState().byId["s-a1"]!.state).toBe("sleeping");
  reopen();
  await waitFor(() => expect(viewer()).toEqual(README));
  expect(useTabs.getState().strip.map(tab => tab.kind)).toEqual(["session", "session", "file"]);
  // nothing more to reopen
  reopen();
  expect(viewer()).toEqual(README);
  expect(api.calls.filter(call => call.name === "sessionWake")).toEqual([]);
  // the workspace's last tab closed: the home screen, and the tab comes back
  await act(async () => { useUi.getState().closeFileTabs(useTabs.getState().strip.filter(tab => tab.kind === "file").map(tab => tab.id)); await tick(); });
  await act(async () => { useUi.getState().closeTabs(["s-run", "s-a1"]); await tick(); });
  expect(useTabs.getState().current).toBeNull();
  reopen();
  await waitFor(() => expect(current()).toBe("s-a1"));
  expect(api.calls.filter(call => call.name === "sessionWake")).toEqual([]);
});

// S-GL-4: Ctrl W is the shell's delete-word: the app never takes it
test("ctrl_w_is_never_taken", async () => {
  await ready();
  await open("s-a1", "s-run");
  const composer = await screen.findByRole("textbox", { name: /nhắn|message/i });
  const event = new KeyboardEvent("keydown", { key: "w", ctrlKey: true, bubbles: true, cancelable: true });
  composer.dispatchEvent(event);
  expect(event.defaultPrevented).toBe(false);
  expect(useTabs.getState().tabs).toEqual(["s-a1", "s-run"]);
  expect(current()).toBe("s-run");
});

// S-GL-4, S-UX-8: the tab keys are rows of Settings › Phím tắt, and a rebinding is followed at once
test("settings_lists_the_tab_rows_and_a_rebinding_is_followed", async () => {
  await ready(api => {
    api.seed.settings.shortcuts = { bindings: { "tab-cycle": ["Ctrl+Alt+J", "Ctrl+Alt+K"], "close-tab": ["Ctrl+Alt+W"] }, terminal_policy: "app_first" };
  });
  await open("s-a1", "s-sleep");
  // the default chord is gone, the new one runs
  next();
  expect(current()).toBe("s-sleep");
  fireEvent.keyDown(window, { key: "j", code: "KeyJ", ctrlKey: true, altKey: true });
  expect(current()).toBe("s-a1");
  fireEvent.keyDown(window, { key: "k", code: "KeyK", ctrlKey: true, altKey: true });
  expect(current()).toBe("s-sleep");
  // the close action of the same table: an asleep session has nothing to end, so its tab just goes
  fireEvent.keyDown(window, { key: "w", code: "KeyW", ctrlKey: true, altKey: true });
  await waitFor(() => expect(useTabs.getState().tabs).toEqual(["s-a1"]));
  // and the rows are in the table
  act(() => useUi.getState().openSettings("shortcuts"));
  for (const label of ["Chuyển tab", "Chuyển tab vừa dùng", "Đóng tab", "Chọn tab 1–9", "Mở không gian làm việc 1–9", "Mở lại tab vừa đóng"]) {
    expect(await screen.findByText(label)).toBeInTheDocument();
  }
});
