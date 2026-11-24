import { afterEach, expect, test, vi } from "vitest";
import { FakeApi } from "../ipc/fake";

const KEY = "ac.ledgerEdits.v2";
const LEGACY_KEY = "ac.ledgerEdits.v1";
const reload = async () => {
  vi.resetModules();
  return (await import("./ledgerEdits")).useLedgerEdits;
};

afterEach(() => {
  localStorage.removeItem(KEY);
  localStorage.removeItem(LEGACY_KEY);
});

// S-LG-3
test("ledger_edits_persist_text_only_and_cap_the_stored_copy", async () => {
  const store = await reload();
  const prefix = "x".repeat(199_999);
  const longEdit = prefix + "🐙tail";
  store.getState().set("s-long", "d-long", longEdit);
  store.getState().set("s-empty", "d-empty", "");

  const stored = localStorage.getItem(KEY);
  expect(stored, "Ledger edits must be saved to localStorage").not.toBeNull();
  const bySession = {
    "s-long": { draftId: "d-long", text: prefix },
    "s-empty": { draftId: "d-empty", text: "" },
  };
  expect(JSON.parse(stored!)).toEqual({ version: 2, state: { bySession } });
  expect(store.getState().bySession["s-long"]?.text).toBe(longEdit);
  expect((await reload()).getState().bySession).toEqual(bySession);
});

// S-LG-3
test("ledger_edits_drop_v1_without_a_draft_id", async () => {
  localStorage.setItem(LEGACY_KEY, JSON.stringify({ version: 1, state: { bySession: { "s-a": "old edit" } } }));
  expect((await reload()).getState().bySession).toEqual({});
  expect(localStorage.getItem(LEGACY_KEY)).toBeNull();
});

// S-LG-3
test("removed_session_clears_only_its_ledger_edit_and_drops_the_empty_key", async () => {
  const store = await reload();
  const { wireStores } = await import("./wire");
  const api = new FakeApi();
  const off = wireStores(api);
  try {
    store.getState().set("s-a", "d-a", "removed");
    store.getState().set("s-b", "d-b", "kept");
    api.emit("session-removed", { id: "s-a" });
    const remaining = { "s-b": { draftId: "d-b", text: "kept" } };
    expect(store.getState().bySession).toEqual(remaining);
    expect(JSON.parse(localStorage.getItem(KEY) ?? "null")?.state.bySession).toEqual(remaining);

    api.emit("session-removed", { id: "s-b" });
    expect(store.getState().bySession).toEqual({});
    expect(localStorage.getItem(KEY)).toBeNull();
  } finally {
    off();
  }
});
