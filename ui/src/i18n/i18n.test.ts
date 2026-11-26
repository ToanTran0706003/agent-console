import { afterEach, expect, test, vi } from "vitest";
import { en, vi as viDict, t, setLanguage, settingsEn, settingsVi, resolveLanguage } from "./index";
import { vi as baseVi } from "./vi";

const allEnglish = import.meta.glob<{ default: Record<string, string> }>("./**/*.en.ts", { eager: true });
const allVietnamese = import.meta.glob<{ default: Record<string, string> }>("./**/*.vi.ts", { eager: true });

afterEach(() => vi.restoreAllMocks());

// S-SE-8
test.each([["vi-VN", "vi"], ["en-US", "en"], ["fr", "en"]] as const)("resolves System for %s to %s and preserves explicit choices", (locale, expected) => {
  vi.spyOn(navigator, "language", "get").mockReturnValue(locale);
  expect(resolveLanguage("system")).toBe(expected);
  expect(resolveLanguage("vi")).toBe("vi");
  expect(resolveLanguage("en")).toBe("en");
});

// S-GL-1
test("Vietnamese tables use Agent terminology and no table names the reference app", () => {
  const fragments = import.meta.glob<{ default: Record<string, string> }>("./**/*.vi.ts", { eager: true });
  const tables = { "./vi.ts": baseVi, ...Object.fromEntries(Object.entries(fragments).map(([path, module]) => [path, module.default])) };
  const violations = Object.entries(tables).flatMap(([path, table]) => Object.entries(table)
    .filter(([, value]) => /tác tử|tác nhân|orca/i.test(value)).map(([key, value]) => `${path}: ${key}: ${value}`));
  expect(violations).toEqual([]);
  for (const [path, table] of Object.entries({ en, ...Object.fromEntries(Object.entries(allEnglish).map(([path, module]) => [path, module.default])) })) {
    expect(Object.entries(table).filter(([, value]) => /orca/i.test(value)), path).toEqual([]);
  }
});

// S-GL-1
test("S-SE-2 vi and en including settings fragments have identical key sets", () => {
  const baseKeys = (dictionary: Record<string, string>) => Object.keys(dictionary).filter(key => !key.endsWith(".one")).sort();
  const placeholders = (text: string) => [...new Set(text.match(/\{\w+\}/g) ?? [])].sort();
  const checkSingular = (dictionary: Record<string, string>) => {
    for (const key of Object.keys(dictionary).filter(key => key.endsWith(".one"))) {
      const base = dictionary[key.slice(0, -4)] ?? dictionary[`${key.slice(0, -4)}.other`];
      expect(base, key).toBeDefined();
      // A singular may spell the count as literal 1; all other placeholders still match.
      const singular = dictionary[key]!;
      const normalized = placeholders(base!).includes("{n}") && !singular.includes("{n}")
        ? singular.replace(/\b1\b/, "{n}") : singular;
      expect(placeholders(normalized)).toEqual(placeholders(base!));
    }
  };
  expect(baseKeys(viDict)).toEqual(baseKeys(en));
  checkSingular(en);
  checkSingular(viDict);
  expect(Object.keys(settingsEn).map(p => p.replace(".en.ts", "")).sort()).toEqual(Object.keys(settingsVi).map(p => p.replace(".vi.ts", "")).sort());
  for (const [path, fragment] of Object.entries(settingsEn)) {
    expect(baseKeys(fragment.default)).toEqual(baseKeys(settingsVi[path.replace(".en.ts", ".vi.ts")]!.default));
    checkSingular(fragment.default);
  }
  // S-DB-10: lazy fragments keep the same parity and placeholder checks as eager settings.
  expect(Object.keys(allEnglish).map(p => p.replace(".en.ts", "")).sort()).toEqual(Object.keys(allVietnamese).map(p => p.replace(".vi.ts", "")).sort());
  for (const [path, fragment] of Object.entries(allEnglish)) {
    const translated = allVietnamese[path.replace(".en.ts", ".vi.ts")]!.default;
    expect(baseKeys(fragment.default), path).toEqual(baseKeys(translated));
    checkSingular(fragment.default);
    checkSingular(translated);
    for (const key of baseKeys(fragment.default)) {
      expect(placeholders(fragment.default[key]!), `${path}: ${key}`).toEqual(placeholders(translated[key]!));
    }
  }
});
test("t interpolates and switches language", () => {
  setLanguage("en");
  expect(t("app.name")).toBe("Agent Console");
  expect(t("accounts.import.removeBody")).toContain("from Agent Console.");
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
