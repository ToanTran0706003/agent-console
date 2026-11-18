import { expect, it, vi } from "vitest";
import { FakeApi } from "./fake";
import { previewFake } from "./preview";

const connection = "db-production";
const database = "banhang";

// S-DB-3
it("splits SQL outside quotes and reports UTF-16 ranges", async () => {
  const sql = "  select '🚀;it''s';\nselect \"a;b\";";
  const parts = await new FakeApi().dbSplit(sql);
  expect(parts).toEqual([
    { from: 2, to: 19, keyword: "SELECT", kind: "read" },
    { from: 21, to: 33, keyword: "SELECT", kind: "read" },
  ]);
  expect(parts.map(({ from, to }) => sql.slice(from, to))).toEqual(["select '🚀;it''s'", 'select "a;b"']);
  await expect(new FakeApi().dbSplit("-- select 1;\nselect 1 /* trailing ; */;"))
    .resolves.toEqual([{ from: 13, to: 21, keyword: "SELECT", kind: "read" }]);
});

// S-DB-3
it("returns the seeded table columns and pages only the last result", async () => {
  const api = new FakeApi();
  const run = await api.dbRun("tab", connection, database,
    'select * from "public"."don_hang"; select * from generate_series(1, 2001)', null);
  const [buffered, paged] = run.results;
  expect(buffered!.columns.map(column => column.name)).toEqual(["id", "ma", "khach_hang_id", "tong_tien", "cap_nhat_luc"]);
  expect(buffered).toMatchObject({ truncated: true, has_more: false });
  expect(buffered!.rows).toHaveLength(10_000);
  expect(paged!.rows).toHaveLength(1000);
  expect(paged!.has_more).toBe(true);
  const second = await api.dbFetch("tab");
  expect(second.rows).toHaveLength(1000);
  expect(second.rows[0]).toEqual(["1001"]);
  expect(second.has_more).toBe(true);
  await expect(api.dbFetch("tab")).resolves.toMatchObject({ rows: [["2001"]], has_more: false });
});

// S-DB-3
it("rejects the whole script with the offending token's range and records the failure", async () => {
  const api = new FakeApi();
  const sql = "select '🚀';\n  uPDaTe don_hang set x = 1";
  await expect(api.dbRun("tab", connection, database, sql, null)).rejects.toMatchObject({
    kind: "rejected",
    rejection: { statement: 1, from: 15, to: 21, reason: "read_only", token: "uPDaTe" },
  });
  await expect(api.dbRun("tab", "db-local", database, "BEGIN; COMMIT", null)).rejects.toMatchObject({
    kind: "rejected", rejection: { statement: 0, reason: "transaction_control", token: "BEGIN" },
  });
  await expect(api.dbRun("tab", "db-local", database, "update don_hang set x = 1", null)).resolves.toMatchObject({
    read_only: false,
  });
  await expect(api.dbRun("tab", "db-local", database, "select 1", null)).resolves.toMatchObject({ read_only: true });
  await api.dbRun("tab", connection, database, "select 1", null);
  const history = await api.dbHistory(connection, 500, null);
  expect(history.map(entry => entry.sql)).toEqual(["select 1", sql]);
  expect(history[0]!.error).toBeNull();
  expect(history[1]!.error).toEqual(expect.any(String));
  await expect(api.dbHistory(connection, 1, history[0]!.id)).resolves.toEqual([history[1]]);
});

// S-DB-3
it("keeps one pending run per tab and lets it be cancelled", async () => {
  const api = new FakeApi();
  const pending = api.dbRun("tab", connection, database, "select pg_sleep(60)", null);
  const cancelled = expect(pending).rejects.toMatchObject({ kind: "cancelled" });
  await expect(api.dbRun("tab", connection, database, "select 1", null)).rejects.toMatchObject({ kind: "invalid" });
  await expect(api.dbCancel("tab")).resolves.toBeNull();
  await cancelled;
  await expect(api.dbRun("tab", connection, database, "select 1", null)).resolves.toMatchObject({ read_only: true });
});

// S-DB-3
it("expires idle pages and discards them when the tab closes", async () => {
  const api = new FakeApi();
  vi.useFakeTimers();
  try {
    const sql = "select * from generate_series(1, 3000)";
    await api.dbRun("idle", connection, database, sql, null);
    vi.advanceTimersByTime(4 * 60_000);
    await expect(api.dbFetch("idle")).resolves.toMatchObject({ has_more: true });
    vi.advanceTimersByTime(5 * 60_000);
    await expect(api.dbFetch("idle")).rejects.toMatchObject({ kind: "expired" });
    await api.dbRun("closed", connection, database, sql, null);
    await expect(api.dbCloseTab("closed")).resolves.toBeNull();
    await expect(api.dbFetch("closed")).rejects.toMatchObject({ kind: "expired" });
  } finally {
    vi.useRealTimers();
  }
});

// S-DB-3
it("returns an EXPLAIN JSON plan and captures a notice", async () => {
  const api = new FakeApi();
  const explained = await api.dbRun("tab", connection, database, "select 1", { analyze: false });
  expect(explained.results).toEqual([]);
  expect(JSON.parse(explained.plan!)).toMatchObject([{ Plan: { "Node Type": expect.any(String) } }]);
  const run = await api.dbRun("tab", connection, database, "RAISE NOTICE 'Bonjour'; select 1", null);
  expect(run.notices).toEqual([{ severity: "NOTICE", message: "Bonjour", detail: null, hint: null }]);
});

// S-DB-3
it("generates the 100k mixed-type preview rows page by page", async () => {
  const api = previewFake("db-huge");
  const allocations = vi.spyOn(Array, "from");
  try {
    const query = await api.dbRun("tab", connection, database, "SeLeCt * fRoM BiG", null);
    const first = query.results[0]!;
    const initialAllocations = allocations.mock.calls.map(([source]) => (source as ArrayLike<unknown>).length ?? 0);
    expect(Math.max(...initialAllocations)).toBe(1000);
    expect(first.columns.map(column => column.type_name)).toEqual(expect.arrayContaining(
      ["int4", "text", "numeric", "timestamptz", "bool", "jsonb"],
    ));
    expect(first.columns).toHaveLength(10);
    expect(first.rows).toHaveLength(1000);
    expect(first.rows[0]![6]).toBeNull();
    expect(first.has_more).toBe(true);

    let rows = first.rows.length;
    for (let page = 1; page < 100; page++) {
      const next = await api.dbFetch("tab");
      expect(next.rows[0]).toContain("Row " + (page * 1000 + 1));
      expect(next.rows).toHaveLength(1000);
      expect(next.has_more).toBe(page < 99);
      rows += next.rows.length;
    }
    expect(rows).toBe(100_000);
    await expect(api.dbFetch("tab")).rejects.toMatchObject({ kind: "expired" });
  } finally {
    allocations.mockRestore();
  }
});

// S-DB-6
it("simulates export and lets tests supply the next save path", async () => {
  const api = new FakeApi();
  expect(await api.pickSavePath("rows.json", [])).toBeNull();
  api.nextPickedSavePath = "C:\\Exports\\rows.json";
  expect(await api.pickSavePath("rows.json", [])).toBe("C:\\Exports\\rows.json");
  expect(await api.pickSavePath("rows.json", [])).toBeNull();
  await expect(api.dbExport(connection, database, "select * from generate_series(1, 1200)", "json", "rows.json"))
    .resolves.toEqual({ rows: 1200, bytes: expect.any(Number) });
  await expect(api.dbExport("db-local", database, "delete from don_hang", "json", "rows.json"))
    .rejects.toMatchObject({ kind: "invalid" });
});
