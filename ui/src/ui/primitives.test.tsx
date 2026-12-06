import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import base from "../styles/base.css?raw";
import fonts from "../styles/fonts.css?raw";
import tokens from "../styles/tokens.css?raw";
import { Icon } from "./Icon";
import css from "./primitives.css?raw";
import { Switch } from "./Switch";
import { Tabs } from "./Tabs";
import { contrast, themeTokens } from "../test/colour";
import { Segmented } from "../features/settings/primitives/Segmented";
import settingsCss from "../features/settings/settings.css?raw";
import addProjectCss from "../features/projects/addProject.css?raw";

let stylesheet: HTMLStyleElement;
beforeEach(() => {
  stylesheet = document.createElement("style");
  stylesheet.textContent = tokens + base.replace(/@import[^;]+;/g, "") + css + settingsCss + addProjectCss;
  document.head.appendChild(stylesheet);
});
afterEach(() => {
  stylesheet.remove();
  delete document.documentElement.dataset.theme;
});

// S-VI-3, S-GL-11
test("section labels use the caption size, medium weight and sentence case", () => {
  render(<div className="section-label">Ứng dụng</div>);
  const style = getComputedStyle(screen.getByText("Ứng dụng"));
  expect(style.fontFamily).toMatch(/^"?Geist"?,/);
  expect(style.fontSize).toBe("11px");
  expect(style.fontWeight).toBe("500");
  expect(style.textTransform).toBe("none");
  expect(css).toMatch(/\.section-label\s*\{[^}]*letter-spacing:\s*0?\.005em/);
});

// S-VI-3
test("kbd_and_badge_use_the_interface_font", () => {
  render(<><kbd className="kbd">Ctrl</kbd><span className="badge">Bundled</span></>);
  for (const name of ["Ctrl", "Bundled"]) expect(getComputedStyle(screen.getByText(name)).fontFamily).toMatch(/^"?Geist"?,/);
  expect(getComputedStyle(screen.getByText("Bundled")).fontSize).toBe("11px");
});

// S-VI-3
test("ghost_and_secondary_buttons_are_filled", () => {
  render(<>{["secondary", "ghost"].map(variant => <button key={variant} className={`btn btn-${variant}`}>{variant}</button>)}
    <span data-testid="fill" style={{ background: "var(--fill)" }} /></>);
  for (const name of ["secondary", "ghost"]) {
    const style = getComputedStyle(screen.getByRole("button", { name }));
    expect(style.backgroundColor).toBe(getComputedStyle(screen.getByTestId("fill")).backgroundColor);
    expect(style.fontWeight).toBe("400");
    expect(style.borderTopColor).toBe("rgba(0, 0, 0, 0)");
  }
});

// S-VI-3
test("default_button_stays_primary", () => {
  render(<><button className="btn btn-default">Send</button><span data-testid="primary" style={{ background: "var(--primary)", color: "var(--primary-foreground)" }} /></>);
  const style = getComputedStyle(screen.getByRole("button", { name: "Send" }));
  const primary = getComputedStyle(screen.getByTestId("primary"));
  expect(style.backgroundColor).toBe(primary.backgroundColor);
  expect(style.color).toBe(primary.color);
  expect(style.fontWeight).toBe("500");
  expect(style.boxShadow).toBe("none");
  expect(css).not.toMatch(/\.btn-default:(?:hover|active)\s*\{/);
});

// S-VI-19: shared selected tile also covers settings radios (CEO16:09).
test("segmented_selected_item_is_raised", () => {
  render(<><div className="segmented"><button aria-selected="true">Selected</button><button aria-pressed="true">Pressed</button><button role="radio" aria-checked="true">Checked</button><button>Other</button></div>
    <span data-testid="raised" style={{ background: "var(--segment-on)", boxShadow: "var(--tab-shadow)" }} /></>);
  for (const [role, name] of [["button", "Selected"], ["button", "Pressed"], ["radio", "Checked"]]) {
    const style = getComputedStyle(screen.getByRole(role!, { name }));
    expect(style.backgroundColor).toBe(getComputedStyle(screen.getByTestId("raised")).backgroundColor);
    expect(style.boxShadow).toBe(getComputedStyle(screen.getByTestId("raised")).boxShadow);
    expect(style.fontWeight).toBe("500");
  }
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
    // M20-T02: Appendix A cyan focus ring, at least 3:1 on every tested surface.
    expect(style.borderTopColor).toBe(theme === "light" ? "rgb(8, 108, 143)" : "rgb(76, 201, 240)");
  }
  const disabled = getComputedStyle(screen.getByRole("button", { name: "Disabled" }));
  expect(disabled.opacity).toBe("0.5");
  expect(disabled.pointerEvents).toBe("none");
  const track = screen.getByRole("switch");
  expect(getComputedStyle(track).width).toBe("32px");
  expect(getComputedStyle(track).height).toBe("18px");
  expect(getComputedStyle(track.firstElementChild!).width).toBe("14px");
});

