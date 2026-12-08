import { act, screen } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { useTabs } from "../../state/tabs";
import { useUi } from "../../state/ui";
import { wireStores } from "../../state/wire";
import tokensCss from "../../styles/tokens.css?raw";
import { shareWorkspace } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { SessionTabs } from "./SessionTabs";
import tabsCss from "./tabs.css?raw";

// M28-T11: the strip looks like the reference app's (docs/reviews/M28-T11-tab-strip.md).

let off: (() => void) | undefined;
afterEach(() => { off?.(); off = undefined; });

async function strip() {
  const api = new FakeApi();
  shareWorkspace(api, api.sessions.map(session => session.id));
  renderWithApi(<SessionTabs />, api);
  off = wireStores(api);
  await useSessions.getState().load(api);
  return api;
}
const open = async (...ids: string[]) => {
  for (const id of ids) await act(async () => { useUi.getState().openSession(id); await new Promise(resolve => setTimeout(resolve, 0)); });
};
const openViewer = (viewer: Parameters<ReturnType<typeof useUi.getState>["openViewer"]>[0]) =>
  act(async () => { useUi.getState().openViewer(viewer); await new Promise(resolve => setTimeout(resolve, 0)); });
const tab = (id: string) => document.querySelector<HTMLElement>(`[role=tab][data-tab-session="${id}"]`)!;
const unread = (id: string) => act(() => useSessions.getState().upsert({ ...useSessions.getState().byId[id]!, unread: true }));

/** The declarations of every rule of tabs.css that lists `selector` exactly (comments dropped). */
const rules = [...tabsCss.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)]
  .map(([, selectors, body]) => ({ selectors: selectors!.split(/,(?![^()]*\))/).map(s => s.trim()), body: body! }));
const css = (selector: string) => rules.filter(rule => rule.selectors.includes(selector)).map(rule => rule.body).join(";");

// S-SH-4: one agent icon, 12 px and dimmed when not selected; a state glyph before it only while the session works, waits on a
// permission or failed; idle and done show the icon alone, and the state stays in the tab's description
test("a_session_tab_shows_one_agent_icon_and_a_glyph_only_for_live_or_failed_states", async () => {
  await strip();
  await open("s-a1", "s-a3", "s-exit", "s-run", "s-perm", "s-a2");
  for (const id of ["s-a1", "s-a3", "s-exit", "s-run", "s-perm", "s-a2"]) {
    const icons = [...tab(id).children].filter(child => child.classList.contains("i"));
    expect(icons, id).toHaveLength(1);
    expect(icons[0], id).toHaveAttribute("width", "12");
    expect(tab(id)).toHaveAccessibleDescription();
  }
  for (const id of ["s-a1", "s-a3", "s-exit"]) expect(tab(id).querySelector(".state-glyph"), id).toBeNull();
  expect(tab("s-run").querySelector(":scope > .state-glyph")).toHaveAttribute("data-visual", "work");
  expect(tab("s-perm").querySelector(":scope > .state-glyph")).toHaveAttribute("data-visual", "attention");
  expect(tab("s-a2").querySelector(":scope > .state-glyph")).toHaveAttribute("data-visual", "fail");
  expect(tab("s-run").querySelector(".state-glyph")?.nextElementSibling).toHaveClass("i");
  expect(css(".session-tab:not(.selected) > .i")).toMatch(/opacity:\s*0?\.7\b/);
});

