import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { Terminal } from "@xterm/xterm";
import { afterEach, expect, test, vi } from "vitest";
import App from "../../app/App";
import { TitleBar } from "../../app/TitleBar";
import type { TabRef } from "../../bindings/TabRef";
import { FakeApi } from "../../ipc/fake";
import { RECORDED_CLAUDE_MODELS } from "../../ipc/recordedModels";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useTabs } from "../../state/tabs";
import { useUi } from "../../state/ui";
import tokensCss from "../../styles/tokens.css?raw";
import { shareWorkspace } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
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

/** The title bar and the palette over a fake core whose s-a1, s-a2 and s-a3 share one worktree; `session`'s own tab is open. */
async function bar(prepare?: (api: FakeApi) => Promise<void> | void, session = "s-a1") {
  const api = new FakeApi();
  shareWorkspace(api, ["s-a1", "s-a2", "s-a3"]);
  await prepare?.(api);
  const result = renderWithApi(<><TitleBar /><Palette /></>, api);
  await act(async () => {
    useSettings.getState().set(api.seed.settings);
    await useSessions.getState().load(api);
    await useTabs.getState().load(api);
    useUi.getState().openSession(session);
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
/** The menu top to bottom once the agents are in: a separator is "—", the create row "row", any other row its text. */
async function layout(menu: HTMLElement) {
  // "Worktree mới…" and "Cài đặt agent…" are there at once; the agents come once the app's info has
  await waitFor(() => expect(menu.querySelectorAll(".ntm-launch").length).toBeGreaterThan(2));
  return [...menu.querySelectorAll('[role="menuitem"], [role="separator"]')]
    .map(el => (el.getAttribute("role") === "separator" ? "—" : el.getAttribute("aria-label") === ROW ? "row" : el.textContent));
}
/** The first row whose text starts with `name`: the chat row once there is one, T03's single row before. */
const firstRow = (menu: HTMLElement, name: string) => within(menu).getAllByRole("menuitem").find(item => item.textContent?.startsWith(name))!;
const creates = (api: FakeApi) => api.calls.filter(call => call.name === "sessionCreate").map(call => call.args[0]);
const HERE_ROWS = ["Claude", "Codex"];
/** M27-T06c: a row's chevron, and the card it opens (null while shut). */
const chevron = (menu: HTMLElement, name: string) => within(menu).getByRole("button", { name: `Cấu hình ${name}` });
const card = (name: string) => screen.queryByRole("dialog", { name: `Cấu hình ${name}` });
/** Opens `name`'s card by its chevron and waits for its models, with the keyboard in its search. */
async function configure(menu: HTMLElement, name: string) {
  fireEvent.click(chevron(menu, name));
  const shown = await screen.findByRole("dialog", { name: `Cấu hình ${name}` });
  const search = within(shown).getByRole("combobox", { name: "Tìm model" });
  await waitFor(() => expect(within(shown).getAllByRole("option").length).toBeGreaterThan(0));
  await waitFor(() => expect(search).toHaveFocus());
  return { shown, search };
}
const launchButtons = (shown: HTMLElement) => within(shown).getAllByRole("button", { name: /^Chạy (chat|terminal)$/ });
const setOpenAs = (mode: "chat" | "terminal") => act(() => useSettings.getState().set({ ...useSettings.getState().settings!, default_mode: mode }));
const HERE = { project_id: "a", repo_id: "a-api", worktree_id: "wt-s-a1", host_id: "local" };
const TAIL = ["Worktree mới…Ctrl+N", "Cài đặt agent…"];

// S-SH-6, S-SH-1 (M27-T03, M27-T06a): a non-modal menu under "+": the search, a separator, the create row, a separator, the agents,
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
  expect(await layout(menu)).toEqual(["—", "row", "—", ...HERE_ROWS, ...TAIL]);
  const items = within(menu).getAllByRole("menuitem");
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
  await layout(menu);
  type(field, "x");
  expect(within(menu).queryAllByRole("menuitem")).toEqual([]);
  expect(within(menu).queryAllByRole("separator")).toEqual([]);
  type(field, "");
  expect(within(menu).getByRole("menuitem", { name: ROW })).toBeInTheDocument();
  expect(firstRow(menu, "Claude")).toBeInTheDocument();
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

// S-SH-6 (M27-T03): an agent shows only when installed, in the rows and in the results; none installed is one disabled row
test("an_agent_that_is_not_installed_has_no_row", async () => {
  const first = await bar(api => { api.seed.appInfo.codex_version = null; });
  let { menu, field } = await open(first.plus);
  await layout(menu);
  expect(firstRow(menu, "Claude")).toBeInTheDocument();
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
  await waitFor(() => expect(useTabs.getState().loadState).toBe("ready"));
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

// ── M27-T06a: "Claude here". In a worktree's workspace the agent rows start the agent in that worktree, as one more tab of it. ──
// ── M27-T06c: the rows are the reference app's agent picker: one row per agent, and a chevron that opens its "Configure" card. ──

// S-SH-6 (M27-T06a): "Claude" starts a chat session in the open worktree: Create stays shut, its tab is added at the end of this
// strip and opens. A refused create says the core's words and opens nothing. RED: the row opens Create.
test("claude_here_adds_a_session_tab_to_the_open_strip", async () => {
  const { api, plus } = await bar(async api => { await terminalTab(api); });
  const before = useTabs.getState().strip.map(tab => tab.id);
  let { menu } = await open(plus);
  await layout(menu);
  fireEvent.click(firstRow(menu, "Claude"));
  expect(screen.queryByRole("menu", { name: MENU })).toBeNull();
  expect(useUi.getState().createDialog.open).toBe(false);
  await waitFor(() => expect(useTabs.getState().strip.map(tab => tab.id).slice(0, -1)).toEqual(before));
  const added = useTabs.getState().strip.at(-1)!;
  expect(added.kind).toBe("session");
  expect(useSessions.getState().byId[added.session_id]).toMatchObject({ agent: "claude", mode: "chat", worktree: { id: "wt-s-a1" } });
  expect(useTabs.getState().current).toBe("wt:wt-s-a1");
  expect(useUi.getState()).toMatchObject({ currentSessionId: added.session_id, viewer: null });
  expect(css(".new-tab-menu .ntm-launch")).toMatch(/min-height: 36px/);
  expect(css(".new-tab-menu .ntm-launch")).toMatch(/font: 500 13px\/16px/);

  vi.spyOn(api, "sessionCreate").mockRejectedValueOnce(new Error("[host_unreachable] ssh: connect to host build-box port 22"));
  const strip = useTabs.getState().strip;
  ({ menu } = await open(plus));
  fireEvent.click(within(menu).getByRole("menuitem", { name: "Codex" }));
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Không kết nối được với máy", kind: "error" }));
  expect(useTabs.getState().strip).toBe(strip);
  expect(useUi.getState().currentSessionId).toBe(added.session_id);
});

// S-SH-6 (M27-T06a): the core gets the open worktree and a chat, so the new session runs in the same folder on the same branch
test("the_new_session_runs_in_the_same_folder", async () => {
  const { api, plus } = await bar();
  const { menu } = await open(plus);
  await layout(menu);
  api.calls.length = 0;
  fireEvent.click(firstRow(menu, "Claude"));
  await waitFor(() => expect(creates(api)).toEqual([{ ...HERE, agent: "claude", mode: "chat" }]));
  const first = api.sessions.find(session => session.id === "s-a1")!;
  await waitFor(() => expect(useSessions.getState().byId[useUi.getState().currentSessionId!]).toMatchObject({ cwd: first.cwd, worktree: first.worktree }));
});

// S-SH-6 (M27-T06c): one row per installed agent with its plain name and, at its end, a chevron "Cấu hình {agent}"; no "(CLI)"
// rows, no heading. RED: T06a's "(CLI)" rows are there.
test("one_row_per_agent_without_cli_rows", async () => {
  let shown = await bar();
  const { menu } = await open(shown.plus);
  expect(await layout(menu)).toEqual(["—", "row", "—", ...HERE_ROWS, ...TAIL]);
  for (const name of HERE_ROWS) {
    const row = within(menu).getByRole("menuitem", { name });
    const more = chevron(menu, name);
    expect(more.parentElement).toBe(row.parentElement);
    expect(follows(row, more)).toBe(true);
    expect(more).toHaveAttribute("aria-haspopup", "dialog");
    expect(more).toHaveAttribute("aria-expanded", "false");
    expect(more).toHaveAttribute("tabindex", "-1");
  }
  shown.unmount();
  shown = await bar(api => { api.seed.appInfo.claude_version = null; });
  expect(await layout((await open(shown.plus)).menu)).toEqual(["—", "row", "—", "Codex", ...TAIL]);
  shown.unmount();
  shown = await bar(api => { api.seed.appInfo.claude_version = null; api.seed.appInfo.codex_version = null; });
  expect(await layout((await open(shown.plus)).menu)).toEqual(["—", "row", "—", "Không tìm thấy agent nào", ...TAIL]);
});

// S-SH-6 (M27-T06c): the agent of Settings' "Default agent" comes first (agent-launch-picker-rows.ts:33-43)
test("the_default_agent_comes_first", async () => {
  const { plus } = await bar(api => { api.seed.settings.default_agent = "codex"; });
  expect(await layout((await open(plus)).menu)).toEqual(["—", "row", "—", "Codex", "Claude", ...TAIL]);
});

// S-SH-6 (M27-T06c): a row click starts what Settings' "Open as" says, here: the chat by default, the terminal when it says so;
// with no card choice it sends no model or effort (the core takes the Settings defaults)
test("a_row_click_starts_the_open_as_surface_here", async () => {
  const { api, plus } = await bar();
  let { menu } = await open(plus);
  await layout(menu);
  api.calls.length = 0;
  fireEvent.click(within(menu).getByRole("menuitem", { name: "Codex" }));
  await waitFor(() => expect(creates(api)).toEqual([{ ...HERE, agent: "codex", mode: "chat" }]));
  setOpenAs("terminal");
  ({ menu } = await open(plus));
  await layout(menu);
  api.calls.length = 0;
  fireEvent.click(within(menu).getByRole("menuitem", { name: "Claude" }));
  await waitFor(() => expect(creates(api)).toEqual([{ ...HERE, agent: "claude", mode: "terminal" }]));
  await waitFor(() => expect(useSessions.getState().byId[useUi.getState().currentSessionId!]).toMatchObject({ agent: "claude", mode: "terminal" }));
});

// S-SH-6 (M27-T06c): on WSL, SSH or a container the chat cannot run: the row is enabled and starts the terminal, and while "Open
// as" says chat it shows why in muted words; in the card "Chạy chat" is disabled with the reason; the search does what the row does
test("a_remote_worktree_row_starts_the_terminal_and_shows_why_no_chat", async () => {
  const hosts = [["wsl:Ubuntu", "Không chat được trong WSL"], ["ssh:build-box", "Không chat được qua SSH"], ["docker:web", "Không chat được trên máy này"]];
  for (const [host, reason] of hosts) {
    const { api, plus, unmount } = await bar(api => { api.sessions.find(session => session.id === "s-wait")!.host_id = host!; }, "s-wait");
    let { menu, field } = await open(plus);
    expect(await layout(menu)).toEqual(["—", "row", "—", `Claude ${reason}`, `Codex ${reason}`, ...TAIL]);
    const row = firstRow(menu, "Claude");
    expect(row).toBeEnabled();
    expect(row.querySelector(".ntm-reason")).toHaveTextContent(reason!);
    const { shown } = await configure(menu, "Claude");
    // the terminal is the one Enter starts here: last and filled
    const [chat, terminal] = launchButtons(shown);
    expect(chat).toHaveAccessibleName("Chạy chat");
    expect(terminal).toHaveClass("btn-default");
    expect(chat).toBeDisabled();
    expect(chat).toHaveAccessibleDescription(reason!);
    expect(terminal).toBeEnabled();
    api.calls.length = 0;
    fireEvent.click(row);
    await waitFor(() => expect(creates(api)).toEqual([
      { project_id: "b", repo_id: "b-main", worktree_id: "wt-s-wait", host_id: host, agent: "claude", mode: "terminal" },
    ]));
    ({ menu, field } = await open(plus));
    type(field, "codex");
    expect(options()).toContain("Chạy agent · Codex");
    api.calls.length = 0;
    key(field, "Enter");
    await waitFor(() => expect(creates(api)).toMatchObject([{ worktree_id: "wt-s-wait", host_id: host, agent: "codex", mode: "terminal" }]));
    setOpenAs("terminal");
    expect(await layout((await open(plus)).menu)).toEqual(["—", "row", "—", ...HERE_ROWS, ...TAIL]);
    unmount();
  }
  expect(css(".ntm-reason")).toMatch(/color: var\(--muted-foreground\)/);
  expect(css(".ntm-reason")).toMatch(/font-weight: 400/);
});

// S-SH-6 (M27-T06c): the pointer over the chevron opens the card and leaves the keyboard where it was; over the name it opens
// nothing. A click on the chevron, or → on the row, opens it with the keyboard in its search. One card at a time, inside the
// menu, 416 px wide, beside the row on the side with room (AgentLaunchSetupSubmenu.tsx:34-55,126-162,178-185)
test("the_chevron_opens_the_card_on_hover_click_and_arrow_right", async () => {
  const { plus } = await bar();
  const { menu, field } = await open(plus);
  await layout(menu);
  chevron(menu, "Claude").parentElement!.getBoundingClientRect = () => new DOMRect(300, 100, 288, 36);
  chevron(menu, "Codex").parentElement!.getBoundingClientRect = () => new DOMRect(620, 140, 288, 36);
  fireEvent.pointerMove(within(menu).getByRole("menuitem", { name: "Claude" }), { pointerType: "mouse" });
  expect(card("Claude")).toBeNull();
  fireEvent.pointerMove(chevron(menu, "Claude"), { pointerType: "mouse" });
  const claude = await screen.findByRole("dialog", { name: "Cấu hình Claude" });
  expect(chevron(menu, "Claude")).toHaveAttribute("aria-expanded", "true");
  expect(field).toHaveFocus();
  expect(menu.contains(claude)).toBe(true);
  expect([claude.style.left, claude.style.top]).toEqual(["592px", "100px"]); // 300 + 288 + 4
  // another row's card takes its place, flipped to the left when the right has no room: 620 − 4 − 416
  fireEvent.pointerMove(chevron(menu, "Codex"), { pointerType: "mouse" });
  const codex = await screen.findByRole("dialog", { name: "Cấu hình Codex" });
  expect(card("Claude")).toBeNull();
  expect([codex.style.left, codex.style.top]).toEqual(["200px", "140px"]);
  expect(field).toHaveFocus();
  const { search } = await configure(menu, "Claude");
  expect(card("Codex")).toBeNull();
  expect(screen.getByRole("menu", { name: MENU })).toBeInTheDocument();
  expect(search).toHaveFocus();
  // → on a row
  const row = within(menu).getByRole("menuitem", { name: "Codex" });
  act(() => row.focus());
  key(row, "ArrowRight");
  const opened = await screen.findByRole("dialog", { name: "Cấu hình Codex" });
  await waitFor(() => expect(within(opened).getByRole("combobox", { name: "Tìm model" })).toHaveFocus());
  expect(card("Claude")).toBeNull();
  expect(css(".ntm-card")).toMatch(/width: 416px/);
  expect(css(".ntm-card")).toMatch(/max-width: calc\(100vw - 16px\)/);
});

// S-SH-6 (M27-T06c): ← goes back to the row (not while the search holds text), Esc closes only the card and gives the keyboard
// to the chevron; the next Esc closes the menu (AgentLaunchSetupSubmenu.tsx:227-250, agent-launch-submenu-keys.ts:5-14)
test("arrow_left_and_esc_close_only_the_card", async () => {
  const { plus } = await bar();
  const { menu } = await open(plus);
  await layout(menu);
  const row = within(menu).getByRole("menuitem", { name: "Claude" });
  act(() => row.focus());
  key(row, "ArrowRight");
  let shown = await screen.findByRole("dialog", { name: "Cấu hình Claude" });
  let search = within(shown).getByRole("combobox", { name: "Tìm model" });
  await waitFor(() => expect(search).toHaveFocus());
  type(search, "op");
  key(search, "ArrowLeft");
  expect(card("Claude")).not.toBeNull();
  type(search, "");
  key(search, "ArrowLeft");
  expect(card("Claude")).toBeNull();
  expect(row).toHaveFocus();
  expect(screen.getByRole("menu", { name: MENU })).toBeInTheDocument();
  key(row, "ArrowRight");
  shown = await screen.findByRole("dialog", { name: "Cấu hình Claude" });
  search = within(shown).getByRole("combobox", { name: "Tìm model" });
  await waitFor(() => expect(search).toHaveFocus());
  key(search, "Escape");
  expect(card("Claude")).toBeNull();
  expect(screen.getByRole("menu", { name: MENU })).toBeInTheDocument();
  expect(chevron(menu, "Claude")).toHaveFocus();
  key(chevron(menu, "Claude"), "Escape");
  expect(screen.queryByRole("menu", { name: MENU })).toBeNull();
});

// S-SH-6 (M27-T06c): the card ends with "Chạy terminal" (outline, Ctrl ↵) then "Chạy chat" (filled, ↵) while "Open as" says chat.
// Enter in its search starts the default surface, on the current model too; on another model it only picks it; Ctrl+Enter starts
// the other surface (AgentLaunchSetupPanel.tsx:224-275, AgentLaunchSetupFooter.tsx:51-90)
test("enter_launches_the_default_surface_and_ctrl_enter_the_other", async () => {
  const { api, plus } = await bar();
  let { menu } = await open(plus);
  await layout(menu);
  let { shown, search } = await configure(menu, "Claude");
  expect(launchButtons(shown).map(button => [button.getAttribute("aria-keyshortcuts"), button.textContent, button.classList.contains("btn-default")]))
    .toEqual([["Control+Enter", "Chạy terminalCtrl ↵", false], ["Enter", "Chạy chat↵", true]]);
  key(search, "ArrowDown");
  api.calls.length = 0;
  key(search, "Enter");
  expect(within(shown).getByRole("option", { name: "Sonnet" })).toHaveAttribute("aria-selected", "true");
  expect(creates(api)).toEqual([]);
  expect(screen.getByRole("menu", { name: MENU })).toBeInTheDocument();
  key(search, "Enter");
  await waitFor(() => expect(creates(api)).toEqual([{ ...HERE, agent: "claude", mode: "chat", model: "sonnet" }]));
  expect(screen.queryByRole("menu", { name: MENU })).toBeNull();

  ({ menu } = await open(plus));
  await layout(menu);
  ({ shown, search } = await configure(menu, "Codex"));
  api.calls.length = 0;
  fireEvent.keyDown(search, { key: "Enter", ctrlKey: true });
  await waitFor(() => expect(creates(api)).toEqual([{ ...HERE, agent: "codex", mode: "terminal" }]));

  setOpenAs("terminal");
  ({ menu } = await open(plus));
  await layout(menu);
  ({ shown } = await configure(menu, "Codex"));
  expect(launchButtons(shown).map(button => button.getAttribute("aria-label"))).toEqual(["Chạy chat", "Chạy terminal"]);
});

// S-SH-6 (M27-T06c): the card is the composer's model menu: the agent's models with the current one checked, the effort of the
// model, no Fast and no Ultracode; a model that lacks the effort drops it; the launch sends both
test("the_card_sends_model_and_effort_to_session_create", async () => {
  const { api, plus } = await bar(api => { api.seed.modelsBySession = { "s-a1": structuredClone(RECORDED_CLAUDE_MODELS) }; });
  let { menu } = await open(plus);
  await layout(menu);
  let { shown, search } = await configure(menu, "Claude");
  expect(within(shown).getByRole("option", { name: /^Opus 5\.5/ })).toHaveAttribute("aria-selected", "true");
  expect(within(shown).queryByRole("button", { name: "Nhanh" })).toBeNull();
  expect(within(shown).queryByRole("button", { name: "Ultracode" })).toBeNull();
  type(search, "sonnet 5.5");
  key(search, "Enter");
  expect(within(shown).getByRole("option", { name: "Sonnet 5.5" })).toHaveAttribute("aria-selected", "true");
  fireEvent.change(within(shown).getByRole("slider", { name: "Mức suy luận" }), { target: { value: "2" } });
  api.calls.length = 0;
  fireEvent.click(launchButtons(shown)[1]!);
  await waitFor(() => expect(creates(api)).toEqual([{ ...HERE, agent: "claude", mode: "chat", model: "claude-sonnet-5-5", effort: "high" }]));
  await waitFor(() => expect(useSessions.getState().byId[useUi.getState().currentSessionId!]).toMatchObject({ model: "claude-sonnet-5-5", effort: "high" }));

  ({ menu } = await open(plus));
  await layout(menu);
  ({ shown, search } = await configure(menu, "Claude"));
  type(search, "haiku 4.5");
  key(search, "Enter");
  api.calls.length = 0;
  fireEvent.click(launchButtons(shown)[0]!);
  await waitFor(() => expect(creates(api)).toEqual([{ ...HERE, agent: "claude", mode: "terminal", model: "claude-haiku-4-5-20251001" }]));
});

// S-SH-6 (M27-T06c): what the card chose (model, effort, the surface launched) is kept per workspace and agent while the window
// lives, and a row click uses it; another workspace or agent does not (native-chat-launch-draft-source.ts:22,58-59)
test("the_card_choice_is_remembered_for_the_next_row_click", async () => {
  const { api, plus } = await bar(api => { api.seed.modelsBySession = { "s-a1": structuredClone(RECORDED_CLAUDE_MODELS) }; });
  let { menu } = await open(plus);
  await layout(menu);
  let { shown, search } = await configure(menu, "Claude");
  type(search, "sonnet 5.5");
  key(search, "Enter");
  fireEvent.change(within(shown).getByRole("slider", { name: "Mức suy luận" }), { target: { value: "2" } });
  fireEvent.keyDown(search, { key: "Enter", ctrlKey: true });
  const chosen = { agent: "claude", mode: "terminal", model: "claude-sonnet-5-5", effort: "high" };
  await waitFor(() => expect(creates(api)).toEqual([{ ...HERE, ...chosen }]));
  ({ menu } = await open(plus));
  await layout(menu);
  api.calls.length = 0;
  fireEvent.click(within(menu).getByRole("menuitem", { name: "Claude" }));
  await waitFor(() => expect(creates(api)).toEqual([{ ...HERE, ...chosen }]));
  ({ menu } = await open(plus));
  await layout(menu);
  ({ shown } = await configure(menu, "Claude"));
  expect(within(shown).getByRole("option", { name: "Sonnet 5.5" })).toHaveAttribute("aria-selected", "true");
  key(document.activeElement!, "Escape");
  api.calls.length = 0;
  fireEvent.click(within(menu).getByRole("menuitem", { name: "Codex" }));
  await waitFor(() => expect(creates(api)).toEqual([{ ...HERE, agent: "codex", mode: "chat" }]));
  act(() => useUi.getState().openSession("s-run"));
  await act(tick);
  ({ menu } = await open(plus));
  await layout(menu);
  api.calls.length = 0;
  fireEvent.click(within(menu).getByRole("menuitem", { name: "Claude" }));
  await waitFor(() => expect(creates(api)).toEqual([
    { project_id: "a", repo_id: "a-mobile", worktree_id: "wt-s-run", host_id: "local", agent: "claude", mode: "chat" },
  ]));
});

// S-SH-6 (M27-T06a): in a folder project's workspace a plain create already lands in the folder: no worktree id, no new worktree
test("a_folder_project_creates_without_a_worktree_id", async () => {
  const { api, plus } = await bar(api => {
    api.seed.projects.find(project => project.id === "c")!.kind = "folder";
    const start = api.sessions.find(session => session.id === "s-start")!;
    start.worktree = null;
    start.cwd = api.seed.projects.find(project => project.id === "c")!.root_path!;
  }, "s-start");
  expect(useTabs.getState().current).toBe("dir:c@local");
  const { menu } = await open(plus);
  expect(await layout(menu)).toEqual(["—", "row", "—", ...HERE_ROWS, ...TAIL]);
  api.calls.length = 0;
  fireEvent.click(firstRow(menu, "Claude"));
  await waitFor(() => expect(creates(api)).toEqual([{ project_id: "c", host_id: "local", agent: "claude", mode: "chat" }]));
  await waitFor(() => expect(useTabs.getState().strip.map(tab => tab.session_id)).toEqual(["s-start", useUi.getState().currentSessionId]));
  expect(useTabs.getState().current).toBe("dir:c@local");
  expect(useUi.getState().createDialog.open).toBe(false);
});

// S-SH-6 (M27-T06a, M27-T06c, Termplex's own): a workspace whose worktree row is gone, or whose worktree a team worker uses (the
// core refuses to join it), keeps T03's rows: Claude and Codex open Create with that agent, "worktree mới" at their end, no chevron
test("a_workspace_without_a_worktree_keeps_the_create_dialog_and_no_chevron", async () => {
  // the same session in a worktree no worker uses: its rows start here, with a chevron and no "worktree mới"
  const joinable = await bar();
  const here = (await open(joinable.plus)).menu;
  expect(await layout(here)).toEqual(["—", "row", "—", ...HERE_ROWS, ...TAIL]);
  expect(within(here).getAllByRole("button", { name: /^Cấu hình / })).toHaveLength(2);
  joinable.unmount();
  const cases: [string, (api: FakeApi) => void][] = [
    ["s:s-a1", api => { api.sessions.find(session => session.id === "s-a1")!.worktree = null; }],
    ["wt:wt-s-a1", api => { api.sessions.find(session => session.id === "s-a2")!.team = { role: "worker", lead_id: "s-a1" }; }],
  ];
  for (const [key, prepare] of cases) {
    const { api, plus, unmount } = await bar(prepare);
    expect(useTabs.getState().current).toBe(key);
    const { menu } = await open(plus);
    expect(await layout(menu)).toEqual(["—", "row", "—", "Claude worktree mới", "Codex worktree mới", ...TAIL]);
    expect(firstRow(menu, "Claude").querySelector(".ntm-tag")).toHaveTextContent("worktree mới");
    expect(within(menu).queryAllByRole("button", { name: /^Cấu hình / })).toEqual([]);
    api.calls.length = 0;
    fireEvent.click(firstRow(menu, "Claude"));
    expect(useUi.getState().createDialog).toMatchObject({ open: true, agent: "claude", projectId: "a" });
    expect(screen.queryByRole("menu", { name: MENU })).toBeNull();
    expect(creates(api)).toEqual([]);
    unmount();
  }
});

// S-SH-6 (M27-T06a, M27-T06c): after a launch the keyboard goes to the new chat's message box, or to the new terminal session's
// terminal
test("the_keyboard_goes_to_the_new_composer_or_terminal", async () => {
  const api = new FakeApi();
  await api.tabsOpen({ session_id: "s-a1", kind: "session", target: null });
  const open_ = vi.spyOn(Terminal.prototype, "open");
  const focus = vi.spyOn(Terminal.prototype, "focus");
  renderWithApi(<App />, api);
  await screen.findByRole("navigation");
  await waitFor(() => expect(useTabs.getState().loadState).toBe("ready"));
  await act(tick);
  const plus = screen.getByRole("button", { name: MENU });
  let { menu } = await open(plus);
  await layout(menu);
  fireEvent.click(firstRow(menu, "Claude"));
  await waitFor(() => expect(document.activeElement?.matches(".composer textarea")).toBe(true));
  expect(useUi.getState().currentSessionId).toMatch(/^new-s-/);
  expect(plus).not.toHaveFocus();
  ({ menu } = await open(plus));
  await layout(menu);
  const { shown } = await configure(menu, "Claude");
  fireEvent.click(within(shown).getByRole("button", { name: "Chạy terminal" }));
  await waitFor(() => expect(useSessions.getState().byId[useUi.getState().currentSessionId!]?.mode).toBe("terminal"));
  await waitFor(() => expect(focus.mock.contexts).toContain(open_.mock.contexts.at(-1)));
  expect(plus).not.toHaveFocus();
});

// S-SH-6 (M27-T06a, M27-T06c): a row says in its tooltip what a click starts, and the card speaks English too
test("the_rows_name_what_they_do_in_their_tooltips", async () => {
  const { plus } = await bar();
  const { menu } = await open(plus);
  await layout(menu);
  const tips = () => within(menu).getAllByRole("menuitem").filter(item => item.hasAttribute("title")).map(item => `${item.textContent} = ${item.getAttribute("title")}`);
  expect(tips()).toEqual(["Claude = Bắt đầu chat với Claude", "Codex = Bắt đầu chat với Codex"]);
  act(() => useUi.setState({ language: "en" }));
  expect(tips()).toEqual(["Claude = Start a chat with Claude", "Codex = Start a chat with Codex"]);
  setOpenAs("terminal");
  expect(tips()).toEqual(["Claude = Launch Claude in a new terminal", "Codex = Launch Codex in a new terminal"]);
  fireEvent.click(within(menu).getByRole("button", { name: "Configure Claude" }));
  const shown = await screen.findByRole("dialog", { name: "Configure Claude" });
  expect(within(shown).getAllByRole("button", { name: /^Launch / }).map(button => button.getAttribute("aria-label"))).toEqual(["Launch chat", "Launch terminal"]);
});
