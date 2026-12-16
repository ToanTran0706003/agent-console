import { fireEvent, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { renderWithApi } from "../../../test/render";
import { setLanguage } from "../../../i18n";
import { ColorField } from "./ColorField";
import { NumberField } from "./NumberField";
import { SearchableSelect } from "./SearchableSelect";
import { Segmented } from "./Segmented";
import { Disclosure } from "./Disclosure";
import { SettingsRow } from "./SettingsRow";
import settingsCss from "../../../ui/settings.css?raw";
import primitiveCss from "../../../ui/primitives.css?raw";

// S-SE-2: icon errors use the shared pattern, including outside settings-control.
it("icon error lines share flex alignment and gap in every container", () => {
  expect(settingsCss).toMatch(/\.settings-error:has\(> \.i\)\s*\{[^}]*display:\s*flex;[^}]*align-items:\s*center;[^}]*gap:\s*(?:4px|var\(--space-1\))/);
  expect(settingsCss).toMatch(/\.settings-error > \.i\s*\{[^}]*flex:\s*none/);
  expect(settingsCss).toMatch(/\.settings-control > \.settings-error\s*\{[^}]*flex-basis:\s*100%/);
});

// S-SE-2
it.each([undefined, "Scale description"])("SettingsRow associates its hint and error with the control (description: %s)", description => {
  renderWithApi(<SettingsRow id="scale" label="Scale" description={description} hint={<kbd>Ctrl 0</kbd>} error="Save failed"><select id="scale"><option>100%</option></select></SettingsRow>);
  const control = screen.getByLabelText("Scale");
  const hint = screen.getByText("Ctrl 0").closest("p")!;
  expect(hint).toHaveClass("settings-description");
  expect(hint.id).toBeTruthy();
  expect(control.getAttribute("aria-describedby")?.split(" ")).toContain(hint.id);
  expect(control).toHaveAccessibleDescription([description, "Ctrl 0", "Save failed"].filter(Boolean).join(" "));
  expect(screen.getByRole("alert").querySelector("svg")).toBeInTheDocument();
});

// S-SE-2
it("S-SE-2 Disclosure has its own full-width header on the label edge and keeps its body mounted", async () => {
  const { user, container } = renderWithApi(<><style>{primitiveCss}{settingsCss}</style><Disclosure title="Advanced"><input aria-label="Nested setting" /></Disclosure></>);
  const toggle = screen.getByRole("button", { name: "Advanced", expanded: false });
  expect(toggle).not.toHaveClass("btn");
  expect(toggle).toHaveClass("settings-disclosure-toggle");
  const style = getComputedStyle(toggle);
  expect(style.display).toBe("flex");
  expect(style.width).toBe("100%");
  expect(style.padding).toBe("12px 0px");
  expect(style.gap).toBe("8px");
  expect(style.fontSize).toBe("14px");
  expect(style.lineHeight).toBe("20px");
  expect(style.fontWeight).toBe("600");
  expect(toggle.querySelector("svg")).toHaveAttribute("width", "14");
  const body = container.querySelector(".settings-disclosure-body")!;
  expect(body.id).toBe(toggle.getAttribute("aria-controls"));
  expect(body).not.toBeVisible();
  expect(body.querySelector("input")).toBeInTheDocument();
  await user.click(toggle);
  expect(toggle).toHaveAttribute("aria-expanded", "true");
  expect(body).toBeVisible();
  await user.click(toggle);
  fireEvent(body, new CustomEvent("settings-target-reveal", { bubbles: true }));
  expect(body).toBeVisible();
});

// S-SE-2
it("S-SE-2 forceOpen disables collapsing without fading the Disclosure header", () => {
  renderWithApi(<><style>{primitiveCss}{settingsCss}</style><Disclosure title="Advanced" forceOpen><p>Invalid setting</p></Disclosure></>);
  const toggle = screen.getByRole("button", { name: "Advanced", expanded: true });
  expect(toggle).toBeDisabled();
  expect(getComputedStyle(toggle).opacity).toBe("1");
  expect(getComputedStyle(toggle).cursor).toBe("default");
  expect(screen.getByText("Invalid setting")).toBeVisible();
});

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
it("S-SE-2 ColorField keeps a 40px swatch and 96px hex input even when primitive CSS loads last", () => {
  const { container } = renderWithApi(<><style>{settingsCss}{primitiveCss}</style><ColorField id="color" label="Colour" value="#aabbcc" fallback="#ffffff" onChange={vi.fn()} /></>);
  const row = container.querySelector("[data-settings-row]")!;
  const swatch = row.querySelector('input[type="color"]')!;
  const hex = screen.getByRole("textbox", { name: "Colour" });
  expect(row.querySelectorAll("input")).toHaveLength(2);
  expect(getComputedStyle(swatch).width).toBe("40px");
  expect(getComputedStyle(hex).width).toBe("96px");
  expect(getComputedStyle(swatch).flex).toBe("0 0 auto");
  expect(getComputedStyle(hex).flex).toBe("0 0 auto");
  expect(getComputedStyle(swatch).height).toBe(getComputedStyle(hex).height);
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

// S-SE-2
it.each(["ArrowRight", "ArrowLeft"])("Segmented keeps a disabled saved choice and allows Tab then %s from the first enabled choice", async key => {
  const change = vi.fn();
  const { user } = renderWithApi(<Segmented label="Choice" value="b" options={[
    { value: "a", label: "A" }, { value: "b", label: "B", disabled: true }, { value: "c", label: "C" }, { value: "d", label: "D" },
  ]} onChange={change} />);
  expect(screen.getByRole("radio", { name: "B" })).toHaveAttribute("aria-checked", "true");
  expect(change).not.toHaveBeenCalled();
  await user.tab();
  expect(screen.getByRole("radio", { name: "A" })).toHaveFocus();
  await user.keyboard(`{${key}}`);
  expect(change).toHaveBeenLastCalledWith(key === "ArrowRight" ? "c" : "d");
  expect(screen.getByRole("radio", { name: key === "ArrowRight" ? "C" : "D" })).toHaveFocus();
});
