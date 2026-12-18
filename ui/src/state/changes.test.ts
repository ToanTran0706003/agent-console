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
  await vi.advanceTimersByTimeAsync(999);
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

// S-CG-4: external HEAD/index changes do not require transcript events.
test("changes_refreshes_external_git_without_transcript", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  api.seed.gitStatusBySession[SID] = status(file("staged.txt", "M", "."));
  const stop = watchChanges(api, SID);
  await vi.advanceTimersByTimeAsync(0);
  api.seed.gitStatusBySession[SID] = { ...status(file("new-index.txt", "A", ".")), branch: "external-head" };
  await vi.advanceTimersByTimeAsync(2000);
  expect(entry()?.status?.branch).toBe("external-head");
  expect(entry()?.status?.files).toEqual([file("new-index.txt", "A", ".")]);
  const snapshot = entry()?.status;
  vi.spyOn(api, "gitStatus").mockResolvedValueOnce({ ...status(), files: null } as unknown as GitStatus);
  await vi.advanceTimersByTimeAsync(2000);
  expect(entry()).toMatchObject({ status: snapshot, stale: true, loading: false });
  api.failNext("gitStatus", "read failed");
  await vi.advanceTimersByTimeAsync(2000);
  expect(entry()).toMatchObject({ status: snapshot, stale: true, error: { detail: "read failed" } });
  await vi.advanceTimersByTimeAsync(2000);
  expect(entry()).toMatchObject({ stale: false, error: null });
  stop();
  const count = calls(api, "gitStatus").length;
  await vi.advanceTimersByTimeAsync(6000);
  expect(calls(api, "gitStatus")).toHaveLength(count);
});

test("visible refreshes coalesce, time out at five seconds and discard late and old-owner replies", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const snapshot = status(file("staged.txt", "A", "."));
  api.seed.gitStatusBySession[SID] = snapshot;
  const stop = watchChanges(api, SID);
  await vi.advanceTimersByTimeAsync(0);
  let late!: (value: GitStatus) => void;
  const reads = vi.spyOn(api, "gitStatus").mockReturnValueOnce(new Promise(resolve => { late = resolve; }));
  await vi.advanceTimersByTimeAsync(2000);
  fileChanged(api);
  await vi.advanceTimersByTimeAsync(4999);
  expect(reads).toHaveBeenCalledTimes(1);
  expect(entry()?.loading).toBe(true);
  await vi.advanceTimersByTimeAsync(1);
  expect(entry()).toMatchObject({ status: snapshot, stale: true, loading: false, error: { code: "timeout" } });
  api.seed.gitStatusBySession[SID] = { ...snapshot, branch: "newest" };
  await useChanges.getState().load(api, SID, { manual: true });
  late({ ...snapshot, branch: "too-late" });
  await vi.advanceTimersByTimeAsync(0);
  expect(entry()?.status?.branch).toBe("newest");
  reads.mockReturnValueOnce(new Promise(resolve => { late = resolve; }));
  await vi.advanceTimersByTimeAsync(1000);
  stop();
  const reopen = watchChanges(api, SID);
  await vi.advanceTimersByTimeAsync(0);
  late({ ...snapshot, branch: "old-owner" });
  await vi.advanceTimersByTimeAsync(0);
  expect(entry()?.status?.branch).toBe("newest");
  reopen();
});

test("hidden windows stop Git reads and discard a reply from before hiding", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const stop = watchChanges(api, SID);
  await vi.advanceTimersByTimeAsync(0);
  let late!: (value: GitStatus) => void;
  const reads = vi.spyOn(api, "gitStatus").mockReturnValueOnce(new Promise(resolve => { late = resolve; }));
  await vi.advanceTimersByTimeAsync(2000);
  api.emit("window-visible", false);
  fileChanged(api);
  late({ ...status(), branch: "hidden-reply" });
  await vi.advanceTimersByTimeAsync(6000);
  expect(reads).toHaveBeenCalledTimes(1);
  expect(entry()?.status?.branch).not.toBe("hidden-reply");
  api.emit("window-visible", true);
  await vi.advanceTimersByTimeAsync(0);
  expect(reads).toHaveBeenCalledTimes(2);
  stop();
});

test("automatic Git polling does not stack uncancellable reads after the deadline", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const reads = vi.spyOn(api, "gitStatus").mockReturnValue(new Promise(() => {}));
  const stop = watchChanges(api, SID);
  await vi.advanceTimersByTimeAsync(12000);
  expect(entry()).toMatchObject({ stale: true, loading: false, error: { code: "timeout" } });
  expect(reads).toHaveBeenCalledTimes(1);
  stop();
});
