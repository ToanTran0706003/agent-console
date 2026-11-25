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

// S-CH-17
test("fake_task_transcript_keeps_only_the_latest_details_for_the_latest_tasks", async () => {
  const api = new FakeApi();
  const rows: TranscriptItem[] = [];
  for (let task = 1; task <= 201; task++) {
    const id = String(task);
    rows.push({ seq: task * 100, at: "t", event: { type: "task_started", id, description: "start", agent_type: null, background: true } });
    for (let detail = 1; detail <= 30; detail++) {
      rows.push({ seq: task * 100 + detail, at: "t", event: detail % 2 === 0
        ? { type: "task_progress", id, description: "working" }
        : { type: "task_step", task_id: id, id: String(detail), tool: null, text: "step", ok: null } });
    }
    rows.push({ seq: task * 100 + 31, at: "t", event: { type: "task_finished", id, status: "completed", summary: null } });
  }
  api.seed.transcripts["s-run"] = rows;
  const read = await api.sessionTaskTranscript("s-run");
  expect(read.length, "200 tasks with 20 details and two endpoints each").toBe(4400);
  expect(read.map(row => row.seq)).toEqual(rows.filter(row => row.seq >= 200 && (row.seq % 100 === 0 || row.seq % 100 >= 11)).map(row => row.seq));
});

// S-TEAM-3: like the core, a task's tool row and its lifecycle row are both kept; they complete each other.
test("fake_task_transcript_keeps_both_start_and_finish_rows_of_a_task", async () => {
  const api = new FakeApi();
  api.seed.transcripts["s-run"] = [
    { seq: 1, at: "t", event: { type: "tool_started", id: "t", name: "Agent", input: { description: "Inspect", subagent_type: "reviewer" } } },
    { seq: 2, at: "t", event: { type: "task_started", id: "t", description: "", agent_type: null, background: true } },
    { seq: 3, at: "t", event: { type: "task_finished", id: "t", status: "completed", summary: null } },
    { seq: 4, at: "t", event: { type: "tool_finished", id: "t", ok: true, output_preview: "" } },
  ];
  expect((await api.sessionTaskTranscript("s-run")).map(row => row.seq)).toEqual([1, 2, 3, 4]);
});
