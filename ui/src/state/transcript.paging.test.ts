import { beforeEach, expect, test, vi } from "vitest";
import type { TranscriptItem } from "../bindings/TranscriptItem";
import { FakeApi } from "../ipc/fake";
import { useTranscript } from "./transcript";

const row = (seq: number): TranscriptItem => ({ seq, at: "t", event: { type: "notice", text: String(seq) } });
const store = useTranscript.getState;
const id = "s-run";
beforeEach(() => store().reset());

// S-RS-16: dropping old rows must preserve paging, lineage, and the live draft.
test("trim_keeps_the_cap_and_marks_more", () => {
  store().load(id, Array.from({ length: 2300 }, (_, i) => row(i + 1)));
  store().delta(id, "draft", "still writing");
  const lineage = store().lineage[id];
  expect(store().trim(id)).toBe(true);
  expect(store().bySession[id]).toHaveLength(2000);
  expect(store().bySession[id]?.[0]?.seq).toBe(301);
  expect(store().hasMore[id]).toBe(true);
  expect(store().lineage[id]).not.toBe(lineage);
  expect(store().drafts[id]?.text).toBe("still writing");
  expect(store().trim(id)).toBe(false);
});

// S-RS-16: permission and question ids have separate resolution namespaces.
test.each(["permission", "question"] as const)("trim_never_drops_an_open_request: %s", kind => {
  const rows = Array.from({ length: 2300 }, (_, i) => row(i + 1));
  const deadline = new Date(Date.now() + 60_000).toISOString();
  rows[49] = { ...row(50), event: kind === "permission"
    ? { type: "permission_requested", request_id: "open", tool: "Read", input: {}, reason: null, deadline }
    : { type: "question_asked", request_id: "open", questions: [], deadline } };
  const release = store().retain(id);
  store().load(id, rows);
  expect(store().trim(id)).toBe(true);
  expect(store().bySession[id]?.[0]?.seq).toBe(50);
  expect(store().bySession[id]?.at(-1)?.seq).toBe(2300);
  store().append(id, { ...row(2301), event: kind === "permission"
    ? { type: "permission_resolved", request_id: "open", decision: { type: "deny", reason: null }, auto: false, app_closed: false }
    : { type: "question_resolved", request_id: "open", answers: null, auto: false, app_closed: false } });
  expect(store().trim(id)).toBe(true);
  expect(store().bySession[id]).toHaveLength(2000);
  expect(store().bySession[id]?.[0]?.seq).toBe(302);
  release();
});

// S-RS-16: an unmounted session is bounded; a held view decides when its rows can go.
test("append_trims_a_session_no_view_holds", () => {
  store().load(id, Array.from({ length: 2200 }, (_, i) => row(i + 1)));
  store().append(id, row(2201));
  expect(store().bySession[id]).toHaveLength(2000);
  expect(store().bySession[id]?.[0]?.seq).toBe(202);
  expect(store().hasMore[id]).toBe(true);
  const release = store().retain(id);
  store().load(id, Array.from({ length: 2300 }, (_, i) => row(i + 1)));
  store().append(id, row(2301));
  expect(store().bySession[id]).toHaveLength(2301);
  release();
});

// S-RS-16: trimmed rows remain recoverable from the core, without a reopen.
test("trimmed_rows_can_be_loaded_again", async () => {
  const api = new FakeApi();
  api.seed.transcripts[id] = Array.from({ length: 2300 }, (_, i) => row(i + 1));
  store().load(id, api.seed.transcripts[id]);
  expect(store().trim(id)).toBe(true);
  expect(await store().fetchEarlier(api, id)).toBe(true);
  expect(store().bySession[id]?.[0]?.seq).toBe(101);
  expect(store().bySession[id]?.at(-1)?.seq).toBe(2300);
});

// S-CH-17
test("open_loads_one_page_then_earlier_from_core", async () => {
  const api = new FakeApi();
  api.seed.transcripts[id] = Array.from({ length: 250 }, (_, n) => row(n + 1));
  const earlier = vi.spyOn(api, "sessionTranscriptPage");
  await store().fetch(api, id);
  expect(store().bySession[id]).toEqual(api.seed.transcripts[id].slice(50));
  expect(store().hasMore[id]).toBe(true);
  expect(earlier).not.toHaveBeenCalled();
  await store().fetchEarlier(api, id);
  expect(earlier.mock.calls.map(call => call.slice(0, 2))).toEqual([[id, 51]]);
  expect(store().bySession[id]).toEqual(api.seed.transcripts[id]);
  expect(store().hasMore[id]).toBe(false);
});

async function openFive(api: FakeApi) {
  const others = api.seed.sessions.map(session => session.id).filter(other => other !== id).slice(0, 4);
  expect(others).toHaveLength(4);
  for (const sessionId of [id, ...others]) {
    const release = store().retain(sessionId);
    await store().fetch(api, sessionId);
    release();
  }
}

// S-CH-17
test("evicted_session_is_read_again_on_open", async () => {
  const api = new FakeApi();
  api.seed.transcripts[id] = [row(1)];
  await openFive(api);
  expect(store().bySession[id]).toBeUndefined();
  api.seed.transcripts[id].push(row(2));
  await store().fetch(api, id);
  expect(store().bySession[id]).toEqual([row(1), row(2)]);
});

// S-CH-17
test("appended_item_for_evicted_session_is_ignored", async () => {
  const api = new FakeApi();
  await openFive(api);
  store().append(id, row(999));
  expect(store().bySession[id]?.some(item => item.seq === 999) ?? false).toBe(false);
});

// S-CH-17
test("reopening_preserves_earlier_rows_when_the_snapshot_overlaps", async () => {
  const api = new FakeApi();
  api.seed.transcripts[id] = Array.from({ length: 250 }, (_, n) => row(n + 1));
  await store().fetch(api, id);
  await store().fetchEarlier(api, id);
  await store().fetch(api, id);
  expect(store().bySession[id]?.[0]?.seq, "oldest loaded row survives reopen").toBe(1);
  expect(store().hasMore[id]).toBe(false);
});

// S-CH-17
test("an_earlier_response_superseded_by_reopen_reports_that_it_was_ignored", async () => {
  const api = new FakeApi();
  api.seed.transcripts[id] = Array.from({ length: 250 }, (_, n) => row(n + 1));
  await store().fetch(api, id);
  let finish!: (page: Awaited<ReturnType<FakeApi["sessionTranscriptPage"]>>) => void;
  vi.spyOn(api, "sessionTranscriptPage").mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  const earlier = store().fetchEarlier(api, id);
  await store().fetch(api, id);
  let result: boolean | undefined;
  void earlier.then(applied => { result = applied; });
  try {
    await vi.waitFor(() => {
      expect(result, "superseded result releases the scroll anchor before the old page responds").toBe(false);
    }, { timeout: 100 });
  } finally {
    finish({ items: [row(50)], has_more: true });
    await earlier;
  }
  expect(store().bySession[id]?.[0]?.seq).toBe(51);
});
