import { beforeEach, expect, test, vi } from "vitest";
import type { TranscriptItem } from "../bindings/TranscriptItem";
import { FakeApi } from "../ipc/fake";
import { useTranscript } from "./transcript";

const row = (seq: number): TranscriptItem => ({ seq, at: "t", event: { type: "notice", text: String(seq) } });
const store = useTranscript.getState;
const id = "s-run";
beforeEach(() => store().reset());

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
