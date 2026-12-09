import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { Terminal } from "@xterm/xterm";
import { afterEach, expect, test, vi } from "vitest";
import App from "../../app/App";
import { TitleBar } from "../../app/TitleBar";
import type { TabRef } from "../../bindings/TabRef";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useTabs } from "../../state/tabs";
import { useUi } from "../../state/ui";
import tokensCss from "../../styles/tokens.css?raw";
import { shareWorkspace } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { Palette } from "../palette/Palette";

// M27-T03 (S-SH-6): "+" opens the reference app's new-tab menu: a search over this workspace, a row of create icons, then the agents.

const tick = () => new Promise(resolve => setTimeout(resolve, 0));
afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });

const MENU = "Tab mới";
const SEARCH = "Tìm tab đang mở, tệp, agent…";
const ROW = "Thao tác tab mới. Trái và phải để chọn.";

// The stylesheet as text; empty while the file does not exist, so a missing rule fails as an assertion.
const sheets = import.meta.glob("./newTabMenu.css", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const rules = [...(sheets["./newTabMenu.css"] ?? "").replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)]
  .map(([, selectors, body]) => ({ selectors: selectors!.split(/,(?![^()]*\))/).map(s => s.trim()), body: body! }));
const css = (selector: string) => rules.filter(rule => rule.selectors.includes(selector)).map(rule => rule.body).join(";");

/** The title bar and the palette over a fake core whose s-a1, s-a2 and s-a3 share one worktree; s-a1's own tab is open. */
async function bar(prepare?: (api: FakeApi) => Promise<void> | void) {
  const api = new FakeApi();
  shareWorkspace(api, ["s-a1", "s-a2", "s-a3"]);
  await prepare?.(api);
  const result = renderWithApi(<><TitleBar /><Palette /></>, api);
  await act(async () => {
    useSettings.getState().set(api.seed.settings);
    await useSessions.getState().load(api);
    await useTabs.getState().load(api);
    useUi.getState().openSession("s-a1");
    await tick();
  });
  return { ...result, api, plus: screen.getByRole("button", { name: MENU }) };
}

async function open(plus: HTMLElement) {
  fireEvent.click(plus);
  const menu = await screen.findByRole("menu", { name: MENU });
  return { menu, field: within(menu).getByRole("combobox", { name: SEARCH }) };
}
const type = (field: HTMLElement, value: string) => fireEvent.change(field, { target: { value } });
const key = (target: Element, name: string) => fireEvent.keyDown(target, { key: name });
const options = () => screen.queryAllByRole("option").map(option => option.getAttribute("aria-label"));
const terminals = (api: FakeApi) => api.calls.filter(call => call.name === "tabsOpen").map(call => call.args[0] as { kind: string })
  .filter(target => target.kind === "terminal");
