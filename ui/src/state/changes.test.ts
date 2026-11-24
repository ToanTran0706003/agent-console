import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { GitStatus } from "../bindings/GitStatus";
import { FakeApi } from "../ipc/fake";
import { useChanges, watchChanges } from "./changes";

const SID = "s-run";
const status = (...files: GitStatus["files"]): GitStatus => ({ branch: "demo/x", upstream: null, ahead: 0, behind: 0, files });
const file = (path: string, index: string, worktree: string) => ({ path, index, worktree, renamed_from: null });
const entry = () => useChanges.getState().bySession[SID];
const calls = (api: FakeApi, name: string) => api.calls.filter(c => c.name === name);
const fileChanged = (api: FakeApi) =>
  api.emit("transcript-appended", { session_id: SID, item: { seq: 9, at: "", event: { type: "file_changed", id: "x", path: "a", kind: "add", diff: null } } });

beforeEach(() => useChanges.getState().reset());
afterEach(() => {
  vi.useRealTimers();
  useChanges.getState().reset();
});

// S-CG-4
test("two views of one session share one status request and one refresh timer; the last to leave stops them", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  api.seed.gitStatusBySession[SID] = status(file("a", ".", "M"));
  const first = watchChanges(api, SID);
  const second = watchChanges(api, SID);
  await vi.advanceTimersByTimeAsync(0);
  expect(calls(api, "gitStatus")).toHaveLength(1);
  expect(entry()?.status?.files).toHaveLength(1);

  fileChanged(api);
  await vi.advanceTimersByTimeAsync(1000);
  expect(calls(api, "gitStatus")).toHaveLength(2); // one refresh, not one per view
  first(); // one view is left: it keeps the list fresh
  fileChanged(api);
  await vi.advanceTimersByTimeAsync(1000);
  expect(calls(api, "gitStatus")).toHaveLength(3);
  second(); // none is left
  fileChanged(api);
  await vi.advanceTimersByTimeAsync(5000);
  expect(calls(api, "gitStatus")).toHaveLength(3);
});

// S-CG-4
test("leaving cancels a refresh that was already waiting for its second", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const stop = watchChanges(api, SID);
  await vi.advanceTimersByTimeAsync(0);
  fileChanged(api);
  stop();
  await vi.advanceTimersByTimeAsync(5000);
  expect(calls(api, "gitStatus")).toHaveLength(1);
});

// S-CG-4
test("refreshes_one_second_after_turn_completed", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const stop = watchChanges(api, SID);
  await vi.advanceTimersByTimeAsync(0);
  const turnCompleted = (session_id: string) => api.emit("transcript-appended", {
    session_id,
    item: { seq: 10, at: "", event: { type: "turn_completed", duration_ms: null, input_tokens: null, output_tokens: null, cost_usd: null } },
  });
  turnCompleted("other");
  await vi.advanceTimersByTimeAsync(1000);
  expect(calls(api, "gitStatus")).toHaveLength(1);

  api.seed.gitStatusBySession[SID] = status(file("bash.txt", "?", "?"));
  turnCompleted(SID);
  await vi.advanceTimersByTimeAsync(999);
  expect(calls(api, "gitStatus")).toHaveLength(1);
  await vi.advanceTimersByTimeAsync(1);
  expect(calls(api, "gitStatus")).toHaveLength(2);
  expect(entry()?.status?.files).toEqual([file("bash.txt", "?", "?")]);
  stop();
});

// S-CG-4
test("another session's files and the agent's other events refresh nothing", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const stop = watchChanges(api, SID);
  await vi.advanceTimersByTimeAsync(0);
  api.emit("transcript-appended", { session_id: "other", item: { seq: 1, at: "", event: { type: "file_changed", id: "x", path: "a", kind: "add", diff: null } } });
  api.emit("transcript-appended", { session_id: SID, item: { seq: 2, at: "", event: { type: "notice", text: "hi" } } });
  await vi.advanceTimersByTimeAsync(5000);
  expect(calls(api, "gitStatus")).toHaveLength(1);
  stop();
});

test("each session has its own entry, and a failed status is that entry's message, not a throw", async () => {
  const api = new FakeApi();
  api.sessions.find(s => s.id === "s-exit")!.worktree = null;
  await useChanges.getState().load(api, SID);
  await useChanges.getState().load(api, "s-exit");
  expect(useChanges.getState().bySession[SID]).toMatchObject({ error: null, loading: false, busy: false });
  expect(useChanges.getState().bySession["s-exit"]).toMatchObject({ status: null, error: { code: "session_worktree_missing", detail: "This session has no worktree" } });
});

test("an answer that was overtaken is dropped: a slow status does not undo a command that finished after it began", async () => {
  const api = new FakeApi();
  api.seed.gitStatusBySession[SID] = status(file("b.txt", ".", "M"));
  const before = status(file("b.txt", ".", "M"));
  let late!: (s: GitStatus) => void;
  vi.spyOn(api, "gitStatus").mockReturnValueOnce(new Promise<GitStatus>(resolve => (late = resolve)));
  const slow = useChanges.getState().load(api, SID);
  expect(entry()?.loading).toBe(true);
  await useChanges.getState().run(SID, () => api.gitStage(SID, ["b.txt"]));
  expect(entry()?.status?.files[0]).toMatchObject({ index: "M", worktree: "." });
  expect(entry()?.loading).toBe(false); // the stage's answer is newer than the request in flight: that one is stale, so the spinner is off
  late(before); // the old answer comes after the stage
  await slow;
  expect(entry()?.status?.files[0]).toMatchObject({ index: "M", worktree: "." });
});

test("a command that fails rejects with git's message and leaves the list as it was", async () => {
  const api = new FakeApi();
  api.seed.gitStatusBySession[SID] = status(file("b.txt", ".", "M"));
  await useChanges.getState().load(api, SID);
  api.failNext("gitStage", "fatal: Unable to create index.lock");
  await expect(useChanges.getState().run(SID, () => api.gitStage(SID, ["b.txt"]))).rejects.toThrow("index.lock");
  expect(entry()?.status?.files[0]).toMatchObject({ index: ".", worktree: "M" });
  expect(entry()?.busy).toBe(false);
});
