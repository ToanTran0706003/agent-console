// S-RS-1: events were dropped on their way to the window; on `window-resync` it reads again what it shows.
import { afterEach, expect, test, vi } from "vitest";
import type { AgentEvent } from "../bindings/AgentEvent";
import type { QueuedMessage } from "../bindings/QueuedMessage";
import type { TranscriptItem } from "../bindings/TranscriptItem";
import { FakeApi } from "../ipc/fake";
import { useQueue } from "./queue";
import { resetters } from "./registry";
import { sessionsListReady, useSessions } from "./sessions";
import { useTranscript } from "./transcript";
import { useUi } from "./ui";
import { wireStores } from "./wire";

const ID = "s-run";
let off: (() => void) | undefined;
afterEach(() => {
  off?.();
  off = undefined;
});

/** The window shows s-run with its page and its queue; what the core does next reaches it only through a resync. */
async function shown(): Promise<FakeApi> {
  for (const reset of resetters) reset();
  const api = new FakeApi();
  await useSessions.getState().load(api);
  useUi.setState({ currentSessionId: ID });
  await useTranscript.getState().fetch(api, ID);
  await useQueue.getState().load(api, ID);
  off = wireStores(api);
  api.calls = [];
  return api;
}

const args = (api: FakeApi, name: string) => api.calls.filter(c => c.name === name).map(c => c.args);

/** A row the core wrote; its event reaches the window only when the test emits it. */
function written(api: FakeApi, event: AgentEvent): TranscriptItem {
  const rows = api.seed.transcripts[ID]!;
  const item: TranscriptItem = { seq: rows.at(-1)!.seq + 1, at: rows.at(-1)!.at, event };
  rows.push(item);
  return item;
}

/** `sessionsList` answers only when the test lets it. */
function holdList(api: FakeApi) {
  let release!: () => void;
  const held = new Promise<void>(resolve => { release = resolve; });
  const list = api.sessionsList.bind(api);
  const spy = vi.spyOn(api, "sessionsList").mockImplementation(async () => {
    await held;
    return list();
  });
  return { spy, release };
}

// S-RS-1
test("resync_reloads_sessions_open_page_and_queue_once", async () => {
  const api = await shown();
  const row = written(api, { type: "assistant_text", id: "m-missed", text: "Đã thêm chỉ mục cho bảng đơn hàng." });
  api.sessions.find(s => s.id === ID)!.title = "Tối ưu truy vấn đơn hàng";
  const queued: QueuedMessage[] = [{ id: "q-missed", session_id: ID, position: 0, text: "Chạy lại bộ kiểm thử", attachments: [] }];
  const queue = vi.spyOn(api, "sessionQueueList").mockResolvedValue(queued);
  api.emit("window-resync", null);
  await vi.waitFor(() => expect(useQueue.getState().bySession[ID]).toEqual(queued));
  await vi.waitFor(() => expect(useTranscript.getState().bySession[ID]?.at(-1)).toEqual(row));
  await vi.waitFor(() => expect(useSessions.getState().byId[ID]?.title).toBe("Tối ưu truy vấn đơn hàng"));
  expect(args(api, "sessionsList")).toEqual([[]]);
  expect(args(api, "sessionTranscriptPage")).toEqual([[ID, null]]);
  expect(queue.mock.calls).toEqual([[ID]]);
  // the newest page is read as it is: opening the session again would mark it read
  expect(args(api, "sessionOpen")).toEqual([]);
  expect(args(api, "sessionMarkRead")).toEqual([]);
});

// S-RS-1
test("resync_during_a_reload_runs_one_more_pass", async () => {
  const api = await shown();
  const { spy, release } = holdList(api);
  api.emit("window-resync", null);
  await vi.waitFor(() => expect(spy).toHaveBeenCalledTimes(1));
  api.emit("window-resync", null);
  api.emit("window-resync", null);
  release();
  await vi.waitFor(() => expect(args(api, "sessionQueueList")).toHaveLength(2));
  await new Promise(resolve => setTimeout(resolve, 50));
  expect(spy).toHaveBeenCalledTimes(2);
  expect(args(api, "sessionTranscriptPage")).toHaveLength(2);
  expect(args(api, "sessionQueueList")).toHaveLength(2);
});

