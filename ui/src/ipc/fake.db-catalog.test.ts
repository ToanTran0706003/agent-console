import { expect, it } from "vitest";
import { FakeApi } from "./fake";

// S-DB-14
it("fake_catalog_from_seed", async () => {
  const api = new FakeApi();
  await expect(api.dbCatalog("db-production", "banhang")).resolves.toMatchObject({
    truncated: false,
    schemas: expect.arrayContaining([{ name: "public", functions: expect.arrayContaining(["tong_don_hang"]), relations: expect.arrayContaining([
      expect.objectContaining({ name: "don_hang", kind: "table", columns: expect.arrayContaining([
        { name: "id", type_name: "bigint", nullable: false, primary_key: true },
      ]), foreign_keys: [{ columns: ["khach_hang_id"], ref_schema: "public", ref_table: "khach_hang", ref_columns: ["id"] }] }),
    ]) }]),
  });
  const catalog = await api.dbCatalog("db-production", "banhang");
  expect(Number.isFinite(Date.parse(catalog.read_at))).toBe(true);
  expect(catalog.schemas.every(schema => schema.name !== "pg_catalog" && schema.name !== "information_schema")).toBe(true);
  catalog.schemas.find(schema => schema.name === "public")!.relations.length = 0;
  expect((await api.dbCatalog("db-production", "banhang")).schemas.find(schema => schema.name === "public")!.relations.length).toBeGreaterThan(0);
  expect(api.calls.filter(call => call.name === "dbCatalog").every(call => JSON.stringify(call.args) === '["db-production","banhang"]')).toBe(true);
  expect(api.calls.some(call => call.name === "dbRun")).toBe(false);
  await expect(api.dbCatalog("missing", "banhang")).rejects.toMatchObject({ kind: "not_found" });
  await expect(api.dbCatalog("db-production", "missing")).rejects.toMatchObject({ kind: "database" });
});

// S-DB-14
it.each(["relations", "columns", "bytes"] as const)("fake catalog bounds %s and marks the suffix truncated", async cap => {
  const api = new FakeApi();
  const objects = api.seed.dbCatalog.get("db-production")!.get("banhang")!;
  const original = objects.get("public")!.find(object => object.name === "don_hang")!;
  const relation = { ...original, name: "a", info: { ...original.info!, columns: [], comment: null } };
  if (cap === "relations") objects.set("public", Array.from({ length: 20_001 }, (_, i) => ({ ...relation, name: `t${String(i).padStart(5, "0")}` })));
  else if (cap === "columns") objects.set("public", [{ ...relation, info: { ...relation.info, columns: Array.from({ length: 100_001 }, (_, i) => ({ name: `c${i}`, data_type: "int", nullable: true, default: null, comment: null })) } }]);
  else objects.set("public", [{ ...relation, info: { ...relation.info, comment: "界\\\"".repeat(1_500_000) } }, { ...relation, name: "z" }]);
  const result = await api.dbCatalog("db-production", "banhang");
  expect(result.truncated).toBe(true);
  const tables = result.schemas.flatMap(schema => schema.relations);
  expect(tables.length).toBeLessThanOrEqual(20_000);
  expect(tables.reduce((n, table) => n + table.columns.length, 0)).toBeLessThanOrEqual(100_000);
  if (cap === "relations") expect(tables).toHaveLength(20_000);
  if (cap === "columns") expect(tables.reduce((n, table) => n + table.columns.length, 0)).toBe(100_000);
  expect(new TextEncoder().encode(JSON.stringify(result)).byteLength).toBeLessThanOrEqual(8 * 1024 * 1024);
  if (cap === "bytes") expect(tables.some(table => table.name === "z")).toBe(false);
});
