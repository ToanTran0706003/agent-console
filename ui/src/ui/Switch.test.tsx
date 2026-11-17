import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { expect, test, vi } from "vitest";
import { Switch } from "./Switch";

test("Space and click toggle a labelled switch and update aria-checked", async () => {
  function Example() {
    const [checked, setChecked] = useState(false);
    return <Switch aria-label="Notifications" checked={checked} onCheckedChange={setChecked} />;
  }
  const user = userEvent.setup();
  render(<Example />);
  const control = screen.getByRole("switch", { name: "Notifications" });
  expect(control).toHaveAttribute("aria-checked", "false");
  await user.tab();
  expect(control).toHaveFocus();
  await user.keyboard(" ");
  expect(control).toHaveAttribute("aria-checked", "true");
  await user.click(control);
  expect(control).toHaveAttribute("aria-checked", "false");
});

test("a disabled switch cannot toggle and never submits its surrounding form", async () => {
  const changed = vi.fn(), submitted = vi.fn(e => e.preventDefault());
  const user = userEvent.setup();
  const { rerender } = render(<form onSubmit={submitted}><Switch aria-label="Notifications" checked disabled onCheckedChange={changed} /></form>);
  const control = screen.getByRole("switch");
  await user.click(control);
  expect(changed).not.toHaveBeenCalled();
  rerender(<form onSubmit={submitted}><Switch aria-label="Notifications" checked onCheckedChange={changed} /></form>);
  await user.click(control);
  expect(changed).toHaveBeenCalledWith(false);
  expect(submitted).not.toHaveBeenCalled();
});

test("a label can name a switch and compact styling is opt-in", () => {
  render(<><label htmlFor="switch">Notifications</label><Switch id="switch" checked={false} onCheckedChange={() => {}} compact /></>);
  expect(screen.getByLabelText("Notifications")).toHaveClass("switch", "switch-compact");
});
