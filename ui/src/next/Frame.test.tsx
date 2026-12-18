import css from "./frame.css?raw";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithApi } from "../test/render";
import { previewFake } from "../ipc/preview";
import { useUi } from "../state/ui";
import { useTabs } from "../state/tabs";
import { useSessions } from "../state/sessions";
import { useTranscript } from "../state/transcript";
import { useMonitor } from "../state/monitor";
import App from "./App";

async function setup(configure?: (api: ReturnType<typeof previewFake>) => void) {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  configure?.(api);
  for (const id of ["s-wait", "s-a1", "s-a2"])
    await api.tabsOpen({ kind: "session", session_id: id, target: null });
  const result = renderWithApi(<App />, api);
  await screen.findByRole("tab", { name: "Báo cáo doanh thu" });
  return result;
}

const originalWidth = Object.getOwnPropertyDescriptor(window, "innerWidth")!;
const setWindowWidth = (width: number) => Object.defineProperty(window, "innerWidth", { configurable: true, value: width });
beforeEach(() => setWindowWidth(1440));
afterEach(() => {
  localStorage.removeItem("ac.next.rightOpen");
  Object.defineProperty(window, "innerWidth", originalWidth);
});

const tabs = () => screen.getAllByRole("tablist");
const button = (name: string) => screen.getByRole("button", { name });
const paneCommand = async (user: Awaited<ReturnType<typeof setup>>["user"], name: string, index = 0) => {
  await user.click(screen.getAllByRole("button", { name: "Pane actions" })[index]!);
  return within(screen.getByRole("menu", { name: "Pane actions" })).getByRole("menuitem", { name });
};
const tabCommand = (tab: string, name: string) => {
  fireEvent.contextMenu(screen.getByRole("tab", { name: tab }));
  return within(screen.getByRole("menu")).getByRole("menuitem", { name });
};
const names = () => tabs().map(list => within(list).queryAllByRole("tab").map(tab => tab.getAttribute("aria-label")));
const paneSeam = () => screen.getByRole("separator", { name: "Resize panes" });

it("tab_close_slot_is_reserved_on_every_unpinned_tab", async () => {
  await setup();
  for (const tab of screen.getAllByRole("tab")) {
    expect(within(tab.closest(".tab")!).getByRole("button", { name: `Close ${tab.getAttribute("aria-label")}` })).toBeInTheDocument();
  }
  expect(css).toMatch(/\.tab-action\s*\{[^}]*width:\s*16px;[^}]*height:\s*16px;[^}]*flex:\s*none;/);
});
it("agent_tab_shows_state_dot_only_when_working_waiting_or_failed", async () => {
  await setup();
  const tab = screen.getByRole("tab", { name: "Sửa lỗi đơn hàng" });
  const session = useSessions.getState().byId["s-a1"]!;
  for (const state of ["working", "waiting_input", "needs_permission", "error", "sleeping", "done", "exited", "starting", "disconnected"] as const) {
    act(() => useSessions.getState().upsert({ ...session, state }));
    const dot = tab.querySelector(".tab-state");
    if (["working", "waiting_input", "needs_permission", "error"].includes(state)) {
      expect(dot).toHaveAttribute("data-state", state);
    } else {
      expect(dot).toBeNull();
    }
  }
});
it("middle click closes unpinned tabs and leaves pinned tabs open", async () => {
  const { user } = await setup();
  await user.click(tabCommand("Báo cáo doanh thu", "Pin"));
  const pinned = screen.getByRole("tab", { name: "Báo cáo doanh thu" });
  fireEvent(pinned, new MouseEvent("auxclick", { bubbles: true, button: 1 }));
  expect(pinned).toBeInTheDocument();
  expect(pinned.closest(".tab")!.querySelector(".tab-pin")).toBeInTheDocument();
  const other = screen.getByRole("tab", { name: "Sửa lỗi đơn hàng" });
  fireEvent(other, new MouseEvent("auxclick", { bubbles: true, button: 1 }));
  await waitFor(() => expect(other).not.toBeInTheDocument());
});
it("scrolls the selected tab into view and distinguishes unfocused selection", async () => {
  expect(css).toMatch(/\.tab\s*\{[^}]*min-width:\s*96px;[^}]*max-width:\s*200px;/);
  const { user } = await setup();
  const first = screen.getByRole("tab", { selected: false });
  const scroll = vi.fn();
  Object.defineProperty(first.closest(".tab"), "scrollIntoView", { configurable: true, value: scroll });
  await user.click(first);
  expect(scroll).toHaveBeenCalledWith({ block: "nearest", inline: "nearest" });
  await user.click(await paneCommand(user, "Split right"));
  const active = screen.getAllByRole("tab", { selected: true });
  expect(active).toHaveLength(2);
  expect(active.map(tab => tab.closest(".pane")!.getAttribute("data-focused"))).toEqual(["false", "true"]);
  expect(css).toMatch(/\.tab\[data-active="true"\]\s*\{[^}]*background: rgba\(255,255,255,\.05\)/);
  expect(css).toMatch(/\.pane\[data-focused="true"\] \.tab\[data-active="true"\]\s*\{[^}]*background: var\(--active-tab\)/);
});
it("tab tooltip shows branch and file path, and closes during drag or menu", async () => {
  const { user, api } = await setup();
  const session = api.seed.sessions.find(s => s.id === "s-a1")!;
  const agent = screen.getByRole("tab", { name: session.title });
  await user.hover(agent);
  expect(await screen.findByText(session.worktree!.branch, { selector: ".tooltip div" })).toBeVisible();
  fireEvent.dragStart(agent);
  await waitFor(() => expect(screen.queryByRole("tooltip")).toBeNull());
  fireEvent.dragEnd(agent);
  fireEvent.contextMenu(agent);
  expect(screen.queryByRole("tooltip")).toBeNull();
  await user.keyboard("{Escape}");
  act(() => useUi.getState().openViewer({ kind: "file", sessionId: session.id, path: "src/lib.ts" }));
  const file = await screen.findByRole("tab", { name: "src/lib.ts" });
  await user.hover(file);
  const tip = await screen.findByRole("tooltip");
  expect(tip).toHaveTextContent(/src[\\/]lib\.ts/);
  expect(tip).toHaveTextContent(session.cwd);
});
describe("outer panel resize", () => {
  const leftSeam = () => screen.getByRole("separator", { name: "Resize workspace sidebar" });
  const rightSeam = () => screen.getByRole("separator", { name: "Resize right panel" });
  const widths = () => {
    const { style } = screen.getByRole("main").parentElement!;
    return [style.getPropertyValue("--left-width"), style.getPropertyValue("--right-width")];
  };
  const resizeWindow = (width: number) => act(() => {
    setWindowWidth(width);
    window.dispatchEvent(new Event("resize"));
  });
  const capture = (seam: HTMLElement) => Object.assign(seam, {
    setPointerCapture: vi.fn(), hasPointerCapture: vi.fn(() => true), releasePointerCapture: vi.fn(),
  });

  beforeEach(() => {
    const matchMedia = window.matchMedia.bind(window);
    vi.spyOn(window, "matchMedia").mockImplementation(query => query === "(max-width: 44em)"
      ? { ...matchMedia(query), matches: window.innerWidth <= 704 }
      : matchMedia(query));
  });
  afterEach(() => {
    localStorage.removeItem("ac.next.outerWidths");
    vi.mocked(window.matchMedia).mockRestore();
  });

  it("right_panel_starts_closed_below_1440", async () => {
    setWindowWidth(1280);
    await setup();
    expect(button("Toggle right panel")).toHaveAttribute("aria-pressed", "false");
    expect(screen.queryByRole("complementary")).toBeNull();
  });
  it("opens a drawer at 1280, without resizing the sidebar, and restores focus on Escape", async () => {
    setWindowWidth(1280);
    const { user } = await setup();
    const trigger = button("Toggle right panel");
    const leftWidth = widths()[0];
    await user.click(trigger);
    expect(screen.getByRole("complementary")).toBeVisible();
    expect(screen.getByRole("main").parentElement).toHaveAttribute("data-right-overlay", "true");
    expect(screen.queryByRole("separator", { name: "Resize right panel" })).toBeNull();
    expect(widths()[0]).toBe(leftWidth);
    expect(button("Explorer")).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("complementary")).toBeNull();
    expect(trigger).toHaveFocus();
  });
  it("honors a saved open choice below 1440", async () => {
    setWindowWidth(1280);
    localStorage.setItem("ac.next.rightOpen", "true");
    await setup();
    expect(button("Toggle right panel")).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("complementary")).toBeVisible();
    expect(screen.queryByRole("separator", { name: "Resize right panel" })).toBeNull();
  });
  it("outer_seams_are_independent", async () => {
    const api = previewFake("three-terminals");
    api.seed.settings.language = "en";
    const { container, user } = renderWithApi(<App />, api);
    await screen.findByRole("tab", { name: "Shell" });
    await user.click(await paneCommand(user, "Split down"));
    const inner = paneSeam();
    const terminal = container.querySelector(".term");
    expect(terminal).toBeInTheDocument();
    fireEvent.keyDown(inner, { key: "ArrowDown" });
    expect(inner).toHaveAttribute("aria-valuenow", "52");
    fireEvent.keyDown(inner, { key: "ArrowDown", shiftKey: true });
    expect(inner).toHaveAttribute("aria-valuenow", "62");
    expect(screen.queryByRole("separator", { name: "Resize workspace sidebar" })).toBeInTheDocument();
    const left = capture(leftSeam());
    const right = capture(rightSeam());
    expect(left).toHaveAttribute("aria-orientation", "vertical");
    expect(right).toHaveAttribute("aria-orientation", "vertical");
    expect(widths()).toEqual(["264px", "256px"]);

    fireEvent.pointerDown(left, { pointerId: 7, clientX: 300 });
    expect(left.setPointerCapture).toHaveBeenCalledWith(7);
    fireEvent.pointerMove(left, { pointerId: 7, clientX: 348 });
    expect(widths()).toEqual(["312px", "256px"]);
    fireEvent.pointerUp(left, { pointerId: 7, clientX: 348 });
    expect(left.releasePointerCapture).toHaveBeenCalledWith(7);

    act(() => right.focus());
    await user.keyboard("{ArrowLeft}{Shift>}{ArrowLeft}{/Shift}");
    expect(widths()).toEqual(["312px", "336px"]);
    fireEvent.pointerDown(right, { pointerId: 8, clientX: 944 });
    fireEvent.pointerMove(right, { pointerId: 8, clientX: 920 });
    fireEvent.pointerUp(right, { pointerId: 8, clientX: 920 });
    expect(widths()).toEqual(["312px", "360px"]);
    expect(left).toHaveAttribute("aria-valuenow", "312");
    expect(right).toHaveAttribute("aria-valuenow", "360");
    expect(paneSeam()).toBe(inner);
    expect(inner).toHaveAttribute("aria-valuenow", "62");
    expect(container.querySelector(".term")).toBe(terminal);
  });

  it("clamps wide columns and restores their widths after collapse and narrow overlay", async () => {
    const { user } = await setup();
    fireEvent.keyDown(leftSeam(), { key: "End" });
    expect(leftSeam()).toHaveAttribute("aria-valuemax", "500");
    fireEvent.keyDown(rightSeam(), { key: "End" });
    expect(widths()).toEqual(["500px", "578px"]);
    fireEvent.keyDown(rightSeam(), { key: "Home" });
    expect(rightSeam()).toHaveAttribute("aria-valuemin", "220");
    expect(widths()).toEqual(["500px", "220px"]);
    fireEvent.keyDown(rightSeam(), { key: "End" });

    resizeWindow(1000);
    expect(widths()).toEqual(["500px", "578px"]);
    expect(screen.queryByRole("separator", { name: "Resize right panel" })).toBeNull();
    fireEvent.keyDown(leftSeam(), { key: "ArrowLeft" });
    expect(widths()).toEqual(["484px", "578px"]);
    expect(leftSeam()).toHaveAttribute("aria-valuemax", "500");
    resizeWindow(1440);
    expect(widths()).toEqual(["484px", "578px"]);
    await user.click(button("Toggle sidebar"));
    expect(screen.queryByRole("separator", { name: "Resize workspace sidebar" })).toBeNull();
    await user.click(button("Toggle right panel"));
    expect(screen.queryByRole("separator", { name: "Resize right panel" })).toBeNull();
    await user.click(button("Toggle sidebar"));
    await user.click(button("Toggle right panel"));
    expect(widths()).toEqual(["484px", "578px"]);

    const left = capture(leftSeam());
    fireEvent.pointerDown(left, { pointerId: 7, clientX: 444 });
    fireEvent.pointerMove(left, { pointerId: 7, clientX: 420 });
    resizeWindow(640);
    expect(left.releasePointerCapture).toHaveBeenCalledWith(7);
    expect(screen.queryAllByRole("separator")).toHaveLength(0);
    expect(screen.getByRole("navigation", { name: "Projects" })).toBeVisible();
    expect(screen.getByRole("complementary")).toBeVisible();
    resizeWindow(1440);
    expect(widths()).toEqual(["484px", "578px"]);
  });

  it("cancels an outer drag and releases capture on Escape, pointer cancel and unmount", async () => {
    const { unmount, user } = await setup();
    const left = capture(leftSeam());
    fireEvent.pointerDown(left, { pointerId: 7, clientX: 300 });
    fireEvent.pointerMove(left, { pointerId: 7, clientX: 340 });
    expect(widths()).toEqual(["304px", "256px"]);
    await user.keyboard("{Escape}");
    expect(left.releasePointerCapture).toHaveBeenCalledWith(7);
    fireEvent.pointerMove(left, { pointerId: 7, clientX: 360 });
    expect(widths()).toEqual(["264px", "256px"]);

    const right = capture(rightSeam());
    fireEvent.pointerDown(right, { pointerId: 8, clientX: 1024 });
    fireEvent.pointerMove(right, { pointerId: 8, clientX: 900 });
    expect(widths()).toEqual(["264px", "380px"]);
    fireEvent.pointerCancel(right, { pointerId: 8 });
    expect(right.releasePointerCapture).toHaveBeenCalledWith(8);
    expect(widths()).toEqual(["264px", "256px"]);
    fireEvent.pointerDown(right, { pointerId: 9, clientX: 1024 });
    unmount();
    expect(right.releasePointerCapture).toHaveBeenCalledWith(9);
  });

  it("restores only committed outer widths on remount", async () => {
    const { unmount } = await setup();
    fireEvent.keyDown(leftSeam(), { key: "ArrowRight" });
    const right = capture(rightSeam());
    fireEvent.pointerDown(right, { pointerId: 7, clientX: 1024 });
    fireEvent.pointerMove(right, { pointerId: 7, clientX: 980 });
    fireEvent.pointerUp(right, { pointerId: 7, clientX: 980 });
    fireEvent.pointerDown(right, { pointerId: 8, clientX: 980 });
    fireEvent.pointerMove(right, { pointerId: 8, clientX: 900 });
    unmount();
    await setup();
    expect(widths()).toEqual(["280px", "300px"]);
  });
});

