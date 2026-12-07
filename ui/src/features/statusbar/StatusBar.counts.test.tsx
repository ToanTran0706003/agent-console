import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import { TitleBar } from "../../app/TitleBar";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { detailsOverlays } from "../details/overlay";
import { SplitView } from "../grid/SplitView";
import { StatusBar } from "./StatusBar";
import css from "./statusbar.css?raw";
import needsCss from "../needs/needs.css?raw";

beforeEach(() => setLanguage("vi"));

function Shell() {
  const view = useUi(s => s.view);
  return <><TitleBar /><StatusBar />{view === "grid" && <SplitView />}</>;
}

async function ledger() {
  const api = new FakeApi();
  const base = api.sessions.find(s => s.id === "s-run")!;
  api.sessions.splice(0, api.sessions.length,
    { ...base, id: "working", state: "working", unread: false },
    { ...base, id: "permission", state: "needs_permission", unread: false },
    { ...base, id: "error", state: "error", unread: false },
    { ...base, id: "reply", state: "waiting_input", unread: true },
  );
  const rendered = renderWithApi(<Shell />, api);
  await act(async () => useSessions.getState().load(api));
  return { ...rendered, bar: screen.getByRole("contentinfo") };
}

// S-VI-6: D1/D4 reserve agent icons for providers and state glyphs for counts.
test("r1_ledger_icons_belong_to_providers_and_counts", async () => {
  const { bar } = await ledger();
  await within(bar).findByRole("button", { name: /CPU 11%/ });
  for (const provider of bar.querySelectorAll(".sbi-provider")) {
    expect(provider.querySelector("svg")).toHaveAttribute("width", "12");
  }
  expect(bar.querySelector(".sbi-awake svg")).toBeNull();
  expect(bar.querySelector(".sbi-monitor svg")).toBeNull();
  expect(bar.querySelectorAll(".sbi-count .state-glyph")).toHaveLength(2);
});

// S-VI-6: keep the stable number slot without a second gap after a single digit.
test("r1_needs_count_slot_is_right_aligned", () => {
  expect(needsCss).toMatch(/\.needs-count\s*\{[^}]*min-width:\s*2ch/);
  expect(needsCss).toMatch(/\.needs-count\s*\{[^}]*text-align:\s*end/);
});

// S-TEAM-4, S-VI-6: the trigger exposes exactly the visible label, with English agreement.
test.each([
  ["vi", 3, "3 cần bạn"], ["vi", 1, "1 cần bạn"],
  ["en", 3, "3 need you"], ["en", 1, "1 needs you"],
] as const)("r1_visible_needs_label_is_its_name_%s_%i", async (language, count, label) => {
  setLanguage(language);
  const { bar } = await ledger();
  if (count === 1) act(() => useSessions.setState({ byId: { permission: useSessions.getState().byId.permission! } }));
  // M20-T27: the queue is opened from the status bar only; the title bar has no needs pill
  const button = within(bar).getByRole("button", { name: label });
  expect(button.textContent).toBe(label);
  expect(within(screen.getByRole("banner")).queryByRole("button", { name: label })).toBeNull();
});

// S-VI-6, S-UX-9
test("ledger_segments_in_order_zero_hidden", async () => {
  const { bar } = await ledger();
  await within(bar).findByRole("button", { name: /CPU 11%/ });
  const right = bar.querySelector('[data-slot="right"]')!;
  expect([...right.querySelectorAll("button")].map(button => button.textContent?.replace(/\s+/g, " ").trim()))
    .toEqual(["Giữ máy thức: Tự động", "CPU 11% · RAM 12/32 GB", "1 đang chạy", "1 lỗi", "3 cần bạn"]);
  expect(bar.querySelector('[data-slot="left"]')).not.toHaveTextContent("Giữ máy thức");
  expect(within(screen.getByRole("banner")).queryByRole("button", { name: /cần bạn/ })).toBeNull();
  act(() => useSessions.setState({ byId: {} }));
  expect(within(bar).queryByRole("button", { name: /đang chạy|lỗi|cần bạn/i })).toBeNull();
});