// S-VI-3: state colour is a small mark; the full label remains neutral and readable.
test.each(["light", "dark"])("%s: badges_have_neutral_fill", theme => {
  document.documentElement.dataset.theme = theme;
  const variants = ["", "secondary", "outline", "host", "success", "warning", "danger", "destructive"];
  const { container } = render(<><span data-testid="neutral" style={{ color: "var(--muted-foreground)" }} />{variants.map(variant => <span key={variant} className={`badge badge-${variant}`}>Status</span>)}</>);
  for (const badge of container.querySelectorAll(".badge")) {
    expect(getComputedStyle(badge).backgroundColor, badge.className).toBe(theme === "light" ? "rgb(220, 220, 225)" : "rgb(54, 56, 61)");
    expect(getComputedStyle(badge).color).toBe(getComputedStyle(screen.getByTestId("neutral")).color);
  }
  for (const variant of ["success", "warning", "danger", "destructive"]) {
    const selector = new RegExp(`\\.badge-${variant}::before\\s*\\{([^}]+)\\}`);
    expect(css.match(selector)?.[1]).toMatch(/border-color:\s*var\(--(?:status-success|status-warning|destructive)\)/);
  }
  expect(css).toMatch(/\.badge:is\([^}]+\)::before\s*\{[^}]*width:\s*6px;[^}]*height:\s*6px/);
});

// S-VI-1: a more specific shorthand must not reset the variant's state colour (CEO R1).
test("status_marks_do_not_reset_the_variant_colour", () => {
  const mark = css.match(/\.badge:is\([^}]+\)::before\s*\{([^}]+)\}/)?.[1];
  expect(mark).toBeDefined();
  expect(mark).not.toMatch(/\bborder(?:-color)?:/);
  expect(mark).toMatch(/border-width:\s*3px/);
  expect(mark).toMatch(/border-style:\s*solid/);
});

// S-VI-3: icon actions stay unboxed; text ghost actions have a neutral fill.
test.each(["light", "dark"])("%s: ghost_icon_actions_are_unboxed_and_text_actions_are_filled", theme => {
  document.documentElement.dataset.theme = theme;
  render(<><span data-testid="input-edge" style={{ border: "1px solid var(--input)" }} />
    {["btn-icon", "btn-icon-xs", "btn-icon-sm", "btn-icon-lg"].map(size => <button key={size} className={`btn btn-ghost ${size}`}>{size}</button>)}
    <button className="btn btn-ghost">Text action</button>
  </>);
  for (const size of ["btn-icon", "btn-icon-xs", "btn-icon-sm", "btn-icon-lg"]) {
    expect(getComputedStyle(screen.getByRole("button", { name: size })).borderTopColor).toBe("rgba(0, 0, 0, 0)");
  }
  expect(getComputedStyle(screen.getByRole("button", { name: "Text action" })).borderTopColor).toBe("rgba(0, 0, 0, 0)");
});

test.each(["light", "dark"])("%s: S-VI-3_primary_500_neutral_400", theme => {
  document.documentElement.dataset.theme = theme;
  render(<>{["", "btn-default", "btn-primary", "btn-ghost", "btn-outline", "btn-secondary", "btn-destructive", "btn-link"].map(variant => <button key={variant} className={`btn ${variant}`}>{variant || "primary"}</button>)}</>);
  for (const name of ["primary", "btn-default", "btn-primary", "btn-ghost", "btn-outline", "btn-secondary", "btn-destructive", "btn-link"]) {
    expect(getComputedStyle(screen.getByRole("button", { name })).fontWeight, name).toBe(["btn-ghost", "btn-secondary"].includes(name) ? "400" : "500");
  }
});

