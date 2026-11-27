import { afterEach, expect, it, vi } from "vitest";
import { FakeApi } from "./fake";
import { TauriApi } from "./tauri";

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const userMessages = (api: FakeApi, id: string, text: string) =>
  (api.seed.transcripts[id] ?? []).filter(i => i.event.type === "user_message" && i.event.text === text).length;

// S-RS-6
it("fake_session_agent_restart: the agent ends and starts again on the same conversation", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const restarted = await api.sessionAgentRestart("s-run");
  expect(restarted.state).toBe("starting");
  expect(api.calls.at(-1)).toEqual({ name: "sessionAgentRestart", args: ["s-run"] });
  await vi.advanceTimersByTimeAsync(300);
  expect(api.sessions.find(s => s.id === "s-run")!.state).toBe("waiting_input");
  await expect(api.sessionAgentRestart("nope")).rejects.toThrow();
});

// S-RS-13
it("fake_session_send_with_a_repeated_client_id_sends_once", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const first = await api.sessionSend("s-wait", "Làm tiếp", [], false, "press-1");
  const again = await api.sessionSend("s-wait", "Làm tiếp", [], false, "press-1");
  expect(first).toEqual({ type: "sent" });
  expect(again).toEqual(first);
  expect(userMessages(api, "s-wait", "Làm tiếp")).toBe(1);
  // a new press is a new message
  await vi.advanceTimersByTimeAsync(1_000);
  expect(await api.sessionSend("s-wait", "Làm tiếp", [], false, "press-2")).toEqual({ type: "sent" });
  expect(userMessages(api, "s-wait", "Làm tiếp")).toBe(2);
});

// S-RS-13
it("tauri gives the core the client id of the press, and null without one", async () => {
  const invoke = vi.fn().mockResolvedValue({ type: "sent" });
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  const api = new TauriApi();
  await api.sessionSend("s1", "hi", [], false, "press-1");
  await api.sessionSend("s1", "hi", [], true);
  expect(invoke.mock.calls).toEqual([
    ["session_send", { id: "s1", text: "hi", attachments: [], steer: false, clientId: "press-1" }, undefined],
    ["session_send", { id: "s1", text: "hi", attachments: [], steer: true, clientId: null }, undefined],
  ]);
});

// S-RS-6
it("tauri asks the core to restart the session's agent", async () => {
  const session = { id: "s1", state: "starting" };
  const invoke = vi.fn().mockResolvedValueOnce(session);
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  expect(await new TauriApi().sessionAgentRestart("s1")).toEqual(session);
  expect(invoke).toHaveBeenCalledExactlyOnceWith("session_agent_restart", { id: "s1" }, undefined);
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

// S-RS-7
it("fake_seed_has_a_stalled_session: a working chat whose agent has said nothing since a time", async () => {
  const api = new FakeApi();
  const stalled = (await api.sessionsList()).find(s => s.id === "s-stalled");
  expect(stalled).toMatchObject({ state: "working", mode: "chat" });
  expect(Number.isNaN(Date.parse(stalled?.stalled_since ?? ""))).toBe(false);
  // a stop clears it, as in the core
  await api.sessionStop("s-stalled");
  expect((await api.sessionsList()).find(s => s.id === "s-stalled")?.stalled_since).toBeUndefined();
});
