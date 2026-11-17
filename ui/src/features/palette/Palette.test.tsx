import { act, screen, within } from "@testing-library/react";
import { expect, test } from "vitest";
import App from "../../app/App";
import { t } from "../../i18n";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { anyOpen } from "../../ui/overlay";
import { Palette } from "./Palette";

async function open() {
  const result = renderWithApi(<App />);
  await screen.findByRole("button", { name: new RegExp(t("titlebar.search")) });
  await result.user.keyboard("{Control>}k{/Control}");
  return { ...result, input: screen.getByRole("combobox") };
}

test("ctrl_k_opens_and_enter_runs_selected", async () => {
  const { user, input } = await open();
  expect(input).toHaveFocus();
  expect(input).toHaveAttribute("aria-controls", screen.getByRole("listbox").id);
  await user.type(input, "thong bao");
  await user.keyboard("{Enter}");
  expect(useUi.getState()).toMatchObject({ view: "settings", settingsSection: "notifications", paletteOpen: false });
  expect(anyOpen()).toBe(false);
});

test("arrow_keys_wrap", async () => {
  const { user, input } = await open();
  const rows = screen.getAllByRole("option");
  await user.keyboard("{ArrowUp}");
  expect(rows.at(-1)).toHaveAttribute("aria-selected", "true");
  await user.keyboard("{ArrowDown}");
  expect(rows[0]).toHaveAttribute("aria-selected", "true");
  await user.keyboard("{ArrowDown}");
  expect(rows[1]).toHaveAttribute("aria-selected", "true");
  await user.type(input, "thong bao");
  expect(screen.getAllByRole("option")[0]).toHaveAttribute("aria-selected", "true");
});

test("esc_closes_and_ctrl_n_blocked_while_open", async () => {
  const { user } = await open();
  expect(anyOpen()).toBe(true);
  await user.keyboard("{Control>}n{/Control}");
  expect(useUi.getState().createDialog.open).toBe(false);
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("combobox")).not.toBeInTheDocument();
  expect(anyOpen()).toBe(false);
});

test("search_pill_obeys_overlay_guard_and_ctrl_k_works_in_input", async () => {
  const { user } = renderWithApi(<App />);
  const pill = await screen.findByRole("button", { name: new RegExp(t("titlebar.search")) });
  await user.keyboard("{Control>}n{/Control}");
  const box = within(screen.getByRole("dialog")).getByPlaceholderText(t("create.phSmart"));
  await user.click(box);
  await user.keyboard("{Control>}k{/Control}");
  await user.click(pill);
  expect(useUi.getState().paletteOpen).toBe(false);
  await user.keyboard("{Escape}");
  await user.click(pill);
  expect(screen.getByRole("combobox")).toHaveFocus();
  await user.keyboard("{Escape}");
  expect(pill).toHaveFocus();
});

test("hover_selects_click_runs_and_create_preserves_query", async () => {
  const { user, input } = await open();
  await user.type(input, "  new workspace ");
  const row = screen.getAllByRole("option").at(-1)!;
  await user.hover(row);
  expect(row).toHaveAttribute("aria-selected", "true");
  await user.click(row);
  expect(useUi.getState()).toMatchObject({ paletteOpen: false, createDialog: { open: true, name: "new workspace" } });
});

test("session_and_project_rows_navigate", async () => {
  const { user, input } = await open();
  await user.type(input, "day nhanh len remote");
  await user.keyboard("{Enter}");
  expect(useUi.getState().currentSessionId).toBe("s-perm");
  // Open from a focused text field outside overlays.
  const field = document.createElement("input");
  document.body.append(field);
  field.focus();
  await user.keyboard("{Control>}k{/Control}");
  field.remove();
  await user.type(screen.getByRole("combobox"), "Project C");
  await user.click(screen.getByRole("option", { name: /Project C.*C:\\/ }));
  expect(useUi.getState().openProjects.has("c")).toBe(true);
  expect(useUi.getState().sidebarCollapsed).toBe(false);
});

test("empty_palette_and_backdrop_close", async () => {
  renderWithApi(<Palette />);
  act(() => useUi.getState().setPaletteOpen(true));
  // The actions group is always present, so an empty query never shows palette.empty.
  expect(screen.queryByText(t("palette.empty"))).toBeNull();
  const dialog = screen.getByRole("dialog");
  const { default: userEvent } = await import("@testing-library/user-event");
  await userEvent.click(dialog.parentElement!);
  expect(useUi.getState().paletteOpen).toBe(false);
});