it("rail_shows_workspaces_activity_settings_account_only", async () => {
  await setup();
  const rail = within(screen.getByRole("navigation", { name: "Destinations" }));
  expect(rail.getAllByRole("button").map(item => item.getAttribute("aria-label")))
    .toEqual(["Workspaces", "Sessions board", "Activity", "Settings", "Accounts"]);
});
// S-SV-5
it("board_hides_sidebar_and_right_panel_then_restores_workspace_selection", async () => {
  const { user } = await setup();
  const before = screen.getByRole("tab", { selected: true }).getAttribute("aria-label");
  expect(screen.getByRole("navigation", { name: "Projects" })).toBeVisible();
  await user.click(button("Sessions board"));
  expect(screen.getByRole("region", { name: "Sessions board" })).toBeVisible();
  expect(screen.queryByRole("navigation", { name: "Projects" })).toBeNull();
  expect(screen.queryByRole("complementary", { name: "Right panel" })).toBeNull();
  await user.click(button("Sessions board"));
  expect(screen.getByRole("navigation", { name: "Projects" })).toBeVisible();
  expect(screen.getByRole("tab", { selected: true })).toHaveAttribute("aria-label", before);
});
// S-SV-5
it("board_has_a_shortcut_and_a_palette_command", async () => {
  const { user } = await setup();
  expect(button("Sessions board")).toHaveAttribute("title", "Sessions board  Ctrl+Shift+B");
  await user.keyboard("{Control>}{Shift>}b{/Shift}{/Control}");
  expect(screen.getByRole("region", { name: "Sessions board" })).toBeVisible();
  await user.keyboard("{Control>}{Shift>}b{/Shift}{/Control}");
  expect(screen.queryByRole("region", { name: "Sessions board" })).toBeNull();
  await user.keyboard("{Control>}k{/Control}");
  await user.type(screen.getByRole("combobox"), "sessions board");
  await user.click(screen.getByRole("option", { name: /Sessions board/ }));
  expect(screen.getByRole("region", { name: "Sessions board" })).toBeVisible();
});
it("rail_survives_list_toggle", async () => {
  const { user, container } = await setup();
  expect(screen.getByRole("navigation", { name: "Projects" })).toBeVisible();
  const header = within(container.querySelector(".left-tools")!);
  const toggle = header.getByRole("button", { name: "Toggle sidebar" });
  expect(header.getAllByRole("button")).toEqual([toggle, button("Back"), button("Forward")]);
  expect(toggle).toHaveAttribute("aria-controls", "workspace-list");
  await user.click(toggle);
  expect(toggle).toHaveFocus();
  expect(toggle).toHaveAttribute("aria-expanded", "false");
  expect(screen.queryByRole("navigation", { name: "Projects" })).not.toBeInTheDocument();

  const rail = within(screen.getByRole("navigation", { name: "Destinations" }));
  for (const name of ["Workspaces", "Sessions board", "Activity", "Settings", "Accounts"])
    expect(rail.getByRole("button", { name })).toBeVisible();
  expect(rail.queryByRole("button", { name: "More" })).not.toBeInTheDocument();
  await user.click(rail.getByRole("button", { name: "Accounts" }));
  await user.click(screen.getByRole("menuitem", { name: "Projects" }));
  expect(await screen.findByRole("region", { name: "Projects" })).toBeVisible();
  expect(screen.queryByRole("navigation", { name: "Destinations" })).toBeNull();
});

it("returns focus to Accounts after opening Projects from the account menu", async () => {
  const { user } = await setup();
  await user.click(button("Accounts"));
  await user.click(screen.getByRole("menuitem", { name: "Projects" }));
  expect(await screen.findByRole("region", { name: "Projects" })).toBeVisible();
  await user.click(button("Back to app"));
  await waitFor(() => expect(button("Accounts")).toHaveFocus());
});

