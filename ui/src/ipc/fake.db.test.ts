import { expect, it, vi } from "vitest";
import type { DbConnectionInput } from "../bindings/DbConnectionInput";
import type { DbError } from "../bindings/DbError";
import { FakeApi } from "./fake";
import { previewFake } from "./preview";

const input: DbConnectionInput = {
  id: null, name: "A test", host: "localhost", port: 5432, database: "db",
  username: "postgres", sslmode: "prefer", color: "#b45309",
  write_enabled: false, agent_access: false, password: "test-secret",
  environment: "none",
};

// S-DB-1
it("creates, sorts, updates and deletes connections without returning or logging passwords", async () => {
  const api = new FakeApi();
  const { connection: saved } = await api.dbConnectionSave(input);
  expect(saved.has_password).toBe(true);
  expect(saved).not.toHaveProperty("password");
  expect((await api.dbConnectionsList()).map(c => c.name)).toEqual([
    "A test", "Kho bán hàng (production)", "Thử nghiệm cục bộ",
  ]);
  expect((await api.dbConnectionSave({ ...input, id: saved.id, password: null })).connection.has_password).toBe(true);
  expect((await api.dbConnectionSave({ ...input, id: saved.id, password: "" })).connection.has_password).toBe(false);
  expect((await api.dbConnectionSave({ ...input, id: saved.id, password: "replacement" })).connection.has_password).toBe(true);
  expect(JSON.stringify(api.calls)).not.toMatch(/test-secret|replacement/);
  await expect(api.dbConnectionDelete(saved.id)).resolves.toBeNull();
  expect(await api.dbConnectionsList()).toHaveLength(2);
  await expect(api.dbConnectionDelete(saved.id)).rejects.toMatchObject({ kind: "not_found" });
  await expect(api.dbConnectionSave({ ...input, id: saved.id })).rejects.toMatchObject({ kind: "not_found" });
});

// S-DB-1
it("rejects invalid connection fields with structured errors", async () => {
  const api = new FakeApi();
  for (const fields of [{ name: " " }, { host: "" }, { database: "" }, { username: "" }, { port: 0 }, { color: "#000000" }]) {
    await expect(api.dbConnectionSave({ ...input, ...fields })).rejects.toMatchObject({
      kind: "invalid", message: expect.any(String), sqlstate: null, detail: null, hint: null, position: null,
    });
  }
});

// S-DB-1
it("tests role privileges and resolves the saved password without changing saved details", async () => {
  const api = new FakeApi();
  const { connection: saved } = await api.dbConnectionSave({ ...input, password: "sai" });
  await expect(api.dbConnectionTest({ ...input, id: saved.id, password: null })).rejects.toMatchObject({ kind: "auth" });
  await expect(api.dbConnectionTest({ ...input, id: saved.id, password: "" })).resolves.toEqual({
    server_version: "18.4", user: "postgres", superuser: true, can_write: true,
  });
  await expect(api.dbConnectionTest({ ...input, username: "reader" })).resolves.toEqual({
    server_version: "18.4", user: "reader", superuser: false, can_write: false,
  });
  expect((await api.dbConnectionsList())[0]).toEqual(saved);
});

// S-DB-1
it("parses PostgreSQL URIs, TLS, percent escapes, IPv6 and defaults", async () => {
  const api = new FakeApi();
  await expect(api.dbParseUri("postgres://user:pass@host:5433/db?sslmode=require&user=ignored")).resolves.toEqual({
    ...input, name: "db@host", host: "host", port: 5433, username: "user", sslmode: "require", password: "pass",
  });
  await expect(api.dbParseUri("postgresql://a%40b:p%3A%2F@[::1]/my%20db")).resolves.toMatchObject({
    username: "a@b", password: "p:/", host: "::1", database: "my db", port: 5432, sslmode: "prefer",
  });
  await expect(api.dbParseUri(" POSTGRESQL:///sales ")).resolves.toMatchObject({
    host: "localhost", username: "postgres", database: "sales", password: null,
  });
  for (const uri of ["junk", "postgres://host/db?sslmode=wrong", "postgres://user:%FF@host/db"]) {
    await expect(api.dbParseUri(uri)).rejects.toMatchObject({ kind: "invalid" });
  }
  expect(JSON.stringify(api.calls)).not.toMatch(/user:pass|p%3A%2F/);
});

