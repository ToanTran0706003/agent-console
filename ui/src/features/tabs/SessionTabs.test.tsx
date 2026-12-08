import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { Profiler } from "react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { useTabs } from "../../state/tabs";
import { useTranscript } from "../../state/transcript";
import { useUi } from "../../state/ui";
import { wireStores } from "../../state/wire";
import { shareWorkspace } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import tabsCss from "./tabs.css?raw";
import { SessionTabs } from "./SessionTabs";

let off: (() => void) | undefined;
afterEach(() => { off?.(); off = undefined; });

/** The strip over the seeded sessions, with the events wired as the app wires them. They share one workspace unless `setup` says otherwise. */
async function strip(setup = (api: FakeApi) => shareWorkspace(api, api.sessions.map(session => session.id))) {
  const api = new FakeApi();
  setup(api);
  const result = renderWithApi(<SessionTabs />, api);
  off = wireStores(api);
  await useSessions.getState().load(api);
  return { ...result, api };
}
/** Opens the sessions as clicks do: each one answered by the core (its workspace is known then) before the next. */
const open = async (...ids: string[]) => {
  for (const id of ids) await act(async () => { useUi.getState().openSession(id); await new Promise(resolve => setTimeout(resolve, 0)); });
};
const tabs = () => screen.queryAllByRole("tab");
const names = () => tabs().map(tab => tab.getAttribute("data-tab-session"));
const selected = () => tabs().filter(tab => tab.getAttribute("aria-selected") === "true").map(tab => tab.getAttribute("data-tab-session"));

beforeEach(() => vi.restoreAllMocks());

// S-SH-4: every route is `openSession`, and it opens or selects the tab
test("every_open_path_opens_or_selects_its_tab", async () => {
  await strip();
  expect(tabs()).toHaveLength(0);
  await open("s-run");
  expect(names()).toEqual(["s-run"]);
  await open("s-a1");
  expect(names()).toEqual(["s-run", "s-a1"]);
  await open("s-run");
  expect(names()).toEqual(["s-run", "s-a1"]);
  expect(selected()).toEqual(["s-run"]);
});

// S-SH-4
test("tab_shows_glyph_agent_title_unread_and_full_title_tooltip", async () => {
  await strip();
  await open("s-run", "s-perm", "s-exit", "s-sleep");
  const tab = (id: string) => tabs().find(item => item.getAttribute("data-tab-session") === id)!;
  expect(tab("s-run").querySelector(".state-glyph")).toHaveAttribute("data-visual", "work");
  expect(tab("s-perm").querySelector(".state-glyph")).toHaveAttribute("data-visual", "attention");
  expect(tab("s-run")).toHaveAttribute("data-agent", "claude");
  expect(tab("s-sleep")).toHaveAttribute("data-agent", "codex");
  expect(tab("s-exit")).toHaveAttribute("data-agent", "blank");
  expect(within(tab("s-run")).getByText("Tối ưu truy vấn")).toBeInTheDocument();
  // an unread session reads bold; the others do not (opening a session marks it read, so the flag comes after)
  expect(tab("s-perm")).not.toHaveClass("unread");
  act(() => useSessions.getState().upsert({ ...useSessions.getState().byId["s-perm"]!, unread: true }));
  expect(tab("s-perm")).toHaveClass("unread");
  expect(tab("s-run")).not.toHaveClass("unread");
  fireEvent.pointerEnter(tab("s-perm").parentElement!, { pointerType: "mouse" });
  // the pointer's tooltip waits 500 ms; a loaded machine gets more than the default second
  expect(await screen.findByRole("tooltip", {}, { timeout: 5000 })).toHaveTextContent("Đẩy nhánh lên remote");
});

// S-SH-4: a deleted session leaves the strip
test("deleting_a_session_removes_its_tab", async () => {
  const { api } = await strip();
  await open("s-a1", "s-run");
  await act(async () => { await api.sessionDelete("s-a1", false); });
  expect(names()).toEqual(["s-run"]);
});

// S-SH-4: the Split view and Database are screens, not tabs
test("no_tab_is_selected_outside_chat_and_a_click_returns", async () => {
  await strip();
  await open("s-a1", "s-run");
  act(() => useUi.getState().setView("grid"));
  expect(selected()).toEqual([]);
  fireEvent.click(tabs()[0]!);
  expect(useUi.getState()).toMatchObject({ view: "chat", currentSessionId: "s-a1" });
  expect(selected()).toEqual(["s-a1"]);
});

