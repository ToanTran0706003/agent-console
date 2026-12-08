import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { defaultSeed } from "../../ipc/seed";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { needsYouCount, subscribeSessions, useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useTabs } from "../../state/tabs";
import { useUi } from "../../state/ui";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { Sidebar } from "./Sidebar";

/** The sidebar alone, with the stores `App` would have loaded. */
async function renderSidebar(api = new FakeApi()) {
  const r = renderWithApi(<Sidebar />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
  });
  return r;
}
// cards render only under expanded projects, so most tests expand them first
const expandAll = () => act(() => useUi.setState({ openProjects: new Set(["a", "b", "c"]) }));
const cardIds = () => [...document.querySelectorAll<HTMLElement>("[data-session-id]")].map(c => c.dataset.sessionId);
const options = () => screen.getByRole("button", { name: /Tuỳ chọn danh sách|Workspace options/ });

const EXPANDED_PROJECTS_KEY = "ac.sidebar.expandedProjects";
afterEach(() => localStorage.removeItem(EXPANDED_PROJECTS_KEY));

function cappedProjectApi() {
  const api = new FakeApi();
  api.seed.settings.sidebar.sort_by = "name";
  api.seed.sessions = Array.from({ length: 12 }, (_, index) => {
    const n = String(index + 1).padStart(2, "0");
    return mkSession({ id: `cap-${n}`, title: `Phiên ${n}` });
  });
  return api;
}

// S-SB-6
test("a project's expanded session list is restored and collapsing saves the choice", async () => {
  localStorage.setItem(EXPANDED_PROJECTS_KEY, '["a"]');
  const { user } = await renderSidebar(cappedProjectApi());
  await expandAll();
  expect(cardIds()).toHaveLength(12);
  await user.click(screen.getByRole("button", { name: "Thu gọn", expanded: true }));
  expect(cardIds()).toHaveLength(10);
  expect(localStorage.getItem(EXPANDED_PROJECTS_KEY)).toBe("[]");
  await user.click(screen.getByRole("button", { name: "Hiện thêm 2 phiên" }));
  expect(localStorage.getItem(EXPANDED_PROJECTS_KEY)).toBe('["a"]');
});

// S-SB-6
test("a capped session needing permission appears after visible cards and leaves the hidden count", async () => {
  const { api } = await renderSidebar(cappedProjectApi());
  await expandAll();
  const visible = cardIds();
  expect(visible).toHaveLength(10);
  expect(visible).not.toContain("cap-12");
  expect(screen.getByRole("button", { name: "Hiện thêm 2 phiên" })).toBeInTheDocument();
  const off = subscribeSessions(api);
  try {
    act(() => api.emit("session-changed", { ...api.sessions[11]!, state: "needs_permission" }));
    expect(cardIds()).toEqual([...visible, "cap-12"]);
    expect(screen.getByRole("button", { name: "Hiện thêm 1 phiên" })).toHaveAttribute("aria-expanded", "false");
  } finally {
    off();
  }
});

// S-SB-6
test("pinned sessions come first in Pinned, followed by the original project lists", async () => {
  await renderSidebar();
  await expandAll();
  expect(cardIds()).toEqual(["s-a1", "s-a2", "s-run", "s-perm", "s-wait", "s-stalled", "s-start", "s-sleep", "s-exit"]);
});

// S-SB-4, S-SB-5
test("options menu: group by status shows status headers with counts and persists", async () => {
  const { api, user } = await renderSidebar();
  await user.click(options());
  await user.click(screen.getByRole("menuitemradio", { name: /Trạng thái|Status/ }));
  expect(api.calls.some(c => c.name === "settingsSet" && (c.args[0] as { sidebar: { group_by: string } }).sidebar.group_by === "status")).toBe(true);
  expect(await screen.findByText(/Đang chạy|In progress/)).toBeInTheDocument();
  // One of seven in-progress sessions is in Pinned; six remain in the status group.
  const header = (name: RegExp) => screen.getByText(name).closest(".wgh") as HTMLElement;
  expect(header(/Cần làm|Todo/)).toHaveTextContent("1");
  expect(header(/Đang chạy|In progress/)).toHaveTextContent("6");
  expect(header(/Đang review|In review/)).toHaveTextContent("1");
  expect(screen.queryByText(/^Xong$|^Done$/)).toBeNull();
  expect(api.seed.settings.sidebar.group_by).toBe("status");
});

// S-SB-1
test("Split view badge equals needsYouCount", async () => {
  await renderSidebar();
  expect(await screen.findByTestId("splitview-badge")).toHaveTextContent(String(needsYouCount(defaultSeed().sessions)));
});