it("moves rail focus and opens Activity and Settings from the keyboard", async () => {
  const { user } = await setup();
  const workspaces = button("Workspaces");
  const activity = button("Activity");
  const accounts = button("Accounts");
  act(() => workspaces.focus());
  fireEvent.keyDown(workspaces, { key: "ArrowDown", isComposing: true });
  expect(workspaces).toHaveFocus();
  await user.keyboard("{End}");
  expect(accounts).toHaveFocus();
  await user.keyboard("{Home}{ArrowDown}{ArrowDown}{Enter}");
  expect(activity).toHaveFocus();
  expect(activity).toHaveAttribute("aria-expanded", "true");
  expect(workspaces).toHaveAttribute("aria-expanded", "false");
  const inbox = within(screen.getByRole("navigation", { name: "Activity" }));
  expect(inbox.getByRole("button", { name: "Sửa lỗi đơn hàng" })).toBeVisible();
  expect(inbox.getByRole("button", { name: "Báo cáo doanh thu" })).toBeVisible();

  await user.keyboard("{End}{Enter}");
  expect(screen.getByRole("menu", { name: "Accounts" })).toBeVisible();
  await user.keyboard("{Escape}");
  expect(accounts).toHaveFocus();
  await user.keyboard("{ArrowUp}{Enter}");
  await screen.findByRole("navigation", { name: "Settings" });
  await user.click(button("Back to app"));
  await waitFor(() => expect(button("Settings")).toHaveFocus());
  expect(activity).toHaveAttribute("aria-expanded", "true");
});

it("shows an empty Activity list and can switch back to Projects", async () => {
  const api = previewFake("empty");
  api.seed.settings.language = "en";
  const { user } = renderWithApi(<App />, api);
  await user.click(await screen.findByRole("button", { name: "Activity" }));
  const inbox = within(screen.getByRole("navigation", { name: "Activity" }));
  expect(await inbox.findByText("No sessions need your attention")).toBeVisible();
  const toggle = button("Toggle sidebar");
  await user.click(toggle);
  expect(screen.queryByRole("navigation", { name: "Activity" })).toBeNull();
  await user.keyboard("{Enter}");
  expect(screen.getByRole("navigation", { name: "Activity" })).toBeVisible();
  expect(toggle).toHaveFocus();
  await user.click(button("Workspaces"));
  expect(screen.getByRole("navigation", { name: "Projects" })).toBeVisible();
});

it("filters Activity by status and title with a count and an empty panel", async () => {
  const { user } = await setup();
  await user.click(button("Activity"));
  const inbox = within(screen.getByRole("navigation", { name: "Activity" }));
  const count = inbox.getByLabelText("Sessions shown");
  const filter = inbox.getByRole("button", { name: "Filter by status" });
  expect(Number(count.textContent)).toBeGreaterThan(3);
  const examples = [
    ["Needs permission", "Đẩy nhánh lên remote"],
    ["Waiting for you", "UAT-95 làm tròn tiền"],
    ["Error", "Báo cáo doanh thu"],
    ["Working", "Tối ưu truy vấn"],
  ];
  for (const [state, title] of examples) {
    await user.click(filter);
    const menu = within(screen.getByRole("menu", { name: "Filter by status" }));
    await user.click(menu.getByRole("menuitemradio", { name: state }));
    expect(inbox.getByRole("button", { name: title! })).toBeVisible();
    expect(inbox.queryByRole("button", { name: examples.find(pair => pair[0] !== state)![1] })).not.toBeInTheDocument();
  }
  await user.click(inbox.getByRole("button", { name: "Search Activity" }));
  const input = inbox.getByRole("searchbox", { name: "Search Activity" });
  expect(input).toHaveFocus();
  await user.type(input, "TRUY VẤN");
  expect(inbox.getByRole("button", { name: "Tối ưu truy vấn" })).toBeVisible();
  expect(count).toHaveTextContent(/^1$/);
  await user.clear(input);
  await user.type(input, "Báo cáo");
  expect(inbox.getByText("No matching sessions")).toBeVisible();
  expect(count).toHaveTextContent(/^0$/);
  await user.click(inbox.getByRole("button", { name: "Clear filters" }));
  expect(input).toHaveValue("");
  expect(input).toHaveFocus();
  expect(inbox.getByRole("button", { name: "Báo cáo doanh thu" })).toBeVisible();
});

it("workspace_rows_nest_agents_under_worktree", async () => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  api.seed.sessions = api.seed.sessions.filter(s => ["s-a1", "s-a2", "s-sleep", "s-ticket", "s-exit"].includes(s.id));
  Object.assign(api.seed.projects[2]!, { kind: "folder", repos: [] });
  for (const session of api.seed.sessions.filter(s => s.project_id === "c")) session.worktree = null;
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("button", { name: "Sửa lỗi đơn hàng" });
  const projects = within(screen.getByRole("navigation", { name: "Projects" }));
  const cardElement = projects.getByRole("group", { name: "Sửa lỗi đơn hàng" });
  const card = within(cardElement);
  const branch = card.getByRole("button", { name: "Fold or unfold Sửa lỗi đơn hàng" });
  expect(card.getByText("demo/sua-loi-don-hang")).toBeVisible();
  expect(branch).toHaveAttribute("aria-expanded", "true");
  expect(card.getByRole("button", { name: "Actions for Sửa lỗi đơn hàng" })).toBeVisible();
  await user.click(branch);
  expect(branch).toHaveAttribute("aria-expanded", "false");
  expect(card.queryByRole("button", { name: "Báo cáo doanh thu" })).not.toBeInTheDocument();
  await user.click(branch);
  const firstRow = card.getByRole("button", { name: "Sửa lỗi đơn hàng" });
  const nextRow = card.getByRole("button", { name: "Báo cáo doanh thu" });
  expect(firstRow.querySelector("svg")).toBeTruthy();
  expect(nextRow.querySelector("svg")).toBeTruthy();
  act(() => firstRow.focus());
  expect(firstRow).toHaveAttribute("tabindex", "0");
  expect(nextRow).toHaveAttribute("tabindex", "-1");
  await user.keyboard("{ArrowDown}");
  expect(nextRow).toHaveFocus();
  expect(firstRow).toHaveAttribute("tabindex", "-1");
  await user.keyboard("{Enter}");
  expect(await screen.findByRole("tab", { name: "Báo cáo doanh thu", selected: true })).toBeVisible();
  for (const name of ["Sửa lỗi đơn hàng", "Báo cáo doanh thu"]) {
    await user.click(card.getByRole("button", { name }));
    expect(await screen.findByRole("tab", { name, selected: true })).toBeVisible();
    expect(cardElement).toHaveAttribute("data-current", "true");
  }
  const folders = projects.getAllByRole("region", { name: "Project C" }).flatMap(region => within(region).getAllByRole("group"));
  expect(folders).toHaveLength(2);
  expect(within(folders[0]!).getByRole("button", { name: "Dò lỗi bằng terminal" })).toBeVisible();
  expect(within(folders[0]!).getByRole("button", { name: "Terminal trống" })).toBeVisible();
  expect(within(folders[1]!).getByRole("button", { name: "TICKET-12 Duplicate gift line" })).toBeVisible();
});
it("opens the selected project's settings and restores focus to its actions", async () => {
  const { user } = await setup();
  const actions = button("Actions for Project A");
  await user.click(actions);
  await user.click(within(screen.getByRole("menu", { name: "Project A" })).getByRole("menuitem", { name: "Project settings" }));
  expect(screen.getByRole("heading", { name: "Project A" })).toBeVisible();
  await user.click(button("Back to app"));
  await waitFor(() => expect(actions).toHaveFocus());
});

it("sidebar_header_has_filter_and_new_workspace_only", async () => {
  const { user } = await setup();
  const list = within(screen.getByRole("navigation", { name: "Projects" }));
  expect(list.queryByRole("button", { name: "Search" })).not.toBeInTheDocument();
  expect(list.getByRole("button", { name: "Filter and display" })).toBeVisible();
  expect(list.getByRole("button", { name: "New session" })).toBeVisible();
  await user.click(list.getByRole("button", { name: "Filter and display" }));
  const filter = within(screen.getByRole("dialog", { name: "Filter and display" }));
  expect(filter.getByRole("searchbox", { name: "Search workspaces" })).toHaveFocus();
  expect(filter.getByRole("button", { name: "Project" })).toHaveAttribute("aria-pressed", "true");
  expect(filter.getByRole("button", { name: "Add project" })).toBeVisible();
  await user.type(filter.getByRole("searchbox"), "UAT-95");
  expect(list.getByRole("button", { name: "UAT-95 làm tròn tiền" })).toBeVisible();
  expect(list.queryByRole("button", { name: "Báo cáo doanh thu" })).toBeNull();
  await user.keyboard("{Escape}");
  await user.click(list.getByRole("button", { name: "New session" }));
  expect(screen.getByRole("dialog", { name: "New session" })).toBeVisible();
  await user.keyboard("{Escape}");
  await user.click(list.getByRole("button", { name: "Filter and display" }));
  await user.click(within(screen.getByRole("dialog", { name: "Filter and display" })).getByRole("button", { name: "Add project" }));
  expect(screen.getByRole("dialog", { name: "Add a project" })).toBeVisible();
});

it("machine_heading_hidden_with_one_machine", async () => {
  await setup(api => {
    api.seed.hosts.push({ id: "ssh:box", name: "Build box", kind: "ssh", target: "box", enabled: true, distro: null, work_root: "/srv/work" });
    api.seed.sessions.forEach(session => { session.host_id = "ssh:box"; });
  });
  const list = within(screen.getByRole("navigation", { name: "Projects" }));
  expect(list.queryAllByText("Build box")).toHaveLength(0);
});

