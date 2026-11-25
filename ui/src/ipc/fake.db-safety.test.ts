import { expect, it } from "vitest";
import { FakeApi } from "./fake";
import { setLanguage, t } from "../i18n";

// S-DB-13
it("fake_save_outcome_duplicate_status_and_prod_confirm", async () => {
  const api = new FakeApi();
  const [original] = await api.dbConnectionsList();
  const input = { ...original!, id: null, name: "Prod safety", environment: "prod" as const, write_enabled: true, agent_access: true, username: "postgres", password: "m17-private" };
  const outcome = await api.dbConnectionSave(input, true);
  expect(outcome).toMatchObject({ connection: { name: input.name, environment: "prod" }, role: { unsafe: { superuser: true, can_write: true } } });
  const { connection } = outcome;
  await expect(api.dbConnectionSave(input, false)).rejects.toMatchObject({ kind: "unsafe_role" });
  const copy = await api.dbConnectionDuplicate(connection.id, "Prod safety (copy)");
  expect(copy).toMatchObject({ name: "Prod safety (copy)", environment: "prod", write_enabled: false, agent_access: false, has_password: true });
  expect(copy.id).not.toBe(connection.id);
  expect(JSON.stringify({ outcome, copy, calls: api.calls })).not.toContain("m17-private");
  expect(await api.dbConnectionStatus()).toContainEqual({ id: connection.id, status: "idle" });
  await api.dbDatabases(connection.id);
  expect(await api.dbConnectionStatus()).toContainEqual({ id: connection.id, status: "connected" });
  await expect(api.dbRun("prod", connection.id, connection.database, "SELECT 1; UPDATE t SET a=2", null, null)).rejects.toMatchObject({ kind: "prod_confirm" });
  await expect(api.dbRun("prod", connection.id, connection.database, "UPDATE t SET a=2", null, "wrong")).rejects.toMatchObject({ kind: "prod_confirm" });
  await expect(api.dbRun("prod", connection.id, connection.database, "UPDATE t SET a=2", null, connection.database)).resolves.toMatchObject({ read_only: false });
  await expect(api.dbRun("prod", connection.id, connection.database, "SELECT 1", null, null)).resolves.toMatchObject({ read_only: true });
  await api.dbDisconnect(connection.id);
  expect(await api.dbConnectionStatus()).toContainEqual({ id: connection.id, status: "idle" });
});

// S-DB-13
it.each([ ["vi", "Sales (bản sao)"], ["en", "Sales (copy)"] ] as const)("duplicate_name_comes_from_t_in_%s", async (language, expected) => {
  setLanguage(language);
  try {
    const api = new FakeApi();
    const [original] = await api.dbConnectionsList();
    const name = t("db.connection.copyName", { name: "Sales" });
    expect(name).toBe(expected);
    const copy = await api.dbConnectionDuplicate(original!.id, name);
    expect(copy.name).toBe(expected);
  } finally {
    setLanguage("vi");
  }
});

// S-DB-13
it("fake_role_probe_is_atomic_and_unreachable_status_stays_cached", async () => {
  const api = new FakeApi();
  const [original] = await api.dbConnectionsList();
  const input = { ...original!, id: null, name: "Safe reader", environment: "staging" as const, username: "reader", password: "kept-private" };
  const outcome = await api.dbConnectionSave(input);
  expect(outcome).toMatchObject({ role: "safe", connection: { environment: "staging" } });
  await expect(api.dbConnectionSave({ ...input, id: outcome.connection.id, name: "Rejected", username: "postgres", agent_access: true, password: "rejected-private" })).rejects.toMatchObject({ kind: "unsafe_role" });
  expect((await api.dbConnectionsList()).find(c => c.id === outcome.connection.id)?.name).toBe("Safe reader");
  const offline = await api.dbConnectionSave({ ...input, name: "Offline", host: "offline.invalid" });
  expect(offline.role).toEqual({ unchecked: { kind: "connect" } });
  expect(await api.dbConnectionStatus()).toContainEqual({ id: offline.connection.id, status: { failed: { kind: "connect" } } });
  await api.dbDisconnect(offline.connection.id);
  expect(await api.dbConnectionStatus()).toContainEqual({ id: offline.connection.id, status: "idle" });
  expect(JSON.stringify(api.calls)).not.toMatch(/kept-private|rejected-private/);
});
