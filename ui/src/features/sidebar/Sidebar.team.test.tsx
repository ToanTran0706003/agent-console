// M10-T19 (red tests, written before the code): the sidebar side of S-TEAM-14. The lead of every case is the seed's `s-run`
// (project a, working); its workers are clones of it (`w1`, `w2`…, `team.lead_id = "s-run"`), w1 the newest, so the sidebar's
// own order inside a team is w1, w2, w3…. `teamCounts`, `.wteam`, the `team.*` keys and the fold row are what T19 builds.
import { act, screen, within } from "@testing-library/react";
import { useEffect } from "react";
import { afterEach, beforeEach, expect, test } from "vitest";
import type { Session } from "../../bindings/Session";
import type { SessionState } from "../../bindings/SessionState";
import { en, setLanguage, vi as viLocale } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { wireStores } from "../../state/wire";
import { mkSession, mkSpawn, mkView } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import cardsCss from "./cards.css?raw";
import sidebarCss from "./sidebar.css?raw";
import { Sidebar } from "./Sidebar";
import { teamCounts } from "./status";

beforeEach(() => setLanguage("vi"));
// "Hiện thêm n phiên" keeps the projects it opened here
afterEach(() => localStorage.removeItem("ac.sidebar.expandedProjects"));

const minute = (m: number) => `2026-11-16T10:${String(m).padStart(2, "0")}:00Z`;
type Crew = SessionState | { state: SessionState; unread?: boolean; pinned?: boolean; title?: string };

/** Worker `n` of `lead`: a clone of it (same project, host and agent), titled "Việc n", started in order and updated in reverse. */
function workerOf(lead: Session, n: number, crew: Crew): Session {
  const spec = typeof crew === "string" ? { state: crew } : crew;
  return {
    ...lead,
    id: `w${n}`,
    title: spec.title ?? `Việc ${n}`,
    state: spec.state,
    unread: spec.unread ?? false,
    pinned: spec.pinned ?? false,
    team: { role: "worker", lead_id: lead.id },
    worktree: { ...lead.worktree!, id: `wt-w${n}`, branch: `team/${lead.id}/${n}-viec-${n}` },
    created_at: minute(n),
    updated_at: minute(50 - n),
  };
}
/** A session of `like`'s project that belongs to no team. */
const plainOf = (like: Session, id: string, partial: Partial<Session> = {}): Session =>
  ({ ...like, id, title: id, team: null, state: "sleeping", unread: false, pinned: false, updated_at: minute(2), ...partial });

/** The seed with only `s-run` (as a lead), its workers and whatever `extra` adds; the other seed sessions would only be noise. */
function teamApi(crew: Crew[], extra: (lead: Session) => Session[] = () => []) {
  const api = new FakeApi();
  const lead: Session = { ...api.sessions.find(s => s.id === "s-run")!, team: { role: "lead" }, updated_at: minute(30) };
  // the clones get a worktree of their own, as the core makes them: sessions that share one are one card (M27-T06b)
  const own = (s: Session): Session => ({ ...s, worktree: s.worktree && { ...s.worktree, id: `wt-${s.id}` } });
  api.sessions.splice(0, api.sessions.length, lead, ...crew.map((c, i) => workerOf(lead, i + 1, c)), ...extra(lead).map(own));
  return { api, lead };
}

/** The sidebar alone with the stores wired like `App` wires them (`session-changed`, `team-changed`), every project open. */
async function renderSidebar(api: FakeApi) {
  function Wired() {
    useEffect(() => wireStores(api), []);
    return <Sidebar />;
  }
  const view = renderWithApi(<Wired />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
    useUi.setState({ openProjects: new Set(api.seed.projects.map(p => p.id)) });
  });
  return view;
}

const card = (id: string) => document.querySelector<HTMLButtonElement>(`button[data-session-id="${id}"]`);
/** The counts line of a lead card: `n worker · m cần bạn`. */
const countsOf = (id: string) => card(id)?.querySelector(".w2 .wteam")?.textContent ?? null;
const ids = (selector: string) => [...document.querySelectorAll<HTMLElement>(selector)].map(el => el.dataset.sessionId!);
const workerIds = () => ids('button[data-session-id^="w"]');
const allIds = () => ids("button[data-session-id]");
/**
 * The fold row (`+k worker`, or "Ẩn bớt worker" once opened) in the session list. `query` so a miss reads as one line, not as a
 * dump of the page.
 */
