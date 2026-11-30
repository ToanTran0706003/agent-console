import { act, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { Palette } from "./Palette";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";

// S-VI-4
test("palette_marks_selected_option", async () => {
  const { user } = renderWithApi(<Palette />);
  act(() => useUi.getState().setPaletteOpen(true));
  const mark = () => screen.getByRole("option", { selected: true }).querySelector(".palette-mark");
  expect(mark()).not.toBeNull();
  expect(mark()).toHaveTextContent("›");
  expect(mark()).toHaveAttribute("aria-hidden", "true");
  await user.keyboard("{ArrowDown}");
  expect(mark()).toHaveTextContent("›");
  expect(document.querySelectorAll('.palette-mark[data-selected="true"]')).toHaveLength(1);
  expect(screen.getByRole("combobox")).toHaveFocus();
});