it("shows machine connection and folds its sessions when multiple machines have work", async () => {
  const { user } = await setup(api => {
    api.seed.hosts.push({ id: "ssh:box", name: "Build box", kind: "ssh", target: "box", enabled: true, distro: null, work_root: "/srv/work" });
    api.seed.sessions.forEach(s => { s.host_id = s.project_id === "b" ? "ssh:box" : "local"; });
  });
  const list = within(screen.getByRole("navigation", { name: "Projects" }));
  const machine = list.getByRole("button", { name: "Build box · 1 workspace" });
  expect(machine).toHaveTextContent("Build box1");
  expect(list.getByRole("button", { name: "DESKTOP-DEMO · 7 workspaces" })).toHaveTextContent("DESKTOP-DEMO7");
  act(() => useMonitor.setState(state => ({ snapshots: { ...state.snapshots, "ssh:box": { host_id: "ssh:box", state: "unreachable",
    health: null, sample: null, per_core: [], disks: [], net_rx_bps: null, net_tx_bps: null, uptime_s: null, alerts: [] } } })));
  expect(machine).toHaveAccessibleName("Build box · Disconnected · 1 workspace");
  act(() => {
    useMonitor.setState({ snapshots: {} });
    const session = useSessions.getState().byId["s-wait"]!;
    useSessions.getState().upsert({ ...session, state: "disconnected", reconnect: { attempt: 1, next_in_s: 10 } });
  });
  expect(machine).toHaveAccessibleName("Build box · Connecting · 1 workspace");
  await user.click(machine);
  expect(list.queryByRole("button", { name: "UAT-95 làm tròn tiền" })).toBeNull();
});
it.each(["UAT-95 làm tròn tiền", "Đẩy nhánh lên remote"])("shows the card title once while preserving the session label %s", async title => {
  await setup(api => {
    api.seed.sessions.forEach(s => { s.host_id = "local"; });
    api.seed.sessions.filter(s => s.project_id === "b").forEach(s => { s.state = "waiting_input"; s.unread = true; });
    api.seed.sessions.find(s => s.id === "s-perm")!.title = title;
    api.seed.transcripts["s-wait"] = [];
    api.seed.transcripts["s-perm"] = [];
  });
  const card = within(screen.getByRole("group", { name: "UAT-95 làm tròn tiền" }));
  expect(card.getAllByText("UAT-95 làm tròn tiền")).toHaveLength(1);
  expect(card.getAllByText("Needs you")).toHaveLength(1);
  expect(card.getAllByRole("button", { name: title }).find(row => row.dataset.session === "s-perm"))
    .toHaveTextContent(title === "UAT-95 làm tròn tiền" ? "Waiting for you" : title);
});
it("uses the quiet selection ring only for pane body focus", () => {
  expect(css).toMatch(/body\[data-ui="next"\] \.pane-body:focus-visible\s*\{[^}]*outline:\s*1px solid var\(--selection-ring\);/);
});
it("shows only one needs-you fallback per card and replaces it with a known question", async () => {
  await setup(api => {
    api.seed.sessions.forEach(s => { s.host_id = "local"; });
    api.seed.sessions.filter(s => s.project_id === "b").forEach(s => { s.state = "waiting_input"; s.unread = true; });
    api.seed.transcripts["s-wait"] = [];
    api.seed.transcripts["s-perm"] = [];
  });
  const card = within(screen.getByRole("group", { name: "UAT-95 làm tròn tiền" }));
  expect(card.getAllByText("Needs you")).toHaveLength(1);
  const session = useSessions.getState().byId["s-wait"]!;
  act(() => useTranscript.setState(state => ({ bySession: { ...state.bySession, [session.id]: [{ seq: 1000, at: session.updated_at, event: { type: "question_asked", request_id: "test-question", deadline: session.updated_at,
    questions: [{ header: "Review", question: "Change the rounding rule?", options: [], multi_select: false, allow_other: true, secret: false }] } }] } })));
  expect(card.getByText("Change the rounding rule?")).toHaveAttribute("data-attention", "true");
  expect(card.queryByText("Needs you")).toBeNull();
  expect(card.getByRole("button", { name: "Đẩy nhánh lên remote" })).toBeVisible();
});
it("keeps the selected idle card at full ink", async () => {
  await setup(api => {
    api.seed.sessions.filter(s => ["s-a1", "s-a2", "s-run"].includes(s.id)).forEach(s => { s.state = "sleeping"; });
  });
  const card = screen.getByRole("group", { name: "Sửa lỗi đơn hàng" });
  expect(card).toHaveAttribute("data-current", "true");
  expect(card).toHaveAttribute("data-visual", "idle");
  const dimRule = css.match(/\.workspace-card\[data-visual="idle"\][^{]*\{[^}]*opacity:\s*\.62;[^}]*\}/)?.[0];
  expect(dimRule).toContain('[data-current="false"]');
});
it.each([
  ["en", ["now", "5m", "3h", "32d"], "32 days ago"],
  ["vi", ["vừa xong", "5 phút", "3 giờ", "32 ngày"], "32 ngày trước"],
] as const)("shows compact card time in %s with a full title", async (language, labels, full) => {
  await setup(api => { api.seed.settings.language = language; });
  const card = within(screen.getByRole("group", { name: "Sửa lỗi đơn hàng" }));
  for (const [index, age] of [0, 5, 180, 46080].entries()) {
    const updated_at = new Date(Date.now() - age * 60000).toISOString();
    act(() => ["s-a1", "s-a2", "s-run"].forEach(id => {
      const session = useSessions.getState().byId[id]!;
      useSessions.getState().upsert({ ...session, updated_at });
    }));
    expect(card.getByRole("time")).toHaveTextContent(labels[index]!);
  }
  expect(card.getByRole("time")).toHaveAttribute("title", full);
});

it("shows a pending question with attention while the cards retain their order", async () => {
  await setup();
  const list = screen.getByRole("navigation", { name: "Projects" });
  const cards = () => Array.from(list.querySelectorAll(".workspace-card"), card => card.getAttribute("aria-label"));
  const order = cards();
  const session = useSessions.getState().byId["s-a2"]!;
  act(() => {
    useSessions.getState().upsert({ ...session, state: "waiting_input", unread: true });
    useTranscript.getState().append(session.id, { seq: 1000, at: session.updated_at, event: { type: "question_asked", request_id: "test-question", deadline: session.updated_at,
      questions: [{ header: "Review", question: "Change the rounding rule?", options: [], multi_select: false, allow_other: true, secret: false }] } });
  });
  const question = within(list).getByText("Change the rounding rule?");
  expect(question).toHaveAttribute("data-attention", "true");
  expect(question.closest(".workspace-card")).toHaveAttribute("data-visual", "attention");
  expect(cards()).toEqual(order);
  expect(css).toMatch(/\.workspace-card\[data-current="true"\]\s*\{[^}]*background:\s*var\(--selection\)[^}]*border-color:\s*var\(--selection-ring\)/);
});

it("starts a new session in an empty project from its plus button", async () => {
  const { user } = await setup(api => { api.seed.sessions = api.seed.sessions.filter(s => s.project_id !== "c"); });
  const list = within(screen.getByRole("navigation", { name: "Projects" }));
  await user.click(list.getByRole("button", { name: "New session in Project C" }));
  expect(within(screen.getByRole("dialog", { name: "New session" })).getByRole("combobox", { name: "Project" })).toHaveValue("c");
});

it("keeps selection, collapsed project groups and Activity across workspace views", async () => {
  const { user } = await setup();
  const list = within(screen.getByRole("navigation", { name: "Projects" }));
  expect(list.queryByRole("button", { name: "Search" })).toBeNull();
  expect(list.getByRole("button", { name: "New session" })).toBeVisible();
  await user.click(list.getByRole("button", { name: /^Project B/ }));
  expect(list.queryByRole("button", { name: "UAT-95 làm tròn tiền" })).not.toBeInTheDocument();
  const options = list.getByRole("button", { name: "Filter and display" });
  await user.click(options);
  const menu = () => within(screen.getByRole("dialog", { name: "Filter and display" }));
  expect(menu().getByRole("button", { name: "Project" })).toHaveAttribute("aria-pressed", "true");
  await user.click(menu().getByRole("button", { name: "None" }));
  expect(options).toHaveFocus();
  const flat = within(screen.getByRole("navigation", { name: "Workspaces" }));
  expect(flat.queryByRole("button", { name: /^Project B/ })).not.toBeInTheDocument();
  expect(flat.getByRole("button", { name: "UAT-95 làm tròn tiền" })).toBeVisible();
  expect(flat.getByRole("button", { name: "Báo cáo doanh thu" })).toHaveAttribute("aria-current", "true");
  await user.click(button("Activity"));
  const inbox = within(screen.getByRole("navigation", { name: "Activity" }));
  expect(inbox.getByRole("button", { name: "UAT-95 làm tròn tiền" })).toBeVisible();
  expect(inbox.queryByRole("button", { name: "Filter and display" })).not.toBeInTheDocument();
  await user.click(button("Workspaces"));
  await user.click(within(screen.getByRole("navigation", { name: "Workspaces" })).getByRole("button", { name: "Filter and display" }));
  expect(menu().getByRole("button", { name: "None" })).toHaveAttribute("aria-pressed", "true");
  await user.click(menu().getByRole("button", { name: "Project" }));
  const grouped = within(screen.getByRole("navigation", { name: "Projects" }));
  expect(grouped.getByRole("button", { name: /^Project B/ })).toHaveAttribute("aria-expanded", "false");
  expect(grouped.getByRole("button", { name: /^Project A/ })).toHaveAttribute("aria-expanded", "true");
  expect(grouped.getByRole("button", { name: "Báo cáo doanh thu" })).toHaveAttribute("aria-current", "true");
});