// S-GL-11: the primary label may grow beyond the old fixed width (CEO R4).
test("add_project_submit_can_grow_for_the_full_vietnamese_label", () => {
  render(<button className="btn btn-default ap-submit">Vẫn mở, không dùng Git</button>);
  const style = getComputedStyle(screen.getByRole("button"));
  expect(style.minWidth).toBe("152px");
  expect(style.width).not.toBe("152px");
});

// S-VI-1, S-GL-9: a segmented control is independent of underlined tabs (CEO R5).
test.each(["light", "dark"] as const)("%s: settings_segments_match_the_inset_track_and_selected_tile", theme => {
  document.documentElement.dataset.theme = theme;
  render(<><Segmented label="Theme" value="system" options={[{ value: "system", label: "Theo hệ thống" }, { value: "light", label: "Sáng" }]} onChange={() => {}} />
    <span data-testid="segment-colours" style={{ background: "var(--segment-on)", color: "var(--foreground)" }} />
    <span data-testid="muted" style={{ color: "var(--muted-foreground)" }} /></>);
  const group = screen.getByRole("radiogroup");
  expect(group).toHaveClass("segmented");
  expect(group).not.toHaveClass("tabs");
  const reference = getComputedStyle(screen.getByTestId("segment-colours"));
  const selected = getComputedStyle(screen.getByRole("radio", { checked: true }));
  expect(selected.backgroundColor).toBe(reference.backgroundColor);
  expect(selected.color).toBe(reference.color);
  const vars = themeTokens(theme);
  expect(contrast(selected.color.replace(/,/g, ""), "--segment-on", vars)).toBeGreaterThanOrEqual(4.5);
  const other = getComputedStyle(screen.getByRole("radio", { checked: false }));
  expect(other.backgroundColor).toBe("rgba(0, 0, 0, 0)");
  expect(other.color).toBe(getComputedStyle(screen.getByTestId("muted")).color);
  expect(other.fontWeight).toBe("400");
});

// S-GL-9: later primitive rules must preserve system-colour state cues (CEO R7).
test("forced_colours_follow_the_switch_rules_and_keep_state_cues", () => {
  const start = css.lastIndexOf("@media (forced-colors: active)");
  expect(start).toBeGreaterThan(css.lastIndexOf('.switch-compact[aria-checked="true"]'));
  const forced = css.slice(start);
  expect(forced).toMatch(/\.switch-thumb\s*\{[^}]*background:\s*CanvasText/);
  expect(forced).toMatch(/\.switch\[aria-checked="true"\]\s*\{[^}]*border-color:\s*Highlight;[^}]*background:\s*Highlight/);
  expect(forced).toMatch(/\.switch\[aria-checked="true"\] \.switch-thumb\s*\{[^}]*background:\s*HighlightText/);
  expect(forced).toMatch(/\.checkbox:indeterminate::after\s*\{[^}]*(?:background:\s*CanvasText|border[^:]*:[^;]*CanvasText)/);
});

// S-VI-1: selection is an underline, and keyboard activation keeps one tab stop.
test.each(["light", "dark"])("%s: tabs_mark_selected_with_underline", async theme => {
  document.documentElement.dataset.theme = theme;
  const user = userEvent.setup();
  const changed = vi.fn();
  const { rerender } = render(<Tabs label="Results" value="result" onChange={changed} items={[{ value: "result", label: "Result" }, { value: "log", label: "Log" }]} />);
  const selected = screen.getByRole("tab", { selected: true });
  expect(getComputedStyle(selected).backgroundColor).toBe("rgba(0, 0, 0, 0)");
  expect(getComputedStyle(selected).boxShadow).toBe("none");
  expect(css).toMatch(/\.tabs \[role="tab"\]\[aria-selected="true"\]::after[^}]*height:\s*2px;[^}]*background:\s*var\(--selection-mark\)/);
  act(() => selected.focus());
  await user.keyboard("{ArrowRight}");
  expect(changed).toHaveBeenLastCalledWith("log");
  expect(screen.getByRole("tab", { name: "Log" })).toHaveFocus();
  rerender(<Tabs label="Results" value="log" onChange={changed} items={[{ value: "result", label: "Result" }, { value: "log", label: "Log" }]} />);
  expect(screen.getByRole("tab", { selected: true })).toHaveAttribute("tabindex", "0");
  expect(screen.getByRole("tab", { selected: false })).toHaveAttribute("tabindex", "-1");
  await user.keyboard("{ArrowRight}");
  expect(changed).toHaveBeenLastCalledWith("result");
  expect(screen.getByRole("tab", { name: "Result" })).toHaveFocus();
  await user.keyboard("{End}");
  expect(changed).toHaveBeenLastCalledWith("log");
  await user.keyboard("{Home}");
  expect(changed).toHaveBeenLastCalledWith("result");
});

