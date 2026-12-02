import { act, fireEvent, screen, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { t } from "../../i18n";
import { renderWithApi } from "../../test/render";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { Palette } from "../palette/Palette";
import { appActions } from "../palette/appActions";
import { AppMenu } from "./AppMenu";

const ids = ["new", "addProject", "split", "open-database", "settings", "reload-window", "quit"];
// S-SH-8, S-UX-8
test("menu_lists_the_actions_with_live_key_hints", async () => {
  const { api } = renderWithApi(<AppMenu />);
  const settings = await api.settingsGet();
  act(() => useSettings.getState().set({ ...settings, shortcuts: { ...settings.shortcuts, bindings: { create: ["Ctrl+Alt+N"], "open-database": [] } } }));
  fireEvent.click(screen.getByRole("button", { name: "Menu" }));
  const menu = screen.getByRole("menu");
  expect(within(menu).getAllByRole("menuitem").map(row => row.querySelector(".menu-label")?.textContent)).toEqual(ids.map(id => appActions(t).find(a => a.id === id)!.title));
  expect(within(menu).getAllByRole("separator")).toHaveLength(3);
  expect(within(menu).getByRole("menuitem", { name: /Phiên mới/ })).toHaveTextContent("Ctrl+Alt+N");
  expect(within(menu).getByRole("menuitem", { name: /Cơ sở dữ liệu/ }).querySelector("kbd")).toBeNull();
  fireEvent.keyDown(menu, { key: "Escape" });
  expect(screen.getByRole("button", { name: "Menu" })).toHaveFocus();
});
// S-SH-8, S-SE-10
test("menu_quit_runs_the_window_close_flow", () => {
  const { api } = renderWithApi(<AppMenu />);
  fireEvent.click(screen.getByRole("button", { name: "Menu" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Thoát" }));
  expect(api.calls.filter(call => call.name === "windowClose")).toHaveLength(1);
  expect(api.calls.some(call => call.name === "appQuitForce")).toBe(false);
});
// S-SH-8: shared metadata feeds the rendered menu and all seven palette search results.
test("palette_and_menu_read_one_action_list", () => {
  renderWithApi(<><AppMenu /><Palette /></>);
  const actions = appActions(t);
  expect(new Set(actions.filter(a => a.menuGroup !== undefined).map(a => a.id))).toEqual(new Set(ids));
  act(() => useUi.getState().setPaletteOpen(true));
  for (const id of ids) {
    const action = actions.find(a => a.id === id)!;
    fireEvent.change(screen.getByRole("combobox"), { target: { value: action.title } });
    expect(screen.getAllByRole("option").some(row => row.textContent?.includes(action.title))).toBe(true);
  }
});