it("opens a hidden project's session without unhiding the project", async () => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  const project = api.seed.projects[1]!;
  project.hidden = true;
  const { user } = renderWithApi(<App />, api);
  const list = within(await screen.findByRole("navigation", { name: "Projects" }));
  expect(list.queryByRole("button", { name: "UAT-95 làm tròn tiền" })).not.toBeInTheDocument();
  const hidden = list.getByRole("button", { name: "Hidden projects (1)" });
  expect(hidden).toHaveAttribute("aria-expanded", "false");
  await user.click(hidden);
  await user.click(list.getByRole("button", { name: "UAT-95 làm tròn tiền" }));
  expect(await screen.findByRole("tab", { name: "UAT-95 làm tròn tiền", selected: true })).toBeVisible();
  expect(project.hidden).toBe(true);
  expect((await api.projectsList()).find(item => item.id === project.id)?.hidden).toBe(true);
  await user.click(hidden);
  expect(list.queryByRole("button", { name: "UAT-95 làm tròn tiền" })).not.toBeInTheDocument();
});

it("reports store failure once and retries the failed store, with no scan badges on repository rows", async () => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  api.seed.projects[0]!.repos[0]!.path = null;
  let finishRetry!: () => void;
  const hosts = vi.spyOn(api, "hostsList").mockRejectedValueOnce(new Error("offline"))
    .mockImplementationOnce(() => new Promise(resolve => { finishRetry = () => resolve(api.seed.hosts); }));
  const projects = vi.spyOn(api, "projectsList");
  const { user } = renderWithApi(<App />, api);
  const list = within(await screen.findByRole("navigation", { name: "Projects" }));
  const alert = await list.findByRole("alert");
  expect(alert).toHaveTextContent("Couldn’t load the workspace");
  expect(list.getAllByRole("alert")).toHaveLength(1);
  const card = within(list.getByRole("group", { name: "Sửa lỗi đơn hàng" }));
  expect(card.getByRole("button", { name: "Sửa lỗi đơn hàng" })).toBeVisible();
  expect(card.queryByRole("alert")).not.toBeInTheDocument();
  expect(card.queryByRole("button", { name: /retry/i })).not.toBeInTheDocument();
  const retry = within(alert).getByRole("button", { name: "Retry" });
  await user.click(retry);
  expect(retry).toBeDisabled();
  expect(retry).toHaveAttribute("aria-busy", "true");
  await user.click(retry);
  act(() => finishRetry());
  await waitFor(() => expect(list.queryByRole("alert")).not.toBeInTheDocument());
  expect(hosts).toHaveBeenCalledTimes(2);
  expect(projects).toHaveBeenCalledTimes(1);
  expect(list.queryByRole("button", { name: /retry/i })).not.toBeInTheDocument();
});

it("keeps selection and focus independent, switches workspaces and closes only a tab", async () => {
  const { user, api } = await setup();
  await user.click(await paneCommand(user, "Split right"));
  expect(names()).toEqual([["Sửa lỗi đơn hàng"], ["Báo cáo doanh thu"]]);
  expect(screen.getAllByRole("tab", { selected: true })).toHaveLength(2);
  await user.click(screen.getByRole("tab", { name: "Sửa lỗi đơn hàng" }));
  expect(useUi.getState().currentSessionId).toBe("s-a1");
  await user.click(button("Tối ưu truy vấn"));
  await screen.findByRole("tab", { name: "Tối ưu truy vấn" });
  expect(names()).toEqual([["Sửa lỗi đơn hàng", "Tối ưu truy vấn"], ["Báo cáo doanh thu"]]);
  await user.click(button("UAT-95 làm tròn tiền"));
  expect(tabs()).toHaveLength(1);
  await user.click(button("Báo cáo doanh thu"));
  expect(tabs()).toHaveLength(2);
  expect(screen.getByRole("tab", { name: "Tối ưu truy vấn" })).toHaveAttribute("aria-selected", "true");
  const second = screen.getByRole("tab", { name: "Báo cáo doanh thu" });
  act(() => second.focus());
  await user.keyboard("{Delete}");
  expect(tabs()).toHaveLength(1);
  expect(screen.getByRole("tab", { selected: true })).toHaveFocus();
  expect(api.seed.sessions.some(s => s.id === "s-a2")).toBe(true);
  expect(api.calls.some(c => c.name === "sessionDelete")).toBe(false);
});

it("reserves the rightmost title strip and keeps drag regions on top panes only", async () => {
  const { user } = await setup();
  await user.click(button("Toggle right panel"));
  await user.click(await paneCommand(user, "Split right"));
  const strips = () => tabs().map(list => list.parentElement!);
  expect(strips().map(strip => strip.hasAttribute("data-tauri-drag-region"))).toEqual([true, true]);
  expect(strips().map(strip => strip.getAttribute("data-top-right"))).toEqual([null, "true"]);
  expect(css).toContain('.strip[data-top-right="true"] { padding-inline-end: var(--window-controls); }');
  // The controls can also overlap the preceding top strip when the last pane is narrow.
  vi.spyOn(strips()[0]!, "getBoundingClientRect").mockReturnValue(new DOMRect(300, 0, 920, 36));
  vi.spyOn(document.querySelector(".right-tools")!, "getBoundingClientRect").mockReturnValue(new DOMRect(1100, 0, 184, 36));
  act(() => window.dispatchEvent(new Event("resize")));
  expect(strips()[0]!.style.getPropertyValue("--strip-window-reserve")).toBe("120px");
  await user.click(await paneCommand(user, "Split down", 1));
  expect(strips().map(strip => strip.hasAttribute("data-tauri-drag-region"))).toEqual([true, true, false]);
  expect(strips().flatMap(strip => [...strip.querySelectorAll("button[data-tauri-drag-region]")])).toEqual([]);
});
it("uses a single glow per pane, with focus winning over a running agent", async () => {
  const { user } = await setup(api => {
    for (const [id, agent] of [["s-a1", "claude"], ["s-a2", "codex"]] as const) {
      const session = api.seed.sessions.find(session => session.id === id)!;
      session.state = "working";
      session.agent = agent;
    }
  });
  await user.click(await paneCommand(user, "Split right"));
  const glows = () => tabs().map(list => list.closest(".pane")?.getAttribute("data-glow"));
  expect(glows()).toEqual(["claude", "focus"]);
  await user.click(screen.getByRole("tab", { name: "Sửa lỗi đơn hàng" }));
  expect(glows()).toEqual(["focus", "codex"]);
});
it("tab_row_moves_pin_and_move_to_context_menu", async () => {
  await setup();
  const tab = screen.getByRole("tab", { name: "Báo cáo doanh thu" });
  const buttons = within(tab.closest(".tab")!).getAllByRole("button");
  expect(buttons.map(item => item.title)).toEqual(["Close Báo cáo doanh thu"]);

  fireEvent.contextMenu(tab);
  const menu = within(screen.getByRole("menu"));
  expect(menu.getByRole("menuitem", { name: "Pin" })).toBeEnabled();
  expect(menu.getByRole("menuitem", { name: "Move tab to next pane" })).toBeVisible();
});
it.each(["Close other tabs", "Close tabs to the left", "Close tabs to the right"])(
  "%s skips pinned tabs",
  async command => {
    const { user } = await setup();
    await user.click(tabCommand("Sửa lỗi đơn hàng", "Pin"));
    await user.click(button("Tối ưu truy vấn"));
    const newest = await screen.findByRole("tab", { name: "Tối ưu truy vấn" });
    expect(newest).toHaveAttribute("aria-selected", "true");
    const invoking = command.endsWith("right") ? "Báo cáo doanh thu" : "Tối ưu truy vấn";
    await user.click(tabCommand(invoking, command));
    expect(names()).toEqual([["Sửa lỗi đơn hàng", invoking]]);
  },
);
it("runs move and close from the initiating pane menu", async () => {
  const { user } = await setup();
  expect(button("Pane actions")).toBeVisible();
  expect(screen.queryByRole("button", { name: "Split right" })).toBeNull();
  expect(await paneCommand(user, "Close pane")).toBeDisabled();
  await user.keyboard("{Escape}");
  await user.click(await paneCommand(user, "Split right"));
  await user.click(await paneCommand(user, "Move tab to next pane", 0));
  expect(names()).toEqual([["Báo cáo doanh thu", "Sửa lỗi đơn hàng"]]);
  await user.click(await paneCommand(user, "Split down"));
  await user.click(await paneCommand(user, "Close pane", 0));
  expect(names()).toEqual([["Sửa lỗi đơn hàng"]]);

  await user.click(await paneCommand(user, "Split right"));
  expect(names()).toEqual([[], ["Sửa lỗi đơn hàng"]]);
  await user.click(await paneCommand(user, "Close pane", 0));
  expect(names()).toEqual([["Sửa lỗi đơn hàng"]]);
});
it("supports arrow navigation, nested splits, keyboard moves and bounded separators", async () => {
  const { user } = await setup();
  const first = screen.getByRole("tab", { name: "Sửa lỗi đơn hàng" });
  act(() => first.focus());
  await user.keyboard("{ArrowLeft}");
  expect(screen.getByRole("tab", { name: "Báo cáo doanh thu" })).toHaveFocus();
  await user.keyboard("{ArrowRight}{Enter}");
  expect(useUi.getState().currentSessionId).toBe("s-a1");
  await user.click(await paneCommand(user, "Split down"));
  const seam = paneSeam();
  expect(seam).toHaveAttribute("aria-orientation", "horizontal");
  act(() => seam.focus());
  await user.keyboard("{ArrowDown}{Shift>}{ArrowDown}{/Shift}");
  expect(seam).toHaveAttribute("aria-valuenow", "62");
  await user.keyboard("{Shift>}{ArrowUp>6/}{/Shift}");
  expect(seam).toHaveAttribute("aria-valuenow", "15");
  await user.click(await paneCommand(user, "Split right", 1));
  expect(tabs()).toHaveLength(3);
  await user.click(tabCommand("Sửa lỗi đơn hàng", "Move tab to next pane"));
  expect(tabs()).toHaveLength(2);
  expect(screen.getAllByRole("tab")).toHaveLength(2);
});

