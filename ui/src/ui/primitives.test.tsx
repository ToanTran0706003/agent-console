import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, test } from "vitest";
import base from "../styles/base.css?raw";
import fonts from "../styles/fonts.css?raw";
import tokens from "../styles/tokens.css?raw";
import { Icon } from "./Icon";
import css from "./primitives.css?raw";
import { Switch } from "./Switch";

let stylesheet: HTMLStyleElement;
beforeEach(() => {
  stylesheet = document.createElement("style");
  stylesheet.textContent = tokens + base.replace(/@import[^;]+;/g, "") + css;
  document.head.appendChild(stylesheet);
});
afterEach(() => {
  stylesheet.remove();
  delete document.documentElement.dataset.theme;
});

test.each(["light", "dark"])("%s: primitive sizes, focus and disabled states are computed from the theme", theme => {
  document.documentElement.dataset.theme = theme;
  render(<>
    <button className="btn">Default</button><button className="btn btn-sm">Small</button>
    <button className="btn btn-xs">Extra small</button><button className="btn btn-lg">Large</button>
    <button className="btn btn-icon-sm" aria-label="Copy"><Icon name="copy" /></button>
    <button className="btn btn-outline">Outline</button><button className="btn" disabled>Disabled</button>
    <div className="tabs" role="tablist"><button role="tab" aria-selected="true">Selected</button></div>
    <Switch aria-label="Notifications" checked={false} onCheckedChange={() => {}} />
  </>);
  for (const [name, height] of [["Default", "36px"], ["Small", "32px"], ["Extra small", "24px"], ["Large", "40px"], ["Copy", "32px"]]) {
    expect(getComputedStyle(screen.getByRole("button", { name })).height).toBe(height);
  }
  expect(getComputedStyle(screen.getByRole("button", { name: "Default" })).borderRadius).toBe("8px");
  expect(getComputedStyle(screen.getByRole("button", { name: "Copy" })).width).toBe("32px");
  for (const control of [screen.getByRole("button", { name: "Default" }), screen.getByRole("button", { name: "Outline" }), screen.getByRole("tab")]) {
    act(() => control.focus());
    const style = getComputedStyle(control);
    expect(style.boxShadow).toContain("3px");
    // --ring, 3:1 on every surface it is drawn on (UI_AUDIT_3: was #8c8c8c / #737373, 2.80 and 2.19:1 on selected rows)
    expect(style.borderTopColor).toBe(theme === "light" ? "rgb(128, 128, 128)" : "rgb(148, 148, 148)");
  }
  const disabled = getComputedStyle(screen.getByRole("button", { name: "Disabled" }));
  expect(disabled.opacity).toBe("0.5");
  expect(disabled.pointerEvents).toBe("none");
  const track = screen.getByRole("switch");
  expect(getComputedStyle(track).width).toBe("32px");
  expect(getComputedStyle(track).height).toBe("18px");
  expect(getComputedStyle(track.firstElementChild!).width).toBe("14px");
});

test.each(["light", "dark"])("%s: select remains native, 36px, keyboard-operable and free of OS appearance", async theme => {
  document.documentElement.dataset.theme = theme;
  const user = userEvent.setup();
  render(<label>Language<span className="select-wrap"><select className="select" defaultValue="vi"><option value="vi">Vietnamese</option><option value="en">English</option></select></span></label>);
  const select = screen.getByRole("combobox", { name: "Language" });
  expect(select.tagName).toBe("SELECT");
  expect(getComputedStyle(select).height).toBe("36px");
  expect(getComputedStyle(select).appearance).toBe("none");
  await user.selectOptions(select, "en");
  expect(select).toHaveValue("en");
});

test("loading replaces the existing icon with a spinner while keeping the label visible", () => {
  render(<button className="btn" disabled aria-busy="true"><Icon name="copy" /><span>Copy path</span></button>);
  const icon = screen.getByRole("button").querySelector("svg")!;
  expect(getComputedStyle(icon).visibility).toBe("visible");
  expect(getComputedStyle(icon).animation).toContain("primitive-spin");
  expect(getComputedStyle(icon).borderRightColor).toBe("rgba(0, 0, 0, 0)");
  expect(getComputedStyle(screen.getByText("Copy path")).visibility).toBe("visible");
});

test("Geist loads from the bundled variable font and the new icons use the shared Lucide surface", () => {
  expect(fonts).toContain('url("../assets/fonts/Geist-Variable.woff2")');
  expect(fonts).toMatch(/font-weight:\s*100 900/);
  expect(fonts).toMatch(/font-display:\s*swap/);
  expect(fonts).not.toMatch(/https?:/);
  const { container } = render(<>{(["copy", "external-link", "code", "chevron-up"] as const).map(name => <Icon key={name} name={name} size={15} strokeWidth={1.5} />)}</>);
  for (const svg of container.querySelectorAll("svg")) {
    expect(svg).toHaveAttribute("viewBox", "0 0 24 24");
    expect(svg).toHaveAttribute("width", "15");
    expect(svg).toHaveAttribute("stroke-width", "1.5");
    expect(svg.querySelector("g")?.innerHTML).not.toBe("");
  }
});