// S-SH-4, S-GL-6: one tab stop, arrows move the focus, Enter opens, Delete closes
test("strip_is_a_tablist_with_one_tab_stop_and_manual_activation", async () => {
  const { user } = await strip();
  await open("s-a1", "s-run", "s-perm");
  const list = screen.getByRole("tablist", { name: "Tab của không gian làm việc" });
  expect(within(list).getAllByRole("tab")).toHaveLength(3);
  expect(tabs().filter(tab => tab.tabIndex === 0).map(tab => tab.getAttribute("data-tab-session"))).toEqual(["s-perm"]);
  tabs()[2]!.focus();
  fireEvent.keyDown(tabs()[2]!, { key: "ArrowRight" });
  expect(document.activeElement).toBe(tabs()[0]); // wraps
  expect(useUi.getState().currentSessionId).toBe("s-perm"); // moving the focus opens nothing
  fireEvent.keyDown(document.activeElement!, { key: "End" });
  expect(document.activeElement).toBe(tabs()[2]);
  fireEvent.keyDown(document.activeElement!, { key: "Home" });
  expect(document.activeElement).toBe(tabs()[0]);
  await user.keyboard("{Enter}"); // the tab is a button: Enter is its click
  expect(useUi.getState().currentSessionId).toBe("s-a1");
  // with no tab selected (another screen) the first one is the tab stop
  act(() => useUi.getState().setView("db"));
  expect(tabs().filter(tab => tab.tabIndex === 0)).toHaveLength(1);
  expect(tabs()[0]).toHaveAttribute("tabindex", "0");
});

// S-SH-4: the strip scrolls sideways (no wrapping, no scrollbar); the selected tab stays in view
test("many_tabs_scroll_and_keep_the_selected_one_in_view", async () => {
  const scroll = vi.fn();
  Element.prototype.scrollIntoView = scroll;
  const api = new FakeApi();
  const ids = api.sessions.map(session => session.id);
  shareWorkspace(api, ids);
  renderWithApi(<SessionTabs />, api);
  off = wireStores(api);
  await useSessions.getState().load(api);
  await open(...ids);
  expect(tabs()).toHaveLength(ids.length);
  scroll.mockClear();
  await open(ids[2]!);
  expect(scroll).toHaveBeenCalledWith({ inline: "nearest", block: "nearest" });
  expect(tabsCss).toMatch(/\.session-tabs\s*\{[^}]*overflow-x:\s*auto/);
  expect(tabsCss).toMatch(/\.session-tabs\s*\{[^}]*scrollbar-width:\s*none/);
});

// S-SH-4 (M28-T09): a tab is as wide as its title, 88 to 220 px, 6 px from the next, with no line between them;
// 12 px text, 8 px at each side, a 26 px pill; the agent icon stays at every width
test("tab_width_follows_the_title_between_88_and_220px", async () => {
  const { api } = await strip();
  await open(...api.sessions.slice(0, 3).map(session => session.id));
  for (const tab of tabs()) {
    // every tab is the strip's flex item through its tooltip's wrapper, which takes the width of what it holds
    expect(tab.parentElement).toHaveClass("tooltip-trigger");
    expect(tab.parentElement?.parentElement).toHaveClass("session-tabs");
    const direct = [...tab.children].filter(child => child.classList.contains("i"));
    expect(direct).toHaveLength(1);
    expect(tab.querySelector(":scope > .state-glyph")).not.toBeNull();
  }
  expect(tabsCss).toMatch(/\.session-tabs\s*\{[^}]*gap:\s*6px/);
  expect(tabsCss).toMatch(/\.session-tabs > \.tooltip-trigger\s*\{[^}]*flex:\s*none[^}]*min-width:\s*88px[^}]*max-width:\s*220px/);
  expect(tabsCss).toMatch(/\.session-tab\s*\{[^}]*height:\s*26px[^}]*padding:\s*0 8px[^}]*font-size:\s*12px/);
  // no separator lines, no container that would fix every tab at one width, no rule that drops the agent icon
  expect(tabsCss).not.toContain("--separator");
  expect(tabsCss).not.toMatch(/container:|@container|contain-intrinsic/);
});