// S-SH-4: an unseen finished turn shows a bell before the agent icon and a faint wash over the pill, never a bold title; a working
// session's state wins over its unread flag
test("an_unseen_finished_turn_shows_a_bell_and_a_live_state_wins", async () => {
  await strip();
  await open("s-exit", "s-run", "s-a1");
  unread("s-exit");
  unread("s-run");
  expect(tab("s-exit")).toHaveClass("unread");
  expect(tab("s-exit").firstElementChild).toHaveClass("tab-bell");
  expect(tab("s-exit").firstElementChild?.nextElementSibling).toHaveClass("i");
  expect(tab("s-exit")).toHaveAccessibleDescription(/^Chưa đọc: Đã thoát$/);
  expect(tab("s-run")).not.toHaveClass("unread");
  expect(tab("s-run").querySelector(".tab-bell")).toBeNull();
  expect(tab("s-run").querySelector(".state-glyph")).toHaveAttribute("data-visual", "work");
  expect(css(".session-tab.unread::before")).toMatch(/background:\s*color-mix\(in srgb, var\(--agent-question\) 10%, transparent\)/);
  expect(css(".tab-bell")).toMatch(/color:\s*var\(--agent-question-text\)/);
  expect(tabsCss).not.toMatch(/\.unread[^{]*\{[^}]*font-weight/);
});

// S-SH-4: the selected tab is a flat fill (the reference's 14 % / 20 % foreground mix over the strip's surface): no shadow, no
// outline, no pressed state and no colour transition
test("the_selected_tab_is_a_flat_fill_with_no_shadow", async () => {
  await strip();
  await open("s-run", "s-a1", "s-a2");
  expect(document.querySelectorAll(".session-tab.selected")).toHaveLength(1);
  expect(tab("s-a2")).toHaveClass("selected");
  expect(css(".session-tab.selected")).toMatch(/background:\s*var\(--tab-on\)/);
  expect(css(".session-tab.selected")).not.toMatch(/box-shadow/);
  expect(tabsCss).not.toContain("--tab-shadow");
  expect(css(".session-tab")).toMatch(/border:\s*1px solid transparent/);
  expect(css(".session-tab")).not.toMatch(/transition/);
  expect(css(".session-tab:active")).toBe("");
  expect(css(".session-tab:hover")).toMatch(/background:\s*var\(--hover-fill\)/);
});

// S-SH-4, S-GL-11: a 1 px line, 6 px short of the pill's top and bottom, centred in the 6 px gap, stands only between two tabs that
// are neither selected nor under the pointer (the left one's ::after, a border so forced colours keep it); none while a tab is dragged
const DIVIDER = ".session-tabs:not([data-reordering]) > .tooltip-trigger:has(> .session-tab:not(.selected))"
  + ":has(+ .tooltip-trigger > .session-tab:not(.selected))";
test("a_line_stands_only_between_two_unselected_tabs_out_of_the_pointer", async () => {
  await strip();
  await open("s-run", "s-a2", "s-a3", "s-a1");
  await open("s-a2");
  const slots = [...document.querySelectorAll<HTMLElement>(".session-tabs > .tooltip-trigger")];
  expect(slots.map(slot => slot.querySelector("[role=tab]")?.getAttribute("data-tab-session"))).toEqual(["s-run", "s-a2", "s-a3", "s-a1"]);
  // s-run sits before the selected tab and s-a1 is last: only s-a3 draws its line
  expect(slots.map(slot => slot.matches(DIVIDER))).toEqual([false, false, true, false]);
  const line = css(`${DIVIDER}::after`);
  expect(line).toMatch(/width:\s*0;/);
  expect(line).toMatch(/border-left:\s*1px solid var\(--tab-divider\)/);
  expect(line).not.toMatch(/background/);
  expect(line).toMatch(/top:\s*6px/);
  expect(line).toMatch(/bottom:\s*6px/);
  expect(line).toMatch(/right:\s*-3\.5px/);
  // the pointer on either tab of the pair hides it
  expect(line).toMatch(/opacity:\s*var\(--tab-line, 1\)/);
  for (const hovered of [".session-tabs > .tooltip-trigger:hover", ".session-tabs > .tooltip-trigger:has(+ .tooltip-trigger:hover)"]) {
    expect(css(hovered), hovered).toMatch(/--tab-line:\s*0/);
  }
  expect(css(".session-tabs > .tooltip-trigger")).toMatch(/position:\s*relative/);
  expect(tokensCss.match(/--tab-divider:/g)).toHaveLength(2);
});

// S-SH-7: a pinned tab keeps its title, as the reference's does, and has no x
test("a_pinned_tab_keeps_its_title_and_has_no_x", async () => {
  await strip();
  await open("s-run", "s-a1");
  await openViewer({ kind: "file", sessionId: "s-run", path: "src/queries/orders.sql" });
  act(() => useTabs.getState().pin("s-run", true));
  const fileTab = useTabs.getState().strip.find(item => item.kind === "file")!;
  act(() => useTabs.getState().pin(fileTab.id, true));
  expect(tab("s-run").querySelector(".session-tab-title")).toHaveTextContent("Tối ưu truy vấn");
  expect(tab("s-run").querySelector(".session-tab-close")).toBeNull();
  const file = screen.getByRole("tab", { name: "Tệp src/queries/orders.sql" });
  expect(file.querySelector(".session-tab-title")).toHaveTextContent("orders.sql");
  expect(file.querySelector(".session-tab-close")).toBeNull();
  expect(tabsCss).not.toMatch(/40px/);
});

// S-SH-4: tabs shrink evenly toward 88 px before the strip scrolls; the strip has a 6 px inset at each end (and starts 12 px after
// back and forward) and no edge fade; 4 px between a pill's parts; the x's hover fill is --muted
test("tabs_shrink_toward_88px_and_the_strip_has_an_inset_and_no_fade", async () => {
  await strip();
  await open("s-run", "s-a1");
  expect(css(".session-tabs > .tooltip-trigger")).toMatch(/flex:\s*0 1 auto/);
  expect(css(".session-tabs > .tooltip-trigger")).toMatch(/min-width:\s*88px/);
  expect(css(".session-tabs > .tooltip-trigger")).toMatch(/max-width:\s*220px/);
  expect(css(".session-tabs")).toMatch(/padding:\s*0 6px/);
  expect(css(".session-tabs")).toMatch(/gap:\s*6px/);
  expect(css(".tab-strip")).toMatch(/margin-left:\s*6px/);
  expect(tabsCss).not.toMatch(/mask-image/);
  expect(screen.getByRole("tablist")).not.toHaveAttribute("data-more-after");
  expect(css(".session-tab")).toMatch(/gap:\s*4px/);
  expect(css(".session-tab-close:hover")).toMatch(/background:\s*var\(--muted\)/);
});

// S-SH-4: file and diff tabs take 12 px icons, muted unless selected; a diff's status letter is 10 px semibold
test("file_and_diff_tabs_take_12px_icons_and_a_10px_status_letter", async () => {
  await strip();
  await open("s-run");
  await openViewer({ kind: "file", sessionId: "s-run", path: "src/queries/orders.sql" });
  await openViewer({ kind: "diff", sessionId: "s-run", group: "staged", path: "src/queries/orders.sql" });
  for (const name of ["Tệp src/queries/orders.sql", "Diff của src/queries/orders.sql"]) {
    expect(screen.getByRole("tab", { name }).querySelector(":scope > .i")).toHaveAttribute("width", "12");
  }
  expect(css(".file-tab:not(.selected) > .i")).toMatch(/color:\s*var\(--muted-foreground\)/);
  expect(css(".session-tab .tab-letter")).toMatch(/font-size:\s*10px/);
  expect(css(".session-tab .tab-letter")).toMatch(/width:\s*10px/);
});

// S-SH-7: the dragged tab is lifted on the floating surface (the reference's drag preview), not on the selected fill
test("a_dragged_tab_floats_on_the_popover_surface", () => {
  const lifted = css(".session-tabs[data-reordering] > [data-tab-dragged] > .session-tab");
  expect(lifted).toMatch(/background:\s*var\(--popover\)/);
  expect(lifted).toMatch(/border-color:\s*var\(--menu-border\)/);
  expect(lifted).toMatch(/box-shadow:\s*var\(--shadow-floating\)/);
});
