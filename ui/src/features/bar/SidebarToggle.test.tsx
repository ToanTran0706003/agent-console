import { fireEvent, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { FakeApi } from "../../ipc/fake";
import { useSettings } from "../../state/settings";
import { sidebarIsCollapsed, useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { SidebarToggle } from "./SidebarToggle";

const toggle = () => screen.getByRole("button", { name: "Thanh bên" });

// S-SH-8: the toggle does what Ctrl B does, and says whether the sidebar is shown
test("sidebar_toggle_does_what_ctrl_b_does", async () => {
  const { user } = renderWithApi(<SidebarToggle />);
  expect(toggle()).toHaveAttribute("aria-pressed", "true");
  expect(sidebarIsCollapsed(useUi.getState())).toBe(false);
  await user.click(toggle());
  expect(sidebarIsCollapsed(useUi.getState())).toBe(true);
  expect(toggle()).toHaveAttribute("aria-pressed", "false");
  await user.click(toggle());
  expect(sidebarIsCollapsed(useUi.getState())).toBe(false);
});

// S-SH-8, S-UX-8: the tooltip names the action and the live binding of Ctrl B
test("sidebar_toggle_tooltip_names_the_live_binding", async () => {
  const api = new FakeApi();
  api.seed.settings.shortcuts = { bindings: { sidebar: ["Ctrl+Alt+B"] }, terminal_policy: "app_first" };
  renderWithApi(<SidebarToggle />, api);
  useSettings.getState().set(await api.settingsGet());
  fireEvent.pointerEnter(toggle().parentElement!, { pointerType: "mouse" });
  const tip = await screen.findByRole("tooltip", {}, { timeout: 5000 });
  expect(tip).toHaveTextContent("Thu gọn");
  expect(tip).toHaveTextContent("Ctrl+Alt+B");
});