// S-VI-3: keycaps retain a compact interface-font box and the dedicated surface/edge tokens.
test("kbd_uses_kbd_tokens", () => {
  render(<kbd className="kbd">Ctrl</kbd>);
  const style = getComputedStyle(screen.getByText("Ctrl"));
  expect(style.height).toBe("18px");
  expect(style.fontSize).toBe("11px");
  expect(style.fontFamily).toContain("Inter");
  expect(css).toMatch(/\.kbd\s*\{[^}]*border:\s*1px solid var\(--kbd-border\);[^}]*background:\s*var\(--kbd-bg\)/);
});

// S-VI-3, S-GL-11: Vietnamese capitals keep their top marks inside the label box.
test("section_label_is_sentence_case_with_room", () => {
  render(<div className="section-label">Ứng dụng</div>);
  const style = getComputedStyle(screen.getByText("Ứng dụng"));
  expect(style.fontFamily).toContain("Inter");
  expect(style.fontSize).toBe("11px");
  expect(style.lineHeight).toBe("16px");
  expect(style.textTransform).toBe("none");
  expect(parseFloat(style.letterSpacing)).toBeCloseTo(parseFloat(style.fontSize) * .005);
  expect(style.paddingTop).toBe("2px");
  expect(css).toMatch(/\.section-label\s*\{[^}]*color:\s*var\(--meta-foreground\)/);
});

// S-GL-9, S-VI-1: the actual checked/on borders must work on light and dark surfaces.
test.each(["light", "dark"] as const)("%s: checked_controls_have_a_three_to_one_state_edge", theme => {
  document.documentElement.dataset.theme = theme;
  render(<><input type="checkbox" className="checkbox" aria-label="Selected" defaultChecked />
    <Switch aria-label="On" checked onCheckedChange={() => {}} />
    <Switch aria-label="Off" checked={false} onCheckedChange={() => {}} /></>);
  const vars = themeTokens(theme);
  for (const control of [screen.getByRole("checkbox"), ...screen.getAllByRole("switch")]) {
    const edge = getComputedStyle(control).borderTopColor.replace(/,/g, "");
    for (const surface of ["--background", "--card", "--popover", "--accent"]) {
      expect(contrast(edge, surface, vars), `${control.getAttribute("aria-label")}/${surface}`).toBeGreaterThanOrEqual(3);
    }
  }
});

// S-VI-1: general counts are neutral; the existing needs-you count is the sole exception.
test("only_needs_you_counts_use_primary", () => {
  render(<><span className="chip-count">8</span><span className="chip-count ncount">3</span></>);
  expect(css).toMatch(/\.chip-count\s*\{[^}]*background:\s*var\(--muted\);[^}]*color:\s*var\(--muted-foreground\)/);
  expect(css).toMatch(/\.chip-count\.ncount\s*\{[^}]*background:\s*var\(--primary\);[^}]*color:\s*var\(--primary-foreground\)/);
});

test.each(["light", "dark"])("%s: select remains native, 32px, keyboard-operable and free of OS appearance", async theme => {
  document.documentElement.dataset.theme = theme;
  const user = userEvent.setup();
  render(<label>Language<span className="select-wrap"><select className="select" defaultValue="vi"><option value="vi">Vietnamese</option><option value="en">English</option></select></span></label>);
  const select = screen.getByRole("combobox", { name: "Language" });
  expect(select.tagName).toBe("SELECT");
  expect(getComputedStyle(select).height).toBe("32px");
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

test("a shared icon defaults to 14 px with the regular lucide stroke", () => {
  render(<Icon name="copy" title="Copy" />);
  const icon = screen.getByRole("img", { name: "Copy" });
  expect(icon).toHaveAttribute("width", "14");
  expect(icon).toHaveAttribute("height", "14");
  expect(icon).toHaveAttribute("stroke-width", "2");
});

test("S-VI-3 Inter loads from the bundled variable font and the new icons use the shared Lucide surface", () => {
  expect(fonts).toContain('url("../assets/fonts/Inter-latin.woff2")');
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
