import { afterEach, expect, it, vi } from "vitest";
import { FakeApi } from "../../ipc/fake";
import { periodDays, periodStart } from "./period";

afterEach(() => vi.useRealTimers());
const at = (iso: string) => Date.parse(iso);

// S-SE-14, M20-T18: the window of the core's `collect`: today and the days before it, from UTC midnight; "all" has none.
it("usage_period_matches_the_core: a window is today and the days before it, from UTC midnight", () => {
  const now = at("2026-12-01T10:00:00Z");
  expect(periodStart("d7", now)).toBe(at("2026-11-25T00:00:00.000Z"));
  expect(periodStart("d30", now)).toBe(at("2026-11-02T00:00:00.000Z"));
  expect(periodStart("d90", now)).toBe(at("2026-09-03T00:00:00.000Z"));
  expect(periodStart("all", now)).toBeNull();
  expect([periodDays("d7"), periodDays("d30"), periodDays("d90"), periodDays("all")]).toEqual([7, 30, 90, null]);
  // The day changes at UTC midnight and nowhere else.
  expect(periodStart("d7", at("2026-12-01T23:59:59.999Z"))).toBe(at("2026-11-25T00:00:00.000Z"));
  expect(periodStart("d7", at("2026-12-02T00:00:00.000Z"))).toBe(at("2026-11-26T00:00:00.000Z"));
  // Across a month and across a year.
  expect(periodStart("d7", at("2027-01-03T12:00:00Z"))).toBe(at("2026-12-28T00:00:00.000Z"));
  expect(periodStart("d30", at("2027-03-01T00:00:00Z"))).toBe(at("2027-01-31T00:00:00.000Z"));
});

// S-SE-14, M20-T18: the fake's token days and the cards are one window, so the browser demo cannot disagree with itself.
it("the fake's token days run from the first day of the period to today", async () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-12-01T10:00:00Z"));
  const api = new FakeApi();
  api.seed.settings.usage = { ...api.seed.settings.usage, claude_enabled: true };
  for (const range of ["d7", "d30", "d90"] as const) {
    const dates = [...new Set((await api.usageStats(range)).days.map(d => d.date))].sort();
    expect(dates[0], range).toBe(new Date(periodStart(range, Date.now())!).toISOString().slice(0, 10));
    expect(dates.at(-1), range).toBe("2026-12-01");
    expect(dates, range).toHaveLength(periodDays(range)!);
  }
});
