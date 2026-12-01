import type { UsageRange } from "../../bindings/UsageRange";

const DAYS: Record<UsageRange, number | null> = { d7: 7, d30: 30, d90: 90, all: null };
const DAY_MS = 86_400_000;

/** How many days a range spans, today included; null is no limit. The core's `collect` counts the same way. */
export const periodDays = (range: UsageRange): number | null => DAYS[range];

/**
 * The first millisecond of a period: UTC midnight of the first day, where a period is today and the days before it
 * (7 days = today and the 6 before). Null means no lower bound. The token days (`usage_analytics.rs`, `collect`) and every
 * card in the Stats pane use this window, so no card can show a different period from the chart.
 */
export function periodStart(range: UsageRange, now: number): number | null {
  const days = DAYS[range];
  if (days === null) return null;
  const today = new Date(now);
  return Date.UTC(today.getUTCFullYear(), today.getUTCMonth(), today.getUTCDate()) - (days - 1) * DAY_MS;
}