// S-RS-1
test("resync_keeps_the_list_on_screen_while_it_reads_it_again", async () => {
  const api = await shown();
  const { spy, release } = holdList(api);
  api.emit("window-resync", null);
  await vi.waitFor(() => expect(spy).toHaveBeenCalledTimes(1));
  // The sidebar, the needs list and Split view hide the list only while it loads for the first time.
  expect(sessionsListReady(useSessions.getState())).toBe(true);
  release();
  await vi.waitFor(() => expect(args(api, "sessionsList")).toHaveLength(1));
  expect(sessionsListReady(useSessions.getState())).toBe(true);
});

// S-RS-1
test("a resync that cannot read the list keeps the one on screen", async () => {
  const api = await shown();
  const before = useSessions.getState().byId;
  const list = vi.spyOn(api, "sessionsList").mockRejectedValue(new Error("[timeout] sessionsList took too long"));
  api.emit("window-resync", null);
  await vi.waitFor(() => expect(list).toHaveBeenCalledTimes(1));
  await vi.waitFor(() => expect(args(api, "sessionQueueList")).toHaveLength(1));
  await new Promise(resolve => setTimeout(resolve, 0));
  expect(useSessions.getState().byId).toBe(before);
  expect(sessionsListReady(useSessions.getState())).toBe(true);
});

// S-RS-1
test("resync_drops_pending_deltas_older_than_the_page", async () => {
  const api = await shown();
  // The delta waits in the frame's buffer when the resync comes; the page read after it is newer.
  api.emit("assistant-delta", { session_id: ID, id: "m-cut", delta: "Đang viết phần" });
  api.emit("window-resync", null);
  await vi.waitFor(() => expect(args(api, "sessionTranscriptPage")).toHaveLength(1));
  await new Promise(resolve => setTimeout(resolve, 80)); // past the buffer's flush (one frame, 50 ms at most)
  expect(useTranscript.getState().drafts[ID]).toBeUndefined();
});

// S-RS-1
test("a draft whose final text came while its event was dropped ends with the resync", async () => {
  const api = await shown();
  api.emit("assistant-delta", { session_id: ID, id: "m-end", delta: "Đã xong" });
  await vi.waitFor(() => expect(useTranscript.getState().drafts[ID]?.text).toBe("Đã xong"));
  written(api, { type: "assistant_text", id: "m-end", text: "Đã xong: truy vấn đơn hàng còn 40 ms." });
  api.emit("window-resync", null);
  await vi.waitFor(() => expect(useTranscript.getState().drafts[ID]).toBeUndefined());
});

// S-RS-1
test("rows the window already had do not end the draft being written", async () => {
  const api = await shown();
  // the end of the last turn reached the window as its event, so the page read again holds a row that ends drafts
  const ended = written(api, { type: "turn_completed", duration_ms: 4200, input_tokens: 5100, output_tokens: 410, cost_usd: 0.018 });
  api.emit("transcript-appended", { session_id: ID, item: ended });
  expect(useTranscript.getState().bySession[ID]?.at(-1)).toEqual(ended);
  api.emit("assistant-delta", { session_id: ID, id: "m-now", delta: "Đang đo lại" });
  await vi.waitFor(() => expect(useTranscript.getState().drafts[ID]?.text).toBe("Đang đo lại"));
  api.emit("window-resync", null);
  await vi.waitFor(() => expect(args(api, "sessionQueueList")).toHaveLength(1));
  await new Promise(resolve => setTimeout(resolve, 0));
  expect(useTranscript.getState().drafts[ID]?.text).toBe("Đang đo lại");
});
