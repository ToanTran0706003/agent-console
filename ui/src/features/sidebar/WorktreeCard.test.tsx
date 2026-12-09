import { act, fireEvent, screen, within } from "@testing-library/react";
import { useEffect } from "react";
import { beforeEach, expect, test } from "vitest";
import { useSessionKeys } from "../../app/sessionKeys";
import type { Session } from "../../bindings/Session";
import { setLanguage, t } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useProjects } from "../../state/projects";
import { subscribeSessions, useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useTabs } from "../../state/tabs";
import { useUi } from "../../state/ui";
import { mkSession, mkWorktree } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { Sidebar } from "./Sidebar";

beforeEach(() => setLanguage("en"));

const wt1 = mkWorktree({ id: "wt1", branch: "me/sua-loi-don-hang" });
const at = (time: string) => `2026-12-09T${time}:00Z`;

/** Claude made the worktree at 09:00, Codex joined it at 09:30 (the "+" menu, M27-T06a); "solo" has a worktree of its own. */
function pairApi(edit: (sessions: Record<string, Session>) => void = () => {}) {
  const api = new FakeApi();
  const sessions = {
    c1: mkSession({ id: "c1", title: "Sửa lỗi đơn hàng", agent: "claude", worktree: wt1, state: "waiting_input", created_at: at("09:00"), updated_at: at("10:00") }),
    x1: mkSession({ id: "x1", title: "Rà soát đơn hàng", agent: "codex", worktree: wt1, state: "working", created_at: at("09:30"), updated_at: at("10:30") }),
    solo: mkSession({ id: "solo", title: "Báo cáo doanh thu", worktree: mkWorktree({ id: "wt2", branch: "me/bao-cao" }), created_at: at("08:00"), updated_at: at("08:00") }),
  };
  edit(sessions);
  api.seed.sessions = Object.values(sessions);
  return api;
}

async function setup(api = pairApi()) {
  function TestSidebar() {
    useEffect(() => subscribeSessions(api), []);
    useSessionKeys(true, false);
    return <Sidebar />;
  }
  const r = renderWithApi(<TestSidebar />, api);
  await act(async () => {
    useSettings.getState().set(await api.settingsGet());
    await Promise.all([useProjects.getState().load(api), useSessions.getState().load(api), useTabs.getState().load(api)]);
    useUi.setState({ openProjects: new Set(["a"]) });
  });
  return r;
}

const cardIds = (root: ParentNode = document) => [...root.querySelectorAll<HTMLElement>("button[data-session-id]")].map(c => c.dataset.sessionId);
const card = (id: string) => document.querySelector<HTMLButtonElement>(`button[data-session-id="${id}"]`)!;
const pill = () => screen.getByRole("button", { name: /^(Expand|Collapse) / });
/** The agent rows a user can see: drawn, and not in a folded (inert) list. */
const rows = () => [...document.querySelectorAll<HTMLButtonElement>("button[data-agent-id]")].filter(row => !row.closest("[inert]"));
const groupBy = (group_by: "project" | "status" | "none") => act(() => {
  const settings = useSettings.getState().settings!;
  useSettings.getState().set({ ...settings, sidebar: { ...settings.sidebar, group_by } });
});

// S-SB-5, S-SB-6 (M27-T06b): one card per worktree in every grouping; under Status, where its first session is
test("two_sessions_of_one_worktree_are_one_card", async () => {
  await setup(pairApi(s => { s.x1!.work_status = "todo"; }));
  expect(cardIds()).toEqual(["c1", "solo"]);
  expect(pill()).toBeVisible();

  groupBy("status");
  expect(cardIds()).toEqual(["c1", "solo"]);
  expect(screen.getAllByRole("button", { name: /^Expand / })).toHaveLength(1);
  expect(screen.queryByText(t("workStatus.todo"))).not.toBeInTheDocument();

  groupBy("none");
  expect(cardIds()).toEqual(["c1", "solo"]);
  expect(screen.getAllByRole("button", { name: /^Expand / })).toHaveLength(1);
});

