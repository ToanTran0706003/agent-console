import { afterEach, expect, test, vi } from "vitest";
import { FakeApi } from "../ipc/fake";
import { useFlash } from "../ui/flash";
import { subscribeLedger, LEDGER_REFRESH_MS, useLedger } from "./ledger";

afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });

// S-RS-18
test("session_changed_burst_reads_badges_at_most_twice", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const read = vi.spyOn(api, "ledgerBadges");
  const off = subscribeLedger(api);
  await Promise.resolve();
  read.mockClear();
  try {
    for (let i = 0; i < 20; i++) {
      api.emit("session-changed", api.sessions[0]!);
      vi.advanceTimersByTime(5);
    }
    expect(read).toHaveBeenCalledOnce();
    await vi.advanceTimersByTimeAsync(LEDGER_REFRESH_MS);
    expect(read).toHaveBeenCalledTimes(2);
    api.emit("session-changed", api.sessions[0]!);
    off();
    const count = read.mock.calls.length;
    await vi.advanceTimersByTimeAsync(LEDGER_REFRESH_MS * 2);
    expect(read).toHaveBeenCalledTimes(count);
  } finally { off(); }
});

// S-RS-18
test("failing_reads_show_one_toast", async () => {
  vi.useFakeTimers();
  useFlash.setState({ text: null, messages: [] });
  const api = new FakeApi();
  vi.spyOn(api, "ledgerBadges").mockRejectedValue(new Error("badge read failed"));
  const off = subscribeLedger(api);
  try {
    for (let i = 0; i < 6; i++) {
      await Promise.resolve();
      api.emit("session-changed", api.sessions[0]!);
      await vi.advanceTimersByTimeAsync(LEDGER_REFRESH_MS);
    }
    expect(useFlash.getState().messages).toHaveLength(1);
    expect(useFlash.getState().messages[0]).toMatchObject({ key: "ledger-badges" });
  } finally { off(); }
});

// S-RS-18: a stale full read must never overwrite a newer direct badge event.
test("ledger_changed_is_immediate_and_old_reads_and_unsubscribe_stay_guarded", async () => {
  const api = new FakeApi();
  let resolve!: (badges: Awaited<ReturnType<FakeApi["ledgerBadges"]>>) => void;
  vi.spyOn(api, "ledgerBadges").mockReturnValue(new Promise(done => { resolve = done; }));
  const off = subscribeLedger(api);
  const badge = { session_id: "s", logged: true, not_logged: false, tried: 1 };
  api.emit("ledger-changed", badge);
  expect(useLedger.getState().badges.s).toBe(badge);
  resolve([]);
  await Promise.resolve();
  expect(useLedger.getState().badges.s).toBe(badge);
  off();
  api.emit("ledger-changed", { ...badge, tried: 2 });
  expect(useLedger.getState().badges.s).toBe(badge);
});
