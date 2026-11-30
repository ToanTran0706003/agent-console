import { expect, test } from "vitest";
import type { Provider } from "../../bindings/Provider";
import type { UsageSnapshot } from "../../bindings/UsageSnapshot";
import { mkSession } from "../../test/factories";
import { chipLevel, formatReset, providerChip, resetLine, sessionCounts } from "./chips";

const snap = (account_id: string, provider: Provider, window: string, used_percent: number, resets_at: string | null = null): UsageSnapshot => ({
  account_id,
  provider,
  window,
  used_percent,
  resets_at,
});

// S-ST-1
test("provider_chip_levels_and_missing_data", () => {
  expect(providerChip([])).toEqual([]);
  expect(providerChip([snap("a", "claude", "seven_day", 79.6), snap("b", "claude", "five_hour", 12), snap("c", "codex", "seven_day", 140)])).toEqual([
    { provider: "claude", percent: 80, level: "warn" },
    { provider: "codex", percent: 140, level: "bad" },
  ]);
});

// S-ST-1
test("the chip shows the highest window of any account of its provider, claude first whatever the order", () => {
  const chips = providerChip([snap("x", "codex", "seven_day", 16), snap("a", "claude", "five_hour", 30), snap("b", "claude", "seven_day", 82)]);
  expect(chips).toEqual([
    { provider: "claude", percent: 82, level: "warn" },
    { provider: "codex", percent: 16, level: "ok" },
  ]);
  expect(providerChip([snap("x", "codex", "seven_day", 5)])).toEqual([{ provider: "codex", percent: 5, level: "ok" }]);
});

// S-ST-1
test("levels switch at 80 and 100 on the rounded number, and an odd number never breaks the chip", () => {
  expect(chipLevel(79)).toBe("ok");
  expect(chipLevel(80)).toBe("warn");
  expect(chipLevel(94)).toBe("warn");
  expect(chipLevel(95)).toBe("warn");
  expect(chipLevel(99)).toBe("warn");
  expect(chipLevel(100)).toBe("bad");
  expect(chipLevel(250)).toBe("bad");
  expect(providerChip([snap("a", "claude", "w", 79.4)])[0]).toMatchObject({ percent: 79, level: "ok" });
  expect(providerChip([snap("a", "claude", "w", 99.5)])[0]).toMatchObject({ percent: 100, level: "bad" });
  expect(providerChip([snap("a", "claude", "w", Number.NaN)])).toEqual([]);
  expect(providerChip([snap("a", "claude", "w", -4)])[0]).toMatchObject({ percent: 0, level: "ok" });
});

test("format_reset_today_other_day_and_past", () => {
  const now = new Date(2026, 10, 16, 10, 0);
  const at = (d: number, h: number, m: number) => new Date(2026, 10, d, h, m).toISOString();
  expect(formatReset(at(16, 18, 0), now, "vi")).toBe("18:00");
  expect(formatReset(at(20, 9, 5), now, "vi")).toBe("20/11 09:05");
  expect(formatReset(at(17, 0, 0), now, "en")).toBe("17/11 00:00");
  expect(formatReset(at(16, 9, 59), now, "vi")).toBe("đang đặt lại");
  expect(formatReset(at(16, 9, 59), now, "en")).toBe("resetting");
  expect(formatReset(at(16, 10, 0), now, "en")).toBe("resetting"); // this very minute counts as past
  expect(formatReset(null, now, "vi")).toBe("");
  expect(formatReset("not a date", now, "vi")).toBe("");
});

// S-ST-2
test("session_counts", () => {
  const sessions = [
    mkSession({ id: "1", state: "working" }),
    mkSession({ id: "2", state: "working" }),
    mkSession({ id: "3", state: "needs_permission" }),
    mkSession({ id: "4", state: "error" }),
    mkSession({ id: "5", state: "waiting_input" }),
    mkSession({ id: "6", state: "waiting_input", unread: true }),
    mkSession({ id: "7", state: "done" }),
  ];
  expect(sessionCounts(sessions)).toEqual({ working: 2, errors: 1, needYou: 3 });
  expect(sessionCounts([])).toEqual({ working: 0, errors: 0, needYou: 0 });
});

test("the popover's reset line says when, says it is resetting when that time has passed, and is empty without a time", () => {
  const now = new Date(2026, 10, 16, 10, 0);
  const at = (d: number, h: number, m: number) => new Date(2026, 10, d, h, m).toISOString();
  expect(resetLine(at(16, 18, 0), now, "vi")).toBe("đặt lại 18:00");
  expect(resetLine(at(20, 9, 5), now, "en")).toBe("resets 20/11 09:05");
  expect(resetLine(at(15, 9, 5), now, "vi")).toBe("đang đặt lại");
  expect(resetLine(null, now, "en")).toBe("");
});
