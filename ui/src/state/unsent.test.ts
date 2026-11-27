import { afterEach, expect, test, vi } from "vitest";
import { FakeApi } from "../ipc/fake";

const KEY = "ac.unsent.v1";
const reload = async () => {
  vi.resetModules();
  return (await import("./unsent")).useUnsent;
};

afterEach(() => localStorage.removeItem(KEY));

// S-RS-13: preserve the existing disk guarantee through the new Sending representation.
test("in_flight_text_stays_on_disk_until_settled", async () => {
  const store = await reload();
  const draft = { text: "sending", attachments: ["private.txt"] };
  store.getState().set("s", draft);
  store.getState().beginSend("s", draft, false, null, "transcript");
  store.getState().set("s", { text: "next" });
  expect(JSON.parse(localStorage.getItem(KEY)!).state.bySession.s).toEqual({ text: "sending\nnext" });
  store.getState().finishSend("s", draft);
  expect(JSON.parse(localStorage.getItem(KEY)!).state.bySession.s).toEqual({ text: "next" });
  expect((await reload()).getState().bySession.s).toEqual({ text: "next", attachments: [] });
});

// S-CH-16
test("draft_survives_reload", async () => {
  const store = await reload();
  store.getState().set("s-a", { text: "draft a" });
  store.getState().set("s-b", { text: "draft b" });

  const restored = await reload();
  expect(restored.getState().bySession["s-a"]?.text).toBe("draft a");
  expect(restored.getState().bySession["s-b"]?.text).toBe("draft b");
  restored.getState().set("s-a", { text: "" });
  expect((await reload()).getState().bySession["s-a"]).toBeUndefined();
});

// S-CH-16
test("attachments_are_not_persisted", async () => {
  const store = await reload();
  store.getState().set("s-a", { text: "draft", attachments: ["temporary.png"] });
  store.getState().set("s-b", { attachments: ["attachment-only.png"] });
  expect(store.getState().bySession["s-a"]?.attachments).toEqual(["temporary.png"]);
  expect(JSON.parse(localStorage.getItem(KEY) ?? "null")).toEqual({
    version: 1,
    state: { bySession: { "s-a": { text: "draft" } } },
  });
  expect((await reload()).getState().bySession["s-a"]).toEqual({ text: "draft", attachments: [] });
});

// S-CH-16
test("corrupt_draft_storage_is_ignored", async () => {
  for (const raw of [
    "{",
    JSON.stringify({ version: 2, state: { bySession: { "s-a": { text: "draft" } } } }),
    JSON.stringify({ version: 1, state: { bySession: { "s-a": { text: 42 } } } }),
    JSON.stringify({ version: 1, state: { bySession: { "s-a": { text: "draft", attachments: ["foreign.png"] } } } }),
  ]) {
    localStorage.setItem(KEY, raw);
    const store = await reload();
    expect(store.persist.hasHydrated()).toBe(true);
    expect(store.getState().bySession).toEqual({});
  }
});

// S-CH-16
test("removed_session_drops_draft", async () => {
  const store = await reload();
  const { wireStores } = await import("./wire");
  const api = new FakeApi();
  const off = wireStores(api);
  try {
    store.getState().set("s-a", { text: "removed" });
    store.getState().set("s-b", { text: "kept" });
    api.emit("session-removed", { id: "s-a" });
    expect(store.getState().bySession["s-a"]).toBeUndefined();
    const restored = await reload();
    expect(restored.getState().bySession["s-a"]).toBeUndefined();
    expect(restored.getState().bySession["s-b"]?.text).toBe("kept");
  } finally {
    off();
  }
});

// S-CH-16
test("draft_cap_never_splits_char", async () => {
  const store = await reload();
  const prefix = "x".repeat(199_999);
  store.getState().set("s-a", { text: prefix + "🐙tail" });
  store.getState().set("s-b", { text: prefix.slice(1) + "🐙tail" });
  const stored = JSON.parse(localStorage.getItem(KEY) ?? "null").state.bySession;
  expect(stored["s-a"].text.length).toBe(199_999);
  expect(stored["s-a"].text).toBe(prefix);
  expect(stored["s-b"].text).toBe(prefix.slice(1) + "🐙");
  const restored = await reload();
  expect(restored.getState().bySession["s-a"]?.text).toBe(stored["s-a"].text);
  expect(restored.getState().bySession["s-b"]?.text).toBe(stored["s-b"].text);
});

// S-CH-16: a draft goes only on an explicit removal. A session list that lacks a session (stale, partial, a project
// list that missed one) never deletes what the user typed.
test("a_session_list_without_the_session_keeps_its_draft", async () => {
  const store = await reload();
  const { useSessions } = await import("./sessions");
  const { wireStores } = await import("./wire");
  const api = new FakeApi();
  await useSessions.getState().load(api);
  const known = api.sessions.find(session => session.project_id === "b")!.id;
  store.getState().set("not-in-this-list", { text: "typed while the list was loading" });
  store.getState().set(known, { text: "draft of a known session" });
  const off = wireStores(api);
  try {
    await api.projectRemove("b"); // the fake sends only projects-changed: a list that lacks the session
  } finally {
    off();
  }
  expect(store.getState().bySession["not-in-this-list"]?.text).toBe("typed while the list was loading");
  expect(store.getState().bySession[known]?.text).toBe("draft of a known session");
  const restored = await reload();
  expect(restored.getState().bySession["not-in-this-list"]?.text).toBe("typed while the list was loading");
  expect(restored.getState().bySession[known]?.text).toBe("draft of a known session");
});

// S-CH-16
test("no_drafts_leave_nothing_in_storage", async () => {
  const store = await reload();
  store.getState().set("s", { text: "x" });
  store.getState().set("s", { text: "" });
  expect(localStorage.getItem(KEY)).toBeNull();
});
