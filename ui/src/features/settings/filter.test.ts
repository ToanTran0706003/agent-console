import { expect, it } from "vitest";
import { capSettingsQuery, fold, searchSettings, type SettingsSearchItem } from "./filter";

const item = (id: string, title: string, description = "", keywords: string[] = [], kind: "pane" | "entry" = "entry"): SettingsSearchItem => ({ id, pane: id, title, description, keywords, kind, icon: "gear" });

// S-SE-2
it("S-SE-2 fold handles composed Vietnamese, decomposed accents and U+0307", () => {
  expect(fold("PHÔNG CHỮ")).toBe("phong chu");
  expect(fold("Phông chữ".normalize("NFD"))).toBe("phong chu");
  expect(fold("İ")).toBe("i");
  expect(fold("Đơn hàng")).toBe("don hang");
});

// S-SE-2
it("S-SE-2 exact/prefix/contains tiers are 900/850/800, 700/650/600, 500/450/400 and 300/250/200", () => {
  const index = [
    item("p1", "font", "", [], "pane"), item("p2", "font size", "", [], "pane"), item("p3", "app font size", "", [], "pane"),
    item("e1", "font"), item("e2", "font size"), item("e3", "app font size"),
    item("d1", "A", "font"), item("d2", "B", "font size"), item("d3", "C", "app font size"),
    item("k1", "D", "", ["font"]), item("k2", "E", "", ["font size"]), item("k3", "F", "", ["app font size"]),
  ].reverse();
  expect(searchSettings("font", index).map(r => r.score)).toEqual([900, 850, 800, 700, 650, 600, 500, 450, 400, 300, 250, 200]);
});

// S-SE-2
it("S-SE-2 caps results at 50, folds all fields and truncates queries at 2 KiB without splitting Unicode", () => {
  const index = Array.from({ length: 80 }, (_, i) => item(String(i), "Phông chữ"));
  expect(searchSettings("phong chu", index)).toHaveLength(50);
  expect(searchSettings("missing", index)).toEqual([]);
  for (const text of ["a".repeat(3000), "ễ".repeat(1000), "😀".repeat(1000)]) {
    const capped = capSettingsQuery(text);
    expect(new TextEncoder().encode(capped).length).toBeLessThanOrEqual(2048);
    expect(capped).not.toMatch(/[\uD800-\uDBFF]$/u);
  }
});