function fold(name: string | RegExp = /^\+\d+ worker/) {
  const list = [...document.querySelectorAll<HTMLElement>(".ngrp")].at(-1)!; // the Hosts section is a `.ngrp` too, above the session list
  const row = within(list).queryByRole("button", { name });
  expect(row, `a fold button named ${name}`).not.toBeNull();
  return row!;
}
const noFold = () => expect(screen.queryByRole("button", { name: /^\+\d+ worker/ })).toBeNull();
const depth = (el: HTMLElement) => el.style.getPropertyValue("--thread-depth");

/** The declarations of every rule that styles `.cls` itself (last compound of a selector, no pseudo-class), whatever its ancestors. */
function declarations(css: string, cls: string): string {
  const out: string[] = [];
  for (const [, selectors, body] of css.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const own = selectors!.split(",").some(selector => {
      const last = selector.trim().split(/[\s>+~]+/).at(-1)!;
      return !last.includes(":") && new RegExp(`\\.${cls}(?![\\w-])`).test(last);
    });
    if (own) out.push(body!);
  }
  return out.join(";");
}
const ELLIPSIS = [/min-width:\s*0\b/, /overflow-x:\s*clip/, /text-overflow:\s*ellipsis/, /white-space:\s*nowrap/];

// The one helper the sidebar, the Split view panes and the create dialog share: `{ n, m }` is what `team.counts` takes.
// Lead's ruling (replaces G24): `sessions` is EVERY session. n = the lead's workers whose state is not "done", whatever is
// pinned, filtered or shown; m = those of them that need you, plus the lead's own pending requests. The lead's own state counts for nothing.
test("teamCounts counts the lead's workers that are not done and the ones that need you, plus its own pending requests", () => {
  const worker = (id: string, lead: string, state: SessionState, partial: Partial<Session> = {}) =>
    mkSession({ id, state, team: { role: "worker", lead_id: lead }, ...partial });
  const sessions = [
    mkSession({ id: "L", state: "needs_permission", team: { role: "lead" } }),
    worker("a", "L", "working"),
    worker("b", "L", "needs_permission", { pinned: true }), // pinned: still counted
    worker("c", "L", "waiting_input", { unread: true }),
    worker("d", "L", "error"),
    worker("e", "L", "sleeping"),
    worker("f", "L", "done", { unread: true }), // done: neither n nor m
    worker("x", "M", "needs_permission"), // another lead's worker
    mkSession({ id: "plain", state: "needs_permission" }),
  ];
  expect(teamCounts(sessions, "L")).toEqual({ n: 5, m: 3 });
  const requests = [mkSpawn({ request_id: "r1", lead_id: "L" }), mkSpawn({ request_id: "r2", lead_id: "M" })];
  expect(teamCounts(sessions, "L", requests)).toEqual({ n: 5, m: 4 });
  expect(teamCounts([], "L")).toEqual({ n: 0, m: 0 });
});

// S-TEAM-14
test("lead_card_counts", async () => {
  const { api } = teamApi(["working", "needs_permission", { state: "waiting_input", unread: true }, "done"]);
  await renderSidebar(api);
  // the done worker is hidden, so n = 3; m = the workers that need you (a permission, an unread turn)
  expect(countsOf("s-run")).toBe("3 worker · 2 cần bạn");
  expect(card("s-run")).toHaveAccessibleName(/3 worker · 2 cần bạn$/);
  expect(["w1", "w2", "w3"].map(card)).not.toContain(null);
  expect(card("w4")).toBeNull();
});

// S-TEAM-14
test("lead_card_counts: a done worker is drawn when show_done is on, and still not counted", async () => {
  const { api } = teamApi(["working", "needs_permission", "done"]);
  api.seed.settings.sidebar.show_done = true;
  await renderSidebar(api);
  expect(card("w3")).not.toBeNull(); // drawn…
  expect(countsOf("s-run")).toBe("2 worker · 1 cần bạn"); // …and counted in neither n nor m
});