it("cancels drag, preserves order on rejected writes and reveals rail controls", async () => {
  const { user, api } = await setup();
  const before = names();
  const first = screen.getByRole("tab", { name: "Sửa lỗi đơn hàng" });
  fireEvent.dragStart(first);
  fireEvent.dragEnd(first);
  expect(names()).toEqual(before);
  vi.spyOn(api, "tabsPin").mockRejectedValueOnce(new Error("offline"));
  await user.click(tabCommand("Báo cáo doanh thu", "Pin"));
  await waitFor(() => expect(useTabs.getState().pinned.size).toBe(0));
  expect(names()).toEqual(before);
  await user.click(button("Toggle sidebar"));
  await user.click(button("Toggle right panel"));
  expect(button("Toggle sidebar")).toBeVisible();
  expect(button("Toggle right panel")).toBeVisible();
  await user.click(button("Minimize"));
  expect(api.calls.some(c => c.name === "windowMinimize")).toBe(true);
});

it("pins, reorders by keyboard, drops between panes and restores a single strip on remount", async () => {
  const { user, api, unmount } = await setup();
  await user.click(tabCommand("Báo cáo doanh thu", "Pin"));
  expect(names()).toEqual([["Báo cáo doanh thu", "Sửa lỗi đơn hàng"]]);
  expect(screen.queryByRole("button", { name: "Close Báo cáo doanh thu" })).not.toBeInTheDocument();
  await user.click(tabCommand("Báo cáo doanh thu", "Unpin"));
  act(() => screen.getByRole("tab", { name: "Sửa lỗi đơn hàng" }).focus());
  await user.keyboard("{Control>}{Shift>}{ArrowLeft}{/Shift}{/Control}");
  expect(names()).toEqual([["Sửa lỗi đơn hàng", "Báo cáo doanh thu"]]);
  await user.click(await paneCommand(user, "Split right"));
  const source = screen.getByRole("tab", { name: "Sửa lỗi đơn hàng" });
  const target = tabs().find(list => !list.contains(source))!;
  fireEvent.dragStart(source);
  fireEvent.dragOver(target);
  fireEvent.drop(target);
  expect(tabs()).toHaveLength(1);
  expect(screen.getAllByRole("tab")).toHaveLength(2);
  await user.click(await paneCommand(user, "Split right"));
  expect(tabs()).toHaveLength(2);
  unmount();
  renderWithApi(<App />, api);
  await screen.findByRole("tab", { name: "Sửa lỗi đơn hàng" });
  expect(tabs()).toHaveLength(1);
  expect(screen.getAllByRole("tab")).toHaveLength(2);
});

it("ignores composing key events and handles pointer cancellation without resizing afterward", async () => {
  const { user } = await setup();
  const tab = screen.getByRole("tab", { name: "Báo cáo doanh thu" });
  fireEvent.keyDown(tab, { key: "Delete", isComposing: true });
  expect(screen.getAllByRole("tab")).toHaveLength(2);
  await user.click(await paneCommand(user, "Split right"));
  const seam = paneSeam();
  seam.setPointerCapture = vi.fn();
  seam.releasePointerCapture = vi.fn();
  vi.spyOn(seam.parentElement!, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 0, 100, 100));
  fireEvent.pointerDown(seam, { pointerId: 7, clientX: 50 });
  fireEvent.pointerMove(seam, { pointerId: 7, clientX: 95 });
  expect(seam).toHaveAttribute("aria-valuenow", "85");
  fireEvent.pointerCancel(seam, { pointerId: 7 });
  fireEvent.pointerMove(seam, { pointerId: 7, clientX: 20 });
  expect(seam).toHaveAttribute("aria-valuenow", "85");
  expect(seam.releasePointerCapture).toHaveBeenCalledWith(7);
});

it("keeps keyboard focus after a split and activates the other pane from its body", async () => {
  const { user } = await setup();
  const split = button("Pane actions");
  act(() => split.focus());
  await user.keyboard("{Enter}{Enter}");
  expect(screen.getByRole("tab", { name: "Báo cáo doanh thu" })).toHaveFocus();
  await user.click(screen.getAllByRole("tabpanel")[0]!);
  expect(useUi.getState().currentSessionId).toBe("s-a1");
  await user.click(button("Back"));
  expect(useUi.getState().currentSessionId).toBe("s-a2");
  await user.click(button("Forward"));
  expect(useUi.getState().currentSessionId).toBe("s-a1");
});

it("new_tab_targets_invoking_leaf", async () => {
  const { user, api } = await setup();
  await user.click(await paneCommand(user, "Split right"));
  await user.click(screen.getByRole("tab", { name: "Sửa lỗi đơn hàng" }));
  const other = screen.getByRole("tab", { name: "Báo cáo doanh thu" }).closest("section")!;
  const trigger = within(other).getByRole("button", { name: "New tab" });
  const open = vi.spyOn(api, "tabsOpen");
  const shells = vi.spyOn(api, "terminalAvailableShells");
  const create = vi.spyOn(api, "sessionCreate");

  act(() => trigger.focus());
  await user.keyboard("{Enter}");
  const menu = screen.getByRole("menu", { name: "New tab" });
  expect(other).toHaveAttribute("data-focused", "false");
  expect(within(menu).getByRole("menuitem", { name: "New terminal" })).toHaveFocus();
  expect(shells).not.toHaveBeenCalled();
  expect(open).not.toHaveBeenCalled();
  expect(create).not.toHaveBeenCalled();

  await user.keyboard("{Enter}");
  const picker = screen.getByRole("dialog", { name: "New terminal" });
  const submit = within(picker).getByRole("button", { name: "Open shell" });
  await waitFor(() => expect(submit).toBeEnabled());
  await user.click(submit);
  expect(await within(other).findByRole("tab", { name: "Terminal 1" })).toBeVisible();
  expect(open.mock.calls.map(([target]) => target).filter(target => target.kind === "terminal"))
    .toEqual([{ kind: "terminal", session_id: "s-a2", target: null }]);
  expect(create).not.toHaveBeenCalled();
});

