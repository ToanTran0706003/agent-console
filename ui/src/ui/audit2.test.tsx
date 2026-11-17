import { render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { Modal } from "./Modal";

// UI_AUDIT_2 A3: opening a dialog put focus (and its "Close" tooltip) on the X instead of the first field
test("a dialog opens with focus on its first control, not on the close button", () => {
  render(<Modal title="Create" closeLabel="Close" onClose={() => {}}><input aria-label="Name" /></Modal>);
  expect(screen.getByRole("textbox", { name: "Name" })).toHaveFocus();
});
