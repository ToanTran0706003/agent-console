import { afterEach, expect, test, vi } from "vitest";
import { setCurrentApi } from "../ipc/context";
import { FakeApi } from "../ipc/fake";
import { flushDrafts, hydrateDraft, useUnsent } from "./unsent";
import { useUi } from "./ui";
import { wireStores } from "./wire";

const KEY = "ac.unsent.v1";
const state = useUnsent.getState;
const legacy = (bySession: Record<string, { text: string }>) => JSON.stringify({ version: 1, state: { bySession } });
const writeCalls = (api: FakeApi) => api.calls.filter(c => c.name === "draftPut" || c.name === "draftRemove");

function setup() {
  const api = new FakeApi();
  setCurrentApi(api);
  return api;
}

afterEach(() => {
  state().reset();
  useUi.setState({ currentSessionId: null, viewer: null });
  localStorage.removeItem(KEY);
  vi.restoreAllMocks();
  vi.useRealTimers();
});

// S-RS-17
test("saves the latest edit 500 ms after typing stops", async () => {
  vi.useFakeTimers();
  const api = setup();
  await hydrateDraft(api, "s-a");
  state().set("s-a", { text: "older" });
  await vi.advanceTimersByTimeAsync(200);
  state().set("s-a", { text: "latest" });
  await vi.advanceTimersByTimeAsync(499);
  expect(writeCalls(api)).toHaveLength(0);
  await vi.advanceTimersByTimeAsync(1);
  expect(writeCalls(api)).toHaveLength(1);
  expect(await api.draftGet("session", "s-a")).toMatchObject({ text: "latest", revision: 1 });
});

test("acknowledges native quit after SQLite confirms the pending draft", async () => {
  const api = setup();
  const unwire = wireStores(api);
  try {
    await hydrateDraft(api, "s-a");
    let release!: () => void;
    const pending = new Promise<void>(resolve => { release = resolve; });
    const put = api.draftPut.bind(api);
    const saving = vi.spyOn(api, "draftPut").mockImplementation(async draft => {
      await pending;
      return put(draft);
    });
    const acknowledged = vi.spyOn(api, "draftFlushComplete");
    state().set("s-a", { text: "save before quit" });
    api.emit("app://draft-flush-requested", null);
    await vi.waitFor(() => expect(saving).toHaveBeenCalledOnce());
    expect(acknowledged).not.toHaveBeenCalled();
    release();
    await vi.waitFor(() => expect(acknowledged).toHaveBeenCalledOnce());
    expect(await api.draftGet("session", "s-a")).toMatchObject({ text: "save before quit" });
  } finally {
    unwire();
  }
});

// S-RS-17
test("reload_restores_attachments_even_without_text", async () => {
  const api = setup();
  await hydrateDraft(api, "s-a");
  await hydrateDraft(api, "s-b");
  state().set("s-a", { text: "Xin chào\nnext", attachments: ["temporary.png", "notes.txt"] });
  state().set("s-b", { attachments: ["attachment-only.png"] });
  expect(await flushDrafts()).toBe(true);
  state().reset();
  await hydrateDraft(api, "s-a");
  await hydrateDraft(api, "s-b");
  expect(state().bySession["s-a"]).toEqual({ text: "Xin chào\nnext", attachments: ["temporary.png", "notes.txt"] });
  expect(state().bySession["s-b"]).toEqual({ text: "", attachments: ["attachment-only.png"] });
  state().set("s-b", { attachments: [] });
  await flushDrafts();
  expect(await api.draftGet("session", "s-b")).toBeNull();
});

test("failed load keeps edits in memory and blocks puts and removes", async () => {
  const api = setup();
  const raw = legacy({ "s-a": { text: "old draft" } });
  localStorage.setItem(KEY, raw);
  api.failNext("draftGet", "disk unavailable");
  await hydrateDraft(api, "s-a");
  state().set("s-a", { attachments: ["notes.txt"] });
  expect(await flushDrafts()).toBe(false);
  expect(state().bySession["s-a"]?.attachments).toEqual(["notes.txt"]);
  expect(state().loadErrors["s-a"]).toBe(true);
  expect(writeCalls(api)).toEqual([]);
  expect(localStorage.getItem(KEY)).toBe(raw);
  await hydrateDraft(api, "s-a", true);
  expect(await flushDrafts()).toBe(true);
  expect(state().bySession["s-a"]).toEqual({ text: "old draft", attachments: ["notes.txt"] });
  expect(localStorage.getItem(KEY)).toBeNull();
});