const follows = (before: Element, after: Element) => (before.compareDocumentPosition(after) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
const terminalTab = (api: FakeApi, session = "s-a1") => api.tabsOpen({ session_id: session, kind: "terminal", target: null }).then(s => s.tabs.at(-1)!);

// S-SH-6, S-SH-1 (M27-T03): a non-modal menu under "+": the search, a separator, the create row, a separator, the agents,
// "Worktree mới…" and "Cài đặt agent…" last. RED: "+" opens the palette.
test("plus_opens_a_menu_with_search_create_row_agents_in_this_order", async () => {
  const { plus } = await bar();
  fireEvent.click(plus);
  expect(useUi.getState().paletteOpen).toBe(false);
  const menu = await screen.findByRole("menu", { name: MENU });
  const field = within(menu).getByRole("combobox", { name: SEARCH });
  expect(plus).toHaveAttribute("aria-haspopup", "menu");
  expect(plus).toHaveAttribute("aria-expanded", "true");
  const row = within(menu).getByRole("menuitem", { name: ROW });
  expect(within(row).getAllByRole("button").map(icon => icon.getAttribute("aria-label"))).toEqual(["Terminal mới", "Mở tệp…"]);
  await within(menu).findByRole("menuitem", { name: /^Claude/ });
  const items = within(menu).getAllByRole("menuitem");
  expect(items.map(item => item === row ? "row" : item.textContent)).toEqual(["row", "Claude worktree mới", "Codex worktree mới", "Worktree mới…Ctrl+N", "Cài đặt agent…"]);
  const [first, second] = within(menu).getAllByRole("separator");
  for (const [before, after] of [[field, first!], [first!, row], [row, second!], [second!, items[1]!]] as const) expect(follows(before, after)).toBe(true);
  // a second press on "+" closes it
  fireEvent.click(plus);
  expect(screen.queryByRole("menu", { name: MENU })).toBeNull();
  expect(plus).toHaveAttribute("aria-expanded", "false");
});

// S-SH-6 (M27-T03): 288 px wide, at the start of "+", 6 px below it; 4 px padding, an 11 px radius and its own shadow; the search
// field is 36 px high with 12 px text and 12 px at each side, reaches the menu's edges and has the keyboard.
test("the_menu_is_288_wide_6_below_plus_and_focuses_the_search_field", async () => {
  const { plus } = await bar();
  plus.getBoundingClientRect = () => new DOMRect(300, 4, 28, 28);
  const { menu, field } = await open(plus);
  expect(menu.style.top).toBe("38px"); // 32 + 6
  expect(menu.style.left).toBe("300px");
  expect(menu).toHaveClass("new-tab-menu");
  expect(field).toHaveFocus();
  expect(field).toHaveAttribute("placeholder", SEARCH);
  expect(css(".new-tab-menu")).toMatch(/width: 288px/);
  expect(css(".new-tab-menu")).toMatch(/padding: 4px/);
  expect(css(".new-tab-menu")).toMatch(/border-radius: var\(--radius-new-tab-menu\)/);
  expect(css(".new-tab-menu")).toMatch(/box-shadow: var\(--shadow-new-tab-menu\)/);
  expect(tokensCss).toMatch(/--radius-new-tab-menu: 11px;/);
  expect(tokensCss).toMatch(/--shadow-new-tab-menu: 0 16px 36px rgb\(0 0 0 \/ 0\.24\);/);
  expect(css(".ntm-search")).toMatch(/margin: -4px -4px 0/);
  expect(css(".ntm-search")).toMatch(/padding: 0 12px/);
  expect(css(".ntm-search input")).toMatch(/height: 36px/);
  expect(css(".ntm-search input")).toMatch(/font: 400 12px\/16px/);
});

// S-SH-6 (M27-T03): Enter on an empty search opens a new terminal tab in this workspace, for the session of its active tab
test("enter_on_an_empty_search_opens_a_new_terminal_here", async () => {
  const { api, plus } = await bar();
  const { field } = await open(plus);
  api.calls.length = 0;
  key(field, "Enter");
  await waitFor(() => expect(terminals(api)).toEqual([{ session_id: "s-a1", kind: "terminal", target: null }]));
  expect(screen.queryByRole("menu", { name: MENU })).toBeNull();
  await waitFor(() => expect(useUi.getState().viewer?.kind).toBe("terminal"));
});

// S-SH-6 (M27-T03): while the query is not empty, the create row and the agent rows are gone
test("typing_hides_the_create_row_and_the_agent_rows", async () => {
  const { plus } = await bar();
  const { menu, field } = await open(plus);
  await within(menu).findByRole("menuitem", { name: /^Claude/ });
  type(field, "x");
  expect(within(menu).queryAllByRole("menuitem")).toEqual([]);
  expect(within(menu).queryAllByRole("separator")).toEqual([]);
  type(field, "");
  expect(within(menu).getByRole("menuitem", { name: ROW })).toBeInTheDocument();
  expect(within(menu).getByRole("menuitem", { name: /^Claude/ })).toBeInTheDocument();
});

// S-SH-6 (M27-T03): open tabs first, then the create actions, then the agents, then the files
test("results_come_as_tabs_then_create_actions_then_agents_then_files", async () => {
  const { plus } = await bar(async api => {
    api.seed.filesBySession["s-a1"] = { "src/orders.ts": "" };
    await terminalTab(api);
  });
  const { field } = await open(plus);
  type(field, "e");
  await waitFor(() => expect(options()).toEqual([
    "Chuyển tab · Terminal 1", "Terminal mới", "Mở tệp…", "Chạy agent · Claude", "Chạy agent · Codex", "Mở tệp · src/orders.ts",
  ]));
  expect(screen.getByRole("listbox")).toBe(screen.getAllByRole("option")[0]!.parentElement);
});

// S-SH-6 (M27-T03, the owner's decision 8): only the open workspace's tabs, the active one left out, at most 4; a row switches
test("an_open_tab_match_switches_to_it_and_other_workspaces_are_not_listed", async () => {
  let tabs: TabRef[] = [];
  const { plus } = await bar(async api => {
    await api.tabsOpen({ session_id: "s-run", kind: "session", target: null });
    for (let i = 0; i < 6; i++) tabs.push(await terminalTab(api));
  });
  act(() => useUi.getState().openTab(tabs[0]!));
  let { field } = await open(plus);
  type(field, "terminal");
  expect(options().filter(name => name?.startsWith("Chuyển tab"))).toEqual(["Terminal 2", "Terminal 3", "Terminal 4", "Terminal 5"].map(n => `Chuyển tab · ${n}`));
  type(field, "toi uu truy van");
  expect(options().filter(name => name?.startsWith("Chuyển tab"))).toEqual([]);
  type(field, "sua loi");
  expect(options()[0]).toBe("Chuyển tab · Sửa lỗi đơn hàng");
  key(field, "Enter");
  expect(useUi.getState().viewer).toBeNull();
  expect(useUi.getState().currentSessionId).toBe("s-a1");
  expect(screen.queryByRole("menu", { name: MENU })).toBeNull();
  ({ field } = await open(plus));
  type(field, "terminal 3");
  fireEvent.click(screen.getByRole("option", { name: "Chuyển tab · Terminal 3" }));
  expect(useUi.getState().viewer).toEqual({ kind: "terminal", sessionId: "s-a1", tabId: tabs[2]!.id });
});

// S-SH-6 (M27-T03): the open session's files, at most 4, a file already in the tab results left out; a row opens a file tab here
test("typing_a_file_name_opens_a_file_tab_of_this_workspace", async () => {
  const { plus } = await bar(api => {
    api.seed.filesBySession["s-a1"] = Object.fromEntries("abcdef".split("").map(name => [`src/orders/${name}.ts`, ""]));
  });
  let { field } = await open(plus);
  type(field, "orders");
  const files = ["a", "b", "c", "d"].map(name => `Mở tệp · src/orders/${name}.ts`);
  await waitFor(() => expect(options().filter(name => name?.startsWith("Mở tệp ·"))).toEqual(files));
  expect(screen.getByRole("option", { name: files[0] })).toHaveAttribute("title", "src/orders/a.ts");
  key(field, "Escape");
  // b.ts open as a tab that is not the active one: it is a "Chuyển tab" row, and no file row
  act(() => useUi.getState().openViewer({ kind: "file", sessionId: "s-a1", path: "src/orders/b.ts" }));
  await act(tick);
  act(() => useUi.getState().openSession("s-a1"));
  await act(tick);
  ({ field } = await open(plus));
  type(field, "orders");
  await waitFor(() => expect(options().filter(name => name?.startsWith("Mở tệp ·"))).toEqual([files[0], files[2], files[3]]));
  expect(options()).toContain("Chuyển tab · b.ts");
  fireEvent.click(screen.getByRole("option", { name: files[2] }));
  expect(useUi.getState().viewer).toEqual({ kind: "file", sessionId: "s-a1", path: "src/orders/c.ts" });
  await act(tick);
  expect(useTabs.getState().strip.map(tab => tab.target)).toContain("src/orders/c.ts");
  expect(screen.queryByRole("menu", { name: MENU })).toBeNull();
});

// S-SH-6 (M27-T03): the first result is highlighted, ↑ ↓ move and wrap, the pointer only hovers, Enter runs the highlighted one
test("the_first_result_is_highlighted_and_enter_runs_it", async () => {
  const { api, plus } = await bar(async api => {
    api.seed.filesBySession["s-a1"] = { "src/orders.ts": "" };
    await terminalTab(api);
  });
  const { field } = await open(plus);
  type(field, "e");
  await waitFor(() => expect(options()).toHaveLength(6));
  const selected = () => screen.getAllByRole("option").find(option => option.getAttribute("aria-selected") === "true");
  expect(selected()).toBe(screen.getAllByRole("option")[0]);
  expect(field).toHaveAttribute("aria-activedescendant", selected()!.id);
  key(field, "ArrowDown");
  expect(selected()).toHaveAttribute("aria-label", "Terminal mới");
  key(field, "ArrowUp");
  key(field, "ArrowUp");
  expect(selected()).toHaveAttribute("aria-label", "Mở tệp · src/orders.ts");
  fireEvent.mouseEnter(screen.getByRole("option", { name: "Chạy agent · Codex" }));
  fireEvent.pointerMove(screen.getByRole("option", { name: "Chạy agent · Codex" }));
  expect(selected()).toHaveAttribute("aria-label", "Mở tệp · src/orders.ts");
  key(field, "ArrowDown");
  key(field, "ArrowDown");
  expect(selected()).toHaveAttribute("aria-label", "Terminal mới");
  api.calls.length = 0;
  key(field, "Enter");
  await waitFor(() => expect(terminals(api)).toHaveLength(1));
  expect(screen.queryByRole("menu", { name: MENU })).toBeNull();
});

// S-SH-6 (M27-T03): no match is one muted row with the placeholder's words, and no listbox
test("a_query_with_no_match_shows_one_muted_row", async () => {
  const { api, plus } = await bar();
  const { menu, field } = await open(plus);
  type(field, "zzqq");
  await waitFor(() => expect(api.calls.some(call => call.name === "filesFind")).toBe(true));
  await act(tick);
  expect(screen.queryAllByRole("option")).toEqual([]);
  expect(screen.queryByRole("listbox")).toBeNull();
  const empty = within(menu).getByText(SEARCH);
  expect(empty).toHaveClass("ntm-empty");
  expect(css(".ntm-empty")).toMatch(/min-height: 24px/);
  expect(css(".ntm-empty")).toMatch(/color: var\(--muted-foreground\)/);
  key(field, "Enter");
  expect(screen.getByRole("menu", { name: MENU })).toBeInTheDocument();
});

// S-SH-6 (M27-T03, until T06): an agent row opens Create with that agent and this project; in a repo project it says "worktree mới"
test("the_claude_row_opens_create_with_claude_preselected", async () => {
  const { plus } = await bar();
  const { menu } = await open(plus);
  const claude = await within(menu).findByRole("menuitem", { name: /^Claude/ });
  expect(claude.querySelector(".ntm-tag")).toHaveTextContent("worktree mới");
  fireEvent.click(claude);
  expect(useUi.getState().createDialog).toMatchObject({ open: true, agent: "claude", projectId: "a" });
  expect(screen.queryByRole("menu", { name: MENU })).toBeNull();
  expect(css(".new-tab-menu .ntm-launch")).toMatch(/min-height: 36px/);
  expect(css(".new-tab-menu .ntm-launch")).toMatch(/font: 500 13px\/16px/);
});

// S-SH-6 (M27-T03): an agent shows only when installed, in the rows and in the results; none installed is one disabled row
test("an_agent_that_is_not_installed_has_no_row", async () => {
  const first = await bar(api => { api.seed.appInfo.codex_version = null; });
  let { menu, field } = await open(first.plus);
  await within(menu).findByRole("menuitem", { name: /^Claude/ });
  expect(within(menu).queryByRole("menuitem", { name: /^Codex/ })).toBeNull();
  type(field, "co");
  expect(options()).not.toContain("Chạy agent · Codex");
  first.unmount();
  const none = await bar(api => { api.seed.appInfo.codex_version = null; api.seed.appInfo.claude_version = null; });
  ({ menu, field } = await open(none.plus));
  const empty = await within(menu).findByRole("menuitem", { name: "Không tìm thấy agent nào" });
  expect(empty).toBeDisabled();
  expect(within(menu).queryByRole("menuitem", { name: /^Claude/ })).toBeNull();
  expect(within(menu).getByRole("menuitem", { name: "Cài đặt agent…" })).toBeInTheDocument();
});

// S-SH-6 (M27-T03): the create icons name their key in a tooltip below them: at once for the keyboard cursor, after 600 ms for the
// pointer, at once while one shows or within 300 ms of one closing; "Worktree mới…" shows Ctrl+N
test("rows_show_their_keys", async () => {
  const { plus } = await bar();
  const { menu, field } = await open(plus);
  expect(within(menu).getByRole("menuitem", { name: "Worktree mới…" })).toHaveTextContent("Ctrl+N");
  key(field, "ArrowDown");
  expect(screen.getByRole("tooltip")).toHaveTextContent("Terminal mớiCtrl+T");
  key(within(menu).getByRole("menuitem", { name: ROW }), "ArrowRight");
  expect(screen.getByRole("tooltip")).toHaveTextContent("Mở tệp…Ctrl+P");
  act(() => field.focus());
  expect(screen.queryByRole("tooltip")).toBeNull();
  vi.useFakeTimers();
  const [terminal, file] = within(menu).getAllByRole("button");
  fireEvent.pointerEnter(terminal!);
  act(() => { vi.advanceTimersByTime(599); });
  expect(screen.queryByRole("tooltip")).toBeNull();
  act(() => { vi.advanceTimersByTime(1); });
  expect(screen.getByRole("tooltip")).toHaveTextContent("Terminal mới");
  fireEvent.pointerLeave(terminal!);
  fireEvent.pointerEnter(file!);
  expect(screen.getByRole("tooltip")).toHaveTextContent("Mở tệp…");
  fireEvent.pointerLeave(file!);
  act(() => { vi.advanceTimersByTime(300); });
  fireEvent.pointerEnter(terminal!);
  expect(screen.queryByRole("tooltip")).toBeNull();
  expect(css(".ntm-icon")).toMatch(/width: 36px/);
  expect(css(".ntm-icon")).toMatch(/height: 28px/);
});

// S-SH-6 (M27-T03): ↓ from the field takes the keyboard to the create row (↑ to the last row); ← → walk its icons and stop at the
// ends, ↑ goes back to the field, Enter runs the icon; Tab never lands on an icon
test("left_and_right_walk_the_create_icons_and_stop_at_the_ends", async () => {
  const { plus } = await bar();
  const { menu, field } = await open(plus);
  key(field, "ArrowUp");
  expect(within(menu).getByRole("menuitem", { name: "Cài đặt agent…" })).toHaveFocus();
  act(() => field.focus());
  key(field, "ArrowDown");
  const row = within(menu).getByRole("menuitem", { name: ROW });
  expect(row).toHaveFocus();
  for (const icon of within(row).getAllByRole("button")) expect(icon).toHaveAttribute("tabindex", "-1");
  const on = () => row.querySelector(".ntm-icon.on")?.getAttribute("aria-label");
  expect(on()).toBe("Terminal mới");
  key(row, "ArrowLeft");
  expect(on()).toBe("Terminal mới");
  key(row, "ArrowRight");
  expect(on()).toBe("Mở tệp…");
  key(row, "ArrowRight");
  expect(on()).toBe("Mở tệp…");
  key(row, "ArrowUp");
  expect(field).toHaveFocus();
  key(field, "ArrowDown");
  key(row, "Enter");
  expect(useUi.getState()).toMatchObject({ paletteOpen: true, paletteMode: "files" });
  expect(screen.queryByRole("menu", { name: MENU })).toBeNull();
});

// S-SH-6 (M27-T03, Termplex's own): Esc closes the menu and gives the keyboard back to "+"
test("escape_returns_focus_to_plus", async () => {
  const { plus } = await bar();
  const { field } = await open(plus);
  key(field, "Escape");
  expect(screen.queryByRole("menu", { name: MENU })).toBeNull();
  expect(plus).toHaveFocus();
  expect(plus).toHaveAttribute("aria-expanded", "false");
});

// S-SH-6 (M27-T03): after a row runs, the keyboard goes to what it opened: the new terminal, never back to "+"
test("a_new_terminal_from_the_menu_gets_the_keyboard", async () => {
  const api = new FakeApi();
  await terminalTab(api);
  await api.tabsOpen({ session_id: "s-a1", kind: "session", target: null });
  const open_ = vi.spyOn(Terminal.prototype, "open");
  const focus = vi.spyOn(Terminal.prototype, "focus");
  renderWithApi(<App />, api);
  await screen.findByRole("navigation");
  await waitFor(() => expect(useTabs.getState().loaded).toBe(true));
  await act(tick);
  const plus = screen.getByRole("button", { name: MENU });
  const { menu } = await open(plus);
  fireEvent.click(within(menu).getByRole("button", { name: "Terminal mới" }));
  const tab = await screen.findByRole("tab", { name: "Terminal 2" });
  await waitFor(() => expect(tab).toHaveAttribute("aria-selected", "true"));
  await waitFor(() => expect(focus.mock.contexts).toContain(open_.mock.contexts.at(-1)));
  expect(plus).not.toHaveFocus();
  expect(screen.queryByRole("menu", { name: MENU })).toBeNull();
});

// S-SH-6 (M27-T03): the menu closes when the window loses focus
test("the_menu_closes_when_the_window_loses_focus", async () => {
  const { plus } = await bar();
  await open(plus);
  fireEvent.blur(window);
  expect(screen.queryByRole("menu", { name: MENU })).toBeNull();
});

// S-SH-6, S-SH-1 (M27-T03): the "new-tab" action opens the menu; Ctrl K still opens the palette
test("the_new_tab_key_opens_the_menu_and_ctrl_k_still_opens_the_palette", async () => {
  const api = new FakeApi();
  api.seed.settings.shortcuts.bindings = { "new-tab": ["Ctrl+Shift+F8"] };
  renderWithApi(<App />, api);
  await screen.findByRole("navigation");
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  act(() => useUi.getState().openSession("s-a1"));
  await act(tick);
  fireEvent.keyDown(document.body, { key: "F8", code: "F8", ctrlKey: true, shiftKey: true });
  const menu = await screen.findByRole("menu", { name: MENU });
  expect(within(menu).getByRole("combobox", { name: SEARCH })).toHaveFocus();
  expect(useUi.getState().paletteOpen).toBe(false);
  key(document.activeElement!, "Escape");
  expect(screen.queryByRole("menu", { name: MENU })).toBeNull();
  fireEvent.keyDown(document.body, { key: "k", code: "KeyK", ctrlKey: true });
  expect(useUi.getState()).toMatchObject({ paletteOpen: true, paletteMode: "all" });
  expect(screen.queryByRole("menu", { name: MENU })).toBeNull();
});
