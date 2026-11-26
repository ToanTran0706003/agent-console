import { expect, test } from "vitest";
import * as paging from "./resultPaging";

function store() {
  expect(paging).toHaveProperty("RowStore", expect.any(Function));
  return new paging.RowStore();
}

// S-DB-16
test("append_page_keeps_old_pages", () => {
  const first = [["a"], ["b"]];
  const a = store().append(first);
  const b = a.append([["c"]]);
  expect(a.length).toBe(2); expect(b.length).toBe(3);
  expect(b.row(0)).toBe(first[0]); expect(b.row(1)).toBe(first[1]);
  expect(() => a.row(2)).toThrow(RangeError);
  const branch = a.append([["branch"]]);
  expect(b.row(2)).toEqual(["c"]); expect(branch.row(2)).toEqual(["branch"]);
});

// S-DB-16: appending never visits a previous page's rows.
test("hundred_pages_append_linear", () => {
  let rows = store(); let reads = 0;
  for (let page = 0; page < 100; page++) {
    const next = new Proxy(Array.from({ length: 1000 }, (_, i) => [String(page * 1000 + i)]), {
      get(target, key, receiver) { if (typeof key === "string" && /^\d+$/.test(key)) reads++; return Reflect.get(target, key, receiver); },
    });
    rows = rows.append(next);
  }
  expect(rows.length).toBe(100_000); expect(reads).toBeLessThanOrEqual(100_000);
  expect(rows.row(0)).toEqual(["0"]); expect(rows.row(99_999)).toEqual(["99999"]);
});

// S-DB-16: the real paging path must retain the first page, not concatenate it.
test("append_db_page_uses_row_store", () => {
  const first = [["first"]];
  const run = { results: [{ rows: first, has_more: true }], notices: [] } as unknown as Parameters<typeof paging.appendDbPage>[0];
  const page = { rows: [["next"]], has_more: false, notices: [] };
  const next = paging.appendDbPage(run, page);
  expect(next.results[0]!.rows).toBeInstanceOf(paging.RowStore);
  expect((next.results[0]!.rows as paging.RowStore).row(0)).toBe(first[0]);
  expect(next.results[0]!.has_more).toBe(false); expect(first).toHaveLength(1);
});
