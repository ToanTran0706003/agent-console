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

afterEach(() => vi.unstubAllGlobals());

// S-SH-1, S-GL-1: D4 moves language to Settings and the palette.
test("P3 titlebar removes language buttons and palette names the target language", async () => {
  const { user, api } = renderWithApi(<App />);
  const bar = await screen.findByRole("banner");
  expect(within(bar).queryByRole("button", { name: "VI" })).toBeNull();
  expect(within(bar).queryByRole("button", { name: "EN" })).toBeNull();
  await user.click(within(bar).getByRole("button", { name: /^Lệnh\s*Ctrl\+K$/ }));
  await user.click(screen.getByRole("option", { name: /Chuyển sang tiếng Anh/ }));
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
test("P3 CSS fixes row density, count width, the 40 px flex title bar and responsive Details overlay", () => {
  // M20-T27: the bar is a flex row (logo, tabs, "+", Command, empty space, window controls), not the old centred-search grid
  expect(titlebar).toMatch(/\.titlebar\s*\{[^}]*display:\s*flex[^}]*height:\s*40px/);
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
