import { afterEach, expect, it, vi } from "vitest";
import type { DbConnectionInput } from "../bindings/DbConnectionInput";
import type { DbError } from "../bindings/DbError";
import { TauriApi } from "./tauri";

afterEach(() => vi.unstubAllGlobals());

const input: DbConnectionInput = {
  id: null, name: "Test", host: "localhost", port: 5432, database: "sales",
  username: "reader", sslmode: "prefer", color: "#b45309",
  write_enabled: false, agent_access: false, password: null,
  environment: "none",
};
const connectionId = "conn-1";
const database = "sales";
const schema = "public";
const name = "report";
const api = new TauriApi();

// S-DB-1
// S-DB-2
it.each([
  ["db_connections_list", {}, () => api.dbConnectionsList()],
  ["db_connection_save", { input, acceptUnsafeRole: false }, () => api.dbConnectionSave(input)],
  ["db_connection_save", { input, acceptUnsafeRole: true }, () => api.dbConnectionSave(input, true)],
  ["db_connection_duplicate", { id: connectionId, name: "Sales (copy)" }, () => api.dbConnectionDuplicate(connectionId, "Sales (copy)")],
  ["db_connection_status", {}, () => api.dbConnectionStatus()],
  ["db_connection_delete", { id: connectionId }, () => api.dbConnectionDelete(connectionId)],
  ["db_connection_test", { input }, () => api.dbConnectionTest(input)],
  ["db_parse_uri", { uri: "postgres://host/db" }, () => api.dbParseUri("postgres://host/db")],
  ["db_disconnect", { id: connectionId }, () => api.dbDisconnect(connectionId)],
  ["db_databases", { connectionId }, () => api.dbDatabases(connectionId)],
  ["db_schemas", { connectionId, database }, () => api.dbSchemas(connectionId, database)],
  ["db_objects", { connectionId, database, schema }, () => api.dbObjects(connectionId, database, schema)],
  ["db_table_info", { connectionId, database, schema, name }, () => api.dbTableInfo(connectionId, database, schema, name)],
  ["db_object_ddl", { connectionId, database, schema, name, kind: "function", signature: "id integer" },
    () => api.dbObjectDdl(connectionId, database, schema, name, "function", "id integer")],
] as const)("invokes %s with the Rust command argument keys", async (command, args, call) => {
  const invoke = vi.fn().mockResolvedValue(null);
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  await expect(call()).resolves.toBeNull();
  expect(invoke).toHaveBeenCalledExactlyOnceWith(command, args, undefined);
});

// S-DB-2
it("passes a DbError rejection through unchanged", async () => {
  const error: DbError = { kind: "server", message: "server text", sqlstate: "XX000", detail: null, hint: null, position: 2, rejection: null };
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke: vi.fn().mockRejectedValue(error) });
  await expect(api.dbDatabases(connectionId)).rejects.toBe(error);
});
