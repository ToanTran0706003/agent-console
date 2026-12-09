import { act, fireEvent, screen, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { TitleBar } from "../../app/TitleBar";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { useTabs } from "../../state/tabs";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { Palette } from "./Palette";

const query = (value: string) => fireEvent.change(screen.getByRole("combobox"), { target: { value } });

// S-SH-6 (M27-T03): the palette's "Tab mới" action closes the palette and opens the new-tab menu under "+"
test("the_new_tab_palette_action_opens_the_new_tab_menu", async () => {
  renderWithApi(<><TitleBar /><Palette /></>);
  act(() => useUi.getState().setPaletteOpen(true));
  query("tab moi");
  fireEvent.click(screen.getByRole("option", { name: "Tab mới · Thao tác" }));
  expect(useUi.getState().paletteOpen).toBe(false);
  const menu = await screen.findByRole("menu", { name: "Tab mới" });
  expect(within(menu).getByRole("combobox")).toHaveFocus();
});

// S-SH-7: the palette cannot bypass the unpin-first rule.
test("the_palette_hides_close_tab_for_a_pinned_tab", async () => {
  const api = new FakeApi();
  renderWithApi(<Palette />, api);
  await act(async () => {
    await useSessions.getState().load(api);
    useUi.getState().openSession("s-run");
    useUi.getState().setPaletteOpen(true);
  });
  query("dong tab");
  expect(screen.getByRole("option", { name: "Đóng tab · Thao tác" })).toBeInTheDocument();
  act(() => useTabs.getState().pin("s-run", true));
  expect(screen.queryByRole("option", { name: "Đóng tab · Thao tác" })).toBeNull();
});
