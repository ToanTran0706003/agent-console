import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import App from "../../app/App";
import { setLanguage } from "../../i18n";
import { useSessions } from "../../state/sessions";
import { sidebarIsCollapsed, useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import layoutCss from "../../app/layout.css?raw";
import titlebarCss from "../../app/titlebar.css?raw";
import sidebarCss from "../sidebar/sidebar.css?raw";

beforeEach(() => {
  setLanguage("vi");
  useUi.setState({ view: "chat", sidebarCollapsed: false, sidebarNarrow: false, sidebarPinnedOpen: false });
});

async function shell() {
  const view = renderWithApi(<App />);
  await screen.findByText("Xem song song");
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  return { ...view, banner: screen.getByRole("banner"), nav: screen.getByRole("navigation", { name: "Thanh bên" }) };
}
const follows = (before: Element, after: Element) => (before.compareDocumentPosition(after) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
const inOrder = (parts: Element[]) => { for (let i = 1; i < parts.length; i++) expect(follows(parts[i - 1]!, parts[i]!), `part ${i}`).toBe(true); };
/** The app icon, the app menu and the sidebar toggle inside `root`, in that order. */
const chrome = (root: HTMLElement) => [
  within(root).getByRole("img", { name: "Termplex" }),
  within(root).getByRole("button", { name: "Menu" }),
  within(root).getByRole("button", { name: "Ẩn / hiện thanh bên" }),
];

// S-SH-1, S-VI-19 (M22-T01o): with the sidebar open, its top holds the icon, the app menu and the toggle; the bar none of them
test("open_sidebar_starts_with_the_icon_the_app_menu_and_the_toggle", async () => {
  const { banner, nav } = await shell();
  const top = nav.querySelector<HTMLElement>(".sidebar-top")!;
  inOrder(chrome(top));
  expect(top).not.toHaveTextContent("Termplex");
  expect(within(banner).queryByRole("img")).toBeNull();
  expect(within(banner).queryByRole("button", { name: "Menu" })).toBeNull();
  expect(within(banner).queryByRole("button", { name: "Ẩn / hiện thanh bên" })).toBeNull();
  expect(screen.getAllByRole("button", { name: "Menu" })).toHaveLength(1);
  inOrder([within(banner).getByRole("button", { name: /^Quay lại/ }), within(banner).getByRole("tablist")]);
});

// S-SH-1, S-SH-8 (M22-T01o): collapsed, the same three lead the title bar, which then runs over the rail
test("collapsed_sidebar_moves_them_to_the_start_of_the_title_bar", async () => {
  const { banner, nav, user } = await shell();
  await user.click(within(nav).getByRole("button", { name: "Ẩn / hiện thanh bên" }));
  expect(sidebarIsCollapsed(useUi.getState())).toBe(true);
  const parts = chrome(banner);
  expect(banner.firstElementChild).toContainElement(parts[0]!);
  inOrder([...parts, within(banner).getByRole("button", { name: /^Quay lại/ }), within(banner).getByRole("tablist")]);
  expect(nav.querySelector(".sidebar-top")).toBeNull();
  expect(screen.getAllByRole("button", { name: "Menu" })).toHaveLength(1);
  expect(screen.getAllByRole("img", { name: "Termplex" })).toHaveLength(1);
  expect(titlebarCss).toMatch(/\.app\.sidebar-collapsed \.titlebar\s*\{[^}]*grid-column:\s*1\s*\/\s*-1/);
  expect(sidebarCss).toMatch(/\.app\.sidebar-collapsed \.sidebar\s*\{[^}]*grid-row:\s*2\s*\/\s*-1/);
  expect(layoutCss).toMatch(/\.app\s*\{[^}]*--titlebar-height:\s*36px/);
});

// S-SH-8 (M22-T01o): the toggle names Ctrl+B, reopens the sidebar from the bar, and keeps the keyboard focus as it moves
test("the_title_bar_toggle_reopens_the_sidebar_and_names_ctrl_b", async () => {
  const { banner, nav, user } = await shell();
  fireEvent.keyDown(window, { key: "b", ctrlKey: true });
  await waitFor(() => expect(sidebarIsCollapsed(useUi.getState())).toBe(true));
  const toggle = within(banner).getByRole("button", { name: "Ẩn / hiện thanh bên" });
  expect(toggle).toHaveAttribute("aria-pressed", "false");
  act(() => toggle.focus());
  expect(await screen.findByRole("tooltip")).toHaveTextContent("Ẩn / hiện thanh bên (Ctrl+B)");
  await user.keyboard("{Enter}");
  expect(sidebarIsCollapsed(useUi.getState())).toBe(false);
  const moved = within(nav.querySelector<HTMLElement>(".sidebar-top")!).getByRole("button", { name: "Ẩn / hiện thanh bên" });
  expect(moved).toHaveAttribute("aria-pressed", "true");
  expect(moved).toHaveFocus();
  expect(within(banner).queryByRole("button", { name: "Ẩn / hiện thanh bên" })).toBeNull();
});

test("ctrl_b_keeps_focus_on_the_sidebar_toggle_as_it_moves", async () => {
  const { banner, nav, user } = await shell();
  const findToggle = (root: HTMLElement) => within(root).getByRole("button", { name: "Ẩn / hiện thanh bên" });
  act(() => findToggle(nav).focus());
  await user.keyboard("{Control>}b{/Control}");
  expect(findToggle(banner)).toHaveFocus();
  await user.keyboard("{Control>}b{/Control}");
  expect(findToggle(nav)).toHaveFocus();
});

// S-VI-19 (M22-T01o): the bundled app icon at both resolutions; it drags the window, the buttons beside it do not
test("the_icon_is_the_bundled_app_icon_and_only_the_gaps_drag", async () => {
  const { nav } = await shell();
  const icon = within(nav).getByRole("img", { name: "Termplex" });
  expect(icon.getAttribute("src")).toMatch(/32x32\.png$/);
  expect(icon.getAttribute("srcset")).toMatch(/32x32\.png 32w, \S*64x64\.png 64w$/);
  expect(icon).toHaveAttribute("sizes", "20px");
  expect(icon).toHaveAttribute("width", "20");
  expect(icon).toHaveAttribute("height", "20");
  expect(icon).toHaveAttribute("draggable", "false");
  const top = nav.querySelector(".sidebar-top")!;
  expect(top).toHaveAttribute("data-tauri-drag-region", "deep");
  for (const button of top.querySelectorAll("button")) expect(button).not.toHaveAttribute("data-tauri-drag-region");
  // each button is reachable from the keyboard and has a name
  for (const button of top.querySelectorAll("button")) {
    expect(button).not.toHaveAttribute("tabindex", "-1");
    expect(button).toHaveAccessibleName();
  }
});
