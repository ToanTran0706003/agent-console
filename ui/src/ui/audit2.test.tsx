import { render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { Modal } from "./Modal";
import flashCss from "./flash.css?raw";
import menuCss from "./menu.css?raw";
import primitives from "./primitives.css?raw";
import modalCss from "./modal.css?raw";
import { contrast, themeTokens } from "../test/colour";

// UI_AUDIT_2 A3: opening a dialog put focus (and its "Close" tooltip) on the X instead of the first field
test("a dialog opens with focus on its first control, not on the close button", () => {
  render(<Modal title="Create" closeLabel="Close" onClose={() => {}}><input aria-label="Name" /></Modal>);
  expect(screen.getByRole("textbox", { name: "Name" })).toHaveFocus();
});

// S-VI-1: feedback uses a state mark, never a coloured toast surface.
test("toast_has_no_coloured_fill", () => {
  expect(flashCss).toMatch(/\.flash\s*\{[^}]*border:\s*1px solid var\(--dialog-border\);[^}]*border-radius:\s*var\(--radius-lg\);[^}]*background:\s*var\(--popover\);[^}]*box-shadow:\s*var\(--shadow-toast\)/);
  for (const kind of ["success", "error", "warning"]) {
    const rules = [...flashCss.matchAll(new RegExp(`\\.flash-${kind}[^{}]*\\{([^}]+)\\}`, "g"))];
    expect(rules.length).toBeGreaterThan(0);
    for (const rule of rules) expect(rule[1]).not.toMatch(/background(?:-color)?:/);
  }
});

// S-VI-1: menus and dialogs share a neutral floating surface; focus never draws a selection chevron.
// M28-T02: each role keeps the neutral --popover fill and has its own edge, radius and shadow (floating.test.tsx).
test("floating_surfaces_and_menu_focus_are_neutral", () => {
  for (const [sheet, selector] of [[primitives, ".menu-surface"], [modalCss, ".modal"]]) {
    const rule = sheet!.split(`${selector} {`)[1]?.split("}")[0];
    expect(rule).toMatch(/border:\s*1px solid var\(--(menu|dialog)-border\)/);
    expect(rule).toMatch(/background:\s*var\(--popover\)/);
    expect(rule).toMatch(/box-shadow:\s*var\(--shadow-(menu|dialog)\)/);
  }
  expect(menuCss).toMatch(/\.menu-item:hover, \.menu-item:focus-visible\s*\{[^}]*background:\s*var\(--focus-fill-menu\)/);
  expect(menuCss).not.toMatch(/content:\s*["']›["']/);
});

// S-VI-1, S-GL-9: final destructive confirmation reacts without losing readable text (CEO R6).
test.each(["light", "dark"] as const)("%s: filled_confirms_have_readable_hover_and_active_steps", theme => {
  const vars = themeTokens(theme);
  for (const [sheet, selector] of [[primitives, ".modal-footer .btn-destructive"], [menuCss, ".menu-item.confirm"]] as const) {
    const fills = ["var(--destructive)"];
    for (const state of ["hover", "active"]) {
      const rule = sheet.split(`${selector}:${state} {`)[1]?.split("}")[0];
      expect(rule, `${selector}:${state}`).toBeDefined();
      const fill = rule?.match(/background:\s*([^;]+);/)?.[1];
      expect(fill).toBeDefined();
      fills.push(fill!);
    }
    expect(new Set(fills).size).toBe(3);
    for (const fill of fills) expect(contrast("--destructive-foreground", fill, vars), `${selector}/${fill}`).toBeGreaterThanOrEqual(4.5);
  }
});