it("pending_creation_tracks_one_leaf", async () => {
  const { api, user } = await setup();
  await user.click(await paneCommand(user, "Split right"));
  await user.click(screen.getByRole("tab", { name: "Sửa lỗi đơn hàng" }));
  const target = () => screen.getByRole("tab", { name: "Báo cáo doanh thu" }).closest("section")!;
  const sidebar = within(screen.getByRole("navigation", { name: "Projects" }));
  const originalCreate = api.sessionCreate.bind(api);
  let finish!: () => void;
  const create = vi.spyOn(api, "sessionCreate").mockImplementation(async input => {
    await new Promise<void>(resolve => { finish = resolve; });
    return originalCreate(input);
  });
  async function openDraft(title: string, branch: string) {
    await user.click(within(target()).getByRole("button", { name: "New tab" }));
    await user.click(screen.getByRole("menuitem", { name: "New Codex session" }));
    const dialog = within(screen.getByRole("dialog", { name: "New session" }));
    await user.type(await dialog.findByLabelText("Session name"), title);
    await user.type(dialog.getByLabelText("Branch"), branch);
    return dialog.getByRole("button", { name: "Create session" });
  }

  const submit = await openDraft("Release checks", "release-checks");
  const form = submit.closest("form")!;
  act(() => {
    form.requestSubmit(submit);
    form.requestSubmit(submit);
  });
  await waitFor(() => expect(create).toHaveBeenCalledTimes(1));
  expect(sidebar.queryAllByRole("button", { name: "Release checks" })).toHaveLength(1);
  expect(sidebar.getByRole("button", { name: "Release checks" })).toHaveTextContent("Creating session…");
  expect(within(target()).getByRole("status")).toHaveTextContent("Creating session…");
  expect(within(screen.getByRole("main")).getAllByText("Creating session…")).toHaveLength(1);
  expect(screen.queryByRole("dialog", { name: "New session" })).toBeNull();
  await user.click(within(target()).getByRole("button", { name: "New tab" }));
  expect(screen.getByRole("menuitem", { name: /^New Codex session/ })).toBeDisabled();
  await user.keyboard("{Escape}");
  await user.click(sidebar.getByRole("button", { name: "UAT-95 làm tròn tiền" }));
  expect(within(screen.getByRole("main")).queryByText("Creating session…")).toBeNull();
  await user.click(sidebar.getByRole("button", { name: "Release checks" }));
  expect(within(target()).getByRole("status")).toHaveTextContent("Creating session…");
  expect(create).toHaveBeenCalledTimes(1);

  await act(async () => finish());
  const id = api.seed.sessions.at(-1)!.id;
  const row = await sidebar.findByRole("button", { name: "Release checks" });
  expect(row).toHaveAttribute("data-session", id);
  expect(row).toHaveAttribute("aria-current", "true");
  expect(sidebar.getAllByRole("button", { name: "Release checks" })).toHaveLength(1);
  expect(await screen.findByRole("tab", { name: "Release checks", selected: true })).toHaveFocus();
  expect(screen.queryByText("Creating session…")).toBeNull();

  await user.click(sidebar.getByRole("button", { name: "Báo cáo doanh thu" }));
  await user.click(screen.getByRole("tab", { name: "Sửa lỗi đơn hàng" }));
  await user.click(await openDraft("Retry this draft", "retry-this-draft"));
  await waitFor(() => expect(create).toHaveBeenCalledTimes(2));
  expect(sidebar.getByRole("button", { name: "Retry this draft" })).toHaveTextContent("Creating session…");
  api.failNext("sessionCreate", "[setup_failed] setup exited with code 1");
  await act(async () => finish());
  expect(sidebar.queryByRole("button", { name: "Retry this draft" })).toBeNull();
  const restored = within(await screen.findByRole("dialog", { name: "New session" }));
  expect(restored.getByRole("alert")).toHaveTextContent("Setup failed");
  expect(restored.getByLabelText("Session name")).toHaveValue("Retry this draft");
  expect(restored.getByLabelText("Branch")).toHaveValue("retry-this-draft");
  expect(restored.getByLabelText("Project")).toHaveValue("a");
  expect(restored.getByLabelText("Repository")).toHaveValue("a-api");
  expect(restored.getByLabelText("Machine")).toHaveValue("local");
  expect(restored.getByRole("radio", { name: "Codex" })).toBeChecked();
  const existingWorktree = api.seed.sessions.find(session => session.id === "s-a2")!.worktree!;
  await user.selectOptions(restored.getByLabelText("Worktree"), existingWorktree.id);
  await user.click(restored.getByRole("button", { name: "Create session" }));
  await waitFor(() => expect(create).toHaveBeenCalledTimes(3));
  await act(async () => finish());
  expect(await sidebar.findByRole("button", { name: "Retry this draft" })).toHaveAttribute("aria-current", "true");
  expect(within(target()).getByRole("tab", { name: "Retry this draft", selected: true })).toHaveFocus();
});

it("opens one terminal in an empty leaf using its workspace session", async () => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  await api.tabsOpen({ kind: "session", session_id: "s-a2", target: null });
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("tab", { name: "Báo cáo doanh thu" });
  await user.click(await paneCommand(user, "Split right"));
  expect(names()).toEqual([[], ["Báo cáo doanh thu"]]);
  const empty = tabs()[0]!.closest("section")!;
  const open = vi.spyOn(api, "tabsOpen");

  await user.click(within(empty).getByRole("button", { name: "New tab" }));
  const terminal = screen.getByRole("menuitem", { name: /^New terminal/ });
  expect(terminal).toBeEnabled();
  await user.click(terminal);
  const picker = screen.getByRole("dialog", { name: "New terminal" });
  const submit = within(picker).getByRole("button", { name: "Open shell" });
  await waitFor(() => expect(submit).toBeEnabled());
  await user.click(submit);

  expect(await within(empty).findByRole("tab", { name: "Terminal 1" })).toBeVisible();
  expect(names()).toEqual([["Terminal 1"], ["Báo cáo doanh thu"]]);
  expect(open.mock.calls.map(([target]) => target).filter(target => target.kind === "terminal"))
    .toEqual([{ kind: "terminal", session_id: "s-a2", target: null }]);
});

it("asks the user to select a session when the frame has no open session", async () => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  const { user } = renderWithApi(<App />, api);
  await user.click(await screen.findByRole("button", { name: "New tab" }));
  expect(names()).toEqual([[]]);
  const terminal = screen.getByRole("menuitem", { name: /^New terminal/ });
  expect(terminal).toBeDisabled();
  expect(terminal).toHaveTextContent("Select a session from Projects");
  await user.keyboard("{Escape}");
  await user.click(within(screen.getByRole("main")).getByRole("button", { name: "Create session" }));
  expect(screen.getByRole("dialog", { name: "New session" })).toBeVisible();
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog", { name: "New session" })).toBeNull();
});

it("keeps one registered launch action and returns focus to the invoking strip on Escape", async () => {
  const { user, api } = await setup();
  await user.click(await paneCommand(user, "Split right"));
  const trigger = screen.getAllByRole("button", { name: "New tab" })[0]!;
  const open = vi.spyOn(api, "tabsOpen");
  const shells = vi.spyOn(api, "terminalAvailableShells");
  const create = vi.spyOn(api, "sessionCreate");
  act(() => trigger.focus());
  for (const key of ["{ArrowDown}", " "]) {
    await user.keyboard(key);
    const menu = screen.getByRole("menu", { name: "New tab" });
    const [terminal, claude, codex] = within(menu).getAllByRole("menuitem");
    expect(terminal).toHaveTextContent("New terminal");
    expect(claude).toHaveTextContent("New Claude session");
    expect(codex).toHaveTextContent("New Codex session");
    expect(terminal).toHaveFocus();
    await user.keyboard("{ArrowDown}{ArrowDown}");
    expect(codex).toHaveFocus();
    await user.keyboard("{ArrowUp}");
    expect(claude).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(trigger).toHaveFocus();
    expect(screen.queryByRole("menu", { name: "New tab" })).toBeNull();
  }
  expect(open).not.toHaveBeenCalled();
  expect(shells).not.toHaveBeenCalled();
  expect(create).not.toHaveBeenCalled();

  await user.keyboard("{Control>}k{/Control}");
  await user.type(screen.getByRole("combobox"), "new terminal");
  expect(screen.getAllByRole("option", { name: /^New terminal\b/ })).toHaveLength(1);
  await user.keyboard("{Escape}");
  act(() => screen.getByRole("tab", { name: "Sửa lỗi đơn hàng" }).focus());
  await user.keyboard("{Control>}t{/Control}");
  const picker = screen.getByRole("dialog", { name: "New terminal" });
  const submit = within(picker).getByRole("button", { name: "Open shell" });
  await waitFor(() => expect(submit).toBeEnabled());
  await user.click(submit);
  expect(await within(tabs()[0]!).findByRole("tab", { name: "Terminal 1" })).toBeVisible();
  expect(open.mock.calls.map(([target]) => target).filter(target => target.kind === "terminal"))
    .toEqual([{ kind: "terminal", session_id: "s-a1", target: null }]);
});

it("offers agent pickers in an empty strip without starting a session", async () => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  await api.tabsOpen({ kind: "session", session_id: "s-a2", target: null });
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("tab", { name: "Báo cáo doanh thu" });
  await user.click(await paneCommand(user, "Split right"));
  expect(names()).toEqual([[], ["Báo cáo doanh thu"]]);
  const empty = tabs()[0]!.closest("section")!;
  expect(await paneCommand(user, "Split down")).toBeDisabled();
  await user.keyboard("{Escape}");
  const trigger = within(empty).getByRole("button", { name: "New tab" });

  for (const agent of ["Codex", "Claude"]) {
    await user.click(trigger);
    const menu = screen.getByRole("menu", { name: "New tab" });
    expect(within(menu).getByRole("separator")).toBeVisible();
    expect(within(menu).getByText("Agents")).toBeVisible();
    expect(within(menu).getAllByRole("menuitem").map(row => row.textContent)).toEqual([
      expect.stringMatching(/^New terminal/), "New Claude session", "New Codex session",
    ]);
    await user.click(within(menu).getByRole("menuitem", { name: `New ${agent} session` }));
    const picker = screen.getByRole("dialog", { name: "New session" });
    expect(within(picker).getByRole("radio", { name: agent })).toBeChecked();
    expect(within(picker).getByRole("combobox", { name: "Project" })).toHaveValue("a");
    expect(within(picker).getByRole("combobox", { name: "Repository" })).toHaveValue("a-api");
    await user.keyboard("{Escape}");
    expect(trigger).toHaveFocus();
  }
  expect(api.calls.filter(call => call.name === "sessionCreate")).toHaveLength(0);
});

it("disables a pending window command and reports its rejection", async () => {
  const { user, api } = await setup();
  let reject!: (reason: Error) => void;
  vi.spyOn(api, "windowToggleMaximize").mockImplementationOnce(() => new Promise((_, fail) => { reject = fail; }));
  await user.click(button("Maximize"));
  expect(button("Maximize")).toBeDisabled();
  act(() => reject(new Error("offline")));
  await screen.findByRole("alert");
  expect(button("Maximize")).toBeEnabled();
});

it("keeps a narrow workspace reachable after selecting a session or opening details", async () => {
  const matchMedia = window.matchMedia.bind(window);
  const narrow = vi.spyOn(window, "matchMedia").mockImplementation(query => {
    const result = matchMedia(query);
    Object.defineProperty(result, "matches", { value: query === "(max-width: 44em)" });
    return result;
  });
  try {
    const { user } = await setup();
    await user.click(button("Sửa lỗi đơn hàng"));
    expect(screen.queryByRole("navigation", { name: "Projects" })).toBeNull();
    await user.click(button("Toggle sidebar"));
    await user.click(button("Toggle right panel"));
    expect(screen.queryByRole("navigation", { name: "Projects" })).toBeNull();
    expect(screen.getByRole("navigation", { name: "Destinations" })).toBeVisible();
    expect(screen.getByRole("complementary")).toBeVisible();
  } finally { narrow.mockRestore(); }
});