// S-TEAM-14
test("worker_rows_collapse_over_three", async () => {
  const { api } = teamApi(["working", "working", "working", "working", "working"]);
  const { user } = await renderSidebar(api);
  expect(workerIds()).toEqual(["w1", "w2", "w3"]);
  expect(fold("+2 worker")).toHaveAttribute("aria-expanded", "false");
  await user.click(fold("+2 worker"));
  expect(workerIds()).toEqual(["w1", "w2", "w3", "w4", "w5"]);
  expect(fold("Thu gọn worker")).toHaveAttribute("aria-expanded", "true");
  // the opened label is its own: "Thu gọn" is the sidebar's collapse button (`sidebar.collapse`), so each name is one button
  expect(screen.getAllByRole("button", { name: "Thu gọn worker" })).toHaveLength(1);
  expect(screen.getAllByRole("button", { name: "Thu gọn" })).toHaveLength(1);
  await user.click(fold("Thu gọn worker"));
  expect(workerIds()).toEqual(["w1", "w2", "w3"]);
  expect(fold("+2 worker")).toHaveAttribute("aria-expanded", "false");
});

// S-TEAM-14
test("worker_rows_collapse_over_three: a worker that needs you is never folded", async () => {
  // by name the needs-you worker is the fifth: three and that one are drawn, the fourth is folded
  const { api } = teamApi(["working", "working", "working", "working", "needs_permission"]);
  api.seed.settings.sidebar.sort_by = "name";
  await renderSidebar(api);
  expect(workerIds()).toEqual(["w1", "w2", "w3", "w5"]);
  expect(fold("+1 worker")).toHaveAttribute("aria-expanded", "false");
});

// S-TEAM-14
test("worker_rows_collapse_over_three: a closed project draws no worker, keeps its needs-you count and reopens folded", async () => {
  const { api } = teamApi(["working", "working", "working", "working", "needs_permission"]);
  const { user } = await renderSidebar(api);
  expect(workerIds()).toHaveLength(3);
  const project = screen.getByRole("button", { name: /^Project A ·/ });
  expect(project).toHaveAccessibleName(/ · 1 cần bạn$/);
  await user.click(project);
  expect(allIds()).toEqual([]);
  noFold();
  expect(project).toHaveAccessibleName(/ · 1 cần bạn$/); // the worker that needs you still counts
  await user.click(project);
  expect(workerIds()).toHaveLength(3);
  expect(fold("+2 worker")).toBeInTheDocument();
});

// S-TEAM-14
test("worker_rows_collapse_over_three: while the project's list is capped every quiet worker is folded", async () => {
  // 12 rows besides the workers: the project draws its first 10 behind "Hiện thêm n phiên"
  const { api } = teamApi(["working", "working", "working"], lead =>
    Array.from({ length: 11 }, (_, i) => plainOf(lead, `p${i}`, { title: `Phiên ${String(i).padStart(2, "0")}`, state: "waiting_input", updated_at: minute(20 - i) })));
  const { user } = await renderSidebar(api);
  const more = screen.getByRole("button", { name: /^Hiện thêm \d+ phiên$/ });
  expect(more).toHaveAttribute("aria-expanded", "false");
  expect(workerIds()).toEqual([]);
  expect(fold("+3 worker")).toHaveAttribute("aria-expanded", "false");
  await user.click(more);
  // the list is whole again, and three workers need no fold
  expect(workerIds()).toEqual(["w1", "w2", "w3"]);
  noFold();
});

// S-TEAM-14
test("worker_rows_collapse_over_three: a capped list still draws the worker that needs you", async () => {
  const { api } = teamApi(["working", "working", "needs_permission"], lead =>
    Array.from({ length: 11 }, (_, i) => plainOf(lead, `p${i}`, { title: `Phiên ${String(i).padStart(2, "0")}`, state: "waiting_input", updated_at: minute(20 - i) })));
  await renderSidebar(api);
  expect(screen.getByRole("button", { name: /^Hiện thêm \d+ phiên$/ })).toBeInTheDocument();
  expect(workerIds()).toEqual(["w3"]);
  expect(fold("+2 worker")).toBeInTheDocument();
});

