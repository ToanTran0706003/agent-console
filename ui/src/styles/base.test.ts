import { expect, it } from "vitest";
import base from "./base.css?raw";

// User 21/11/2026: in dark theme the native dropdown list painted white rows with light text (unreadable until hover).
// The popup takes its colours from <option>, so options carry the popover pair explicitly in both themes.
it("native dropdown options use the popover colours, never inherited light text on a white popup", () => {
  const rule = /(?:^|\n)option,\s*optgroup\s*\{([^}]*)\}/.exec(base)?.[1] ?? "";
  expect(rule).toContain("background-color: var(--popover)");
  expect(rule).toContain("color: var(--popover-foreground)");
});
