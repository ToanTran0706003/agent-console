import { afterEach, expect, it, vi } from "vitest";
import { FakeApi } from "./fake";
import { TauriApi } from "./tauri";

afterEach(() => {
  vi.unstubAllGlobals();
});

// S-RS-2
it("fake_session_transcript_item: the stored row of a seq", async () => {
  const api = new FakeApi();
  const id = api.seed.sessions.find(s => (api.seed.transcripts[s.id] ?? []).length > 0)!.id;
  const row = api.seed.transcripts[id]!.at(-1)!;
  expect(await api.sessionTranscriptItem(id, row.seq)).toEqual(row);
  expect(api.calls.at(-1)).toEqual({ name: "sessionTranscriptItem", args: [id, row.seq] });
  await expect(api.sessionTranscriptItem(id, row.seq + 1_000)).rejects.toThrow();
});

// S-RS-2
it("tauri asks the core for one stored row", async () => {
  const row = { seq: 7, at: "2026-11-26T00:00:00Z", event: { type: "notice", text: "x" } };
  const invoke = vi.fn().mockResolvedValueOnce(row);
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  expect(await new TauriApi().sessionTranscriptItem("s1", 7)).toEqual(row);
  expect(invoke).toHaveBeenCalledExactlyOnceWith("session_transcript_item", { id: "s1", seq: 7 }, undefined);
});