// S-SB-6
test("a_worktree_with_one_session_keeps_its_session_card", async () => {
  await setup();
  expect(card("solo").closest(".wtc")).toBeNull();
  expect(card("c1").closest(".wtc")).not.toBeNull();
  expect(screen.getAllByRole("button", { name: /^Expand / })).toHaveLength(1);
});

// S-SB-6: the reference's classic pill: one group per state, each its mark and its agents' icons, then a chevron
test("the_card_shows_an_agents_pill_collapsed_with_one_dot_each", async () => {
  await setup();
  const summary = pill();
  expect(summary).toHaveAccessibleName("Expand 2 agents: Claude Code · Waiting for you; Codex · Working");
  expect(summary).toHaveAttribute("aria-expanded", "false");
  expect(summary.closest("button[data-session-id]")).toBeNull();
  const groups = [...summary.querySelectorAll<HTMLElement>(".wtc-group")].map(group =>
    [group.querySelector<SVGElement>(".state-glyph")!.dataset.visual, [...group.querySelectorAll<HTMLElement>("[data-agent]")].map(i => i.dataset.agent)]);
  expect(groups).toEqual([["work", ["codex"]], ["idle", ["claude"]]]);
  expect(rows()).toEqual([]);

  act(() => setLanguage("vi"));
  expect(screen.getByRole("button", { name: /^Mở rộng / })).toHaveAccessibleName("Mở rộng 2 agent: Claude Code · Chờ bạn; Codex · Đang chạy");
});

// S-SB-6: open and closed by click, Enter and Space, never opening the card; kept per worktree while the window lives
test("the_pill_shows_and_hides_the_agent_rows_oldest_first", async () => {
  const { user } = await setup();
  await user.click(pill());
  expect(pill()).toHaveAttribute("aria-expanded", "true");
  expect(pill()).toHaveAccessibleName("Collapse 2 agents");
  expect(pill()).toHaveTextContent("2 agents");
  expect(rows().map(row => row.dataset.agentId)).toEqual(["c1", "x1"]);
  expect(rows()[0]).toHaveTextContent(/Sửa lỗi đơn hàng - Waiting for you/);
  expect(useUi.getState().currentSessionId).toBeNull();

  act(() => useUi.setState({ openProjects: new Set() }));
  act(() => useUi.setState({ openProjects: new Set(["a"]) }));
  expect(pill()).toHaveAttribute("aria-expanded", "true");

  pill().focus();
  await user.keyboard("{Enter}");
  expect(pill()).toHaveAttribute("aria-expanded", "false");
  expect(rows()).toEqual([]);
  await user.keyboard(" ");
  expect(pill()).toHaveAttribute("aria-expanded", "true");
  expect(useUi.getState().currentSessionId).toBeNull();
});

/** Both agents have a tab in the worktree's workspace, and Codex's was the one shown last. */
async function twoTabs(api: FakeApi) {
  await api.tabsOpen({ session_id: "c1", kind: "session", target: null });
  const workspace = await api.tabsOpen({ session_id: "x1", kind: "session", target: null });
  await api.tabsActivate(workspace.tabs.find(tab => tab.session_id === "x1")!.id);
  return api;
}

// S-SB-6
test("the_card_opens_the_workspace_at_its_last_tab", async () => {
  const { user } = await setup(await twoTabs(pairApi()));
  const worktreeCard = pill().closest(".wtc")!.querySelector<HTMLButtonElement>("button[data-session-id]")!;
  await user.click(worktreeCard);
  expect(useUi.getState().currentSessionId).toBe("x1");
});

// S-SB-6
test("an_agent_row_opens_its_own_tab_only", async () => {
  const { user } = await setup(await twoTabs(pairApi()));
  await user.click(pill());
  await user.click(rows()[0]!);
  expect(useUi.getState().currentSessionId).toBe("c1");
  await user.click(rows()[1]!);
  expect(useUi.getState().currentSessionId).toBe("x1");
});