// S-TEAM-14, S-TEAM-13
test("lead_card_hides_zero_counts", async () => {
  const { api } = teamApi(["working", "working"], lead => [
    { ...lead, id: "lead-bare", title: "Nhóm chưa chia việc", updated_at: minute(20) }, // a lead with no worker yet
    plainOf(lead, "plain", { title: "Phiên thường", state: "waiting_input" }),
  ]);
  await renderSidebar(api);
  expect(countsOf("s-run")).toBe("2 worker"); // two workers that need nobody: no "· 0 cần bạn"
  expect(card("s-run")).toHaveAccessibleName(/ · 2 worker$/);
  // a lead without workers and an ordinary session have no line and keep their old names (U7: no team, no change)
  for (const [id, name] of [["lead-bare", "Nhóm chưa chia việc · Đang chạy"], ["plain", "Phiên thường · Chờ bạn"]] as const) {
    expect(card(id)!.querySelector(".wteam"), id).toBeNull();
    expect(card(id), id).toHaveAccessibleName(name);
  }
});

// S-TEAM-14
test("lead_card_counts_follow_events_and_aria", async () => {
  const { api, lead } = teamApi(["working", "needs_permission", { state: "waiting_input", unread: true }, "done"]);
  await renderSidebar(api);
  expect(countsOf("s-run")).toBe("3 worker · 2 cần bạn");
  // a worker asks for a permission
  act(() => api.emit("session-changed", { ...api.sessions.find(s => s.id === "w1")!, state: "needs_permission" }));
  expect(countsOf("s-run")).toBe("3 worker · 3 cần bạn");
  expect(card("s-run")).toHaveAccessibleName(/3 worker · 3 cần bạn$/);
  // the lead asks to create a worker: it waits for the user too (G24)
  act(() => api.emit("team-changed", mkView({ lead_id: "s-run", spawn_requests: [mkSpawn({ request_id: "sr-1", lead_id: "s-run" })] })));
  expect(countsOf("s-run")).toBe("3 worker · 4 cần bạn");
  expect(card("s-run")).toHaveAccessibleName(/3 worker · 4 cần bạn$/);
  // another lead's request is not this lead's
  act(() => api.emit("team-changed", mkView({ lead_id: "s-other", spawn_requests: [mkSpawn({ request_id: "sr-2", lead_id: "s-other" })] })));
  expect(countsOf("s-run")).toBe("3 worker · 4 cần bạn");
  // answered: the workers alone again
  act(() => api.emit("team-changed", mkView({ lead_id: "s-run" })));
  expect(countsOf("s-run")).toBe("3 worker · 3 cần bạn");
  // the lead's own permission is not one of its workers waiting (G24)
  act(() => api.emit("session-changed", { ...lead, state: "needs_permission" }));
  expect(countsOf("s-run")).toBe("3 worker · 3 cần bạn");
});

// S-TEAM-14
test("lead_card_counts_in_compact_layout", async () => {
  const { api } = teamApi(["working", "needs_permission", { state: "waiting_input", unread: true }, "working", "working"]);
  api.seed.settings.sidebar.layout = "compact";
  const { user } = await renderSidebar(api);
  const lead = card("s-run")!;
  // a compact card is one line high: no second line to draw the counts on…
  expect(lead.querySelector(".w2, .wteam")).toBeNull();
  // …so they are in its name and in its tooltip
  expect(lead).toHaveAccessibleName(/5 worker · 2 cần bạn$/);
  await user.hover(lead);
  expect(await screen.findByRole("tooltip", {}, { timeout: 4000 })).toHaveTextContent("5 worker · 2 cần bạn"); // it opens after 500 ms
  // the worker rows and the fold still render
  expect(workerIds()).toHaveLength(3);
  expect(fold("+2 worker")).toBeInTheDocument();
});

