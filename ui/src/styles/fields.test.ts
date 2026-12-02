import { expect, test } from "vitest";
import tokens from "./tokens.css?raw";
import primitives from "../ui/primitives.css?raw";
import settings from "../features/settings/settings.css?raw";
import terminal from "../features/settings/panes/terminal/terminal-settings.css?raw";

function declarations(css: string, selector: string) {
  const blocks = [...css.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)];
  return Object.assign({}, ...blocks.filter(block => block[1]!.split(/,(?![^()]*\))/).some(value => value.trim() === selector))
    .map(block => Object.fromEntries([...block[2]!.matchAll(/([\w-]+)\s*:\s*([^;]+);?/g)].map(match => [match[1]!, match[2]!.trim()]))));
}

// S-VI-3
test("search_field_is_filled_without_border", () => {
  for (const selector of ['.input[type="search"]', ".input-compact"]) {
    expect(declarations(primitives, selector), selector).toMatchObject({
      "background-color": "var(--field)", "border-color": "transparent",
    });
    expect(declarations(primitives, selector).height).toBe(selector === ".input-compact" ? "var(--h-field-compact)" : "auto");
  }
});

// S-VI-1, S-VI-3: ordinary form density changes without clipping Vietnamese capitals or resizing compact fields.
test("fields_are_inset_and_32px", () => {
  expect(tokens).toMatch(/--h-field:\s*32px\s*;/);
  for (const selector of [".input", ".textarea", ".select"]) {
    expect(declarations(primitives, selector), selector).toMatchObject({ "background-color": "var(--field-raised)", "box-shadow": "none" });
    const dark = declarations(primitives, `[data-theme="dark"] ${selector}`);
    if (dark["background-color"]) expect(dark["background-color"], `dark ${selector}`).toBe("var(--field-raised)");
    expect(declarations(primitives, `${selector}:focus-visible`)["box-shadow"], `${selector} focus`).toBe("0 0 0 2px var(--ring-halo)");
  }
  expect(declarations(primitives, ".input")).toMatchObject({ height: "auto", "padding-block": "calc((var(--h-field) - 22px) / 2)" });
  expect(declarations(primitives, ".select").height).toBe("var(--h-field)");
  expect(declarations(primitives, ".textarea").height).toBe("auto");
  expect(declarations(primitives, ".input-compact")).toMatchObject({ height: "var(--h-field-compact)", "background-color": "var(--field)" });
  expect(declarations(primitives, ".input.input-compact")).toMatchObject({ height: "auto", "padding-block": "calc((var(--h-field-compact) - 20px) / 2)", "line-height": "18px" });
  for (const selector of [".input-compact:focus-visible", ".select-compact:focus-visible"]) expect(declarations(primitives, selector)["box-shadow"]).toBe("0 0 0 3px var(--ring-halo)");
  expect(declarations(primitives, ".input-mono")["font-family"]).toBe("var(--font-mono)");
});

// S-VI-1, S-VI-9: one control column at both capture widths, with tall font previews aligned at the top.
test("settings_group_and_column_match_the_mocks", () => {
  expect(declarations(settings, ".settings-group-card")["border-radius"]).toBe("var(--radius-md)");
  expect(declarations(settings, ".settings-control").width).toBe("270px");
  expect(declarations(settings, ".settings-control")["max-width"]).not.toBe("52%");
  const widths = [...settings.matchAll(/\.settings-control\s*\{[^}]*?\bwidth:\s*([^;]+);/g)].map(match => match[1]!.trim());
  expect(widths).toEqual(["270px"]);
  expect(declarations(settings, ".settings-field:has(.font-picker-preview)")["align-items"]).toBe("flex-start");
  expect(declarations(settings, '.settings-control > .input:not([type="checkbox"]):not(.settings-number):not(.settings-color)')).toMatchObject({ flex: "0 0 100%", width: "100%" });
});

// S-VI-1: a small selected tile sits inside an inset track rather than forming its outside edge.
test("segmented_is_a_track_with_a_tile", () => {
  expect(declarations(primitives, ".segmented")).toMatchObject({ background: "var(--fill)", padding: "2px", "border-radius": "8px" });
  expect(declarations(primitives, '.segmented > button:is([aria-selected="true"], [aria-pressed="true"], [aria-checked="true"])')).toMatchObject({ background: "var(--segment-on)", "box-shadow": "var(--tab-shadow)" });
  expect(declarations(settings, ".settings-segmented > button")).toEqual({ flex: "1" });
});

// S-VI-1: the PowerShell options wrap inside their track at the fixed control width.
test("powershell_wrapped_options_stay_inside_the_track", () => {
  expect(declarations(terminal, ".terminal-powershell .settings-segmented")).toMatchObject({
    height: "auto", "min-height": "var(--h-field)", "flex-wrap": "wrap", width: "100%",
  });
});

// S-VI-9: the disabled reset must not shrink the scale select below the shared control width.
test("scale_select_fills_the_control_column", () => {
  expect(declarations(settings, ".settings-control:has(> .settings-scale-reset) > .select-wrap")).toMatchObject({ width: "100%", flex: "0 0 100%" });
});