// S-SH-4 (M28-T09): the x has a 16 px slot of its own, kept while it is hidden, so a tab never changes width on hover
test("the_close_x_keeps_a_16px_slot_while_hidden", async () => {
  await strip();
  await open("s-run", "s-a1");
  for (const tab of tabs()) {
    const close = tab.querySelector(":scope > .session-tab-close");
    expect(close).not.toBeNull();
    expect(close?.previousElementSibling).toHaveClass("session-tab-title");
  }
  const rule = /\.session-tab-close\s*\{([^}]*)\}/.exec(tabsCss)?.[1] ?? "";
  expect(rule).toMatch(/flex:\s*none/);
  expect(rule).toMatch(/width:\s*16px/);
  expect(rule).toMatch(/height:\s*16px/);
  expect(rule).toMatch(/visibility:\s*hidden/);
  expect(rule).not.toMatch(/position:\s*absolute/);
  expect(tabsCss).not.toMatch(/\.session-tab\.selected \.session-tab-title\s*\{[^}]*padding-right/);
});

// S-SH-4 (M28-T09): an overflowing strip gets scroll buttons at both ends, disabled at the end it has reached, and an 8 px fade on
// each side that hides tabs; the wheel still scrolls; a strip that fits has neither
test("an_overflowing_strip_gets_scroll_buttons_and_a_fade", async () => {
  await strip();
  await open("s-run", "s-a1", "s-a2", "s-a3");
  const list = screen.getByRole("tablist");
  const left = () => screen.queryByRole("button", { name: "Cuộn dải tab sang trái" });
  const right = () => screen.queryByRole("button", { name: "Cuộn dải tab sang phải" });
  expect(left()).toBeNull();
  expect(right()).toBeNull();
  const size = (scrollLeft: number, scrollWidth = 900) => {
    Object.defineProperty(list, "clientWidth", { configurable: true, value: 400 });
    Object.defineProperty(list, "scrollWidth", { configurable: true, value: scrollWidth });
    Object.defineProperty(list, "scrollLeft", { configurable: true, writable: true, value: scrollLeft });
    fireEvent.scroll(list);
  };
  size(0);
  expect(left()).toBeDisabled();
  expect(right()).toBeEnabled();
  expect(list).toHaveAttribute("data-more-after");
  expect(list).not.toHaveAttribute("data-more-before");
  const scrollBy = vi.fn();
  list.scrollBy = scrollBy;
  fireEvent.click(right()!);
  expect(scrollBy).toHaveBeenCalledWith(expect.objectContaining({ left: 300 }));
  size(250);
  expect(left()).toBeEnabled();
  expect(right()).toBeEnabled();
  expect(list).toHaveAttribute("data-more-before");
  expect(list).toHaveAttribute("data-more-after");
  fireEvent.click(left()!);
  expect(scrollBy).toHaveBeenLastCalledWith(expect.objectContaining({ left: -300 }));
  size(500);
  expect(right()).toBeDisabled();
  expect(list).not.toHaveAttribute("data-more-after");
  // the wheel still scrolls the strip
  fireEvent.wheel(list, { deltaY: -40 });
  expect(list.scrollLeft).toBe(460);
  // it fits again: no buttons, no fade
  size(0, 400);
  expect(left()).toBeNull();
  expect(list).not.toHaveAttribute("data-more-before");
  expect(list).not.toHaveAttribute("data-more-after");
  // the buttons are 20 x 26 px; the fade is 8 px
  expect(tabsCss).toMatch(/\.tab-strip-scroll\s*\{[^}]*width:\s*20px[^}]*height:\s*26px/);
  expect(tabsCss).toMatch(/\[data-more-before\][^{]*\{[^}]*mask-image:[^}]*8px/);
  expect(tabsCss).toMatch(/\[data-more-after\][^{]*\{[^}]*mask-image:[^}]*8px/);
});

