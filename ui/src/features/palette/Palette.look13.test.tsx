import { act, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { Palette } from "./Palette";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import css from "./palette.css?raw";

// S-VI-4
test("palette_fills_selected_option_without_a_mark", async () => {
  const { user } = renderWithApi(<Palette />);
  act(() => useUi.getState().setPaletteOpen(true));
  const mark = () => screen.getByRole("option", { selected: true }).querySelector(".palette-mark");
  expect(mark()).toBeNull();
  const before = screen.getByRole("option", { selected: true });
  await user.keyboard("{ArrowDown}");
  expect(mark()).toBeNull();
  expect(screen.getByRole("option", { selected: true })).not.toBe(before);
  expect(css).toMatch(/\.palette-row\[aria-selected="true"\][^{]*\{[^}]*background:\s*var\(--selection-fill\)/);
  expect(screen.getByRole("combobox")).toHaveFocus();
});
