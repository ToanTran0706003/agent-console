import { expect, test, vi } from "vitest";
import type { TranscriptItem } from "../bindings/TranscriptItem";
import { FakeApi } from "../ipc/fake";
import { useTranscript } from "./transcript";

const item = (seq: number, text = "x"): TranscriptItem => ({ seq, at: "t", event: { type: "notice", text } });
const seqs = (id: string) => useTranscript.getState().bySession[id]?.map(i => i.seq);

test("load replaces a session's items, fetch asks the core (which marks it read), reset empties", async () => {
  const api = new FakeApi();
  useTranscript.getState().reset();
  useTranscript.getState().load("a", [item(1), item(2)]);
  expect(useTranscript.getState().bySession.a).toHaveLength(2);
  useTranscript.getState().load("a", [item(5)]);
  expect(useTranscript.getState().bySession.a).toEqual([item(5)]);
  await useTranscript.getState().fetch(api, "s-perm");
  expect(api.calls.at(-1)).toEqual({ name: "sessionOpen", args: ["s-perm"] });
  expect(useTranscript.getState().bySession["s-perm"]).toHaveLength(4);
  useTranscript.getState().reset();
  expect(useTranscript.getState().bySession).toEqual({});
});

test("append adds to a retained session and ignores a seq it already has", () => {
  useTranscript.getState().reset();
  useTranscript.getState().retain("a");
  useTranscript.getState().append("a", item(1));
  useTranscript.getState().append("a", item(2));
  useTranscript.getState().append("a", item(2, "again"));
  expect(useTranscript.getState().bySession.a?.map(i => i.seq)).toEqual([1, 2]);
  useTranscript.getState().load("a", [item(1), item(2), item(3)]);
  useTranscript.getState().append("a", item(3, "dup of the one the open call already returned"));
  expect(useTranscript.getState().bySession.a).toHaveLength(3);
});

// S-SE-11: the palette opens a session and sends to it at once, so `transcript-appended` can beat the snapshot `sessionOpen` took before the send
test("a snapshot older than an item that transcript-appended already brought keeps that item, once", () => {
  useTranscript.getState().reset();
  const { append, load } = useTranscript.getState();
  useTranscript.getState().retain("a");
  useTranscript.getState().retain("b");
  append("a", item(3, "delivered first"));
  load("a", [item(1), item(2)]);
  expect(seqs("a")).toEqual([1, 2, 3]);
  load("a", [item(1), item(2), item(3)]); // a later snapshot that has it does not double it
  expect(seqs("a")).toEqual([1, 2, 3]);
  append("b", item(1, "the first message of a session that had nothing yet"));
  load("b", []);
  expect(seqs("b")).toEqual([1]);
  load("a", [item(7)]); // what the snapshot has is the truth for its own range: older items go
  expect(seqs("a")).toEqual([7]);
});

// S-SE-11
test("fetch keeps an item that arrived while sessionOpen was still on its way", async () => {
  const api = new FakeApi();
  useTranscript.getState().reset();
  api.seed.transcripts["s-run"] = [item(1), item(2)];
  const asked = api.sessionOpen.bind(api);
  let release = () => {};
  const held = new Promise<void>(resolve => { release = resolve; });
  api.sessionOpen = async id => {
    const snapshot = await asked(id); // what the core had when it was asked
    await held; // the answer is slower than the event
    return snapshot;
  };
  const fetching = useTranscript.getState().fetch(api, "s-run");
  await vi.waitFor(() => expect(api.calls.some(call => call.name === "sessionOpen")).toBe(true));
  useTranscript.getState().append("s-run", item(3, "appended after the snapshot"));
  release();
  await fetching;
  expect(seqs("s-run")).toEqual([1, 2, 3]);
});

test("a failed fetch rejects and keeps what was there", async () => {
  const api = new FakeApi();
  useTranscript.getState().reset();
  useTranscript.getState().load("s-run", [item(1)]);
  api.failNext("sessionOpen", "boom");
  await expect(useTranscript.getState().fetch(api, "s-run")).rejects.toThrow("boom");
  expect(useTranscript.getState().bySession["s-run"]).toHaveLength(1);
});

// M4-T08: the streaming draft
const text = (seq: number, id: string, body = "x"): TranscriptItem => ({ seq, at: "t", event: { type: "assistant_text", id, text: body } });
const done = (seq: number): TranscriptItem => ({ seq, at: "t", event: { type: "turn_completed", duration_ms: null, input_tokens: null, output_tokens: null, cost_usd: null } });

test("delta grows one draft per session and starts a new one for another message id", () => {
  useTranscript.getState().reset();
  const { delta } = useTranscript.getState();
  useTranscript.getState().retain("a");
  useTranscript.getState().retain("b");
  delta("a", "msg_1", "Hel");
  delta("a", "msg_1", "lo");
  delta("b", "msg_9", "other session");
  expect(useTranscript.getState().drafts).toEqual({ a: { id: "msg_1", text: "Hello" }, b: { id: "msg_9", text: "other session" } });
  delta("a", "msg_2", "next");
  expect(useTranscript.getState().drafts.a).toEqual({ id: "msg_2", text: "next" });
  useTranscript.getState().reset();
  expect(useTranscript.getState().drafts).toEqual({});
});

test("the final text of the message ends its draft: Claude's id is `<draft id>:<n>`, Codex's is the draft id itself", () => {
  useTranscript.getState().reset();
  const { delta, append } = useTranscript.getState();
  useTranscript.getState().retain("a");
  delta("a", "msg_1", "Hel");
  append("a", text(1, "msg_2:0")); // another message: the draft stays
  append("a", text(2, "msg_10:0")); // a longer id that merely starts the same: it is not `msg_1:`
  expect(useTranscript.getState().drafts.a).toEqual({ id: "msg_1", text: "Hel" });
  append("a", text(3, "msg_1:1", "Hello"));
  expect(useTranscript.getState().drafts.a).toBeUndefined();
  delta("a", "item_7", "Wor");
  append("a", text(4, "item_7", "Working"));
  expect(useTranscript.getState().drafts.a).toBeUndefined();
  expect(useTranscript.getState().bySession.a?.map(i => i.seq)).toEqual([1, 2, 3, 4]);
});

test("a turn that ends without its text (stopped, failed, exited) does not leave the draft behind", () => {
  for (const event of [done(5).event, { type: "error", message: "x" }, { type: "exited", code: 1 }] as const) {
    useTranscript.getState().reset();
    useTranscript.getState().retain("a");
    useTranscript.getState().delta("a", "msg_1", "half");
    useTranscript.getState().append("a", { seq: 5, at: "t", event });
    expect(useTranscript.getState().drafts.a, event.type).toBeUndefined();
  }
  // other events leave it
  useTranscript.getState().delta("a", "msg_1", "half");
  useTranscript.getState().append("a", item(6));
  expect(useTranscript.getState().drafts.a).toEqual({ id: "msg_1", text: "half" });
});

test("a final text the open call already returned still ends the draft", () => {
  useTranscript.getState().reset();
  useTranscript.getState().load("a", [text(1, "msg_1:0", "Hello")]);
  useTranscript.getState().delta("a", "msg_1", "Hel");
  useTranscript.getState().append("a", text(1, "msg_1:0", "Hello")); // same seq: not added again, but the draft goes
  expect(useTranscript.getState().bySession.a).toHaveLength(1);
  expect(useTranscript.getState().drafts.a).toBeUndefined();
});
