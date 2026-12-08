import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { useSettings } from "../../state/settings";
import { renderWithApi } from "../../test/render";
import { StatusBar } from "./StatusBar";

const label = "Hiện trên thanh trạng thái";

// S-UX-9
test("right_click_opens_the_show_hide_menu_and_saves", async () => {
  const { api, user } = renderWithApi(<StatusBar />);
  const loaded = await api.settingsGet();
  act(() => useSettings.getState().set({ ...loaded, statusbar: { ...loaded.statusbar, usage_display: "remaining" } }));
  const bar = screen.getByRole("contentinfo");

  for (const [name, key] of [["Claude", "show_claude"], ["Codex", "show_codex"], ["CPU · RAM", "show_monitor"]] as const) {
    fireEvent.contextMenu(bar, { clientX: 350, clientY: 800 });
    const menu = within(screen.getByRole("menu", { name: label }));
    expect(menu.getAllByRole("menuitemradio")).toHaveLength(3);
    const row = menu.getByRole("menuitemradio", { name, checked: true });
    await user.click(row);
    await waitFor(() => expect(useSettings.getState().settings?.statusbar[key]).toBe(false));
  }
  expect((await api.settingsGet()).statusbar).toEqual({
    show_claude: false, show_codex: false, show_monitor: false, usage_display: "remaining",
  });
  fireEvent.contextMenu(bar);
  expect(within(screen.getByRole("menu", { name: label })).getAllByRole("menuitemradio", { checked: false })).toHaveLength(3);
});

// S-UX-9
test.each([{ key: "F10", shiftKey: true }, { key: "ContextMenu" }])("$key opens the visibility menu and Escape restores segment focus", async keys => {
  const { user } = renderWithApi(<StatusBar />);
  const chip = screen.getByRole("button", { name: /tài khoản Claude/ });
  act(() => chip.focus());
  fireEvent.keyDown(chip, keys);
  const menu = screen.getByRole("menu", { name: label });
  expect(within(menu).getByRole("menuitemradio", { name: "Claude" })).toHaveFocus();
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("menu", { name: label })).toBeNull();
  expect(chip).toHaveFocus();
});

test("overlapping_menu_saves_preserve_both_visibility_changes", async () => {
  const { api, user } = renderWithApi(<StatusBar />);
  const save = api.settingsSet.bind(api);
  let finishFirst!: () => void;
  const first = new Promise<void>(resolve => { finishFirst = resolve; });
  vi.spyOn(api, "settingsSet").mockImplementationOnce(async patch => {
    await first;
    return save(patch);
  });
  const bar = screen.getByRole("contentinfo");

  try {
    fireEvent.contextMenu(bar);
    await user.click(screen.getByRole("menuitemradio", { name: "Claude" }));
    fireEvent.contextMenu(bar);
    await user.click(screen.getByRole("menuitemradio", { name: "Codex" }));
  } finally {
    finishFirst();
  }

  await waitFor(async () => expect((await api.settingsGet()).statusbar).toMatchObject({ show_claude: false, show_codex: false }));
});

test("hiding_the_focused_segment_leaves_focus_on_the_bar", async () => {
  const { user } = renderWithApi(<StatusBar />);
  const chip = screen.getByRole("button", { name: /tài khoản Claude/ });
  act(() => chip.focus());
  fireEvent.keyDown(chip, { key: "F10", shiftKey: true });
  await user.keyboard("{Enter}");
  await waitFor(() => expect(chip).not.toBeInTheDocument());
  await waitFor(() => expect(screen.getByRole("button", { name: /Giữ máy thức/ })).toHaveFocus());
});
