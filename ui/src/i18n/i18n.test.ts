import { expect, test } from "vitest";
import { en } from "./en";
import { vi as viDict } from "./vi";
import { t, setLanguage } from "./index";

// S-GL-1
test("vi and en have identical key sets", () => {
  expect(Object.keys(viDict).sort()).toEqual(Object.keys(en).sort());
});
test("t interpolates and switches language", () => {
  setLanguage("en");
  expect(t("app.name")).toBe("Agent Console");
  setLanguage("vi");
  expect(t("sidebar.hiddenProjects", { n: 2 })).toBe("Hiện 2 dự án đã ẩn");
});
