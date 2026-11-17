import { expect, test } from "vitest";
import type { TranscriptItem } from "../bindings/TranscriptItem";
import { FakeApi } from "../ipc/fake";
import { useTranscript } from "./transcript";

const item = (seq: number, text = "x"): TranscriptItem => ({ seq, at: "t", event: { type: "notice", text } });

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

test("append adds to the end, starts a list for an unseen session, and ignores a seq it already has", () => {
  useTranscript.getState().reset();
  useTranscript.getState().append("a", item(1));
  useTranscript.getState().append("a", item(2));
  useTranscript.getState().append("a", item(2, "again"));
  expect(useTranscript.getState().bySession.a?.map(i => i.seq)).toEqual([1, 2]);
  useTranscript.getState().load("a", [item(1), item(2), item(3)]);
  useTranscript.getState().append("a", item(3, "dup of the one the open call already returned"));
  expect(useTranscript.getState().bySession.a).toHaveLength(3);
});

test("a failed fetch rejects and keeps what was there", async () => {
  const api = new FakeApi();
  useTranscript.getState().reset();
  useTranscript.getState().load("s-run", [item(1)]);
  api.failNext("sessionOpen", "boom");
  await expect(useTranscript.getState().fetch(api, "s-run")).rejects.toThrow("boom");
  expect(useTranscript.getState().bySession["s-run"]).toHaveLength(1);
});