// S-SB-2
test("host filter narrows cards and labels header", async () => {
  const api = new FakeApi();
  api.sessions.find(s => s.id === "s-run")!.host_id = "wsl:Ubuntu";
  await renderSidebar(api);
  await expandAll();
  expect(cardIds()).toContain("s-run");
  act(() => useUi.setState({ hostFilter: "local" }));
  expect(await screen.findByText(/trên DESKTOP-DEMO/)).toBeInTheDocument();
  expect(cardIds()).not.toContain("s-run");
  expect(cardIds()).toContain("s-a1");
});

test("clicking a card opens it", async () => {
  const { user } = await renderSidebar();
  await expandAll();
  const card = document.querySelector<HTMLElement>("[data-session-id]")!;
  await user.click(card);
  expect(useUi.getState().currentSessionId).toBe(card.dataset.sessionId);
});

test("card_counts_the_terminal_tabs_of_its_workspace", async () => {
  const api = new FakeApi();
  const owner = api.sessions.find(s => s.id === "s-a1")!;
  const peer = api.sessions.find(s => s.id === "s-a2")!;
  peer.worktree = owner.worktree;
  await api.tabsOpen({ session_id: owner.id, kind: "file", target: "README.md" });
  await api.tabsOpen({ session_id: owner.id, kind: "terminal", target: null });
  await api.tabsOpen({ session_id: owner.id, kind: "terminal", target: null });
  await api.tabsOpen({ session_id: "s-run", kind: "terminal", target: null });
  await renderSidebar(api);
  await expandAll();
  await act(async () => {
    setLanguage("en");
    await useTabs.getState().load(api);
  });

  const card = (id: string) => within(document.querySelector<HTMLElement>(`button[data-session-id="${id}"]`)!);
  expect(card(owner.id).getByText("· 2 terminals")).toBeVisible();
  expect(card(peer.id).getByText("· 2 terminals")).toBeVisible();
  expect(card("s-run").getByText("· 1 terminal")).toBeVisible();
  expect(card("s-perm").queryByText(/· \d+ terminals?/)).not.toBeInTheDocument();

  act(() => setLanguage("vi"));
  expect(card(peer.id).getByText("· 2 terminal")).toBeVisible();
  expect(card("s-run").getByText("· 1 terminal")).toBeVisible();
});

// S-SB-5
test("project_badge_counts_needs_you", async () => {
  await renderSidebar();
  // a: the failed child; b: the permission request and the unread finished turn; c: nothing waits
  expect(screen.getByLabelText("1 cần bạn").closest(".nprow")).toHaveTextContent("Project A");
  expect(screen.getByLabelText("2 cần bạn").closest(".nprow")).toHaveTextContent("Project B");
  expect(within(screen.getByRole("button", { name: /^Project C/ })).queryByLabelText(/cần bạn/)).toBeNull();
});

// S-SB-2
test("host_count_excludes_done", async () => {
  await renderSidebar();
  const host = screen.getByRole("button", { name: /Máy này/ });
  // Nine local sessions, one done; Ubuntu has one active and one done session.
  expect(host.querySelector(".hc")).toHaveTextContent("8");
  expect(host).toHaveAttribute("aria-label", expect.stringContaining("8"));
  expect(screen.getByRole("button", { name: /^Ubuntu ·/ }).querySelector(".hc")).toHaveTextContent("1");
});

// S-SB-8
test("per_project_show_finished", async () => {
  const { user } = await renderSidebar();
  await expandAll();
  expect(cardIds()).not.toContain("s-a3");
  await user.click(screen.getByRole("button", { name: "Tuỳ chọn cho Project A" }));
  await user.click(screen.getByRole("menuitem", { name: "Hiện phiên đã xong" }));
  expect(cardIds()).toContain("s-a3");
  // the global option is untouched: only this project shows its finished sessions
  expect(useSettings.getState().settings?.sidebar.show_done).toBe(false);
});

// Extras beyond the plan.
// S-SB-3, S-CW-1
test("the Workspaces header has options, add project and new workspace; the last two open their dialogs", async () => {
  const { user } = await renderSidebar();
  expect(options()).toHaveAttribute("aria-haspopup", "menu");
  await user.click(screen.getByRole("button", { name: "Phiên mới" }));
  expect(useUi.getState().createDialog).toEqual({ open: true });
  await user.click(screen.getByRole("button", { name: "Thêm dự án" }));
  expect(useUi.getState().dialog).toEqual({ kind: "addProject" });
});

