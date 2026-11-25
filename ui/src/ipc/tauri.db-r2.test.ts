import { afterEach, expect, it, vi } from "vitest";
import { TauriApi } from "./tauri";

afterEach(() => vi.unstubAllGlobals());

// S-DB-3
it("invokes each DB-R2 command with its Rust name and camelCase arguments", async () => {
  const api = new TauriApi();
  const invoke = vi.fn().mockResolvedValue(null);
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  const tabId = "tab";
  const connectionId = "conn";
  const database = "banhang";
  const sql = "select * from don_hang";
  const explain = { analyze: false };
  const path = "C:\\Exports\\orders.csv";

  await api.dbSplit(sql);
  await api.dbRun(tabId, connectionId, database, sql, explain);
  await api.dbFetch(tabId);
  await api.dbCancel(tabId);
  await api.dbCloseTab(tabId);
  await api.dbHistory(connectionId, 50, null);
  await api.dbExport(tabId, connectionId, database, sql, "csv", path);

  expect(invoke.mock.calls).toEqual([
    ["db_split", { sql }, undefined],
    ["db_run", { tabId, connectionId, database, sql, explain, prodConfirm: null }, undefined],
    ["db_fetch", { tabId }, undefined],
    ["db_cancel", { tabId }, undefined],
    ["db_close_tab", { tabId }, undefined],
    ["db_history", { connectionId, limit: 50, before: null }, undefined],
    ["db_export", { tabId, connectionId, database, sql, format: "csv", path }, undefined],
  ]);
});

// S-DB-13
it("passes the typed target database name through IPC unchanged", async () => {
  const invoke = vi.fn().mockResolvedValue(null);
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  await new TauriApi().dbRun("tab", "connection", "target", "UPDATE t SET a=2", null, "target");
  expect(invoke).toHaveBeenCalledExactlyOnceWith("db_run", { tabId: "tab", connectionId: "connection", database: "target", sql: "UPDATE t SET a=2", explain: null, prodConfirm: "target" }, undefined);
});

// S-DB-6
it("passes the suggested name and filters to the native save dialog", async () => {
  const invoke = vi.fn().mockResolvedValue(null);
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  const filters = [{ name: "CSV", extensions: ["csv"] }];
  await expect(new TauriApi().pickSavePath("orders.csv", filters)).resolves.toBeNull();
  expect(invoke).toHaveBeenCalledWith("plugin:dialog|save", {
    options: { defaultPath: "orders.csv", filters },
  }, undefined);
});