// S-VI-6
test("only_the_need_block_has_a_fill", () => {
  expect(css).toMatch(/\.statusbar\s*\{[^}]*background:\s*var\(--chrome\)/s);
  expect(css).toMatch(/\.statusbar \.needs-trigger\s*\{[^}]*background:\s*var\(--need-fill\)/s);
  expect(css).toMatch(/\.statusbar \.sbi\s*\{[^}]*background:\s*transparent/s);
  expect(css).toMatch(/\.provider-track\s*\{[^}]*width:\s*36px[^}]*height:\s*4px/s);
});

// S-UX-9: each count opens the counted sessions across hosts; repeating a click reapplies it.
test("ledger_navigation_clears_host_reapplies_filter_and_puts_errors_first", async () => {
  const { bar, user } = await ledger();
  act(() => useUi.getState().setHostFilter("missing-host"));
  const running = within(bar).getByRole("button", { name: "1 đang chạy" });
  running.focus();
  await user.keyboard("{Enter}");
  expect(useUi.getState()).toMatchObject({ view: "grid", hostFilter: null });
  const grid = screen.getByRole("region", { name: "Xem song song" });
  const ids = () => [...grid.querySelectorAll("[data-session-id]")].map(pane => pane.getAttribute("data-session-id"));
  expect(ids()).toEqual(["working"]);
  const error = within(bar).getByRole("button", { name: "1 lỗi" });
  await user.click(error);
  expect(ids()).toEqual(["error", "permission", "reply"]);
  await user.click(within(grid).getByRole("button", { name: /^Đang chạy/ }));
  expect(ids()).toEqual(["working"]);
  await user.click(error);
  expect(ids()).toEqual(["error", "permission", "reply"]);
  await user.click(within(grid).getByRole("button", { name: /^Cần bạn/ }));
  expect(ids()).toEqual(["permission", "reply", "error"]);
  act(() => useUi.getState().setView("chat"));
  act(() => useUi.getState().setView("grid"));
  expect([...screen.getByRole("region", { name: "Xem song song" }).querySelectorAll("[data-session-id]")].map(pane => pane.getAttribute("data-session-id")))
    .toEqual(["permission", "reply", "error", "working"]);
});

// S-UX-9: the ledger reuses the queue and restores focus to its own trigger.
test("ledger_needs_opens_queue_first_action_and_restores_focus", async () => {
  const { bar, user } = await ledger();
  const trigger = within(bar).getByRole("button", { name: "3 cần bạn" });
  await user.click(trigger);
  const menu = await screen.findByRole("menu");
  await waitFor(() => expect(within(menu).getAllByRole("button", { name: /^Mở/ })[0]).toHaveFocus());
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("menu")).toBeNull();
  expect(trigger).toHaveFocus();
});

// S-VI-9
test("details_overlays_when_main_under_760", () => {
  expect(detailsOverlays(1280, 272)).toBe(true);
  expect(detailsOverlays(1440, 272)).toBe(false);
  expect(detailsOverlays(1280, 60)).toBe(false);
  expect(detailsOverlays(1372, 272)).toBe(false);
  expect(detailsOverlays(1371, 272)).toBe(true);
});

// S-VI-6, S-SH-1: the commands menu opens the palette (M22-T01m); Settings is the sidebar's, not the bar's (M20-T27)
test("commands_menu_opens_palette", async () => {
  const { user } = renderWithApi(<TitleBar />);
  await user.click(screen.getByRole("button", { name: "Thêm lệnh và thao tác" }));
  const palette = screen.getByRole("menuitem", { name: "Bảng lệnh" });
  expect(palette).toHaveTextContent("Ctrl+K");
  await user.click(palette);
  await waitFor(() => expect(useUi.getState().paletteOpen).toBe(true));
  expect(screen.queryByRole("button", { name: "Cài đặt" })).toBeNull();
});
