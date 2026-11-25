import { expect, test } from "vitest";
import type { DbCatalog } from "../../bindings/DbCatalog";
import { catalogFilter, schemaMarkdown } from "./catalog";

const catalog: DbCatalog = {
  read_at: "2026-11-25T00:00:00Z", truncated: false,
  schemas: [{ name: "chưa_mở", functions: ["tổng_tiền"], relations: [
    { name: "khách_hàng", kind: "table", comment: null, foreign_keys: [], columns: [
      { name: "mã", type_name: "bigint", nullable: false, primary_key: true },
    ] },
    { name: "đơn_hàng", kind: "table", comment: null, foreign_keys: [
      { columns: ["khách_id"], ref_schema: "chưa_mở", ref_table: "khách_hàng", ref_columns: ["mã"] },
    ], columns: [
      { name: "id", type_name: "bigint", nullable: false, primary_key: true },
      { name: "khách_id", type_name: "bigint", nullable: true, primary_key: false },
      { name: "giá_bán", type_name: "numeric(12,2)", nullable: false, primary_key: false },
    ] },
  ] }, { name: "zzz", functions: [], relations: [
    { name: "unrelated", kind: "view", comment: null, foreign_keys: [], columns: [] },
  ] }],
};

// S-DB-14
test("filter_finds_unopened_schema_tables_and_columns", () => {
  expect(catalogFilter(catalog, "chưa_mở")).toContainEqual({ schema: "chưa_mở" });
  expect(catalogFilter(catalog, "đơn_hàng")).toContainEqual({ schema: "chưa_mở", relation: catalog.schemas[0]!.relations[1] });
  expect(catalogFilter(catalog, "chưa_mở.đơn_hàng.giá_bán")).toEqual([
    { schema: "chưa_mở", relation: catalog.schemas[0]!.relations[1], column: catalog.schemas[0]!.relations[1]!.columns[2] },
  ]);
  expect(catalogFilter(catalog, "tổng_tiền")).toContainEqual({ schema: "chưa_mở", function: "tổng_tiền" });
  expect(catalogFilter(catalog, "absent")).toEqual([]);
});

// S-DB-14
test("filter_ignores_accents_and_case", () => {
  expect(catalogFilter(catalog, "  CHUA_MO.DON_HANG.GIA_BAN  ")).toEqual(catalogFilter(catalog, "chưa_mở.đơn_hàng.giá_bán"));
  expect(catalogFilter(catalog, "GIA_BAN")).toHaveLength(1);
  const many = structuredClone(catalog);
  many.schemas[1]!.relations = Array.from({ length: 501 }, (_, i) => ({ ...catalog.schemas[1]!.relations[0]!, name: "match_" + i }));
  expect(catalogFilter(many, "match")).toHaveLength(300);
  expect(catalogFilter(many, "match", Infinity)).toHaveLength(501);
  expect(catalogFilter(many, "match", 0)).toEqual([]);
});

// S-DB-14
test("schema_markdown_focus_first_and_caps", () => {
  const text = schemaMarkdown(catalog, ["chưa_mở.đơn_hàng"]);
  expect(text.indexOf("đơn_hàng")).toBeLessThan(text.indexOf("khách_hàng"));
  expect(text.indexOf("khách_hàng")).toBeLessThan(text.indexOf("unrelated"));
  const huge = structuredClone(catalog);
  huge.schemas[0]!.relations[1]!.columns = Array.from({ length: 1000 }, (_, i) => ({ name: "long_column_" + i, type_name: "character varying(255)", nullable: false, primary_key: false }));
  expect(schemaMarkdown(huge, ["chưa_mở.đơn_hàng"])).toHaveLength(8000);
  expect(schemaMarkdown(huge, ["chưa_mở.đơn_hàng"], 123)).toHaveLength(123);
  expect(schemaMarkdown(huge, [], 0)).toBe("");
});

// S-DB-14
test("schema_markdown_lists_pk_and_fk", () => {
  const text = schemaMarkdown(catalog, ["chưa_mở.đơn_hàng"]);
  expect(text).toContain('"id" bigint PRIMARY KEY NOT NULL');
  expect(text).toContain('FOREIGN KEY ("khách_id") REFERENCES "chưa_mở"."khách_hàng" ("mã")');
  expect(text).toContain('"giá_bán" numeric(12,2) NOT NULL');
  expect(schemaMarkdown(catalog, ["chưa_mở.khách_hàng"]).indexOf("đơn_hàng")).toBeLessThan(schemaMarkdown(catalog, ["chưa_mở.khách_hàng"]).indexOf("unrelated"));
});

// S-DB-14: dots inside identifiers must not confuse FK neighbours with qualified names.
test("schema_markdown_distinguishes_quoted_fk_targets", () => {
  const relation = catalog.schemas[1]!.relations[0]!;
  const data: DbCatalog = { ...catalog, schemas: [
    { name: "focus", functions: [], relations: [{ ...relation, name: "selected", foreign_keys: [{ columns: ["id"], ref_schema: "a.b", ref_table: "c", ref_columns: ["id"] }] }] },
    { name: "a.b", functions: [], relations: [{ ...relation, name: "c" }] },
    { name: "a", functions: [], relations: [{ ...relation, name: "b.c" }] },
  ] };
  const text = schemaMarkdown(data, ["focus.selected"]);
  expect(text.indexOf('VIEW "a.b"."c"')).toBeLessThan(text.indexOf('VIEW "a"."b.c"'));
});
