import { expect, test } from "vitest";
import { FakeApi } from "./fake";

// S-DB-12
test("fake_export_accepts_markdown_and_cancel", async () => {
  const api = new FakeApi();
  const pending = api.dbExport("export", "db-production", "banhang", "SELECT pg_sleep(20)", "markdown", "C:\\rows.md");
  const rejected = expect(pending).rejects.toMatchObject({ kind: "cancelled" });
  await api.dbCancel("export");
  await rejected;
  await expect(api.dbExport("export", "db-production", "banhang", "SELECT 42", "markdown", "C:\\rows.md")).resolves.toMatchObject({ rows: 1 });
  expect(api.calls).toContainEqual({ name: "dbExport", args: ["export", "db-production", "banhang", "SELECT 42", "markdown", "C:\\rows.md"] });
});
