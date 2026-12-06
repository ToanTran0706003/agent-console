import { afterEach, expect, test, vi } from "vitest";
import { BUNDLED, fontStack, groupFonts, preloadBundledFonts, rowHeightPx } from "./fontStack";

// S-VI-17
test("the bundled UI choice and default stack put Geist first", () => {
  expect(BUNDLED.ui).toBe("Geist");
  expect(fontStack("", "ui")).toBe('"Geist", "Inter", "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif');
  expect(fontStack("Geist", "ui")).toBe('"Geist", "Inter", "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif');
  expect(groupFonts([], "ui", false, "").full[0]?.family).toBe("Geist");
});

// S-VI-17
 test("font_stack_appends_bundled_once", () => {
  expect(BUNDLED).toEqual({ terminal: "JetBrains Mono", ui: "Geist" });
  expect(fontStack("Cascadia Mono, Consolas, monospace", "terminal")).toBe('"Cascadia Mono", "Consolas", "JetBrains Mono", monospace');
  expect(fontStack(' "Consolas", consolas, , ui-monospace, "JetBrains Mono" ', "terminal")).toBe('"Consolas", "JetBrains Mono", monospace');
  expect(fontStack("Arial", "ui")).toBe('"Arial", "Geist", "Inter", "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif');
  expect(fontStack('Arial, "Inter", Arial, sans-serif, serif, system-ui, ui-sans-serif', "ui")).toBe('"Arial", "Inter", "Geist", "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif');
 });
// S-VI-17
 test("row_height_matches_xterm", () => {
  expect(rowHeightPx(17, 1.2)).toBe(20);
  expect(rowHeightPx(17.16, 1.2)).toBe(21);
  expect(rowHeightPx(17, 1)).toBe(17);
 });
// S-VI-17
 test("group_fonts_vietnamese_first_monospace_filter", () => {
  const fonts = [
    { family: "Lucida Console", monospace: true, vietnamese: false },
    { family: "Arial", monospace: false, vietnamese: true },
    { family: "Consolas", monospace: true, vietnamese: true },
    { family: "JetBrains Mono", monospace: true, vietnamese: false },
  ];
  const terminal = groupFonts(fonts, "terminal", false, "");
  expect(terminal.full.map(font => font.family)).toEqual(["JetBrains Mono", "Consolas"]);
  expect(terminal.full[0]?.vietnamese).toBe(true);
  expect(terminal.missing.map(font => font.family)).toEqual(["Lucida Console"]);
  expect(groupFonts(fonts, "terminal", true, "").full.map(font => font.family)).toEqual(["JetBrains Mono", "Arial", "Consolas"]);
  expect(groupFonts(fonts, "ui", false, "").full.map(font => font.family)).toEqual(["Geist", "Arial", "Consolas"]);
  expect(groupFonts([{ family: "Phông Việt", monospace: true, vietnamese: true }], "terminal", false, "PHONG viet").full.map(font => font.family)).toEqual(["Phông Việt"]);
  expect(groupFonts(fonts, "terminal", false, "uninstalled")).toEqual({ full: [], missing: [] });
 });
// S-VI-17
 test("bundled_font_subsets_load_once_and_failures_are_ignored", async () => {
  const previous = Object.getOwnPropertyDescriptor(document, "fonts");
  const load = vi.fn().mockRejectedValue(new Error("font unavailable"));
  Object.defineProperty(document, "fonts", { configurable: true, value: { load } });
  try {
    await Promise.all([preloadBundledFonts(), preloadBundledFonts()]);
    expect(load).toHaveBeenCalledTimes(2);
    expect(load).toHaveBeenCalledWith('13px "JetBrains Mono"', "aĂẪ");
    expect(load).toHaveBeenCalledWith('13px "Geist"', "aĂẪ");
  } finally {
    if (previous) Object.defineProperty(document, "fonts", previous);
    else Reflect.deleteProperty(document, "fonts");
  }
 });
afterEach(() => vi.restoreAllMocks());
