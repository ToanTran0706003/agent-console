import { expect, test } from "vitest";
import * as paging from "../resultPaging";
import { copySelection, type CopyFormat } from "./copyFormats";

const columns = [{ name: "id", type_name: "int8" }, { name: "name", type_name: "text" }, { name: "unused", type_name: "text" }];
const rows = [["1", "first", "x"], ["2", "second", "y"], ["3", "third", "z"]];
const store = new paging.RowStore(rows);
const sel = { anchor: { row: 1, col: 0 }, end: { row: 2, col: 1 } };

// S-DB-16: spreadsheet pastes must preserve embedded delimiters and quotes.
test("tsv_quotes_tabs_newlines_and_double_quotes", () => {
  const source = new paging.RowStore([['x\ty\n"z"', null]]);
  const meta = [{ name: "a\tb", type_name: "text" }, { name: "empty", type_name: "text" }];
  expect(copySelection("tsv", meta, source, null, { headers: true })).toBe('"a\tb"\tempty\n"x\ty\n""z"""\t');
});

// S-DB-16
test.each([
  ["tsv", "id\tname\n2\tsecond\n3\tthird"],
  ["csv", "id,name\r\n2,second\r\n3,third"],
  ["json", JSON.stringify([{ id: "2", name: "second" }, { id: "3", name: "third" }], null, 2)],
  ["markdown", "| id | name |\n| --- | --- |\n| 2 | second |\n| 3 | third |"],
  ["insert", 'INSERT INTO "public"."items" ("id", "name") VALUES (2, \'second\'), (3, \'third\');'],
] as [CopyFormat, string][])("copy_formats_use_selection_with_headers (%s)", (format, expected) => {
  expect(copySelection(format, columns, store, sel, { headers: true, table: '"public"."items"' })).toBe(expected);
});

// S-DB-16
test("insert_quotes_literals_and_nulls", () => {
  const cells = [["9007199254740993", "O'Brien", null, "t", "NaN"]];
  const source = new paging.RowStore(cells);
  const meta = [columns[0]!, columns[1]!, { name: "empty", type_name: "text" }, { name: "ok", type_name: "bool" }, { name: "n", type_name: "numeric" }];
  expect(copySelection("insert", meta, source, null, { headers: true, table: '"odd""table"' }))
    .toBe('INSERT INTO "odd""table" ("id", "name", "empty", "ok", "n") VALUES (9007199254740993, \'O\'\'Brien\', NULL, TRUE, \'NaN\');');
});

// S-DB-16
test("markdown_escapes_pipes", () => {
  const source = new paging.RowStore([["a|b\nc"]]);
  expect(copySelection("markdown", [columns[1]!], source, null, { headers: true })).toBe("| name |\n| --- |\n| a\\|b<br>c |");
});
// S-DB-16
test("csv_quotes_commas_quotes_newlines", () => {
  const source = new paging.RowStore([['a,"b"\nc']]);
  expect(copySelection("csv", [columns[1]!], source, null, { headers: true })).toBe('name\r\n"a,""b""\nc"');
});