test("lost save response retries the exact revision and retains the editing payload", async () => {
  const api = setup();
  const write = api.draftPut.bind(api);
  const put = vi.spyOn(api, "draftPut").mockImplementationOnce(async draft => {
    await write(draft);
    throw new Error("lost response");
  });
  await hydrateDraft(api, "s-a");
  state().set("s-a", { text: "keep me", attachments: ["notes.txt"] });
  expect(await flushDrafts("s-a")).toBe(false);
  expect(state().bySession["s-a"]).toEqual({ text: "keep me", attachments: ["notes.txt"] });
  expect(state().saveErrors["s-a"]).toBe(true);
  expect(await flushDrafts("s-a")).toBe(true);
  expect(put.mock.calls[1]).toEqual(put.mock.calls[0]);
  expect(state().saveErrors["s-a"]).toBe(false);
});

test("a save completion is scoped to its session", async () => {
  const api = setup();
  const write = api.draftPut.bind(api);
  let complete!: () => void;
  const wait = new Promise<void>(resolve => { complete = resolve; });
  vi.spyOn(api, "draftPut").mockImplementationOnce(async draft => {
    await wait;
    return write(draft);
  });
  await hydrateDraft(api, "s-a");
  await hydrateDraft(api, "s-b");
  state().set("s-a", { text: "first session" });
  const pending = flushDrafts("s-a");
  state().set("s-b", { text: "second session", attachments: ["b.txt"] });
  await flushDrafts("s-b");
  complete();
  await pending;
  expect(state().bySession["s-b"]).toEqual({ text: "second session", attachments: ["b.txt"] });
  expect(await api.draftGet("session", "s-b")).toMatchObject({ text: "second session", revision: 1 });
});

test("a controlled session switch awaits the prior draft", async () => {
  const api = setup();
  const write = api.draftPut.bind(api);
  let complete!: () => void;
  const wait = new Promise<void>(resolve => { complete = resolve; });
  vi.spyOn(api, "draftPut").mockImplementationOnce(async draft => {
    await wait;
    return write(draft);
  });
  await hydrateDraft(api, "s-a");
  useUi.setState({ currentSessionId: "s-a", view: "chat" });
  state().set("s-a", { text: "before switch" });
  useUi.getState().openSession("s-b");
  expect(useUi.getState().currentSessionId).toBe("s-a");
  complete();
  await vi.waitFor(() => expect(useUi.getState().currentSessionId).toBe("s-b"));
  expect(await api.draftGet("session", "s-a")).toMatchObject({ text: "before switch" });
});

test("hidden and leaving events flush edits ahead of the timer", async () => {
  const api = setup();
  const off = wireStores(api);
  try {
    await hydrateDraft(api, "s-a");
    state().set("s-a", { text: "hidden" });
    vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    document.dispatchEvent(new Event("visibilitychange"));
    expect(await api.draftGet("session", "s-a")).toMatchObject({ text: "hidden" });
    state().set("s-a", { text: "leaving" });
    window.dispatchEvent(new Event("pagehide"));
    await vi.waitFor(async () => expect(await api.draftGet("session", "s-a")).toMatchObject({ text: "leaving" }));
  } finally { off(); }
});

test("a failed legacy import leaves the original bytes until confirmation", async () => {
  const api = setup();
  const raw = legacy({ "s-a": { text: "old\nnext" }, untouched: { text: "another draft" } });
  localStorage.setItem(KEY, raw);
  api.failNext("draftPut", "disk full");
  await hydrateDraft(api, "s-a");
  expect(localStorage.getItem(KEY)).toBe(raw);
  expect(state().loadErrors["s-a"]).toBe(true);
  await hydrateDraft(api, "s-a", true);
  expect(await api.draftGet("session", "s-a")).toMatchObject({ text: "old\nnext", revision: 1 });
  expect(localStorage.getItem(KEY)).toBe(legacy({ untouched: { text: "another draft" } }));
});