// S-TEAM-14
test.each(["project", "none"] as const)("worker_rows_sit_indented_under_their_lead (grouped by %s)", async group => {
  const { api } = teamApi(["working", "working"], lead => {
    const closed: Session = { ...lead, id: "l-done", title: "Nhóm đã xong", state: "done", updated_at: minute(5) };
    return [
      closed,
      workerOf(closed, 7, "working"), // its lead is done, so hidden
      { ...workerOf(lead, 8, "working"), project_id: "b" }, // its lead is in another project
      plainOf(lead, "p1", { title: "Phiên thường" }),
    ];
  });
  api.seed.settings.sidebar.group_by = group;
  await renderSidebar(api);
  const order = allIds();
  const at = order.indexOf("s-run");
  // the workers come right under their lead, one level in, although their `parent_id` is null
  expect(order.slice(at + 1, at + 3).sort()).toEqual(["w1", "w2"]);
  for (const id of ["w1", "w2"]) {
    expect(card(id), id).toHaveClass("child");
    expect(depth(card(id)!), id).toBe("1");
  }
  // a worker whose lead is not in the list, or is in another project, is a top-level card, never dropped
  for (const id of ["s-run", "w7", "w8", "p1"]) {
    expect(card(id), id).not.toBeNull();
    expect(card(id), id).not.toHaveClass("child");
    expect(depth(card(id)!), id).toBe("0");
  }
});

// S-TEAM-14
test("fold_row_is_a_named_button_in_the_tab_order", async () => {
  const { api } = teamApi(["working", "working", "working", "working", "working"], lead => [plainOf(lead, "p1", { title: "Phiên thường" })]);
  const { user } = await renderSidebar(api);
  const row = fold("+2 worker");
  expect(row).toHaveAttribute("aria-expanded", "false");
  expect(row).not.toHaveAttribute("data-session-id"); // not a session: the arrows of the list skip it
  const third = card(workerIds()[2]!)!;
  act(() => third.focus());
  await user.tab();
  expect(row).toHaveFocus(); // right after the third worker card
  await user.tab();
  expect(card("p1")).toHaveFocus();
  await user.tab({ shift: true });
  expect(row).toHaveFocus();
  // Enter and Space toggle it, and the focus stays on it while the list grows and shrinks
  await user.keyboard("{Enter}");
  expect(workerIds()).toHaveLength(5);
  expect(row).toHaveFocus();
  expect(row).toHaveAccessibleName("Thu gọn worker");
  expect(row).toHaveAttribute("aria-expanded", "true");
  await user.keyboard(" ");
  expect(workerIds()).toHaveLength(3);
  expect(row).toHaveFocus();
  expect(row).toHaveAccessibleName("+2 worker");
  // the arrows of the session list go from card to card and never stop on the fold row
  act(() => third.focus());
  await user.keyboard("{ArrowDown}");
  expect(card("p1")).toHaveFocus();
  await user.keyboard("{ArrowUp}");
  expect(third).toHaveFocus();
});

/** What the lead's list draws, in order: a session's id, or "fold" for the fold row. */
const rowsOf = () => [...card("s-run")!.closest(".nss")!.children].map(el =>
  el.querySelector<HTMLElement>("[data-session-id]")?.dataset.sessionId ?? (el.matches("button.team-fold") ? "fold" : "?"));

// S-TEAM-14
test("child_of_a_folded_worker_folds_with_it", async () => {
  // a session nested under the fourth worker (`parent_id`) goes with it, never drawn without its worker; the fold row closes the whole group
  const { api } = teamApi(["working", "working", "working", "working"], lead => [
    plainOf(lead, "kid", { title: "Nhánh của việc 4", parent_id: "w4" }),
    plainOf(lead, "after", { title: "Phiên sau" }),
  ]);
  const { user } = await renderSidebar(api);
  expect(rowsOf()).toEqual(["s-run", "w1", "w2", "w3", "fold", "after"]);
  expect(card("kid")).toBeNull();
  await user.click(fold("+1 worker"));
  // opened: the child right under its worker, one level deeper, and the fold row after it
  expect(rowsOf()).toEqual(["s-run", "w1", "w2", "w3", "w4", "kid", "fold", "after"]);
  expect(card("kid")).toHaveClass("child");
  expect(depth(card("kid")!)).toBe("2");
  await user.click(fold("Thu gọn worker"));
  expect(rowsOf()).toEqual(["s-run", "w1", "w2", "w3", "fold", "after"]);
});

// S-TEAM-14
test("child_of_a_folded_worker_folds_with_it: a session under a worker that needs you keeps that worker drawn", async () => {
  // nothing that needs you is folded away: the fourth worker would fold, but its child waits for the user, so both stay
  const { api } = teamApi(["working", "working", "working", "working", "working"], lead => [
    plainOf(lead, "kid", { title: "Nhánh của việc 4", parent_id: "w4", state: "waiting_input", unread: true }),
  ]);
  await renderSidebar(api);
  expect(rowsOf()).toEqual(["s-run", "w1", "w2", "w3", "w4", "kid", "fold"]); // only the fifth is folded, and the fold row ends the group
  expect(fold("+1 worker")).toHaveAttribute("aria-expanded", "false");
});