// S-SH-4 (M28-T10): the strip's scroll buttons never pass for back and forward, which stand right before the strip: names of their
// own, a gap of 10 px or more after the history pair, and a muted 12 px chevron that takes the text colour only under the pointer
test("the_scroll_buttons_stand_apart_from_back_and_forward", async () => {
  await strip();
  await open("s-run", "s-a1", "s-a2", "s-a3");
  const list = screen.getByRole("tablist");
  Object.defineProperty(list, "clientWidth", { configurable: true, value: 400 });
  Object.defineProperty(list, "scrollWidth", { configurable: true, value: 900 });
  fireEvent.scroll(list);
  for (const name of ["Cuộn dải tab sang trái", "Cuộn dải tab sang phải"]) {
    const button = screen.getByRole("button", { name });
    expect(button).toHaveClass("tab-strip-scroll");
    expect(button.querySelector(".i")).toHaveAttribute("width", "12");
  }
  act(() => setLanguage("en"));
  expect(screen.getByRole("button", { name: "Scroll the tab strip left" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Scroll the tab strip right" })).toBeInTheDocument();
  act(() => setLanguage("vi"));
  const gap = /\.tab-strip\s*\{[^}]*margin-left:\s*(\d+)px/.exec(tabsCss)?.[1];
  expect(Number(gap)).toBeGreaterThanOrEqual(10);
  expect(tabsCss).toMatch(/\.tab-strip-scroll\s*\{[^}]*color:\s*var\(--muted-foreground\)/);
  expect(tabsCss).toMatch(/\.tab-strip-scroll:hover\s*\{[^}]*color:\s*var\(--foreground\)/);
  expect(tabsCss).toMatch(/\.tab-strip-scroll \.i\s*\{[^}]*width:\s*12px[^}]*height:\s*12px/);
});

// S-SH-4 (M28-T10): the scroll buttons come in when the strip starts to overflow and take 48 px from it, so the selected tab, put in
// view a moment before, is put in view again
test("the_selected_tab_stays_in_view_when_the_scroll_buttons_come_in", async () => {
  const scroll = vi.fn();
  Element.prototype.scrollIntoView = scroll;
  await strip();
  await open("s-run", "s-a1", "s-a2", "s-a3");
  const list = screen.getByRole("tablist");
  scroll.mockClear();
  Object.defineProperty(list, "clientWidth", { configurable: true, value: 400 });
  Object.defineProperty(list, "scrollWidth", { configurable: true, value: 900 });
  fireEvent.scroll(list);
  expect(screen.getByRole("button", { name: "Cuộn dải tab sang trái" })).toBeInTheDocument();
  expect(scroll).toHaveBeenCalledWith({ inline: "nearest", block: "nearest" });
  expect(scroll.mock.contexts.at(-1)).toHaveAttribute("data-tab-session", "s-a3");
});

// S-SH-4 (M28-T10): a diff tab reads as one at a glance beside the file's own tab: its file's status letter in its status colour after
// the name (the letter of the Changes list, kept fresh, in a slot of its own), and "Thay đổi · <path>" against "Tệp · <path>" in the
// tooltip
test("a_diff_tab_shows_its_status_letter_and_says_changes", async () => {
  await strip();
  await open("s-run");
  for (const viewer of [
    { kind: "file", sessionId: "s-run", path: "src/queries/orders.sql" },
    { kind: "diff", sessionId: "s-run", group: "staged", path: "src/queries/orders.sql" },
    { kind: "diff", sessionId: "s-run", group: "untracked", path: "docs/ghi chú truy vấn.md" },
    { kind: "diff", sessionId: "s-run", group: "changes", path: "src/committed.ts" },
  ] as const) await act(async () => { useUi.getState().openViewer(viewer); await new Promise(resolve => setTimeout(resolve, 0)); });
  const file = screen.getByRole("tab", { name: "Tệp src/queries/orders.sql" });
  const diff = screen.getByRole("tab", { name: "Diff của src/queries/orders.sql" });
  const added = screen.getByRole("tab", { name: "Diff của docs/ghi chú truy vấn.md" });
  await waitFor(() => expect(diff.querySelector(".tab-letter")).toHaveTextContent("M"));
  expect(diff.querySelector(".tab-letter")).toHaveClass("chg-st", "mod");
  expect(added.querySelector(".tab-letter")).toHaveTextContent("?");
  expect(added.querySelector(".tab-letter")).toHaveClass("add");
  expect(file.querySelector(".tab-letter")).toBeNull();
  // a file no longer changed (or a status not known yet) keeps the letter's slot, empty, so the letter never widens the tab later
  const unchanged = screen.getByRole("tab", { name: "Diff của src/committed.ts" }).querySelector(".tab-letter");
  expect(unchanged).not.toBeNull();
  expect(unchanged).toBeEmptyDOMElement();
  expect(unchanged).toHaveAttribute("aria-hidden", "true");
  // after the name, before the x's slot
  expect(diff.querySelector(".tab-letter")?.previousElementSibling).toHaveClass("session-tab-title");
  expect(diff.querySelector(".tab-letter")?.nextElementSibling).toHaveClass("session-tab-close");
  fireEvent.pointerEnter(diff.parentElement!, { pointerType: "mouse" });
  expect(await screen.findByRole("tooltip", {}, { timeout: 5000 })).toHaveTextContent("Thay đổi · src/queries/orders.sql");
  fireEvent.pointerLeave(diff.parentElement!, { pointerType: "mouse" });
  fireEvent.pointerEnter(file.parentElement!, { pointerType: "mouse" });
  await waitFor(() => expect(screen.getByRole("tooltip")).toHaveTextContent("Tệp · src/queries/orders.sql"), { timeout: 5000 });
});

// S-SH-4 (M28-T09): the strip holds files and diffs too, so it is named for the workspace
test("the_strip_is_named_for_the_workspace", async () => {
  await strip();
  await open("s-run");
  expect(screen.getByRole("tablist", { name: "Tab của không gian làm việc" })).toBeInTheDocument();
});

// S-SH-4 (CEO N5, M20-T20): with the icon gone, the tab's tooltip and its accessible name still say which agent runs the session
test("session_tab_names_its_agent_in_tooltip_and_accessible_name", async () => {
  await strip();
  await open("s-run", "s-sleep", "s-exit");
  // the name starts with the visible title (label in name), then the agent's own name (claude, codex, a blank terminal)
  expect(screen.getByRole("tab", { name: "Tối ưu truy vấn · Claude Code" })).toHaveAttribute("data-tab-session", "s-run");
  expect(screen.getByRole("tab", { name: /· Codex$/ })).toHaveAttribute("data-tab-session", "s-sleep");
  expect(screen.getByRole("tab", { name: /· Terminal trống$/ })).toHaveAttribute("data-tab-session", "s-exit");
  fireEvent.pointerEnter(screen.getByRole("tab", { name: /· Claude Code$/ }).parentElement!, { pointerType: "mouse" });
  const tip = await screen.findByRole("tooltip", {}, { timeout: 5000 });
  expect(tip).toHaveTextContent("Tối ưu truy vấn");
  expect(tip).toHaveTextContent("Claude Code");
});

// S-SH-4 (CEO N1): a streaming session changes its transcript and its usage, and the strip draws nothing again
test("a_transcript_update_does_not_rerender_the_strip", async () => {
  const api = new FakeApi();
  shareWorkspace(api, ["s-run", "s-a1"]);
  const onRender = vi.fn();
  renderWithApi(<Profiler id="strip" onRender={onRender}><SessionTabs /></Profiler>, api);
  off = wireStores(api);
  await useSessions.getState().load(api);
  await open("s-run", "s-a1");
  await act(async () => {});
  onRender.mockClear();
  act(() => {
    const running = useSessions.getState().byId["s-run"]!;
    useSessions.getState().upsert({ ...running, updated_at: "2026-12-01T12:00:00Z", cost_usd: 1.5, context_usage: { used_tokens: 100, max_tokens: 1000, percent: 10 } });
    useTranscript.getState().delta("s-run", "msg:1", "streaming text");
    useTranscript.getState().delta("s-run", "msg:1", " more");
  });
  expect(onRender).not.toHaveBeenCalled();
  // a change the strip shows does draw it again
  act(() => useSessions.getState().upsert({ ...useSessions.getState().byId["s-run"]!, title: "Đổi tên" }));
  await waitFor(() => expect(screen.getByText("Đổi tên")).toBeInTheDocument());
  expect(onRender).toHaveBeenCalled();
});

// S-SH-4 (M28-T07): each workspace keeps the strip's scroll position, and gets it back on return
test("each_workspace_keeps_its_strip_scroll_position", async () => {
  await strip(api => shareWorkspace(api, ["s-a1", "s-a2", "s-a3"]));
  await open("s-a1", "s-a2", "s-a3");
  const list = screen.getByRole("tablist");
  list.scrollLeft = 40;
  fireEvent.scroll(list);
  await open("s-run");
  expect(names()).toEqual(["s-run"]);
  expect(list.scrollLeft).toBe(0);
  await open("s-a2");
  expect(names()).toEqual(["s-a1", "s-a2", "s-a3"]);
  expect(list.scrollLeft).toBe(40);
});
