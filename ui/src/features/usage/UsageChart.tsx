import type { UsageDay } from "../../bindings/UsageDay";
import { useT } from "../../i18n";
import { Disclosure } from "../../next/settings/primitives/Disclosure";

/** S-SE-14: SVG is a summary; the same daily values remain available as a native table. */
export function UsageChart({ days, number, locale }: { days: UsageDay[]; number: Intl.NumberFormat; locale: string }) {
  const t = useT();
  const totals = new Map<string, number>();
  for (const d of days) totals.set(d.date, (totals.get(d.date) ?? 0) + d.input + d.output + d.cache_read + d.cache_write);
  const daily = [...totals].sort(([a], [b]) => a.localeCompare(b));
  const max = Math.max(1, ...daily.map(([, n]) => n));
  const date = (day: string) => new Intl.DateTimeFormat(locale, { month: "short", day: "numeric", timeZone: "UTC" }).format(new Date(`${day}T00:00:00Z`));
  // Positions use elapsed UTC days, so missing days are gaps rather than adjacent observations.
  const first = Date.parse(daily[0]![0]);
  const span = Math.max(1, (Date.parse(daily.at(-1)![0]) - first) / 86400000 + 1);
  return <div className="usage-chart">
    <svg viewBox="0 0 640 216" role="img" aria-label={t("settings.s.daily")}>
      <text x="0" y="14">{t("settings.s.tokens")}</text>
      {[0, .5, 1].map(f => <g key={f}><line x1="96" x2="624" y1={176 - f * 144} y2={176 - f * 144} /><text x="88" y={180 - f * 144} textAnchor="end">{number.format(Math.round(max * f))}</text></g>)}
      {daily.map(([day, n]) => <rect key={day} x={96 + ((Date.parse(day) - first) / 86400000) * 528 / span} y={176 - n / max * 144} width={Math.max(.5, 528 / span - 2)} height={n / max * 144}><title>{date(day)}: {number.format(n)}</title></rect>)}
      <text x="96" y="204">{date(daily[0]![0])}</text><text x="624" y="204" textAnchor="end">{date(daily.at(-1)![0])}</text>
    </svg>
    <Disclosure title={t("settings.s.showTable")}><div className="usage-table-scroll"><table><caption>{t("settings.s.daily")}</caption><thead><tr><th scope="col">{t("settings.s.date")}</th><th scope="col">{t("settings.s.tokens")}</th></tr></thead>
      <tbody>{daily.map(([day, n]) => <tr key={day}><th scope="row">{date(day)}</th><td>{number.format(n)}</td></tr>)}</tbody>
    </table></div></Disclosure>
  </div>;
}
