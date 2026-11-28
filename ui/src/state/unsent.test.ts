import { afterEach, expect, test, vi } from "vitest";
import { FakeApi } from "../ipc/fake";

const KEY = "ac.unsent.v1";
let loaded: typeof import("./unsent") | undefined;
const reload = async () => {
  // A real reload flushes on pagehide; model it before replacing this module.
  loaded?.flushDrafts();
  vi.resetModules();
  loaded = await import("./unsent");
  return loaded.useUnsent;
};

afterEach(() => {
  loaded?.useUnsent.getState().reset();
  loaded?.flushDrafts();
  localStorage.removeItem(KEY);
  vi.restoreAllMocks();
  vi.useRealTimers();
});

// S-RS-17
test("keystrokes_write_storage_once_after_a_pause", async () => {
  const store = await reload();
  const { flushDrafts, DRAFT_SAVE_MS } = await import("./unsent");
  vi.useFakeTimers();
  const text = "x".repeat(100_000);
  const reads = vi.fn(() => text);
  for (let i = 0; i < 5; i++) {
    store.getState().set(`large-${i}`, { text });
    Object.defineProperty(store.getState().bySession[`large-${i}`]!, "text", { get: reads, configurable: true });
  }
  flushDrafts();
  reads.mockClear();
  const writes = vi.spyOn(Storage.prototype, "setItem");
  const stringify = vi.spyOn(JSON, "stringify");
  try {
    for (let i = 0; i < 50; i++) {
      store.getState().set("editing", { text: `typed ${i}` });
      vi.advanceTimersByTime(10);
    }
    expect(writes).not.toHaveBeenCalled();
    expect(stringify).not.toHaveBeenCalled();
    expect(reads).not.toHaveBeenCalled();
    vi.advanceTimersByTime(DRAFT_SAVE_MS - 11);
    expect(writes).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(writes).toHaveBeenCalledOnce();
    expect(JSON.parse(localStorage.getItem(KEY)!).state.bySession.editing.text).toBe("typed 49");
  } finally {
    writes.mockRestore(); stringify.mockRestore(); vi.useRealTimers();
  }
});

// S-RS-17
test("opening_another_session_writes_at_once", async () => {
  const store = await reload();
  const { useUi } = await import("./ui");
  const { setCurrentApi } = await import("../ipc/context");
  setCurrentApi(new FakeApi());
  useUi.setState({ currentSessionId: "s-a" });
  store.getState().set("s-a", { text: "before switch" });
  const writes = vi.spyOn(Storage.prototype, "setItem");
  try {
    useUi.getState().openSession("s-b");
    expect(writes).toHaveBeenCalledWith(KEY, expect.any(String));
    expect(JSON.parse(localStorage.getItem(KEY)!).state.bySession["s-a"].text).toBe("before switch");
  } finally { writes.mockRestore(); }
});

// S-RS-17
test("hiding_or_leaving_the_page_writes_at_once", async () => {
  const store = await reload();
  const { wireStores } = await import("./wire");
  const off = wireStores(new FakeApi());
  const writes = vi.spyOn(Storage.prototype, "setItem");
  try {
    store.getState().set("s", { text: "hidden" });
    writes.mockClear();
    vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    document.dispatchEvent(new Event("visibilitychange"));
    expect(writes).toHaveBeenCalledWith(KEY, expect.any(String));
    store.getState().set("s", { text: "leaving" });
    writes.mockClear();
    window.dispatchEvent(new Event("pagehide"));
    expect(writes).toHaveBeenCalledWith(KEY, expect.any(String));
    expect(JSON.parse(localStorage.getItem(KEY)!).state.bySession.s.text).toBe("leaving");
  } finally { off(); writes.mockRestore(); vi.restoreAllMocks(); }
});

// S-RS-17
test("quit_request_writes_at_once", async () => {
  const store = await reload();
  const { wireStores } = await import("./wire");
  const api = new FakeApi();
  const off = wireStores(api);
  store.getState().set("s", { text: "before quit" });
  const writes = vi.spyOn(Storage.prototype, "setItem");
  try {
    api.emit("app://quit-requested", { sessions: 1, terminals: 0, uncounted: false });
    expect(writes).toHaveBeenCalledWith(KEY, expect.any(String));
    expect(JSON.parse(localStorage.getItem(KEY)!).state.bySession.s.text).toBe("before quit");
  } finally { off(); writes.mockRestore(); }
});

// S-RS-17
test("clearing_persisted_storage_cancels_a_pending_write", async () => {
  const store = await reload();
  store.getState().set("s", { text: "do not restore this" });
  store.persist.clearStorage();
  loaded!.flushDrafts();
  expect(localStorage.getItem(KEY)).toBeNull();
});

// S-RS-17
test("unavailable_storage_keeps_the_latest_draft_in_memory", async () => {
  const store = await reload();
  const blocked = vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => { throw new Error("storage full"); });
  try {
    expect(() => { store.getState().set("s", { text: "still here" }); loaded!.flushDrafts(); }).not.toThrow();
    expect(store.getState().bySession.s?.text).toBe("still here");
  } finally { blocked.mockRestore(); }
  store.getState().set("s", { text: "latest" });
  loaded!.flushDrafts();
  expect(JSON.parse(localStorage.getItem(KEY)!).state.bySession.s.text).toBe("latest");
});

// S-RS-13: preserve the existing disk guarantee through the new Sending representation.
test("in_flight_text_stays_on_disk_until_settled", async () => {
  const store = await reload();
  const draft = { text: "sending", attachments: ["private.txt"] };
  store.getState().set("s", draft);
  store.getState().beginSend("s", draft, false, null, "transcript");
  expect(JSON.parse(localStorage.getItem(KEY)!).state.bySession.s).toEqual({ text: "sending" });
  store.getState().set("s", { text: "next" });
  loaded!.flushDrafts(); // Typed drafts now wait for the save pause or a lifecycle flush.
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
  loaded!.flushDrafts();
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
  loaded!.flushDrafts();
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
  loaded!.flushDrafts();
  expect(localStorage.getItem(KEY)).toBeNull();
});
