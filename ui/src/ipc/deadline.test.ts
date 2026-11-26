import { afterEach, expect, test, vi } from "vitest";
import { api as defaultApi } from "./index";
import { DEADLINE_MS, DeadlineError, withDeadline, withDeadlines } from "./deadline";
import { describeError } from "./errorText";
import { FakeApi } from "./fake";

afterEach(() => { vi.restoreAllMocks(); vi.useRealTimers(); });

// S-RS-12
test("answer_on_time_passes_through_without_delay", async () => {
  vi.useFakeTimers();
  const value = { ok: true };
  expect(await withDeadline(Promise.resolve(value), 100, "sessionOpen")).toBe(value);
  expect(vi.getTimerCount()).toBe(0);
  await expect(withDeadline(Promise.reject(new Error("original")), 100, "sessionOpen")).rejects.toThrow("original");
  expect(vi.getTimerCount()).toBe(0);
});

// S-RS-12
test("no_answer_rejects_with_timeout_after_the_deadline", async () => {
  vi.useFakeTimers();
  let error: unknown;
  void withDeadline(new Promise(() => {}), 100, "sessionOpen").catch(e => { error = e; });
  await vi.advanceTimersByTimeAsync(99);
  expect(error).toBeUndefined();
  await vi.advanceTimersByTimeAsync(1);
  expect(error).toBeInstanceOf(DeadlineError);
  expect(describeError(error).code).toBe("timeout");
  expect(String(error)).toContain("[timeout] sessionOpen did not answer within 0.1 s");
  expect(vi.getTimerCount()).toBe(0);
});

// S-RS-12
test("late_answer_after_the_deadline_is_dropped", async () => {
  vi.useFakeTimers();
  for (const lateReject of [false, true]) {
    let resolve!: (value: string) => void, reject!: (error: Error) => void;
    const answer = new Promise<string>((yes, no) => { resolve = yes; reject = no; });
    const received = vi.fn(), failed = vi.fn();
    void withDeadline(answer, 10, "sessionOpen").then(received, failed);
    await vi.advanceTimersByTimeAsync(10);
    expect(failed).toHaveBeenCalledExactlyOnceWith(expect.any(DeadlineError));
    if (lateReject) reject(new Error("late")); else resolve("late");
    await vi.advanceTimersByTimeAsync(0);
    expect(received).not.toHaveBeenCalled();
    expect(failed).toHaveBeenCalledTimes(1);
    expect(vi.getTimerCount()).toBe(0);
  }
});

// S-RS-12
test("unlisted_members_are_untouched", () => {
  const target = new FakeApi(), wrapped = withDeadlines(target);
  expect(wrapped.seed).toBe(target.seed);
  expect(wrapped.on).toBe(wrapped.on);
  expect(wrapped.emit).toBe(wrapped.emit);
  const listener = vi.fn();
  const { on, emit } = wrapped;
  let off!: () => void;
  expect(() => {
    off = on("session-removed", listener);
    emit("session-removed", { id: "s-run" });
  }).not.toThrow();
  expect(listener).toHaveBeenCalledExactlyOnceWith({ id: "s-run" });
  off();
});

// S-RS-12
test("wrapped_methods_use_current_target_and_support_spy_restore", async () => {
  vi.useFakeTimers();
  const target = new FakeApi(), wrapped = withDeadlines(target);
  const method = wrapped.sessionOpen;
  expect(wrapped.sessionOpen).toBe(method);
  const spy = vi.spyOn(wrapped, "sessionOpen").mockImplementation(() => new Promise(() => {}));
  let error: unknown;
  void method.call(wrapped, "s-run").catch(e => { error = e; });
  await vi.advanceTimersByTimeAsync(DEADLINE_MS.sessionOpen);
  expect(spy).toHaveBeenCalledExactlyOnceWith("s-run");
  expect(error).toBeInstanceOf(DeadlineError);
  spy.mockRestore();
  expect((await method.call(wrapped, "s-run")).items.length).toBeGreaterThan(0);
  expect(vi.getTimerCount()).toBe(0);
});

// S-RS-12
test("default_api_uses_the_deadline_table", async () => {
  vi.useFakeTimers();
  vi.spyOn(defaultApi, "sessionOpen").mockImplementation(() => new Promise(() => {}));
  let error: unknown;
  void defaultApi.sessionOpen("s-run").catch(e => { error = e; });
  await vi.advanceTimersByTimeAsync(DEADLINE_MS.sessionOpen);
  expect(error).toBeInstanceOf(DeadlineError);
  expect(DEADLINE_MS.sessionReconnect).toBe(60_000);
});
