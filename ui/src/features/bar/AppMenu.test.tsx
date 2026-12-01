import { screen, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { t } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { appActions } from "../palette/appActions";
import { AppMenu } from "./AppMenu";

async function menuApp(configure?: (api: FakeApi) => void) {
  const api = new FakeApi();
  configure?.(api);
  const result = renderWithApi(<AppMenu />, api);
  await useSessions.getState().load(api);
  useSettings.getState().set(await api.settingsGet());
  const open = async () => {
    await result.user.click(screen.getByRole("button", { name: "Menu" }));
    return screen.getByRole("menu");
  };
  return { ...result, api, open };
}
const label = (item: HTMLElement) => item.querySelector(".menu-label")!.textContent;
const hint = (item: HTMLElement) => item.querySelector(".kbd")?.textContent;

// S-SH-8: the menu lists the application's actions, each with the key it has now
test("menu_lists_the_actions_with_live_key_hints", async () => {
  const { open } = await menuApp();
  const items = within(await open()).getAllByRole("menuitem");
  expect(items.map(label)).toEqual(["Phiên mới", "Thêm dự án", "Xem song song", "Mở Cơ sở dữ liệu", "Cài đặt", "Tải lại cửa sổ", "Thoát"]);
  expect(hint(items[0]!)).toBe("Ctrl+N");
  expect(hint(items[3]!)).toBe("Ctrl+Shift+D");
  expect(hint(items[2]!)).toBeUndefined();
});

// S-SH-8, S-UX-8: a rebinding shows in the menu
test("menu_key_hints_follow_a_rebinding", async () => {
  const { open } = await menuApp(api => { api.seed.settings.shortcuts = { bindings: { create: ["Ctrl+Alt+N"] }, terminal_policy: "app_first" }; });
  const items = within(await open()).getAllByRole("menuitem");
  expect(hint(items[0]!)).toBe("Ctrl+Alt+N");
});

// S-SH-8: each item is the action of that name
test("menu_items_run_the_actions", async () => {
  const { user, open } = await menuApp();
  const pick = async (name: string) => user.click(within(await open()).getByRole("menuitem", { name: new RegExp(name) }));
  await pick("Phiên mới");
  expect(useUi.getState().createDialog.open).toBe(true);
  await pick("Xem song song");
  expect(useUi.getState().view).toBe("grid");
  await pick("Mở Cơ sở dữ liệu");
  expect(useUi.getState().view).toBe("db");
  await pick("Cài đặt");
  expect(useUi.getState().view).toBe("settings");
});

// S-SH-8: Thoát is the window's close button: its own flow asks about running work
test("menu_quit_runs_the_window_close_flow", async () => {
  const { user, api, open } = await menuApp();
  await user.click(within(await open()).getByRole("menuitem", { name: /Thoát/ }));
  expect(api.calls.map(call => call.name)).toContain("windowClose");
});

// S-SH-8: the palette and the menu read one list, so an action cannot be in one and not the other
test("palette_and_menu_read_one_action_list", () => {
  const ids = appActions(t).map(action => action.id);
  expect(new Set(ids).size).toBe(ids.length);
  for (const id of ["new", "addProject", "split", "open-database", "settings", "reload-window", "quit"]) expect(ids).toContain(id);
});