// S-SB-6, S-GL-7: the card's glyph and name say the state that ranks first
test("the_card_state_rolls_up_needs_you_first", async () => {
  await setup(pairApi(s => { s.c1!.state = "working"; s.x1!.state = "needs_permission"; }));
  const worktreeCard = card("c1");
  expect(worktreeCard.querySelector<SVGElement>(".state-glyph")!.dataset.visual).toBe("attention");
  expect(worktreeCard).toHaveAccessibleName(/^Sửa lỗi đơn hàng · Needs permission · 2 agents/);
});

// S-GL-4, S-SB-6: Ctrl 1–9 and the arrows stop once on a worktree card; its rows are reached with Tab
test("ctrl_digits_and_the_arrows_count_a_worktree_card_once", async () => {
  const { user } = await setup();
  fireEvent.keyDown(document.body, { key: "2", code: "Digit2", ctrlKey: true });
  expect(useUi.getState().currentSessionId).toBe("solo");
  fireEvent.keyDown(document.body, { key: "1", code: "Digit1", ctrlKey: true });
  expect(useUi.getState().currentSessionId).toBe("c1");
  // Ctrl Shift ↓ from an agent that is not the card's first goes on from its card
  act(() => useUi.getState().openSession("x1"));
  fireEvent.keyDown(document.body, { key: "ArrowDown", ctrlKey: true, shiftKey: true });
  expect(useUi.getState().currentSessionId).toBe("solo");

  card("c1").focus();
  fireEvent.keyDown(card("c1"), { key: "ArrowDown" });
  expect(card("solo")).toHaveFocus();
  fireEvent.keyDown(card("solo"), { key: "ArrowUp" });
  expect(card("c1")).toHaveFocus();
  await user.tab();
  expect(pill()).toHaveFocus();
});

// S-SB-7 (M27-T06b): the core keeps a worktree another session uses, so the dialog says so and offers no branch
test("deleting_an_agent_of_a_shared_worktree_says_the_worktree_stays", async () => {
  const { user } = await setup();
  await user.click(pill());
  fireEvent.contextMenu(rows()[0]!);
  await user.click(screen.getByRole("menuitem", { name: t("session.delete") }));
  const dialog = screen.getByRole("dialog");
  expect(dialog).toHaveAccessibleDescription("Delete the session “Sửa lỗi đơn hàng”? The worktree stays.");
  expect(within(dialog).queryByRole("checkbox")).not.toBeInTheDocument();
  await user.click(within(dialog).getByRole("button", { name: t("common.cancel") }));

  // bulk: the card selects its first session; the worktree stays for it, and there is no branch to delete
  fireEvent.click(card("c1"), { ctrlKey: true });
  await user.click(screen.getByRole("button", { name: t("sidebar.selection.delete") }));
  const bulk = screen.getByRole("dialog");
  expect(bulk).toHaveTextContent("The worktree stays");
  expect(within(bulk).queryByRole("checkbox")).not.toBeInTheDocument();
});

// S-SB-6: pinning stays per session
test("a_pinned_session_of_a_shared_worktree_shows_alone_under_pinned", async () => {
  await setup(pairApi(s => { s.c1!.pinned = true; }));
  const pinned = () => screen.getByRole("region", { name: t("settings.u.pinnedHeading") });
  expect(cardIds(pinned())).toEqual(["c1"]);
  expect(cardIds()).toEqual(["c1", "x1", "solo"]);
  expect(screen.queryByRole("button", { name: /^Expand / })).not.toBeInTheDocument();

  act(() => {
    const settings = useSettings.getState().settings!;
    useSettings.getState().set({ ...settings, appearance: { ...settings.appearance, show_pinned_in_groups: true } });
  });
  expect(cardIds(pinned())).toEqual(["c1"]);
  expect(within(pinned()).queryByRole("button", { name: /^Expand / })).not.toBeInTheDocument();
  expect(cardIds()).toEqual(["c1", "c1", "solo"]);
  expect(pill()).toBeVisible();
});
