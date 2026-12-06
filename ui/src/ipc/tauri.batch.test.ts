import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { DIRECT_EVENTS, TauriApi } from "./tauri";

// S-RS-11
test("direct_events_match_the_shell_emitters", async () => {
  const { readFileSync, readdirSync } = await vi.importActual<{
    readFileSync(path: string, encoding: "utf8"): string;
    readdirSync(path: string, options: { recursive: true }): string[];
  }>("node:fs");
  const { join } = await vi.importActual<{ join(...parts: string[]): string }>("node:path");
  const root = join("..", "src-tauri", "src");
  const names = new Set(readdirSync(root, { recursive: true }).filter(path => path.endsWith(".rs"))
    .flatMap(path => [...readFileSync(join(root, path), "utf8").matchAll(/\.emit\s*\(\s*"([^"]+)"/g)].map(match => match[1]!)));
  names.delete("window-events");
  expect([...names].sort()).toEqual([...DIRECT_EVENTS].sort());
});

const transport = {
  registrations: [] as { name: string; callback: (event: { payload: unknown }) => void; off: import("vitest").Mock<() => void>; resolve: () => void; reject: (error: Error) => void }[],
};
beforeEach(() => {
  transport.registrations = [];
  vi.stubGlobal("__TAURI_EVENT_PLUGIN_INTERNALS__", { unregisterListener: vi.fn() });
  const callbacks: ((event: { payload: unknown }) => void)[] = [];
  vi.stubGlobal("__TAURI_INTERNALS__", {
    transformCallback: (callback: (event: { payload: unknown }) => void) => callbacks.push(callback) - 1,
    unregisterCallback: vi.fn(),
    invoke: (command: string, args: { event: string; handler: number; eventId: number }) => {
      if (command === "plugin:event|unlisten") {
        transport.registrations[args.eventId]!.off();
        return Promise.resolve();
      }
      if (command !== "plugin:event|listen") throw new Error(command);
      return new Promise<number>((resolve, rejectListen) => {
        const id = transport.registrations.length;
        const off = vi.fn<() => void>();
        // A rejected listen never delivers: marking it off keeps deliver() from calling its callback.
        transport.registrations.push({ name: args.event, callback: callbacks[args.handler]!, off, resolve: () => resolve(id), reject: error => { off(); rejectListen(error); } });
      });
    },
  });
});
afterEach(() => vi.unstubAllGlobals());
const tick = async () => { for (let i = 0; i < 8; i++) await Promise.resolve(); };
const deliver = (name: string, payload: unknown) => {
  for (const entry of [...transport.registrations]) {
    if (entry.name === name && !entry.off.mock.calls.length) entry.callback({ payload });
  }
};

// S-RS-11
test("one_batch_dispatches_in_order_in_one_callback", async () => {
  const api = new TauriApi();
  const seen: string[] = [];
  const a = api.on("session-removed", p => seen.push(`a:${p.id}`));
  const b = api.on("lost-changed", () => seen.push("lost"));
  const c = api.on("session-removed", p => seen.push(`c:${p.id}`));
  expect(transport.registrations.map(r => r.name)).toEqual(["window-events"]);
  transport.registrations.forEach(r => r.resolve());
  await tick();
  deliver("window-events", [
    { name: "session-removed", payload: { id: "s" } },
    { name: "lost-changed", payload: null },
  ]);
  expect(seen).toEqual(["a:s", "c:s", "lost"]);
  a(); b(); c();
  await tick();
  expect(transport.registrations[0]!.off).toHaveBeenCalledTimes(1);
});

// S-RS-11
test("unsubscribe_stops_during_batch_and_pending_listen", async () => {
  const api = new TauriApi();
  const seen: string[] = [];
  const old = api.on("lost-changed", () => seen.push("old"));
  old(); old();
  const first = api.on("lost-changed", () => {
    seen.push("first");
    second();
    if (!added) added = api.on("lost-changed", () => seen.push("added"));
  });
  let added: (() => void) | undefined;
  const second = api.on("lost-changed", () => seen.push("second"));
  transport.registrations.forEach(r => r.resolve());
  await tick();
  deliver("window-events", [{ name: "lost-changed", payload: null }, { name: "lost-changed", payload: null }]);
  expect(seen).toEqual(["first", "first", "added"]);
  first(); added?.();
  await tick();
  expect(transport.registrations.every(r => r.off.mock.calls.length === 1)).toBe(true);
});

// S-RS-11
test("throwing_handler_reports_error_and_does_not_stop_batch", () => {
  const report = vi.fn();
  vi.stubGlobal("reportError", report);
  const api = new TauriApi();
  const error = new Error("subscriber failed");
  const seen: string[] = [];
  const a = api.on("lost-changed", () => { throw error; });
  const b = api.on("lost-changed", () => seen.push("same"));
  const c = api.on("session-removed", p => seen.push(p.id));
  deliver("window-events", [{ name: "lost-changed", payload: null }, { name: "session-removed", payload: { id: "next" } }]);
  expect(report).toHaveBeenCalledExactlyOnceWith(error);
  expect(seen).toEqual(["same", "next"]);
  a(); b(); c();
  transport.registrations.forEach(r => r.resolve());
});

// S-RS-11 S-RS-1
test("resync_and_non_bridge_events_stay_direct", async () => {
  const api = new TauriApi();
  const seen: unknown[] = [];
  const offs = [api.on("window-resync", p => seen.push(p)), api.on("ui-ping", p => seen.push(p)), api.on("window-visible", p => seen.push(p))];
  expect(transport.registrations.map(r => r.name)).toEqual(["window-resync", "ui-ping", "window-visible"]);
  deliver("window-resync", null); deliver("ui-ping", 4); deliver("window-visible", true);
  expect(seen).toEqual([null, 4, true]);
  offs.forEach(off => off());
  deliver("ui-ping", 5);
  expect(seen).toEqual([null, 4, true]);
  transport.registrations.forEach(r => r.resolve());
  await tick();
  expect(transport.registrations.every(r => r.off.mock.calls.length === 1)).toBe(true);
});

// S-RS-11 S-RS-1
test("a_rejected_batch_listen_is_retried_and_events_arrive_after", async () => {
  vi.useFakeTimers();
  try {
    const report = vi.fn();
    vi.stubGlobal("reportError", report);
    const api = new TauriApi();
    const seen: string[] = [];
    const off = api.on("lost-changed", () => seen.push("early"));
    const error = new Error("listen failed");
    transport.registrations[0]!.reject(error);
    await tick();
    expect(report).toHaveBeenCalledExactlyOnceWith(error);
    expect(transport.registrations).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(250);
    expect(transport.registrations.map(r => r.name)).toEqual(["window-events", "window-events"]);
    transport.registrations[1]!.resolve();
    await tick();
    deliver("window-events", [{ name: "lost-changed", payload: null }]);
    expect(seen).toEqual(["early"]);
    off();
    await tick();
    expect(transport.registrations[1]!.off).toHaveBeenCalledTimes(1);
  } finally {
    vi.useRealTimers();
  }
});

// S-RS-11 S-RS-1
test("a_batch_listen_that_fails_three_times_lets_the_next_on_register_again", async () => {
  vi.useFakeTimers();
  try {
    const report = vi.fn();
    vi.stubGlobal("reportError", report);
    const api = new TauriApi();
    const first = api.on("lost-changed", () => {});
    transport.registrations[0]!.reject(new Error("one"));
    await tick();
    await vi.advanceTimersByTimeAsync(250);
    expect(transport.registrations).toHaveLength(2);
    transport.registrations[1]!.reject(new Error("two"));
    await tick();
    await vi.advanceTimersByTimeAsync(999);
    expect(transport.registrations).toHaveLength(2);
    await vi.advanceTimersByTimeAsync(1);
    expect(transport.registrations).toHaveLength(3);
    transport.registrations[2]!.reject(new Error("three"));
    await tick();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(report).toHaveBeenCalledTimes(3);
    expect(transport.registrations).toHaveLength(3);
    const second = api.on("session-removed", () => {});
    expect(transport.registrations.map(r => r.name)).toEqual(["window-events", "window-events", "window-events", "window-events"]);
    first(); second();
  } finally {
    vi.useRealTimers();
  }
});

// S-RS-11 S-RS-1
test("no_retry_after_the_last_subscriber_left", async () => {
  vi.useFakeTimers();
  try {
    vi.stubGlobal("reportError", vi.fn());
    const api = new TauriApi();
    const a = api.on("lost-changed", () => {});
    const b = api.on("session-removed", () => {});
    transport.registrations[0]!.reject(new Error("listen failed"));
    await tick();
    a(); b();
    await tick();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(transport.registrations).toHaveLength(1);
  } finally {
    vi.useRealTimers();
  }
});