it("uses the quiet rule until the separator is hovered or dragged", () => {
  expect(css.match(/\.split > \.seam\s*\{([^}]+)\}/)?.[1]).toContain("flex: 0 0 6px");
  expect(css).toMatch(/\.seam:hover,\s*[^{}]*\.seam:active\s*\{\s*background: var\(--mute\)/);
});

it("restores the right panel and workspace highlight when closing the only tab fails", async () => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  await api.tabsOpen({ kind: "session", session_id: "s-a2", target: null });
  vi.spyOn(api, "tabsClose").mockRejectedValueOnce(new Error("offline"));
  const { user } = renderWithApi(<App />, api);
  const name = "Báo cáo doanh thu";
  const tab = await screen.findByRole("tab", { name, selected: true });
  await waitFor(() => expect(button(name)).toHaveAttribute("aria-current", "true"));
  act(() => tab.focus());
  await user.keyboard("{Delete}");
  expect(await screen.findByRole("tab", { name, selected: true })).toBeVisible();
  expect(api.tabsClose).toHaveBeenCalledTimes(1);
  expect(useUi.getState().currentSessionId).toBeNull();
  const sidebar = within(screen.getByRole("navigation", { name: "Projects" }));
  expect(sidebar.getByRole("button", { name })).toHaveAttribute("aria-current", "true");
  const panel = within(screen.getByRole("complementary"));
  expect(panel.getByRole("region", { name: "Files" })).toBeVisible();
});

it("right_panel_is_activity_navigation (S-DT-7)", async () => {
  const { user } = await setup();
  const panel = within(screen.getByRole("complementary"));
  const bar = within(panel.getByRole("toolbar", { name: "Right panel activities" }));
  const [explorer, sourceControl] = bar.getAllByRole("button");
  expect(bar.getAllByRole("button")).toHaveLength(2);
  expect(explorer).toHaveAccessibleName("Explorer");
  expect(sourceControl).toHaveAccessibleName("Source Control");
  for (const activity of [explorer!, sourceControl!]) {
    expect(activity.querySelector("svg")).toBeInTheDocument();
  }
  expect(explorer).toHaveAttribute("aria-pressed", "true");
  expect(panel.getByRole("region", { name: "Files" })).toBeVisible();
  explorer!.focus();
  await user.keyboard("{ArrowRight} ");
  expect(sourceControl).toHaveFocus();
  expect(await screen.findByRole("tooltip", { name: "Source Control" })).toBeVisible();
  expect(sourceControl).toHaveAttribute("aria-pressed", "true");
  expect(panel.queryByRole("region", { name: "Files" })).not.toBeInTheDocument();
  expect(panel.getByRole("region", { name: "Changes" })).toBeVisible();
  await user.click(explorer!);
  expect(panel.getByRole("region", { name: "Files" })).toBeVisible();
});

it("shows folder Explorer and an empty Source Control panel for a folder session", async () => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  const session = api.seed.sessions.find(session => session.id === "s-a1")!;
  session.worktree = null;
  await api.tabsOpen({ kind: "session", session_id: session.id, target: null });
  const { user } = renderWithApi(<App />, api);
  const panel = within(await screen.findByRole("complementary"));
  await panel.findByRole("region", { name: "Files" });
  await user.click(panel.getByRole("button", { name: "Source Control" }));
  expect(panel.getByText("No Git worktree for this session")).toBeVisible();
});

it("keeps the right panel closed across mounts after a title bar toggle", async () => {
  const { unmount, user } = await setup();
  await user.click(button("Toggle right panel"));
  expect(screen.queryByRole("complementary")).not.toBeInTheDocument();
  unmount();
  const second = await setup();
  expect(screen.queryByRole("complementary")).not.toBeInTheDocument();
  await second.user.click(button("Toggle right panel"));
  expect(screen.getByRole("complementary")).toBeVisible();
});

it("shows session facts and the matching row state in card details", async () => {
  const { api, user } = await setup(api => {
    api.seed.sessions.find(session => session.id === "s-a2")!.ticket = "UI-42";
  });
  const session = api.seed.sessions.find(session => session.id === "s-a2")!;
  const row = button(session.title);
  row.focus();
  await user.keyboard("{Shift>}{F10}{/Shift}");
  await user.click(screen.getByRole("menuitem", { name: "Session details" }));
  const details = within(screen.getByRole("dialog", { name: "Session details" }));
  for (const fact of ["Project", "Host", "Repo", "Branch", "Base", "Worktree", "Agent", "Account", "Created", "Ticket"])
    expect(details.getByText(fact, { selector: "dt" }).nextElementSibling).not.toBeEmptyDOMElement();
  expect(details.getByText("UI-42")).toBeVisible();
  expect(details.getByText(session.worktree!.path)).toBeVisible();
  expect(details.getByRole("button", { name: "Copy path" })).toBeEnabled();
  expect(details.getByText("Error").querySelector(".indicator")).toHaveAttribute("data-state", "error");
  await user.keyboard("{Escape}");
  expect(row).toHaveFocus();
});

it("edits the note from session card details", async () => {
  const { api, user } = await setup();
  fireEvent.contextMenu(button("Báo cáo doanh thu"));
  await user.click(screen.getByRole("menuitem", { name: "Session details" }));
  const note = within(screen.getByRole("dialog")).getByRole("textbox", { name: "Note" });
  await user.clear(note);
  await user.type(note, "Review the totals");
  await user.tab();
  await waitFor(() => expect(api.calls).toContainEqual({ name: "sessionUpdate", args: ["s-a2", { note: "Review the totals" }] }));
});

it("runs Find, Compact and Switch from the current chat's card menu", async () => {
  const { api, user } = await setup(api => {
    const session = api.seed.sessions.find(session => session.id === "s-a2")!;
    Object.assign(session, { mode: "chat", state: "waiting_input", team: null });
  });
  const row = button("Báo cáo doanh thu");
  const ellipsis = button("Actions for Báo cáo doanh thu");
  await user.hover(ellipsis);
  expect(await screen.findByRole("tooltip", { name: "Actions for Báo cáo doanh thu" })).toBeVisible();
  await user.click(ellipsis);
  const menu = within(screen.getByRole("menu", { name: "Báo cáo doanh thu" }));
  for (const name of ["Delete session", "Session details", "Find in chat", "Compact context", "Switch agent"]) {
    expect(menu.getByRole("menuitem", { name })).toBeVisible();
  }
  await user.keyboard("{Escape}");
  expect(ellipsis).toHaveFocus();
  async function choose(name: string) {
    fireEvent.contextMenu(row);
    await user.click(screen.getByRole("menuitem", { name }));
  }
  await choose("Find in chat");
  expect(await screen.findByRole("searchbox", { name: "Find in chat" })).toHaveFocus();
  await choose("Compact context");
  expect(api.calls).toContainEqual({ name: "sessionCompact", args: ["s-a2"] });
  await choose("Switch agent");
  expect(screen.getByRole("dialog", { name: "Switch agent" })).toBeVisible();
});

it("targets the sidebar row and the current palette session, then selects a surviving tab", async () => {
  const { api, user } = await setup();
  const first = "Sửa lỗi đơn hàng";
  const second = "Báo cáo doanh thu";
  const firstRow = button(first);
  fireEvent.contextMenu(firstRow);
  expect(screen.queryByRole("menu")?.getAttribute("role")).toBe("menu");
  await user.click(screen.getByRole("menuitem", { name: "Delete session" }));
  const dialog = () => screen.getByRole("dialog", { name: "Delete session" });
  expect(dialog()).toHaveAccessibleDescription(new RegExp(first));
  expect(button(second)).toHaveAttribute("aria-current", "true");
  await user.keyboard("{Escape}");
  expect(firstRow).toHaveFocus();
  await user.keyboard("{Shift>}{F10}{/Shift}");
  expect(screen.getByRole("menuitem", { name: "Session details" })).toHaveFocus();
  await user.keyboard("{ArrowDown}");
  expect(screen.getByRole("menuitem", { name: "Sleep" })).toHaveFocus();
  await user.keyboard("{ArrowDown}");
  expect(screen.getByRole("menuitem", { name: "Delete session" })).toHaveFocus();
  await user.keyboard("{Escape}");
  expect(firstRow).toHaveFocus();

  fireEvent.contextMenu(button(second));
  await user.click(screen.getByRole("menuitem", { name: "Delete session" }));
  expect(dialog()).toHaveAccessibleDescription(new RegExp(second));
  await user.keyboard("{Escape}");
  await user.keyboard("{Control>}k{/Control}");
  await user.type(screen.getByRole("combobox"), "delete session");
  const action = screen.getAllByRole("option", { name: /^Delete session\b/ });
  expect(action).toHaveLength(1);
  await user.click(action[0]!);
  expect(dialog()).toHaveAccessibleDescription(new RegExp(second));
  const confirm = within(dialog()).getByRole("button", { name: "Delete session" });
  await waitFor(() => expect(confirm).toBeEnabled());
  await user.click(confirm);
  await waitFor(() => expect(firstRow).toHaveAttribute("aria-current", "true"));
  expect(screen.queryByRole("button", { name: second })).not.toBeInTheDocument();
  expect(api.calls.filter(call => call.name === "sessionDelete")).toEqual([{ name: "sessionDelete", args: ["s-a2", false] }]);
});
