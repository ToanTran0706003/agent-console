import { fireEvent, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { renderWithApi } from "../../../test/render";
import { setLanguage } from "../../../i18n";
import { ColorField } from "./ColorField";
import { NumberField } from "./NumberField";
import { SearchableSelect } from "./SearchableSelect";
import { Segmented } from "./Segmented";

// S-SE-2
it("S-SE-2 NumberField commits on blur/Enter, clamps, rejects unsafe integers and reverts invalid drafts", () => {
  const change = vi.fn();
  renderWithApi(<NumberField id="n" label="Number" value={5} min={1} max={10} integer onChange={change} />);
  const field = screen.getByLabelText("Number");
  fireEvent.change(field, { target: { value: "99" } });
  expect(change).not.toHaveBeenCalled();
  fireEvent.keyDown(field, { key: "Enter" });
  expect(change).toHaveBeenLastCalledWith(10);
  fireEvent.change(field, { target: { value: "-2" } });
  fireEvent.blur(field);
  expect(change).toHaveBeenLastCalledWith(1);
  change.mockClear();
  for (const value of ["1.5", "9007199254740992", ""]) {
    fireEvent.change(field, { target: { value } });
    fireEvent.blur(field);
    expect(field).toHaveValue(5);
    expect(change).not.toHaveBeenCalled();
  }
});

// S-SE-2
it("S-SE-2 NumberField can clear and associates its default description", () => {
  const clear = vi.fn();
  setLanguage("en");
  renderWithApi(<NumberField id="n" label="Number" value={5} defaultValue={5} onChange={vi.fn()} onClear={clear} clearOnZero />);
  const field = screen.getByLabelText("Number");
  expect(field).toHaveAccessibleDescription("Default: 5");
  fireEvent.change(field, { target: { value: "0" } });
  fireEvent.blur(field);
  expect(clear).toHaveBeenCalledOnce();
  expect(field).toHaveValue(null);
});

// S-SE-2
it("S-SE-2 ColorField normalizes short hex and reverts an invalid colour", () => {
  const change = vi.fn();
  renderWithApi(<ColorField id="color" label="Colour" value="#AABBCC" fallback="#ffffff" onChange={change} />);
  const field = screen.getByRole("textbox", { name: "Colour" });
  fireEvent.change(field, { target: { value: "invalid" } });
  fireEvent.blur(field);
  expect(field).toHaveValue("#aabbcc");
  expect(change).not.toHaveBeenCalled();
  fireEvent.change(field, { target: { value: "#ABC" } });
  fireEvent.keyDown(field, { key: "Enter" });
  expect(change).not.toHaveBeenCalled();
  fireEvent.change(field, { target: { value: "#123" } });
  fireEvent.blur(field);
  expect(change).toHaveBeenLastCalledWith("#112233");
});

// S-SE-2
it("S-SE-2 SearchableSelect keeps a native select and the current value when filtering accents", async () => {
  setLanguage("en");
  const change = vi.fn();
  const { user } = renderWithApi(<SearchableSelect label="Font" value="a" options={[{ value: "a", label: "Current" }, { value: "b", label: "Phông chữ" }, { value: "c", label: "Other" }]} onChange={change} />);
  await user.type(screen.getByRole("textbox", { name: "Search Font options" }), "phong chu");
  const select = screen.getByRole("combobox", { name: "Font" });
  expect(select.tagName).toBe("SELECT");
  expect(select).toHaveValue("a");
  expect(screen.getAllByRole("option")).toHaveLength(2);
  await user.selectOptions(select, "b");
  expect(change).toHaveBeenLastCalledWith("b");
});

// S-SE-2
it("S-SE-2 Segmented exposes radios with one tab stop and arrow navigation skips disabled choices", () => {
  const change = vi.fn();
  renderWithApi(<Segmented label="Choice" value="a" options={[{ value: "a", label: "A" }, { value: "b", label: "B", disabled: true }, { value: "c", label: "C" }]} onChange={change} />);
  const first = screen.getByRole("radio", { name: "A" });
  expect(first).toHaveAttribute("aria-checked", "true");
  expect(first).toHaveAttribute("tabindex", "0");
  expect(screen.getByRole("radio", { name: "C" })).toHaveAttribute("tabindex", "-1");
  fireEvent.keyDown(first, { key: "ArrowRight" });
  expect(change).toHaveBeenLastCalledWith("c");
  expect(screen.getByRole("radio", { name: "C" })).toHaveFocus();
});
