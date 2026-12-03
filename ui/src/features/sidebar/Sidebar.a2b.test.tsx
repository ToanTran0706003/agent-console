import { act, render, screen, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { ApiProvider } from "../../ipc/context";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSessions, visibleSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { mkSession, mkWorktree } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { projectDisplayColor, projectInk } from "./colors";
import { ProjectRow } from "./ProjectRow";
import { SessionCard, cardTree } from "./SessionCard";
import { Sidebar } from "./Sidebar";
import sidebarCss from "./sidebar.css?raw";
import cardsCss from "./cards.css?raw";

const rule = (css: string, selector: string) => css.split("}").find(block => block.slice(0, block.indexOf("{")).trim() === selector)?.split("{")[1] ?? "";
const ids = (root: ParentNode = document) => [...root.querySelectorAll<HTMLElement>("[data-session-id]")].map(el => el.dataset.sessionId);
const projectCards = (name: string) => screen.getByRole("button", { name: new RegExp(`^${name} ·`) }).closest(".nprow")!.nextElementSibling!;

async function renderSidebar(api = new FakeApi()) {
  const result = renderWithApi(<Sidebar />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
    useUi.setState({ openProjects: new Set(api.seed.projects.map(p => p.id)) });
  });
  return result;
}

// S-SB-5, S-GL-6 — A10: hidden actions do not steal name width, including keyboard use.
test("project name reaches the count while hover and focus actions overlay the row", async () => {
  const api = new FakeApi();
  const project = { ...api.seed.projects[0]!, name: "Hệ thống quản lý bán hàng và phân phối trên toàn quốc mở rộng" };
  const { user } = renderWithApi(<ProjectRow project={project} sessionCount={999999} />);
  const row = screen.getByRole("button", { name: new RegExp(`^${project.name}`) });
  expect(row.querySelector(".nl")).toHaveTextContent(project.name);
  expect(rule(sidebarCss, ".nv.np")).not.toMatch(/padding-right:\s*88px/);
  expect(rule(sidebarCss, ".project-actions")).toMatch(/position:\s*absolute/);
  expect(rule(sidebarCss, ".project-actions")).toMatch(/background:\s*var\(--sidebar/);
  expect(sidebarCss).toMatch(/\.nprow:focus-within \.project-actions/);
  act(() => row.focus());
  await user.tab();
  expect(screen.getByRole("button", { name: `Tuỳ chọn cho ${project.name}` })).toHaveFocus();
});

// S-SB-6 — A11: the pinned project subtitle owns its ellipsis.
test("pinned project subtitle truncates on its own element and exposes the full name", async () => {
  const api = new FakeApi();
  api.seed.projects[0]!.name = "Hệ thống quản lý bán hàng và phân phối rộng khắp toàn quốc";
  renderWithApi(<SessionCard session={mkSession({ pinned: true })} showProject layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />, api);
  await act(async () => useProjects.getState().load(api));
  const subtitle = screen.getByText(api.seed.projects[0]!.name);
  expect(subtitle).toHaveClass("wpj");
  // UI_AUDIT_4: clipped sideways only, so the marks over a capital (Ẫ) are not cut (S-GL-11)
  for (const declaration of ["min-width: 0", "overflow-x: clip", "text-overflow: ellipsis", "white-space: nowrap"]) {
    expect(rule(cardsCss, ".wpj")).toContain(declaration);
  }
  expect(subtitle).toHaveAttribute("aria-label", api.seed.projects[0]!.name);
});

// S-SB-6 — A12: the note/ledger marker cannot shrink with a long branch.
test("long branch yields to the complete trailing metadata icon", () => {
  renderWithApi(<SessionCard session={mkSession({ note: "Ghi chú", ticket: "TICKET-123456789", worktree: mkWorktree({ branch: `feature/${"khuyen-mai-".repeat(15)}` }) })} layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />);
  const icon = screen.getByLabelText("Ghi chú");
  expect(icon).toHaveClass("wmeta-icon");
  expect(icon.querySelector("svg")).toHaveAttribute("width", "12");
  expect(rule(cardsCss, ".w2 > .tooltip-trigger:has(.wmeta-icon)")).toMatch(/flex:\s*none/);
  expect(rule(cardsCss, ".wbr")).toMatch(/flex:\s*1/);
  expect(rule(cardsCss, ".wbr")).toMatch(/text-overflow:\s*ellipsis/);
});

// S-SB-4, S-SB-5, S-SB-6 — A13: cap only grouped project lists; preserve sorting and pins.
test.each(["vi", "en"] as const)("%s: 50 sessions expand per project, preserving attention order and pinned section", async language => {
  setLanguage(language);
  const api = new FakeApi();
  api.sessions.splice(0, api.sessions.length,
    ...Array.from({ length: 50 }, (_, i) => mkSession({ id: `a-${i}`, title: `Session ${i}`, state: i === 49 ? "needs_permission" : "waiting_input" })),
    ...Array.from({ length: 12 }, (_, i) => mkSession({ id: `b-${i}`, project_id: "b" })),
    ...Array.from({ length: 12 }, (_, i) => mkSession({ id: `pin-${i}`, pinned: true })),
  );
  const { user, unmount } = await renderSidebar(api);
  const ordered = cardTree(visibleSessions(api.sessions.filter(s => s.project_id === "a" && !s.pinned), api.seed.settings.sidebar, null)).map(row => row.session.id);
  expect(ids(projectCards("Project A"))).toEqual(ordered.slice(0, 10));
  expect(ids(projectCards("Project A"))[0]).toBe("a-49");
  expect(ids(projectCards("Project B"))).toHaveLength(10);
  const pinned = screen.getByRole("region", { name: language === "vi" ? "Đã ghim" : "Pinned" });
  const pinnedIds = ids(pinned);
  expect(pinnedIds).toHaveLength(12);
  const more = within(projectCards("Project A") as HTMLElement).getByRole("button", { name: language === "vi" ? "Hiện thêm 40 phiên" : "Show 40 more" });
  expect(more).toHaveClass("btn", "btn-ghost", "btn-xs");
  expect(more).toHaveAttribute("aria-expanded", "false");
  await user.click(more);
  expect(ids(projectCards("Project A"))).toEqual(ordered);
  expect(ids(projectCards("Project B"))).toHaveLength(10);
  expect(ids(pinned)).toEqual(pinnedIds);
  const less = within(projectCards("Project A") as HTMLElement).getByRole("button", { name: language === "vi" ? "Thu gọn" : "Show less" });
  expect(less).toHaveAttribute("aria-expanded", "true");
  // Re-mounting the sidebar retains this project's UI state.
  unmount();
  const remounted = render(<ApiProvider api={api}><Sidebar /></ApiProvider>);
  expect(ids(projectCards("Project A"))).toEqual(ordered);
  await user.click(within(projectCards("Project A") as HTMLElement).getByRole("button", { name: language === "vi" ? "Thu gọn" : "Show less" }));
  expect(ids(projectCards("Project A"))).toEqual(ordered.slice(0, 10));
  remounted.unmount();
});

// S-SB-5 — A13: a small project has no extra control; slicing never rearranges child rows.
test("ten sessions need no toggle and a child at the limit stays in its existing order", async () => {
  const api = new FakeApi();
  api.sessions.splice(0, api.sessions.length, ...Array.from({ length: 11 }, (_, i) => mkSession({ id: `a-${i}`, title: String(i).padStart(2, "0"), parent_id: i === 10 ? "a-8" : null })));
  api.seed.settings.sidebar.sort_by = "name";
  const { user } = await renderSidebar(api);
  const ordered = cardTree(visibleSessions(api.sessions, api.seed.settings.sidebar, null)).map(row => row.session.id);
  expect(ids(projectCards("Project A"))).toEqual(ordered.slice(0, 10));
  await user.click(screen.getByRole("button", { name: "Hiện thêm 1 phiên" }));
  expect(ids(projectCards("Project A"))).toEqual(ordered);
  act(() => useSessions.getState().remove("a-9"));
  expect(ids(projectCards("Project A"))).toHaveLength(10);
  expect(within(projectCards("Project A") as HTMLElement).queryByRole("button", { name: /Hiện thêm|Thu gọn/ })).toBeNull();
});

// S-SH-2, S-SB-5 — A14/A15: identifiable avatars without changing rail dimensions.
test.each([["Project A", "PA"], ["Project B", "PB"], ["Hệ thống", "HT"], ["đồ án", "ĐÁ"], ["  Ứng   dụng  ", "ỨD"], ["Solo", "S"], ["###", "P"]])("rail monogram for %s is %s and uses project tint", (name, initials) => {
  const project = { ...new FakeApi().seed.projects[0]!, name };
  renderWithApi(<ProjectRow project={project} needsYou={3} />);
  act(() => useUi.setState({ sidebarNarrow: true }));
  const row = screen.getByRole("button", { name: new RegExp(`^${name.trim().replace(/\s+/g, " ")}`) });
  expect(row.querySelector(".mono")).toHaveTextContent(initials);
  // M20-T18: the tint is the colour the row is drawn with (a legacy stored colour maps to its new swatch).
  expect((row.querySelector(".mono") as HTMLElement).style.getPropertyValue("--project-color")).toBe(projectInk(projectDisplayColor(project.color)));
  expect(row.querySelector(".ncount")).toHaveTextContent("3");
});

// S-SH-2, S-VI-9 (M20-T20): in the rail a count is a small badge on the corner of its icon, as wide as its number; the open sidebar's 32 px pill covered the icon
test("rail_count_badge_sits_on_the_corner_and_never_covers_its_icon", () => {
  const px = (css: string, property: string) => Number(new RegExp(`(?:^|[;\\s])${property}:\\s*(-?\\d+)px`).exec(css)?.[1]);
  const badge = rule(sidebarCss, ".sidebar-collapsed .ncount");
  expect(badge).toMatch(/position:\s*absolute/);
  expect(badge).toMatch(/width:\s*auto/);
  // geometry from the rules: a square button, the monogram (the largest thing a badge sits on) centred in it, the widest badge on its top-right corner
  const button = px(rule(sidebarCss, ".sidebar-collapsed .nv"), "width");
  const icon = px(rule(sidebarCss, ".mono"), "width");
  const edge = (button - icon) / 2;
  const right = button - px(badge, "right");
  const left = right - px(badge, "max-width");
  const top = px(badge, "top");
  const bottom = top + px(badge, "height");
  const covered = Math.max(0, Math.min(right, edge + icon) - Math.max(left, edge)) * Math.max(0, Math.min(bottom, edge + icon) - Math.max(top, edge));
  expect(covered / (icon * icon)).toBeLessThanOrEqual(0.15);
});

// S-SH-2, S-VI-9 (M20-T20): the rail's list is a scroll box, so what hangs off a row must hang into the list's own padding. The 960 probe
// measured 36 px of room and 42 px of content: the badge cut at the top of the first row and the list scrolling sideways by its overhang.
test("rail_list_leaves_room_for_the_badges_that_hang_off_its_rows", () => {
  const px = (css: string, property: string) => Number(new RegExp(`(?:^|[;\\s])${property}:\\s*(-?\\d+)px`).exec(css)?.[1] ?? 0);
  const badge = rule(sidebarCss, ".sidebar-collapsed .ncount");
  const list = rule(sidebarCss, ".sidebar-collapsed .side-scroll");
  // the list's padding shorthand: "padding: <top> <inline> <bottom>"
  const padding = /(?:^|[;\s])padding:\s*(\d+)px\s+(\d+)px/.exec(list);
  const [roomTop, roomInline] = [Number(padding?.[1] ?? 0), Number(padding?.[2] ?? 0)];
  expect(roomTop).toBeGreaterThanOrEqual(-px(badge, "top"));
  expect(roomInline).toBeGreaterThanOrEqual(-px(badge, "right"));
  // the room is the rail's own side padding, taken back by the list, so the rows keep their place and width
  expect(px(list, "margin-inline")).toBe(-roomInline);
});

// S-SH-2 — A14: retain a divider instead of a wrapping label in the rail.
test("collapsed pinned heading is a divider with no visible text", async () => {
  await renderSidebar();
  act(() => useUi.setState({ sidebarNarrow: true }));
  const pinned = screen.getByRole("region", { name: "Đã ghim" });
  expect(pinned.querySelector(".pinned-heading")).not.toBeNull();
  expect(rule(sidebarCss, ".sidebar-collapsed .pinned-heading")).toMatch(/font-size:\s*0|display:\s*none/);
  expect(rule(sidebarCss, ".sidebar-collapsed .pinned-section")).toMatch(/border-top:\s*1px solid var\(--sidebar-border\)/);
});
