import { describe, expect, it } from "vitest";
import { PANEL_CANVAS_DEFAULT_PERCENT, PANEL_SHELL_DEFAULT_PERCENT, PANEL_CARD_DEFAULT_PERCENT, plateAlpha, needsReadabilityHint } from "./transparency";

// S-BG-5
describe("panel transparency percentages", () => {
  it("exports the approved light and dark plate defaults", () => {
    expect(PANEL_CANVAS_DEFAULT_PERCENT).toEqual({ light: 97, dark: 80 });
    expect(PANEL_SHELL_DEFAULT_PERCENT).toEqual({ light: 97, dark: 92 });
    expect(PANEL_CARD_DEFAULT_PERCENT).toEqual({ light: 97, dark: 84 });
  });

  it.each([97, 80, 92, 84])("keeps %s at zero and subtracts at most 30 integer points", (defaultPercent) => {
    for (let points = 0; points <= 30; points++) {
      expect(plateAlpha(defaultPercent, points)).toBe(defaultPercent - points);
    }
  });

  it.each([
    [-100, 0], [-0.5, 0], [0.49, 0], [0.5, 1], [12.49, 12], [12.5, 13],
    [29.5, 30], [30.4, 30], [100, 30], [-Infinity, 0], [Infinity, 30], [NaN, 0],
  ])("normalizes %s points to %s", (input, points) => {
    expect(plateAlpha(80, input)).toBe(80 - points);
  });

  it.each([[-1, false], [0, false], [0.1, true], [1, true], [30, true]])("shows readability hint for %s points: %s", (points, expected) => {
    expect(needsReadabilityHint(points)).toBe(expected);
  });
});