test("a newer SQLite draft leaves the old legacy bytes intact", async () => {
  const api = setup();
  const raw = legacy({ "s-a": { text: "old" } });
  localStorage.setItem(KEY, raw);
  await api.draftPut({ kind: "session", session_id: "s-a", text: "new", attachments: ["new.txt"], revision: 2 });
  const put = vi.spyOn(api, "draftPut");
  await hydrateDraft(api, "s-a");
  expect(state().bySession["s-a"]).toEqual({ text: "new", attachments: ["new.txt"] });
  expect(put).not.toHaveBeenCalled();
  expect(localStorage.getItem(KEY)).toBe(raw);
});

test("clearing a newer SQLite draft cannot restore the older legacy text", async () => {
  const api = setup();
  const raw = legacy({ "s-a": { text: "old" } });
  localStorage.setItem(KEY, raw);
  await api.draftPut({ kind: "session", session_id: "s-a", text: "new", attachments: [], revision: 2 });
  await hydrateDraft(api, "s-a");
  state().set("s-a", { text: "" });
  expect(await flushDrafts()).toBe(true);
  state().reset();
  await hydrateDraft(api, "s-a");
  expect(state().bySession["s-a"]).toBeUndefined();
  expect(localStorage.getItem(KEY)).toBe(raw);
});

test("malformed legacy storage stays intact", async () => {
  const api = setup();
  for (const raw of ["{", '{"version":1,"state":{"bySession":{"s-a":{"text":42}}}}']) {
    localStorage.setItem(KEY, raw);
    state().reset();
    await hydrateDraft(api, "s-a");
    expect(state().bySession).toEqual({});
    expect(localStorage.getItem(KEY)).toBe(raw);
  }
  expect(writeCalls(api)).toEqual([]);
});

test("an in-flight send never becomes part of the editing draft on reload", async () => {
  const api = setup();
  await hydrateDraft(api, "s-a");
  const outgoing = { text: "sending", attachments: ["private.txt"] };
  state().set("s-a", outgoing);
  expect(state().beginSend("s-a", outgoing, false, null, "transcript")).toBe(true);
  state().set("s-a", { text: "next", attachments: ["next.txt"] });
  await flushDrafts();
  state().reset();
  await hydrateDraft(api, "s-a");
  expect(state().bySession["s-a"]).toEqual({ text: "next", attachments: ["next.txt"] });
  expect(state().sendingBySession["s-a"]).toBeUndefined();
});

test("the persisted session cap preserves Unicode boundaries and the editor keeps full text", async () => {
  const api = setup();
  const prefix = "x".repeat(199_999);
  const text = prefix + "🐙tail";
  state().set("s-a", { text });
  state().set("s-b", { text: prefix.slice(1) + "🐙tail" });
  await flushDrafts();
  expect(state().bySession["s-a"]?.text).toBe(text);
  expect((await api.draftGet("session", "s-a"))?.text).toBe(prefix);
  expect((await api.draftGet("session", "s-b"))?.text).toBe(prefix.slice(1) + "🐙");
});

test("an explicit session removal forgets its draft and stops unsaved writes", async () => {
  const api = setup();
  const off = wireStores(api);
  try {
    state().set("s-a", { text: "removed" });
    state().set("s-b", { text: "kept" });
    api.emit("session-removed", { id: "s-a" });
    await flushDrafts();
    expect(state().bySession["s-a"]).toBeUndefined();
    expect(await api.draftGet("session", "s-a")).toBeNull();
    expect(await api.draftGet("session", "s-b")).toMatchObject({ text: "kept" });
  } finally { off(); }
});

test("a partial session list keeps the draft of an unlisted session", async () => {
  const api = setup();
  const off = wireStores(api);
  try {
    state().set("not-in-list", { text: "typed while the list was loading" });
    api.emit("projects-changed", api.seed.projects);
    await flushDrafts();
    state().reset();
    await hydrateDraft(api, "not-in-list");
    expect(state().bySession["not-in-list"]?.text).toBe("typed while the list was loading");
  } finally { off(); }
});