// S-TEAM-14
test("fold_is_off_while_filtering_and_pinned_workers_leave_the_group", async () => {
  // A pinned worker is drawn in Pinned, not under its lead, but it is still the lead's worker: the counts take every worker
  // that is not done, whatever is pinned, filtered or shown (lead's ruling, replaces G24). The fold row counts the rows under the lead.
  const crew = Array.from({ length: 5 }, (_, i) => ({ state: (i === 4 ? "needs_permission" : "working") as SessionState, pinned: i === 4, title: `Việc ${i + 1} truy vấn` }));
  const { api } = teamApi(crew);
  const { user } = await renderSidebar(api);
  expect(screen.getByRole("region", { name: "Đã ghim" })).toContainElement(card("w5"));
  expect(card("w5")).not.toHaveClass("child");
  expect(countsOf("s-run")).toBe("5 worker · 1 cần bạn"); // the pinned worker needs you and counts
  expect(fold("+1 worker")).toBeInTheDocument(); // control: of the four under the lead the fourth is folded
  // while filtering, every matching row is drawn: no fold row, and the workers still sit under the lead that matches too
  const filter = screen.getByRole("searchbox", { name: "Lọc phiên…" });
  await user.type(filter, "truy van");
  noFold();
  expect(workerIds().sort()).toEqual(["w1", "w2", "w3", "w4", "w5"]);
  expect(card("w4")).toHaveClass("child");
  expect(countsOf("s-run")).toBe("5 worker · 1 cần bạn");
  // a filter that matches the lead only: its workers are not listed and are still counted
  await user.clear(filter);
  await user.type(filter, "toi uu");
  expect(workerIds()).toEqual([]);
  expect(countsOf("s-run")).toBe("5 worker · 1 cần bạn");
  // a filter that matches the workers only: the lead is not listed, so they are top-level cards, none dropped
  await user.clear(filter);
  await user.type(filter, "viec");
  noFold();
  expect(card("s-run")).toBeNull();
  expect(workerIds().sort()).toEqual(["w1", "w2", "w3", "w4", "w5"]);
  for (const id of workerIds()) expect(card(id), id).not.toHaveClass("child");
});

// S-TEAM-14
test("project_row_and_split_badge_still_count_workers", async () => {
  const { api } = teamApi(["working", "needs_permission", { state: "waiting_input", unread: true }, "done"]);
  const { user } = await renderSidebar(api);
  // control: the grouping code is there and counts what it draws
  expect(countsOf("s-run")).toBe("3 worker · 2 cần bạn");
  // workers are sessions: the project row and the Split view badge count the two that need you (the lead itself works)
  expect(screen.getByTestId("splitview-badge").textContent).toBe("2");
  const project = screen.getByRole("button", { name: /^Project A ·/ });
  expect(project).toHaveAccessibleName(/ · 2 cần bạn$/);
  await user.click(project); // collapsed: nothing is drawn, nothing is forgotten
  expect(card("s-run")).toBeNull();
  expect(project).toHaveAccessibleName(/ · 2 cần bạn$/);
  expect(screen.getByTestId("splitview-badge").textContent).toBe("2");
});

// S-TEAM-14
test.each([
  ["en", ["working", "needs_permission", "needs_permission"], "3 workers · 2 awaiting you", null, null],
  ["en", ["needs_permission"], "1 worker · 1 awaiting you", null, null],
  ["en", ["working", "working"], "2 workers", null, null],
  ["en", ["working"], "1 worker", null, null],
  ["en", ["working", "working", "working", "working", "working"], "5 workers", "+2 workers", "Show fewer workers"],
  ["en", ["working", "working", "working", "working"], "4 workers", "+1 worker", "Show fewer workers"],
  ["vi", ["needs_permission"], "1 worker · 1 cần bạn", null, null],
  ["vi", ["working"], "1 worker", null, null],
  ["vi", ["working", "working", "working", "working"], "4 worker", "+1 worker", "Thu gọn worker"],
] as [language: "vi" | "en", crew: Crew[], counts: string, folded: string | null, opened: string | null][])("english_and_plurals: %s %j", async (language, crew, counts, folded, opened) => {
  setLanguage(language);
  const { api } = teamApi(crew);
  const { user } = await renderSidebar(api);
  expect(countsOf("s-run")).toBe(counts);
  if (folded === null) noFold();
  else {
    await user.click(fold(folded));
    expect(fold(opened!)).toHaveAttribute("aria-expanded", "true"); // `team.foldLess`: no plural, so one text in each language
  }
});

