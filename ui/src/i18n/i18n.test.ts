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
  expect(t("accounts.codex.local")).toContain("in Agent Console.");
  expect(t("accounts.import.removeBody", { app: "Test App" })).toBe("Remove it from Test App. Its sign-in folder stays where it is, untouched.");
  setLanguage("vi");
  expect(t("sidebar.hiddenProjects", { n: 2 })).toBe("Hiện 2 dự án đã ẩn");
});

// S-AC-13
test("no user-visible copy names the reference app; account keys use accounts", () => {
  const whitelist = new Set<string>(); // the app never names the reference app to the user
  for (const dictionary of [en, viDict]) {
    expect(Object.keys(dictionary).filter(key => key.startsWith("orca."))).toEqual([]);
    expect(Object.entries(dictionary).filter(([key, value]) => /orca/i.test(value) && !whitelist.has(key))).toEqual([]);
  }
});
