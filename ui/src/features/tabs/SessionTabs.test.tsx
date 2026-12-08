import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { Profiler } from "react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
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
  const list = screen.getByRole("tablist", { name: "Phiên đang mở" });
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

// S-SH-4: 120-186 px, then the strip scrolls; the selected tab stays in view
test("many_tabs_shrink_then_scroll_and_keep_the_selected_one_in_view", async () => {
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
  // a tab is 186 px wide, shrinks to 120 px, and then the strip scrolls sideways (no wrapping, no scrollbar)
  expect(tabsCss).toMatch(/\.session-tabs\s*>\s*\.tooltip-trigger\s*\{[^}]*flex:\s*0 1 186px[^}]*min-width:\s*120px[^}]*max-width:\s*186px/);
  expect(tabsCss).toMatch(/\.session-tabs\s*\{[^}]*overflow-x:\s*auto/);
  expect(tabsCss).toMatch(/\.session-tabs\s*\{[^}]*scrollbar-width:\s*none/);
});

// S-SH-4 (user 02/12): tabs share one width, and a line marks the edge between two neighbours
test("tabs_share_one_width_and_a_line_separates_neighbours", async () => {
  const { api } = await strip();
  await open(...api.sessions.slice(0, 3).map(session => session.id));
  expect(tabs()).toHaveLength(3);
  // every tab is the strip's flex item through the same wrapper, so one width rule sizes and shrinks them all alike
  for (const tab of tabs()) {
    expect(tab.parentElement).toHaveClass("tooltip-trigger");
    expect(tab.parentElement?.parentElement).toHaveClass("session-tabs");
  }
  // a 1px line in the separator colour (--border is too faint on the bar) in the gap before every tab but the first;
  // a border, so forced colours keep it
  expect(tabsCss).toMatch(/\.session-tabs\s*>\s*\.tooltip-trigger\s*\{[^}]*position:\s*relative/);
  expect(tabsCss).toMatch(/\.session-tabs\s*>\s*\.tooltip-trigger\s*\+\s*\.tooltip-trigger::before\s*\{[^}]*content:\s*""[^}]*border-left:\s*1px solid var\(--separator\)/);
  // the selected and the hovered tab draw their own edges: the lines on both of their sides hide
  const hidden = /([^{}]*)\{\s*visibility:\s*hidden;?\s*\}/.exec(tabsCss)?.[1]?.split(/,(?![^()]*\))/).map(s => s.replace(/\s+/g, " ").trim()) ?? [];
  expect(hidden).toEqual([
    ".session-tabs > .tooltip-trigger:has(> .session-tab:is(.selected, :hover))::before",
    ".session-tabs > .tooltip-trigger:has(> .session-tab:is(.selected, :hover)) + .tooltip-trigger::before",
  ]);
});

// S-SH-4 (CEO N5, M20-T20): below 140 px every tab drops its agent icon, so the selected title keeps room ("Phiên mới" is 56 px wide); the glyph stays
test("session_tab_hides_the_agent_icon_below_140px", async () => {
  const { api } = await strip();
  await open(...api.sessions.slice(0, 3).map(session => session.id));
  for (const tab of tabs()) {
    // the one direct `.i` child of a tab is its agent icon: the state glyph is a `.state-glyph`, the x lives inside `.session-tab-close`
    const direct = [...tab.children].filter(child => child.classList.contains("i"));
    expect(direct).toHaveLength(1);
    expect(direct[0]).toHaveAttribute("aria-hidden", "true");
    expect(tab.querySelector(":scope > .state-glyph")).not.toBeNull();
    expect(tab.querySelector(":scope > .session-tab-close .i")).not.toBeNull();
  }
  // the wrapper is the tab's size container, and it keeps the 186 px the strip gave a tab before (a container has no content width of its own)
  expect(tabsCss).toMatch(/\.session-tabs\s*>\s*\.tooltip-trigger\s*\{[^}]*container:\s*session-tab\s*\/\s*inline-size[^}]*contain-intrinsic-inline-size:\s*186px/);
  const narrow = /@container session-tab \(width < 140px\)\s*\{\s*([^{}]+)\{([^{}]*)\}\s*\}/.exec(tabsCss);
  expect(narrow?.[1]?.trim()).toBe(".session-tab > .i");
  expect(narrow?.[2]).toMatch(/display:\s*none/);
  // the state glyph and the tab's minimum width stay as they were
  expect(tabsCss).toMatch(/\.session-tabs\s*>\s*\.tooltip-trigger\s*\{[^}]*min-width:\s*120px/);
  expect(narrow?.[0]).not.toMatch(/state-glyph/);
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
