import { defaultHighlightStyle, type TagStyle } from "@codemirror/language";
import { expect, test } from "vitest";
import { greySqlStyle } from "./SqlEditor";

const GREYS = ["var(--foreground)", "var(--muted-foreground)", "var(--meta-foreground)"];
const DEFAULT_ROLE_COLOURS = ["#708", "#a11", "#164", "#940"]; // keyword, string, number (the literal style), comment in CodeMirror's default palette
const colourOf = (specs: readonly TagStyle[], colour: string) => specs.findIndex(spec => spec.color === colour);

// S-VI-1, S-VI-13, M20-T19: code is drawn in grey tones only: keywords in the foreground at weight 600, strings and numbers muted, comments meta.
test("sql_highlight_uses_grey_tokens: every colour is one of the three greys and all four roles are found", () => {
  const { specs, found } = greySqlStyle(defaultHighlightStyle.specs);
  // The roles are found by CodeMirror's default colours: if a palette change loses one, this fails instead of a style vanishing.
  expect([...found].sort()).toEqual(["comment", "keyword", "number", "string"]);
  const coloured = specs.filter(spec => typeof spec.color === "string");
  expect(coloured.length).toBeGreaterThan(8);
  for (const spec of coloured) expect(GREYS, `a style coloured ${String(spec.color)}`).toContain(spec.color);
  expect(specs.some(spec => /#|rgb|hsl|oklch|color-mix/i.test(String(spec.color ?? "")))).toBe(false);
  // keywords: the foreground, weight 600, and no other style is that heavy
  const keyword = colourOf(defaultHighlightStyle.specs, "#708");
  expect(specs[keyword]).toMatchObject({ color: "var(--foreground)", fontWeight: "600" });
  expect(specs.filter(spec => spec.fontWeight === "600")).toHaveLength(1);
  // strings and numbers (the string and literal styles) are muted, comments are meta
  expect(specs[colourOf(defaultHighlightStyle.specs, "#a11")]?.color).toBe("var(--muted-foreground)");
  expect(specs[colourOf(defaultHighlightStyle.specs, "#164")]?.color).toBe("var(--muted-foreground)");
  expect(specs[colourOf(defaultHighlightStyle.specs, "#940")]?.color).toBe("var(--meta-foreground)");
  // what has no colour (underline, emphasis) is kept as CodeMirror has it
  expect(specs.length).toBe(defaultHighlightStyle.specs.length);
  defaultHighlightStyle.specs.forEach((spec, index) => {
    if (typeof spec.color !== "string") expect(specs[index]).toBe(spec);
    expect(specs[index]!.tag).toBe(spec.tag);
  });
});

test("sql_highlight_uses_grey_tokens: a palette that loses a role is reported, and no unknown colour survives", () => {
  const lose = (colours: string[]) => defaultHighlightStyle.specs.map((spec): TagStyle =>
    colours.includes(String(spec.color)) ? { ...spec, color: "#123456" } : spec);
  expect(greySqlStyle(lose(DEFAULT_ROLE_COLOURS)).found.size).toBe(0);
  const noKeyword = greySqlStyle(lose(["#708"]));
  expect([...noKeyword.found].sort()).toEqual(["comment", "number", "string"]);
  expect(noKeyword.specs.every(spec => spec.color === undefined || String(spec.color).startsWith("var(--"))).toBe(true);
});
