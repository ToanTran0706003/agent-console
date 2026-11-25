import { expect, test } from "vitest";
import { persistable, restore, migratePanelWidth, type DbWorkspace } from "./dbWorkspace";
import { FakeApi } from "../ipc/fake";
const workspace = (): DbWorkspace => ({ version: 1, currentConnectionId: "db-production", selectedDatabase: {},
  tabs: [{ kind: "query", id: "q", connectionId: "db-production", database: "banhang", number: 1, sql: "select 1" }],
  activeTabId: "q", recent: {}, panelWidth: 280 });
// S-DB-10
test("persistable_drops_rows_and_error_detail", () => {
  const w = workspace();
  Object.assign(w, { password: "SECRET", rows: [["VALUE"]] });
  Object.assign(w.tabs[0]!, { rows: [["VALUE"]], error: { detail: "DETAIL" }, lastRun: {
    keyword: "SELECT", rows: 2, durationMs: 12, finishedAt: "2026-11-25T00:00:00Z", failed: true, sqlstate: "42703", detail: "DETAIL",
  } });
  const result = persistable(w);
  expect(JSON.stringify(result)).not.toMatch(/SECRET|VALUE|DETAIL/);
  expect(result.tabs[0]).toHaveProperty("lastRun.sqlstate", "42703");
});
// S-DB-10
test("persistable_caps_tabs_and_sql", () => {
  const w = workspace();
  w.tabs = Array.from({ length: 35 }, (_, i) => ({ kind: "query", id: `q${i}`, connectionId: "db-production", database: "banhang", number: i + 1, sql: "漢😀".repeat(100_000) }));
  w.activeTabId = "q34";
  const result = persistable(w);
  expect(result.tabs).toHaveLength(30);
  expect(result.tabs.some(tab => tab.id === "q34")).toBe(true);
  expect(new TextEncoder().encode(JSON.stringify(result)).length).toBeLessThanOrEqual(1024 * 1024);
  for (const tab of result.tabs) if (tab.kind === "query") {
    expect(new TextEncoder().encode(tab.sql).length).toBeLessThanOrEqual(256 * 1024);
    expect(tab.sql).not.toMatch(/[\uD800-\uDBFF]$/);
  }
  expect(w.tabs).toHaveLength(35);
});
// S-DB-10
test("restore_drops_unknown_connections", () => {
  const w = workspace();
  const connections = new FakeApi().seed.dbConnections;
  w.tabs.push({ ...w.tabs[0]!, id: "missing", connectionId: "deleted" });
  const result = restore(JSON.stringify(w), connections);
  expect(result.dropped).toBe(1);
  expect(result.workspace.tabs.map(tab => tab.id)).toEqual(["q"]);
});
// S-DB-10
test("corrupt_saved_workspace_starts_empty", () => {
  for (const raw of ["broken", "null", "[]", '{"version":1}', JSON.stringify({ ...workspace(), tabs: [null] })]) {
    expect(restore(raw, []).workspace.tabs).toEqual([]);
  }
});
// S-DB-10
test("newer_version_starts_empty", () => {
  expect(restore(JSON.stringify({ ...workspace(), version: 2 }), new FakeApi().seed.dbConnections).workspace.tabs).toEqual([]);
});
// S-DB-10
test("panel_width_migrated_once", () => {
  localStorage.clear();
  localStorage.setItem("ac.db.panelWidth", "999");
  expect(migratePanelWidth(workspace()).panelWidth).toBe(360);
  expect(localStorage.getItem("ac.db.panelWidth")).toBeNull();
  expect(migratePanelWidth({ ...workspace(), panelWidth: 300 }).panelWidth).toBe(300);
  localStorage.clear();
});