// S-SB-4
test("the options menu marks the current choices and keeps the rail's collapsed flag when it saves", async () => {
  const api = new FakeApi();
  api.seed.settings.sidebar = { group_by: "project", sort_by: "name", layout: "detailed", show_done: false, collapsed: true, hosts_collapsed: false };
  const { user } = await renderSidebar(api);
  await user.click(options());
  expect(screen.getByRole("menuitemradio", { name: "Dự án" })).toHaveAttribute("aria-checked", "true");
  expect(screen.getByRole("menuitemradio", { name: "Tên" })).toHaveAttribute("aria-checked", "true");
  expect(screen.getByRole("menuitemradio", { name: /Chi tiết/ })).toHaveAttribute("aria-checked", "true");
  expect(screen.getByRole("menuitemradio", { name: "Hiện phiên đã xong" })).toHaveAttribute("aria-checked", "false");
  await user.click(screen.getByRole("menuitemradio", { name: /Gọn/ }));
  expect(api.seed.settings.sidebar).toEqual({ group_by: "project", sort_by: "name", layout: "compact", show_done: false, collapsed: true, hosts_collapsed: false });
  // the menu stays open and now shows the new choice
  await waitFor(() => expect(screen.getByRole("menuitemradio", { name: /Gọn/ })).toHaveAttribute("aria-checked", "true"));
});

// S-SB-4
test("Show finished restores the done session in its project; compact cards lose their second line", async () => {
  const { user } = await renderSidebar();
  await expandAll();
  await user.click(options());
  await user.click(screen.getByRole("menuitemradio", { name: "Hiện phiên đã xong" }));
  await waitFor(() => expect(cardIds().slice(0, 4)).toEqual(["s-a1", "s-a2", "s-run", "s-a3"]));
  // Its pinned parent is in a different list, so the child is top-level in this list.
  expect(document.querySelector('[data-session-id="s-a3"]')).not.toHaveClass("child");
  expect(document.querySelector('[data-session-id="s-a1"]')).toHaveTextContent("sua-loi-don-hang");
  await user.click(screen.getByRole("menuitemradio", { name: /Gọn/ }));
  await waitFor(() => expect(document.querySelector('[data-session-id="s-a1"]')).not.toHaveTextContent("sua-loi-don-hang"));
});

test("sort by name uses the Vietnamese order, recent goes by creation", async () => {
  const api = new FakeApi();
  api.seed.settings.sidebar.sort_by = "name";
  api.sessions.find(s => s.id === "s-wait")!.created_at = "2026-11-16T12:00:00Z"; // newer than s-perm, which needs you as much
  await renderSidebar(api);
  await expandAll();
  // project a: s-a1 is pinned and leads (its child follows); then s-run
  expect(cardIds().slice(0, 3)).toEqual(["s-a1", "s-a2", "s-run"]);
  api.seed.settings.sidebar.sort_by = "recent";
  act(() => useSettings.getState().set(structuredClone(api.seed.settings)));
  // recent: the newest created first (s-wait), where activity would put s-perm first (updated later)
  const ids = cardIds();
  expect(ids.indexOf("s-wait")).toBeLessThan(ids.indexOf("s-perm"));
});

// S-SB-5
test("group by none lists every visible session flat with its project chip; group by status shows it too", async () => {
  const api = new FakeApi();
  api.seed.settings.sidebar.group_by = "none";
  await renderSidebar(api);
  expect(cardIds()).toEqual(["s-a1", "s-perm", "s-wait", "s-a2", "s-run", "s-stalled", "s-start", "s-sleep", "s-exit"]);
  const card = document.querySelector('[data-session-id="s-wait"]') as HTMLElement;
  expect(card).toHaveTextContent("Project B");
  expect(document.querySelector(".nprow")).toBeNull();
});

test("a hidden project's sessions are not listed in the flat views", async () => {
  const api = new FakeApi();
  api.seed.settings.sidebar.group_by = "none";
  api.seed.projects.find(p => p.id === "b")!.hidden = true;
  await renderSidebar(api);
  expect(cardIds()).not.toContain("s-wait");
  expect(cardIds()).toContain("s-a1");
});

test("an expanded project with nothing to show says so", async () => {
  const api = new FakeApi();
  api.seed.sessions.splice(0, api.seed.sessions.length);
  await renderSidebar(api);
  await expandAll();
  expect(screen.getAllByText("Chưa có phiên")).toHaveLength(3);
});

// S-SB-6
test("a card of the open session is marked on", async () => {
  await renderSidebar();
  await expandAll();
  act(() => useUi.setState({ view: "chat", currentSessionId: "s-run" }));
  expect(document.querySelector('[data-session-id="s-run"]')?.className).toMatch(/\bon\b/);
});
