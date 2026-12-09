import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { Palette } from "../features/palette/Palette";
import { FakeApi } from "../ipc/fake";
import { useSessions } from "../state/sessions";
import { useUi } from "../state/ui";
import { renderWithApi } from "../test/render";
import { TitleBar } from "./TitleBar";

async function bar() {
  const api = new FakeApi();
  const result = renderWithApi(<><TitleBar /><Palette /></>, api);
  await useSessions.getState().load(api);
  return { ...result, api, banner: screen.getByRole("banner") };
}
const follows = (before: Element, after: Element) => (before.compareDocumentPosition(after) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;

// S-SH-1, S-SH-4: T30 moves the logo to the sidebar; M22-T01m puts the commands menu right after "+".
test("title_bar_order_tabs_plus_commands_drag_space_details_window_controls", async () => {
  const { banner } = await bar();
  act(() => useUi.getState().openSession("s-run"));
  const parts = [
    within(banner).getByRole("tablist"),
    within(banner).getByRole("button", { name: "Tab mới" }),
    within(banner).getByRole("button", { name: "Thêm lệnh và thao tác" }),
    banner.querySelector(".tb-fill")!,
    within(banner).getByRole("button", { name: "Chi tiết" }),
    banner.querySelector(".winctl")!,
  ];
  for (const part of parts) expect(part).not.toBeNull();
  for (let i = 1; i < parts.length; i++) expect(follows(parts[i - 1]!, parts[i]!)).toBe(true);
  expect(banner.querySelector(".brand")).toBeNull();
});

// S-SH-1, S-SH-5, S-SH-8 (M22-T01o: the icon, the app menu and the sidebar toggle lead the bar only while the sidebar is collapsed)
test("bar_order_menu_sidebar_toggle_back_forward_strip_plus_commands_details_controls", async () => {
  const { banner } = await bar();
  expect(within(banner).queryByRole("button", { name: "Menu" })).toBeNull();
  expect(within(banner).queryByRole("button", { name: "Ẩn / hiện thanh bên" })).toBeNull();
  act(() => useUi.getState().setSidebarCollapsed(true));
  const parts = [
    within(banner).getByRole("img", { name: "Termplex" }),
    within(banner).getByRole("button", { name: "Menu" }),
    within(banner).getByRole("button", { name: "Ẩn / hiện thanh bên" }),
    within(banner).getByRole("button", { name: /^Quay lại/ }),
    within(banner).getByRole("button", { name: /^Tiến tới/ }),
    within(banner).getByRole("tablist"),
    within(banner).getByRole("button", { name: "Tab mới" }),
    within(banner).getByRole("button", { name: "Thêm lệnh và thao tác" }),
    banner.querySelector(".tb-fill")!,
    within(banner).getByRole("button", { name: "Chi tiết" }),
    banner.querySelector(".winctl")!,
  ];
  for (let i = 1; i < parts.length; i++) expect(follows(parts[i - 1]!, parts[i]!)).toBe(true);
  const details = within(banner).getByRole("button", { name: "Chi tiết" }).closest(".tooltip-trigger")!;
  expect(banner.querySelector(".tb-fill")!.nextElementSibling).toBe(details);
  expect(details.nextElementSibling).toBe(banner.querySelector(".winctl"));
  expect(banner.querySelector(".brand")).toBeNull();
});

// S-SH-1 (user order 01/12): only the window controls on the right; the needs queue is the status bar's, Settings the sidebar's
test("no_needs_pill_and_no_settings_button_in_the_bar", async () => {
  const { banner } = await bar();
  expect(within(banner).queryByRole("button", { name: /cần bạn/i })).toBeNull();
  expect(within(banner).queryByRole("button", { name: "Cài đặt" })).toBeNull();
  for (const name of ["Thu nhỏ", "Phóng to", "Đóng"]) expect(within(banner).getByRole("button", { name })).toBeInTheDocument();
  expect(banner.querySelector(".gsearch")).toBeNull();
});

// S-SH-6 (M27-T03): "+" opens the new-tab menu, not the palette, with the keyboard in its search field
test("plus_opens_the_new_tab_menu_with_its_placeholder", async () => {
  const { banner } = await bar();
  act(() => useUi.getState().openSession("s-a1"));
  fireEvent.click(within(banner).getByRole("button", { name: "Tab mới" }));
  const menu = await screen.findByRole("menu", { name: "Tab mới" });
  expect(within(menu).getByPlaceholderText("Tìm tab đang mở, tệp, agent…")).toHaveFocus();
  expect(useUi.getState().paletteOpen).toBe(false);
  expect(useUi.getState().createDialog.open).toBe(false);
});

// S-SH-1: the search field is gone; the commands menu (M22-T01m) opens the palette and names its key
test("commands_menu_opens_the_palette", async () => {
  const { banner, user } = await bar();
  await user.click(within(banner).getByRole("button", { name: "Thêm lệnh và thao tác" }));
  const palette = screen.getByRole("menuitem", { name: "Bảng lệnh" });
  expect(palette).toHaveTextContent("Ctrl+K");
  await user.click(palette);
  await waitFor(() => expect(useUi.getState().paletteOpen).toBe(true));
});

// S-SH-1: one drag region for the whole bar; the tabs and the buttons are the controls Tauri's drag script skips
test("drag_region_is_deep_and_the_tabs_are_buttons", async () => {
  const { banner } = await bar();
  await act(async () => { useUi.getState().openSession("s-run"); await new Promise(resolve => setTimeout(resolve, 0)); });
  expect(banner).toHaveAttribute("data-tauri-drag-region", "deep");
  const list = within(banner).getByRole("tablist");
  // a focusable tablist would count as a control and stop the drag
  expect(list).not.toHaveAttribute("tabindex");
  for (const tab of within(list).getAllByRole("tab")) expect(tab.tagName).toBe("BUTTON");
});