// S-DB-2
it("lists the seeded catalog and returns table structure and overload-specific DDL", async () => {
  const api = new FakeApi();
  const [production, local] = await api.dbConnectionsList();
  expect(production).toMatchObject({ name: "Kho bán hàng (production)", has_password: true, write_enabled: false, agent_access: false, color: "#b45309" });
  expect(local).toMatchObject({ name: "Thử nghiệm cục bộ", host: "localhost", write_enabled: true, color: "#4d7c5f" });
  const id = production!.id;
  await expect(api.dbDatabases(id)).resolves.toEqual(["banhang", "postgres"]);
  expect((await api.dbConnectionsList())[0]!.last_used_at).toEqual(expect.any(String));
  await expect(api.dbSchemas(id, "banhang")).resolves.toEqual([
    { name: "public", system: false }, { name: "kho", system: false },
    { name: "pg_catalog", system: true }, { name: "information_schema", system: true },
  ]);
  const objects = await api.dbObjects(id, "banhang", "public");
  expect(objects.filter(o => o.kind === "table").map(o => o.name)).toEqual(["chi_tiet_don_hang", "don_hang", "khach_hang", "san_pham"]);
  expect(new Set(objects.map(o => o.kind))).toEqual(new Set(["table", "view", "materialized_view", "sequence", "function", "procedure"]));
  const routines = objects.filter(o => o.kind === "function");
  expect(routines).toHaveLength(2);
  expect(routines[0]!.name).toBe(routines[1]!.name);
  const [first, second] = await Promise.all(routines.map(o => api.dbObjectDdl(id, "banhang", "public", o.name, o.kind, o.signature)));
  expect(first).toContain("CREATE FUNCTION");
  expect(first).not.toBe(second);
  const info = await api.dbTableInfo(id, "banhang", "public", "don_hang");
  expect(info).toMatchObject({ row_estimate: expect.any(Number), total_bytes: expect.any(Number) });
  expect(info.columns.length).toBeGreaterThan(1);
  expect(info.indexes).toContainEqual(expect.objectContaining({ primary: true }));
  expect(info.constraints.map(c => c.kind)).toEqual(expect.arrayContaining(["primary_key", "foreign_key", "unique", "check"]));
  expect(info.triggers).toHaveLength(1);
  await expect(api.dbObjectDdl(id, "banhang", "public", "don_hang", "table", null)).resolves.toMatch(/CREATE TABLE.*don_hang/);
  await expect(api.dbTableInfo(id, "banhang", "public", routines[0]!.name)).rejects.toMatchObject({ kind: "invalid" });
  await expect(api.dbDatabases("missing")).rejects.toMatchObject({ kind: "not_found" });
  await expect(api.dbObjects(id, "banhang", "missing")).rejects.toMatchObject({ kind: "not_found" });
});

// S-DB-2
it("delays answers and rejects only the next DB call with the injected error", async () => {
  const api = new FakeApi();
  const error: DbError = { kind: "connect", message: "connection refused", sqlstate: null, detail: null, hint: null, position: null, rejection: null };
  api.dbFailNext = error;
  api.dbLatencyMs = 20;
  vi.useFakeTimers();
  try {
    const failed = expect(api.dbConnectionsList()).rejects.toBe(error);
    const resolved = vi.fn();
    const next = api.dbConnectionsList().then(resolved);
    await vi.advanceTimersByTimeAsync(19);
    expect(resolved).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    await failed;
    await next;
    expect(resolved).toHaveBeenCalledOnce();
  } finally {
    vi.useRealTimers();
  }
});

// S-DB-2
it("previews empty, large and unavailable database states", async () => {
  await expect(previewFake("empty").dbConnectionsList()).resolves.toEqual([]);
  const huge = previewFake("db-huge");
  const [first] = await huge.dbConnectionsList();
  const objects = await huge.dbObjects(first!.id, "banhang", "public");
  expect(objects).toHaveLength(1000);
  expect(objects[0]).toMatchObject({ name: "bang_0001", kind: "table" });
  expect(objects[999]).toMatchObject({ name: "bang_1000", kind: "table" });
  await expect(huge.dbTableInfo(first!.id, "banhang", "public", "bang_1000")).resolves.toMatchObject({ kind: "table" });
  const unavailable = previewFake("db-error");
  const [bad, good] = await unavailable.dbConnectionsList();
  await expect(unavailable.dbDatabases(bad!.id)).rejects.toMatchObject({ kind: "connect", message: "connection refused (os error 10061)" });
  await expect(unavailable.dbDatabases(good!.id)).resolves.toContain("postgres");
});

// S-DB-2: the fake's server lists a database a connection was edited to point at
it("editing a connection's database makes that database browsable", async () => {
  const api = new FakeApi();
  const [first] = await api.dbConnectionsList();
  const { id, name, host, port, username, sslmode, color, write_enabled, agent_access, environment } = first!;
  await api.dbConnectionSave({ id, name, host, port, database: "kho_moi", username, sslmode, color, write_enabled, agent_access, environment, password: null });
  expect(await api.dbDatabases(id)).toContain("kho_moi");
  expect((await api.dbSchemas(id, "kho_moi")).map(s => s.name)).toContain("public");
});
