import { act, fireEvent, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { useUi, sidebarIsCollapsed } from "../../state/ui";
import { useNav } from "../../state/nav";
import { useTabs } from "../../state/tabs";
import { useSettings } from "../../state/settings";
import { renderWithApi } from "../../test/render";
import { NavButtons, useNavKeys } from "./NavButtons";
import { SidebarToggle } from "./SidebarToggle";

// S-SH-8
test("sidebar_toggle_does_what_ctrl_b_does", () => {
  useUi.setState({ view: "chat", sidebarCollapsed: false, sidebarNarrow: false, sidebarPinnedOpen: false });
  renderWithApi(<SidebarToggle />);
  const toggle = screen.getByRole("button", { name: "Ẩn / hiện thanh bên" });
  expect(toggle).toHaveAttribute("aria-pressed", "true");
  fireEvent.click(toggle);
  expect(sidebarIsCollapsed(useUi.getState())).toBe(true);
  expect(toggle).toHaveAccessibleName("Ẩn / hiện thanh bên");
  expect(toggle).toHaveAttribute("aria-pressed", "false");
  act(() => useUi.setState({ sidebarNarrow: true, sidebarPinnedOpen: false }));
  fireEvent.click(screen.getByRole("button", { name: "Ẩn / hiện thanh bên" }));
  expect(sidebarIsCollapsed(useUi.getState())).toBe(false);
  expect(toggle).toHaveAccessibleName("Ẩn / hiện thanh bên");
  expect(toggle).toHaveAttribute("aria-pressed", "true");
});

function Navigation() {
  useNavKeys();
  return <NavButtons />;
}
async function navigation() {
  const api = new FakeApi();
  useTabs.getState().reset();
  useNav.getState().reset();
  const result = renderWithApi(<Navigation />, api);
  await act(() => useSessions.getState().load(api));
  act(() => { useUi.getState().openSession("s-run"); useUi.getState().openSession("s-wait"); });
  return result;
}

// S-SH-5
test("back_and_forward_buttons_disable_at_the_ends_and_name_the_target", async () => {
  await navigation();
  const title = useSessions.getState().byId["s-run"]!.title;
  fireEvent.click(screen.getByRole("button", { name: `Quay lại: ${title}` }));
  expect(useUi.getState().currentSessionId).toBe("s-run");
  expect(screen.getByRole("button", { name: /^Quay lại/ })).toBeDisabled();
  fireEvent.click(screen.getByRole("button", { name: /^Tiến tới/ }));
  expect(useUi.getState().currentSessionId).toBe("s-wait");
  expect(screen.getByRole("button", { name: /^Tiến tới/ })).toBeDisabled();
  expect(useNav.getState().history).toEqual(["s-run", "s-wait"]);
});

// S-SH-5
test("mouse_back_and_forward_navigate_except_over_a_terminal", async () => {
  const { unmount } = await navigation();
  fireEvent.mouseUp(document.body, { button: 3 });
  expect(useUi.getState().currentSessionId).toBe("s-run");
  const terminal = document.createElement("div");
  terminal.className = "term-host";
  document.body.append(terminal);
  fireEvent.mouseUp(terminal, { button: 4 });
  expect(useUi.getState().currentSessionId).toBe("s-run");
  terminal.remove();
  fireEvent.mouseUp(document.body, { button: 4 });
  expect(useUi.getState().currentSessionId).toBe("s-wait");
  unmount();
  fireEvent.mouseUp(document.body, { button: 3 });
  expect(useUi.getState().currentSessionId).toBe("s-wait");
});

// S-SH-5: Settings returns to its opener without consuming tab history.
test("mouse_back_in_settings_closes_settings", async () => {
  await navigation();
  act(() => useUi.getState().openSettings());
  const history = useNav.getState().history;
  fireEvent.mouseUp(document.body, { button: 4 });
  expect(useUi.getState().view).toBe("settings");
  fireEvent.mouseUp(document.body, { button: 3 });
  expect(useUi.getState().view).toBe("chat");
  expect(useUi.getState().currentSessionId).toBe("s-wait");
  expect(useNav.getState().history).toEqual(history);
});

// S-SH-5, S-GL-4: saved navigation keys follow the mouse rule and leave terminal keys alone.
test("bound_back_in_settings_closes_settings_and_ignores_a_terminal", async () => {
  const { api } = await navigation();
  const settings = await api.settingsGet();
  act(() => useSettings.getState().set({ ...settings, shortcuts: {
    ...settings.shortcuts, bindings: { "nav-back": ["ctrl+alt+arrowleft"], "nav-forward": ["ctrl+alt+arrowright"] },
  } }));
  act(() => useUi.getState().openSettings());
  fireEvent.keyDown(window, { key: "ArrowRight", ctrlKey: true, altKey: true });
  expect(useUi.getState().view).toBe("settings");
  fireEvent.keyDown(window, { key: "ArrowLeft", ctrlKey: true, altKey: true });
  expect(useUi.getState().view).toBe("chat");
  expect(useUi.getState().currentSessionId).toBe("s-wait");
  const terminal = document.createElement("div");
  terminal.className = "term-host";
  document.body.append(terminal);
  fireEvent.keyDown(terminal, { key: "ArrowLeft", ctrlKey: true, altKey: true });
  expect(useUi.getState().currentSessionId).toBe("s-wait");
  terminal.remove();
});