// S-TEAM-14
test("english_and_plurals: the copy lives under the agreed keys", () => {
  // en has a `.one` form (the plural variable is `n`), vi never pluralises
  for (const key of ["team.counts", "team.countsQuiet", "team.foldMore", "create.otherTeam"]) {
    expect(key in viLocale, `vi has ${key}`).toBe(true);
    expect(key in en, `en has ${key}`).toBe(true);
    expect(`${key}.one` in en, `en has ${key}.one`).toBe(true);
    expect(`${key}.one` in viLocale, `vi has no ${key}.one`).toBe(false);
  }
  // the opened fold row has a label of its own (`sidebar.a2b.showLess` is "Thu gọn", the sidebar's collapse button), with no plural
  expect(viLocale["team.foldLess"]).toBe("Thu gọn worker");
  expect(en["team.foldLess"]).toBe("Show fewer workers");
  expect("team.foldLess.one" in en || "team.foldLess.one" in viLocale).toBe(false);
});

// S-TEAM-14
test("lead_counts_fit_the_272px_sidebar", async () => {
  // twelve workers that all wait for the user: the longest line the card is asked to draw
  const { api } = teamApi(Array.from({ length: 12 }, () => "needs_permission" as const));
  await renderSidebar(api);
  const lead = card("s-run")!;
  expect(countsOf("s-run")).toBe("12 worker · 12 cần bạn");
  // it is a two-line card, not the `branch-only` kind whose second line stays hidden until hover (the seed's branch repeats its title)
  expect(lead).toHaveClass("has-meta");
  expect(lead).not.toHaveClass("branch-only");
  // jsdom has no layout: the sheet says the line ellipsizes instead of wrapping, and that the branch is what gives way
  const sheets = `${cardsCss}\n${sidebarCss}`;
  const line = declarations(sheets, "wteam");
  for (const declaration of ELLIPSIS) expect(line).toMatch(declaration);
  expect(line).not.toMatch(/(?:^|[;\s])overflow:\s*hidden/);
  const colour = line.match(/(?:^|[;\s])color:\s*([^;]+)/)?.[1]?.trim();
  expect(colour === undefined || colour === "var(--muted-foreground)").toBe(true);
  expect(declarations(sheets, "w2")).toMatch(/color:\s*var\(--muted-foreground\)/);
  expect(declarations(sheets, "wbr")).toMatch(/flex:\s*1(?:\s|;|$)/);
});

// S-TEAM-14
test("lead_counts_fit_the_272px_sidebar: the fold row sits where the worker cards do", async () => {
  const { api } = teamApi(["working", "working", "working", "working"]);
  await renderSidebar(api);
  const row = fold("+1 worker");
  expect(row).toHaveClass("btn", "btn-ghost", "btn-xs");
  expect(row.closest(".nss")).not.toBeNull();
  // worker cards are indented one thread level (12 px): the row, or a wrapper of its own under `.nss`, takes the same inset
  const own: Element[] = [];
  for (let el: Element | null = row; el && !el.classList.contains("nss"); el = el.parentElement) own.push(el);
  const names = new Set(own.flatMap(el => [...el.classList]).filter(name => !["btn", "btn-ghost", "btn-xs", "tooltip-trigger"].includes(name)));
  const rules = [...names].map(name => declarations(`${cardsCss}\n${sidebarCss}`, name)).concat(own.map(el => el.getAttribute("style") ?? "")).join(";");
  expect(rules).toMatch(/(?:margin-left|margin-inline-start|padding-left)\s*:[^;]*(?:12px|--thread-depth|--space-3)/);
});
