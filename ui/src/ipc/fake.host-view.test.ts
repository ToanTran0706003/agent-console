import { expect, test } from "vitest";
import type { HostViewEvent } from "../bindings/HostViewEvent";
import { mkSession } from "../test/factories";
import { FakeApi } from "./fake";

const key = "hosted";

async function start() {
  const api = new FakeApi();
  api.seed.settings.terminal.keep_terminals_running = true;
  api.seed.sessions.push(mkSession({ id: key, mode: "terminal", state: "working" }));
  await api.ptyOpen(key, 80, 24, () => {});
  return api;
}

test("fake hosted viewer resumes by byte without drawing another snapshot", async () => {
  const api = await start();
  const events: HostViewEvent[] = [];
  const view = await api.hostViewOpen(key, "0", 80, 24, event => events.push(event));
  expect(events.map(event => event.type)).toEqual(["snapshot_begin", "snapshot_chunk", "snapshot_end"]);
  const end = events.at(-1);
  if (end?.type !== "snapshot_end") throw new Error("expected snapshot end");
  await api.hostViewAck(key, view.subscription, end.to_seq);
  await api.hostViewDetach(key, view.subscription);
  await api.ptyWrite(key, "é");
  events.length = 0;
  const resume = await api.hostViewOpen(key, String(BigInt(end.to_seq) + 1n), 80, 24, event => events.push(event));
  expect(resume.terminal).toBe(view.terminal);
  expect(resume.subscription).not.toBe(view.subscription);
  expect(events).toEqual([{ type: "output", terminal: resume.terminal, subscription: resume.subscription,
    seq: String(BigInt(end.to_seq) + 2n), bytes: [0xc3, 0xa9] }]);
});

test("fake hosted viewers are independent and a fresh view uses a snapshot", async () => {
  const api = await start();
  const first: HostViewEvent[] = [];
  const second: HostViewEvent[] = [];
  const a = await api.hostViewOpen(key, "0", 80, 24, event => first.push(event));
  const b = await api.hostViewOpen(key, "0", 80, 24, event => second.push(event));
  await api.hostViewDetach(key, a.subscription);
  await api.hostViewDetach(key, a.subscription);
  await api.ptyWrite(key, "x");
  expect(first.at(-1)?.type).toBe("snapshot_end");
  expect(second.at(-1)).toMatchObject({ type: "output", subscription: b.subscription, bytes: [120] });
  await expect(api.hostViewAck(key, b.subscription, "18446744073709551616")).rejects.toThrow();
  await expect(api.hostViewAck(key, b.subscription, "99999")).rejects.toThrow();
  api.ptyExit(key, 7);
  expect(second.at(-1)).toMatchObject({ type: "exit", subscription: b.subscription, code: 7 });
});

test("fake hosted viewer reports missing history before the retained snapshot", async () => {
  const api = await start();
  await api.ptyWrite(key, "x".repeat(4 * 1024 * 1024 + 1));
  const events: HostViewEvent[] = [];
  const view = await api.hostViewOpen(key, "1", 80, 24, event => events.push(event));
  expect(events[0]).toMatchObject({ type: "data_gap", from_seq: "1" });
  expect(events[1]).toMatchObject({ type: "snapshot_begin" });
  expect(events.some(event => event.type === "snapshot_end")).toBe(false);
  expect(events.reduce((count, event) => count + (event.type === "snapshot_chunk" ? event.bytes.length : 0), 0)).toBe(512 * 1024);
  for (let i = 2; i < events.length; i++) {
    const event = events[i]!;
    if (event.type === "snapshot_chunk") await api.hostViewAck(key, view.subscription, event.seq);
  }
  expect(events.at(-1)?.type).toBe("snapshot_end");
});
