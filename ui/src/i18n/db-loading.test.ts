import { expect, test, vi } from "vitest";

// S-DB-10 — DB_CLIENT §1b: DB-only translations follow the lazy view, in both languages.
test("DB translations load synchronously with the view, keeping shell and error labels eager", async () => {
  vi.resetModules();
  const { en, vi: vietnamese, t, setLanguage } = await import("./index");
  expect(en["db.filter"]).toBeUndefined();
  expect(vietnamese["db.filter"]).toBeUndefined();
  for (const dictionary of [en, vietnamese]) {
    for (const key of ["db.title", "db.open", "db.loading", "db.error.prod_confirm", "db.error.unsafe_role", "db.ask.openSql", "db.workspace.trimmed"]) {
      expect(dictionary[key], key).toBeTruthy();
    }
  }
  await import("../features/db/DbView");
  for (const language of ["vi", "en", "vi", "en"] as const) {
    setLanguage(language);
    expect(t("db.filter")).toBe(language === "vi" ? "Lọc bảng, view…" : "Filter tables, views…");
    const dictionary = language === "vi" ? vietnamese : en;
    for (const key of ["db.query.run", "db.grid.copyCsv", "db.grid.raw"]) {
      expect(t(key), key).toBe(dictionary[key]);
      expect(t(key), key).not.toBe(key);
    }
  }
});
