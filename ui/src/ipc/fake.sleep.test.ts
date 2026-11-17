import { afterEach, expect, test, vi } from "vitest";
import type { Session } from "../bindings/Session";
import { FakeApi } from "./fake";

afterEach(() => vi.useRealTimers());

test("sessionSleep puts the session to sleep and says so", async () => {
  const api = new FakeApi();
  const seen: Session[] = [];
  api.on("session-changed", s => seen.push(s));
  const slept = await api.sessionSleep("s-run");
  expect(slept).toMatchObject({ id: "s-run", state: "sleeping" });
  expect(api.sessions.find(s => s.id === "s-run")!.state).toBe("sleeping");
  expect(seen.map(s => s.state)).toEqual(["sleeping"]);
  expect(api.calls.at(-1)).toEqual({ name: "sessionSleep", args: ["s-run"] });
});

test("sessionWake starts the session, and it waits for input 300 ms later", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const seen: string[] = [];
  api.on("session-changed", s => seen.push(s.state));
  const woke = await api.sessionWake("s-sleep");
  expect(woke).toMatchObject({ id: "s-sleep", state: "starting" });
  expect(seen).toEqual(["starting"]);
  await vi.advanceTimersByTimeAsync(299);
  expect(api.sessions.find(s => s.id === "s-sleep")!.state).toBe("starting");
  await vi.advanceTimersByTimeAsync(1);
  expect(api.sessions.find(s => s.id === "s-sleep")!.state).toBe("waiting_input");
  expect(seen).toEqual(["starting", "waiting_input"]);
  expect(api.calls.at(-1)).toEqual({ name: "sessionWake", args: ["s-sleep"] });
});

test("sleeping again before the 300 ms are up is not undone by the wake that was pending", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  await api.sessionWake("s-sleep");
  await api.sessionSleep("s-sleep");
  await vi.advanceTimersByTimeAsync(1000);
  expect(api.sessions.find(s => s.id === "s-sleep")!.state).toBe("sleeping");
});

test("an unknown session rejects, and a call can be made to fail", async () => {
  const api = new FakeApi();
  await expect(api.sessionSleep("nope")).rejects.toThrow("not found: session nope");
  await expect(api.sessionWake("nope")).rejects.toThrow("not found: session nope");
  api.failNext("sessionSleep", "session service is closed");
  await expect(api.sessionSleep("s-run")).rejects.toThrow("session service is closed");
  expect(api.sessions.find(s => s.id === "s-run")!.state).toBe("working");
});
