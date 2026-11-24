import { expect, test } from "vitest";
import type { TranscriptItem } from "../bindings/TranscriptItem";
import { FakeApi } from "./fake";

// S-CH-17
test("fake_open_pages_and_earlier_page", async () => {
  const api = new FakeApi();
  const id = "s-wait";
  const rows: TranscriptItem[] = Array.from({ length: 205 }, (_, index) => ({
    seq: index + 1,
    at: "t",
    event: { type: "notice", text: "ready" },
  }));
  rows[1]!.event = { type: "permission_requested", request_id: "closed", tool: "Read", input: null, reason: null, deadline: "later" };
  rows[2]!.event = { type: "question_asked", request_id: "open", questions: [], deadline: "later" };
  rows[203]!.event = { type: "permission_resolved", request_id: "closed", decision: { type: "allow" }, auto: false, app_closed: false };
  api.seed.transcripts[id] = rows;

  const open = await api.sessionOpen(id);
  expect(open.items.map(item => item.seq), "open extends the newest page to the pending question")
    .toEqual(rows.slice(2).map(item => item.seq));
  expect(open.has_more).toBe(true);

  await api.sessionMarkUnread(id);
  expect(await api.sessionTranscriptPage(id, null, 1)).toEqual({ items: [rows[204]], has_more: true });
  expect(await api.sessionTranscriptPage(id, open.items[0]!.seq, 1)).toEqual({ items: [rows[1]], has_more: true });
  expect(await api.sessionTranscriptPage(id, 2, 1)).toEqual({ items: [rows[0]], has_more: false });
  expect(await api.sessionTranscriptPage(id, 1)).toEqual({ items: [], has_more: false });
  expect(api.sessions.find(session => session.id === id)?.unread).toBe(true);

  rows.push({
    seq: 206,
    at: "t",
    event: { type: "question_resolved", request_id: "open", answers: null, auto: true, app_closed: false },
  });
  const resolved = await api.sessionOpen(id, 0);
  expect(resolved).toEqual({ items: rows.slice(-200), has_more: true });
});
