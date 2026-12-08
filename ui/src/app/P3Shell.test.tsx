import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import App from "./App";
import { FakeApi } from "../ipc/fake";
import { useUi } from "../state/ui";
import { useHosts } from "../state/hosts";
import { useSessions } from "../state/sessions";
import { SessionCard, cardTree } from "../features/sidebar/SessionCard";
import { mkSession, mkWorktree } from "../test/factories";
import { renderWithApi } from "../test/render";
import layout from "./layout.css?raw";
import sidebar from "../features/sidebar/sidebar.css?raw";
import titlebar from "./titlebar.css?raw";
import cards from "../features/sidebar/cards.css?raw";
import tabs from "../features/tabs/tabs.css?raw";
import statusbar from "../features/statusbar/statusbar.css?raw";
import needs from "../features/needs/needs.css?raw";
import palette from "../features/palette/palette.css?raw";
import settings from "../features/settings/settings.css?raw";

afterEach(() => vi.unstubAllGlobals());

// S-VI-19 (M22-T01o: the app icon replaces the glyph and the name)
test("sidebar_spans_the_window_height_and_shows_the_logo", async () => {
  renderWithApi(<App />);
  const nav = await screen.findByRole("navigation", { name: "Thanh bên" });
  expect(within(nav.querySelector<HTMLElement>(".sidebar-top")!).getByRole("img", { name: "Termplex" })).toHaveClass("app-icon");
  expect(nav.querySelector(".sidebar-top")).not.toHaveTextContent("Termplex");
  expect(nav.querySelector(".sidebar-top")).toHaveAttribute("data-tauri-drag-region");
  expect(sidebar).toMatch(/\.sidebar\s*\{[^}]*grid-row:\s*1\s*\/\s*-1/);
  expect(sidebar).not.toMatch(/\.sidebar\s*\{[^}]*border-right:\s*1px/);
});

// S-SH-1, S-VI-19
test("title_bar_has_no_brand_and_starts_after_the_sidebar", async () => {
  renderWithApi(<App />);
  expect((await screen.findByRole("banner")).querySelector(".brand")).toBeNull();
  expect(titlebar).toMatch(/\.titlebar\s*\{[^}]*grid-column:\s*2\s*\/\s*-1/);
  expect(titlebar).toMatch(/\.titlebar\s*\{[^}]*padding-left:\s*8px/);
});

// S-VI-19, S-SH-4
// M28-T11: the selected tab is a flat fill, as the reference app's: no shadow
test("tabs_are_26px_pills_selected_is_a_flat_fill", () => {
  expect(tabs).toMatch(/\.session-tab\s*\{[^}]*height:\s*26px/);
  expect(tabs).toMatch(/\.session-tab\s*\{[^}]*border-radius:\s*8px/);
  expect(tabs).toMatch(/\.session-tabs > \.tooltip-trigger\s*\{[^}]*flex:\s*0 1 auto[^}]*min-width:\s*88px[^}]*max-width:\s*220px/);
  expect(tabs).toMatch(/\.session-tab\.selected\s*\{\s*background:\s*var\(--tab-on\);\s*color:\s*var\(--foreground\);\s*\}/);
  expect(tabs).not.toContain("--tab-shadow");
  expect(tabs).not.toContain("inset 0 -2px");
});

// S-VI-4
test("selected_row_is_a_fill_without_a_mark", () => {
  expect(cards).not.toContain(".session-selection-mark");
  expect(cards).toMatch(/\.ns\.on\s*\{[^}]*background:\s*var\(--selection-fill\)[^}]*font-weight:\s*400/);
  expect(palette).not.toContain(".palette-mark");
  expect(palette).toMatch(/\.palette-row\[aria-selected="true"\][^{]*\{[^}]*background:\s*var\(--selection-fill\)/);
  expect(settings).not.toContain('content: "›"');
  expect(settings).toMatch(/\.settings-nav-item\[aria-current="page"\]\s*\{[^}]*background:\s*var\(--selection-fill\)/);
});

