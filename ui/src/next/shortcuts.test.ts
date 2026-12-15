import { expect, it } from "vitest";
import { binding, rank } from "./shortcuts";

it("uses saved chords including disabled and directional slots, and reports conflicts", () => {
  expect(binding("palette", {}).keys).toEqual(["Ctrl+K"]);
  expect(binding("palette", { palette: [] }).keys).toEqual([]);
  expect(binding("palette", { palette: ["Ctrl+P"] }).conflict).toBe(true);
  expect(binding("tab-cycle", { "tab-cycle": ["Ctrl+L", "Ctrl+J"] }, 1).keys).toEqual(["Ctrl+J"]);
  expect(binding("tab-cycle", { "tab-cycle": ["Ctrl+L"] }, 1).keys).toEqual([]);
});

it("ranks all words by the weakest match across Vietnamese names and metadata", () => {
  expect(rank("don", "Đơn hàng")).toBe(0);
  expect(rank("don", "Sửa đơn")).toBe(1);
  expect(rank("on", "Đơn")).toBe(2);
  expect(rank("don hang", "Đơn", "Hàng")).toBe(3);
  expect(rank("don khac", "Đơn", "Hàng")).toBe(Infinity);
});
