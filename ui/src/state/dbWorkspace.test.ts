import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { persistable, restore, flushDbWorkspace, useDbWorkspace, DB_WORKSPACE_KEY, type DbWorkspace } from "./dbWorkspace";
import { FakeApi } from "../ipc/fake";
import { resetters } from "./registry";
const workspace = (): DbWorkspace => ({ version: 1, currentConnectionId: "db-production", selectedDatabase: {},
  tabs: [{ kind: "query", id: "q", connectionId: "db-production", database: "banhang", number: 1, sql: "select 1" }],
  activeTabId: "q", recent: {}, panelWidth: 280 });

const connections = () => new FakeApi().seed.dbConnections;
beforeEach(() => {
  localStorage.clear();
  resetters.forEach(reset => reset());
});
afterEach(() => {
  vi.restoreAllMocks();
  localStorage.clear();
  resetters.forEach(reset => reset());
});

test("a rejected database workspace read blocks writes and removes", () => {
  const key = DB_WORKSPACE_KEY;
  const original = JSON.stringify(workspace());
  localStorage.setItem(key, original);
  localStorage.setItem("ac.db.panelWidth", "312");
  localStorage.setItem(`${key}.trimmed`, "1");
  const read = Storage.prototype.getItem;
  const get = vi.spyOn(Storage.prototype, "getItem").mockImplementation(function(this: Storage, item) {
    if (item === key) throw new DOMException("denied", "SecurityError");
    return read.call(this, item);
  });
  const set = vi.spyOn(Storage.prototype, "setItem");
  const remove = vi.spyOn(Storage.prototype, "removeItem");
  try {
    useDbWorkspace.getState().initialize(connections());
    useDbWorkspace.getState().update(w => ({ ...w, panelWidth: 300 }));
    flushDbWorkspace();
    expect({ writes: set.mock.calls, removes: remove.mock.calls }).toEqual({ writes: [], removes: [] });
    expect(read.call(localStorage, key)).toBe(original);
  } finally {
    get.mockRestore();
    set.mockRestore();
    remove.mockRestore();
  }
  useDbWorkspace.getState().retryLoad();
  flushDbWorkspace();
  expect(JSON.parse(localStorage.getItem(key)!)).toMatchObject({ tabs: workspace().tabs, panelWidth: 300 });
});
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
test("restore_keeps_valid_tabs_when_one_is_malformed", () => {
  const w = workspace();
  const result = restore(JSON.stringify({ ...w, tabs: [w.tabs[0], null, { kind: "query" }] }), new FakeApi().seed.dbConnections);
  expect(result.workspace.tabs).toEqual(w.tabs);
  expect(result.dropped).toBe(2);
  const partial = restore(JSON.stringify({ version: 1, tabs: w.tabs }), new FakeApi().seed.dbConnections);
  expect(partial.workspace.tabs).toEqual(w.tabs);
  expect(partial.workspace.panelWidth).toBe(280);
});
// S-DB-10
test("notice_quota_failure_does_not_prevent_workspace_save", () => {
  localStorage.clear();
  const w = workspace();
  w.tabs[0] = { ...w.tabs[0]!, sql: "x".repeat(256 * 1024 + 1) } as typeof w.tabs[number];
  useDbWorkspace.getState().initialize(connections());
  useDbWorkspace.getState().update(() => w);
  const original = Storage.prototype.setItem;
  const setter = vi.spyOn(Storage.prototype, "setItem").mockImplementation(function(this: Storage, key, value) {
    if (key === `${DB_WORKSPACE_KEY}.trimmed`) throw new DOMException("quota", "QuotaExceededError");
    original.call(this, key, value);
  });
  try {
    expect(() => flushDbWorkspace()).not.toThrow();
    expect(localStorage.getItem(DB_WORKSPACE_KEY)).not.toBeNull();
    expect(JSON.parse(localStorage.getItem(DB_WORKSPACE_KEY)!).tabs[0].sql).toHaveLength(256 * 1024);
  } finally { setter.mockRestore(); }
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
test("panel_width_migration_keeps_legacy_bytes_until_the_new_workspace_is_written", () => {
  localStorage.setItem("ac.db.panelWidth", "999");
  const set = vi.spyOn(Storage.prototype, "setItem").mockImplementationOnce(() => { throw new DOMException("quota", "QuotaExceededError"); });
  useDbWorkspace.getState().initialize(connections());
  expect(useDbWorkspace.getState().workspace.panelWidth).toBe(360);
  flushDbWorkspace();
  expect(localStorage.getItem("ac.db.panelWidth")).toBe("999");
  expect(localStorage.getItem(DB_WORKSPACE_KEY)).toBeNull();
  set.mockRestore();
  flushDbWorkspace();
  expect(localStorage.getItem("ac.db.panelWidth")).toBeNull();
  expect(JSON.parse(localStorage.getItem(DB_WORKSPACE_KEY)!).panelWidth).toBe(360);
});

test.each([
  ["{broken", "312"],
  [JSON.stringify({ ...workspace(), version: 2 }), "312"],
  [JSON.stringify({ ...workspace(), selectedDatabase: [] }), "312"],
  [JSON.stringify(workspace()), "{broken"],
])("failed workspace or legacy reads survive repeated startup and unload", (raw, legacy) => {
  localStorage.setItem(DB_WORKSPACE_KEY, raw);
  localStorage.setItem("ac.db.panelWidth", legacy);
  for (let restart = 0; restart < 2; restart++) {
    const store = useDbWorkspace.getState();
    store.initialize(connections());
    store.update(w => ({ ...w, panelWidth: 300 }));
    flushDbWorkspace();
    expect(useDbWorkspace.getState().loadState).toBe("error");
    expect(localStorage.getItem(DB_WORKSPACE_KEY)).toBe(raw);
    expect(localStorage.getItem("ac.db.panelWidth")).toBe(legacy);
    resetters.forEach(reset => reset());
  }
});
