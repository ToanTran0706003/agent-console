import { expect, it } from "vitest";
import { reorderIndex } from "./reorder";

const rects = [
  { left: 10, width: 40 },
  { left: 52, width: 120 },
  { left: 174, width: 160 },
  { left: 336, width: 120 },
];

// S-SH-7
it("reorder_index_uses_the_midpoints", () => {
  const group = { start: 0, end: 3 };
  expect(reorderIndex(rects, 253, 1, group)).toBe(1);
  expect(reorderIndex(rects, 255, 1, group)).toBe(2);
  expect(reorderIndex(rects, 397, 1, group)).toBe(3);
  expect(reorderIndex(rects, 111, 3, group)).toBe(1);
});

// S-SH-7
it("reorder_index_stays_inside_the_group", () => {
  expect(reorderIndex(rects, -500, 3, { start: 2, end: 3 })).toBe(2);
  expect(reorderIndex(rects, 900, 0, { start: 0, end: 1 })).toBe(1);
  expect(reorderIndex(rects, 900, 1, { start: 1, end: 1 })).toBe(1);
});