// S-VI-6
test("status_bar_uses_the_data_font_and_a_needs_pill", () => {
  expect(statusbar).toMatch(/\.statusbar\s*\{[^}]*grid-column:\s*2\s*\/\s*-1/);
  expect(statusbar).toMatch(/\.statusbar\s*\{[^}]*font:\s*400 11px\/16px var\(--font-data\)/);
  expect(statusbar).toMatch(/\.statusbar\s*\{[^}]*padding-inline:\s*14px\s*;/);
  expect(needs).toMatch(/\.needs-trigger\s*\{[^}]*height:\s*20px/);
  expect(needs).toMatch(/\.needs-trigger\s*\{[^}]*border-radius:\s*10px/);
  expect(needs).toMatch(/\.needs-trigger\s*\{[^}]*background:\s*var\(--need-fill\)/);
});

// S-VI-19
test("main_is_a_sheet_with_a_rounded_corner", () => {
  expect(layout).toMatch(/\.main\s*\{[^}]*border-top-left-radius:\s*var\(--radius-menu\)/);
  expect(layout).toMatch(/\.main\s*\{[^}]*border-top:\s*1px solid var\(--panel-line\)/);
  expect(layout).toMatch(/\.main\s*\{[^}]*border-left:\s*1px solid var\(--panel-line\)/);
  expect(layout).toMatch(/\.details\s*\{[^}]*border-top:\s*1px solid var\(--panel-line\)/);
  // M22-T01n: no session header under the tabs, so the overlay starts right under the title bar
  expect(layout).toMatch(/\.app\.details-overlay \.details\s*\{[^}]*top:\s*var\(--titlebar-height\);/);
});

// S-VI-3, S-VI-19: 500 belongs to the shared primary/selected-segment primitives.
test("chrome_uses_regular_type_and_data_metadata", () => {
  for (const css of [sidebar, cards, tabs, statusbar, needs, palette, settings]) {
    expect(css).not.toMatch(/font-weight:\s*500\b|font:\s*500\b/);
  }
  for (const selector of ["session-time", "wbr"]) {
    expect(cards).toMatch(new RegExp(`\\.${selector}\\s*\\{[^}]*font-family:\\s*var\\(--font-data\\)`));
    expect(cards).toMatch(new RegExp(`\\.${selector}\\s*\\{[^}]*font-variant-numeric:\\s*tabular-nums`));
  }
});

// S-SH-1, S-GL-1: D4 moves language to Settings and the palette.
test("P3 titlebar removes language buttons and palette names the target language", async () => {
  const { user, api } = renderWithApi(<App />);
  const bar = await screen.findByRole("banner");
  expect(within(bar).queryByRole("button", { name: "VI" })).toBeNull();
  expect(within(bar).queryByRole("button", { name: "EN" })).toBeNull();
  await user.click(within(bar).getByRole("button", { name: "Thêm lệnh và thao tác" }));
  await user.click(screen.getByRole("menuitem", { name: "Bảng lệnh" }));
  await user.click(await screen.findByRole("option", { name: /Chuyển sang tiếng Anh/ }));
  expect(await screen.findByText("Split view")).toBeInTheDocument();
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ language: "en" }] });
});

