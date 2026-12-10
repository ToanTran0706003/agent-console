import type { UiLanguage } from "../../i18n";
import type { Provider } from "../../bindings/Provider";
import type { Session } from "../../bindings/Session";
import type { SpawnRequest } from "../../bindings/SpawnRequest";
import type { UsageSnapshot } from "../../bindings/UsageSnapshot";
import { en } from "../../i18n/en";
import { vi } from "../../i18n/vi";
import { needsCount } from "../needs/needs";

export type ChipLevel = "ok" | "warn" | "bad";

/** S-ST-1 usage thresholds: `warn` from 80 %, `bad` from 100 %. */
export function chipLevel(percent: number): ChipLevel {
  return percent >= 100 ? "bad" : percent >= 80 ? "warn" : "ok";
}

const PROVIDERS: Provider[] = ["claude", "codex"];

/**
 * One chip per provider that has a reading, Claude first: the highest window of any of its accounts, rounded. The level
 * is judged on the rounded number, so 79.6 reads "80 %" and warns. A number over 100 is shown as it is; one that is not a
 * number is ignored, and so is a provider with nothing else.
 */
export function providerChip(snaps: UsageSnapshot[]): { provider: Provider; percent: number; level: ChipLevel }[] {
  return PROVIDERS.flatMap(provider => {
    const used = snaps.filter(s => s.provider === provider && Number.isFinite(s.used_percent)).map(s => s.used_percent);
    if (used.length === 0) return [];
    const percent = Math.max(0, Math.round(Math.max(...used)));
    return [{ provider, percent, level: chipLevel(percent) }];
  });
}

/** Needs-you is the canonical queue count; errors also have a separate navigation target. */
export function sessionCounts(sessions: Session[], requests: SpawnRequest[] = []): { working: number; errors: number; needYou: number } {
  const errors = sessions.filter(s => s.state === "error").length;
  return { working: sessions.filter(s => s.state === "working").length, errors, needYou: needsCount(sessions, requests) };
}

const pad = (n: number) => String(n).padStart(2, "0");
const words = (lang: UiLanguage) => (lang === "vi" ? vi : en);

/** When a window resets: `null` without a usable time, `{ past: true }` when that moment has gone, else the clock time (`HH:mm` today, `dd/MM HH:mm` another day). */
export function resetOf(iso: string | null, now: Date): { past: true } | { past: false; time: string } | null {
  if (iso === null) return null;
  const at = new Date(iso);
  if (Number.isNaN(at.getTime())) return null;
  if (at.getTime() <= now.getTime()) return { past: true };
  const time = `${pad(at.getHours())}:${pad(at.getMinutes())}`;
  const today = at.getFullYear() === now.getFullYear() && at.getMonth() === now.getMonth() && at.getDate() === now.getDate();
  return { past: false, time: today ? time : `${pad(at.getDate())}/${pad(at.getMonth() + 1)} ${time}` };
}

/** The reset time in local time; `""` without one, and the "resetting" word when the time has passed (the reading is old). */
export function formatReset(iso: string | null, now: Date, lang: UiLanguage): string {
  const reset = resetOf(iso, now);
  return reset === null ? "" : reset.past ? words(lang)["status.resetPending"] : reset.time;
}

/** The small line under a popover row: "resets 18:00", "resetting", or nothing. */
export function resetLine(iso: string | null, now: Date, lang: UiLanguage): string {
  const reset = resetOf(iso, now);
  return reset === null ? "" : reset.past ? words(lang)["status.resetPending"] : words(lang)["status.resets"].replace("{time}", reset.time);
}