// S-SB-2, S-SB-3: this computer alone still has the Hosts section, with its usage line and info button; the Workspaces header holds no host chip.
test("P3 a single host keeps the Hosts section; add host remains in the Workspaces options menu", async () => {
  const api = new FakeApi();
  api.seed.hosts.find(host => host.id === "wsl:Ubuntu")!.enabled = false;
  const { user } = renderWithApi(<App />, api);
  const local = await screen.findByRole("button", { name: /Máy này/ });
  expect(local.closest(".wsh")).toBeNull();
  expect(local.closest(".host-row")).not.toBeNull();
  expect(local).toHaveAccessibleName(/CPU \d+%, RAM \d+%/);
  expect(document.querySelector(".nsec")).toHaveTextContent("Máy");
  expect(screen.getByRole("button", { name: /^Thông tin máy / })).toBeInTheDocument();
  expect(document.querySelector(".wsh .host-row, .host-chip, .host-filter")).toBeNull();
  await user.click(screen.getByRole("button", { name: "Tuỳ chọn danh sách" }));
  await user.click(screen.getByRole("menuitem", { name: "Thêm máy" }));
  expect(useUi.getState().settingsSection).toBe("hosts");
});

// S-SB-2: every enabled host has its row.
test("P3 two enabled hosts retain the host section", async () => {
  const api = new FakeApi();
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("banner");
  await waitFor(() => expect(useHosts.getState().hosts.length).toBeGreaterThan(0));
  act(() => useHosts.setState(s => ({ hosts: s.hosts.map(h => ({ ...h, enabled: true })) })));
  expect(document.querySelector(".nsec")).not.toBeNull();
  await user.click(screen.getByRole("button", { name: /Ubuntu.*phiên/ }));
  expect(useUi.getState().hostFilter).toContain("Ubuntu");
});

// S-SH-2, S-SB-9: automatic collapse never writes the saved preference.
test("P3 narrow windows collapse automatically, explicit expansion stays pinned across resize", async () => {
  let narrow = true;
  const listeners = new Set<() => void>();
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: query.includes("999") && narrow, media: query,
    addEventListener: (_: string, fn: () => void) => { if (query.includes("999")) listeners.add(fn); },
    removeEventListener: (_: string, fn: () => void) => listeners.delete(fn),
  }));
  const { api, user } = renderWithApi(<App />);
  await screen.findByRole("banner");
  expect(document.querySelector(".app")).toHaveClass("sidebar-collapsed");
  expect(api.calls.filter(c => c.name === "settingsSet")).toHaveLength(0);
  await user.click(within(screen.getByRole("navigation", { name: "Thanh bên" })).getByRole("button", { name: "Mở rộng" }));
  expect(document.querySelector(".app")).not.toHaveClass("sidebar-collapsed");
  act(() => { narrow = false; listeners.forEach(fn => fn()); });
  act(() => { narrow = true; listeners.forEach(fn => fn()); });
  expect(document.querySelector(".app")).not.toHaveClass("sidebar-collapsed");
  fireEvent.keyDown(window, { key: "b", ctrlKey: true });
  expect(document.querySelector(".app")).toHaveClass("sidebar-collapsed");
});

// S-SH-2, S-CW-1
test("P3 empty main offers the same create action as Ctrl N", async () => {
  const { user } = renderWithApi(<App />);
  const empty = await screen.findByTestId("shell-empty");
  expect(empty.querySelector("kbd")).toHaveTextContent("Ctrl+N");
  await user.click(within(empty).getByRole("button", { name: "Phiên mới" }));
  expect(useUi.getState().createDialog.open).toBe(true);
});

// S-SH-2: fixed shell geometry, density and value-stable counts.
test("P3 CSS fixes row density, count width, the 36 px flex title bar and responsive Details overlay", () => {
  expect(titlebar).toMatch(/\.titlebar\s*\{[^}]*display:\s*flex[^}]*height:\s*var\(--titlebar-height\)/);
  expect(titlebar).toMatch(/\.titlebar\s*\{[^}]*--h-sm:\s*28px/);
  expect(titlebar).toMatch(/\.winbtn\s*\{[^}]*width:\s*46px/);
  expect(sidebar).toMatch(/\.sidebar-top\s*\{[^}]*height:\s*var\(--titlebar-height\)/);
  expect(sidebar).toMatch(/\.nv\s*\{[^}]*height:\s*28px/);
  expect(sidebar).toMatch(/\.ncount\s*\{[^}]*width:\s*32px/);
  expect(sidebar).toContain("mask-image:");
  expect(layout).toContain(".app.details-open.details-overlay");
  expect(layout).toMatch(/\.details\s*\{[^}]*position:\s*absolute/);
  expect(layout).toContain("z-index: var(--z-popover)");
  expect(cards).toMatch(/\.ns\s*\{[^}]*height:\s*28px/);
  expect(cards).toMatch(/\.ns.has-meta\s*\{[^}]*height:\s*44px/);
  expect(sidebar).toMatch(/\.nsec\s*\{[^}]*height:\s*24px/);
  // T06: only the letter is tinted; the tile keeps a visible neutral edge in high contrast.
  expect(sidebar).toMatch(/\.mono\s*\{[^}]*border:\s*1px solid var\(--border\)/);
  expect(sidebar).toMatch(/\.sidebar \.mono\s*\{[^}]*background:\s*var\(--hover-fill\)/);
});

// S-GL-6, S-SB-9: every rail control keeps a labelled Tooltip trigger.
test("P3 rail controls have labels and keyboard tooltips placed to the right", async () => {
  const api = new FakeApi();
  api.seed.settings.sidebar.collapsed = true;
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("banner");
  await waitFor(() => expect(document.querySelectorAll(".nprow")).toHaveLength(3));
  for (const button of document.querySelectorAll(".sidebar :is(.nv, .wsb, .host-filter)")) {
    expect(button.getAttribute("aria-label")).toBeTruthy();
    expect(button.parentElement).toHaveClass("tooltip-trigger");
    expect(button).not.toHaveAttribute("title");
  }
  const split = screen.getByRole("button", { name: "Xem song song" });
  split.focus();
  const tip = await screen.findByRole("tooltip");
  expect(tip).toHaveTextContent("Xem song song");
  expect(tip).toHaveAttribute("data-side", "right");
  await user.tab();
  expect(await screen.findByRole("tooltip")).toHaveAttribute("data-side", "right");
});

// S-SB-6: metadata density, accessible state and consistent 12px nesting.
test("P3 redundant branch slugs keep single-line density and selected sessions announce state", () => {
  const session = mkSession({ title: "Sửa lỗi đơn hàng", state: "working", worktree: mkWorktree({ branch: "demo/sua-loi-don-hang" }) });
  const { rerender } = renderWithApi(<SessionCard session={session} layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />);
  const row = screen.getByRole("button");
  expect(row).not.toHaveClass("has-meta");
  expect(row.querySelector(".wbr")).toHaveClass("redundant");
  expect(row.querySelector('svg[data-visual="work"]')).not.toBeNull();
  expect(row).toHaveAccessibleName(/Đang chạy/);
  act(() => useUi.setState({ currentSessionId: session.id }));
  expect(row).toHaveAttribute("aria-current", "true");
  rerender(<SessionCard session={{ ...session, note: "Details" }} layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />);
  expect(row).toHaveClass("has-meta");
  const tree = cardTree([session, mkSession({ id: "child", parent_id: session.id }), mkSession({ id: "grandchild", parent_id: "child" })]);
  expect(tree.map(s => s.depth)).toEqual([0, 1, 2]);
});

// S-SH-2: opening Details does not change the automatic rail state.
test("P3 Details can open over a narrow chat while sidebar preference remains expanded", async () => {
  vi.stubGlobal("matchMedia", (query: string) => ({ matches: query.includes("999"), addEventListener: () => {}, removeEventListener: () => {} }));
  const { api } = renderWithApi(<App />);
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  act(() => { useUi.getState().openSession("s-run"); useUi.getState().openDetails("details"); });
  expect(document.querySelector(".app")).toHaveClass("sidebar-collapsed", "details-open");
  expect(await screen.findByRole("complementary")).toBeInTheDocument();
  expect(api.seed.settings.sidebar.collapsed).toBe(false);
});
