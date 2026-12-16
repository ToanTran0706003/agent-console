import { ErrorMessage } from "../../../../ui/ErrorState";
import { useEffect, useState } from "react";
import type { UsageStats } from "../../../../bindings/UsageStats";
import type { UsageSettings } from "../../../../bindings/UsageSettings";
import { formatDateTime, useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { describeError, type DescribedError } from "../../../../ipc/errorText";
import { useSessions } from "../../../../state/sessions";
import { useUi } from "../../../../state/ui";
import { Icon } from "../../../../ui/Icon";
import { Switch } from "../../../../ui/Switch";
import { periodStart } from "../../../../features/usage/period";
import { UsageChart } from "../../../../features/usage/UsageChart";
import { SettingsGroup } from "../../../../features/settings/primitives/SettingsGroup";
import { SettingsRow } from "../../../../features/settings/primitives/SettingsRow";
import { Segmented } from "../../../../features/settings/primitives/Segmented";
import type { SettingsPane } from "../../../../features/settings/registry";
import { useSettingsWriteError } from "../../saveSettings";
import { useSettingsBlock } from "../../../../features/settings/useSettingsBlock";
import "../../../../features/usage/usage.css";
import "./stats.css";

const columns = ["input", "output", "cache_read", "cache_write"] as const;

/** S-SE-14: token-only, opt-in local analytics. Session cards never read transcripts. */
export function StatsPane() {
  const t = useT(), api = useApi();
  const locale = useUi(s => s.language) === "vi" ? "vi-VN" : "en-US";
  const number = new Intl.NumberFormat(locale);
  const byId = useSessions(s => s.byId);
  const storeReady = useSessions(s => s.loaded && s.error === null);
  const sessions = Object.values(byId).filter(s => s.agent !== "blank");
  const writeError = useSettingsWriteError();
  const [usage, setUsage] = useSettingsBlock("usage");
  // One period rules every card: the sessions started on or after its first UTC midnight, the same window the token days use ("all" has none).
  const start = periodStart(usage.range, Date.now());
  const inPeriod = start === null ? sessions : sessions.filter(s => Date.parse(s.created_at) >= start);
  const minutes = Math.floor(inPeriod.reduce((sum, s) => sum + Math.max(0, Date.parse(s.updated_at) - Date.parse(s.created_at) || 0), 0) / 60000);
  const [saving, setSaving] = useState(false), [saveError, setSaveError] = useState<string | DescribedError>("");
  const [provider, setProvider] = useState("overview");
  const [refresh, setRefresh] = useState(0);
  const [result, setResult] = useState<{ key: string; stats?: UsageStats; error: string | DescribedError }>();
  const enabled = usage.claude_enabled || usage.codex_enabled;
  const key = JSON.stringify([usage.claude_enabled, usage.codex_enabled, usage.range, usage.scope, refresh]);
  const loading = enabled && result?.key !== key;
  useEffect(() => {
    let active = true;
    api.usageStats(usage.range).then(stats => { if (active) setResult({ key, stats, error: "" }); }, e => { if (active) setResult(previous => ({ key, stats: previous?.stats, error: describeError(e) })); });
    return () => { active = false; };
  }, [api, enabled, key, usage.range]);
  const write = async (patch: Partial<UsageSettings>) => {
    setSaving(true); setSaveError("");
    try { await setUsage({ ...usage, ...patch }); } catch (e) { setSaveError(writeError(e)); } finally { setSaving(false); }
  };
  const stats = result?.key === key ? result.stats : undefined;
  const summary = result?.stats;
  const providers = enabled && stats ? stats.providers.filter(p => (provider === "overview" || p.provider === provider) && usage[`${p.provider}_enabled`]) : [];
  const projectCount = new Set(providers.flatMap(p => p.projects.flatMap(project => project.cwd === null ? [] : [project.cwd]))).size;
  const projects = providers.flatMap(p => [...p.projects].sort((a, b) =>
    Number(a.cwd === null) - Number(b.cwd === null) || columns.reduce((sum, c) => sum + b[c] - a[c], 0) || (a.cwd ?? "").localeCompare(b.cwd ?? "")
  ).map(project => ({ ...project, provider: p.provider })));
  const groupedProjects = projects.some(project => project.cwd === null);
  const showReasoning = usage.codex_enabled && provider !== "claude";
  const modelColumns = showReasoning ? [...columns, "reasoning" as const] : columns;
  const days = enabled && stats ? stats.days.filter(d => (provider === "overview" || d.provider === provider) && usage[`${d.provider}_enabled`]) : [];
  const totals = { input: 0, output: 0, cache_read: 0, cache_write: 0, reasoning: 0 };
  const activeDates = new Set<string>();
  for (const day of days) {
    for (const column of columns) totals[column] += day[column];
    if (day.provider === "codex") totals.reasoning += day.reasoning;
    if (columns.some(column => day[column] > 0) || day.reasoning > 0) activeDates.add(day.date);
  }
  const cacheInput = totals.input + totals.cache_read;
  const unavailable = loading || !!result?.error;
  const cards = [
    ...columns.map((column, i) => ({ label: t(`settings.s.${["input", "output", "cacheRead", "cacheWrite"][i]}`), value: number.format(totals[column]) })),
    { label: t("settings.s.cacheReuse"), value: cacheInput > 0 ? new Intl.NumberFormat(locale, { style: "percent", maximumFractionDigits: 1 }).format(totals.cache_read / cacheInput) : t("settings.s.noCacheData") },
    { label: t("settings.s.activeDays"), value: number.format(activeDates.size) },
    { label: t("settings.s.sessions"), value: number.format(providers.reduce((sum, p) => sum + p.sessions, 0)) },
    { label: t("settings.s.turns"), value: number.format(providers.reduce((sum, p) => sum + p.turns, 0)) },
    { label: t("settings.s.zeroCacheTurns"), value: number.format(providers.reduce((sum, p) => sum + p.zero_cache_turns, 0)) },
    { label: t("settings.s.projects"), value: groupedProjects ? t("settings.s.projectsGrouped", { count: projectCount }) : number.format(projectCount) },
    ...(showReasoning ? [{ label: t("settings.s.reasoning"), value: number.format(totals.reasoning) }] : []),
  ];
  const models = new Map<string, { provider: string; model: string; input: number; output: number; cache_read: number; cache_write: number; reasoning: number }>();
  for (const d of days) {
    const id = `${d.provider}:${d.model}`;
    const row = models.get(id) ?? { provider: d.provider, model: d.model, input: 0, output: 0, cache_read: 0, cache_write: 0, reasoning: 0 };
    for (const column of columns) row[column] += d[column];
    if (d.provider === "codex") row.reasoning += d.reasoning;
    models.set(id, row);
  }
  // The period select belongs to the cards it rules, so it shows before the opt-in too: the two top cards come from the local session store.
  const rangeSelect = <span className="select-wrap"><select id="usage.range" className="select" aria-label={t("settings.s.range")} value={usage.range} disabled={saving} onChange={e => void write({ range: e.target.value as typeof usage.range })}>{(["d7", "d30", "d90", "all"] as const).map(value => <option key={value} value={value}>{t(`settings.s.${value}`)}</option>)}</select></span>;
  const firstRun = !!summary && !summary.sessions_created && !sessions.length;
  return <div className="usage-pane">
    {!summary && !result?.error ? <p className="settings-description">{t("settings.loading")}</p> : <>
      <SettingsGroup title={t("settings.look18.overview")} action={rangeSelect}>
        {firstRun ? <div className="settings-empty usage-session-empty">
          <p className="settings-description">{t("settings.s.noSessions")}</p>
          <button type="button" className="btn btn-outline btn-sm" onClick={() => useUi.getState().openCreate()}>{t("settings.s.startFirst")}</button>
        </div> : <div className="usage-cards usage-overview-cards">
          <div className="usage-card" role="group" aria-label={t("settings.s.agents")}><span><Icon name="users" />{t("settings.s.agents")}</span><strong>{storeReady ? number.format(inPeriod.length) : "-"}</strong><p className="settings-description">{t("settings.look18.agentsDescription")}</p></div>
          <div className="usage-card" role="group" aria-label={t("settings.s.time")}><span><Icon name="clock" />{t("settings.s.time")}</span><strong>{storeReady ? t("settings.s.duration", { hours: number.format(Math.floor(minutes / 60)), minutes: number.format(minutes % 60) }) : "-"}</strong><p className="settings-description">{t("settings.s.timeDescription")}</p></div>
        </div>}
      </SettingsGroup>
      {!firstRun && summary?.tracking_since && <p className="settings-description usage-lifetime">{t("settings.look18.lifetime", { count: summary.sessions_created, date: formatDateTime(summary.tracking_since) })}</p>}
    </>}
    {!enabled && result?.error && <div role="alert" className="settings-error"><Icon name="alert" size={14} /><ErrorMessage error={result.error} /></div>}
    <SettingsGroup title={t("settings.s.analytics")} description={t("settings.s.privacy")}>
      {(["claude", "codex"] as const).map(p => <SettingsRow key={p} id={`usage.${p}_enabled`} label={t(`settings.s.${p}`)} description={t(`settings.s.${p}Source`)}>
        <Switch id={`usage.${p}_enabled`} checked={usage[`${p}_enabled`]} disabled={saving} onCheckedChange={v => void write({ [`${p}_enabled`]: v })} />
      </SettingsRow>)}
      {enabled && <SettingsRow id="usage.provider" label={t("settings.s.provider")} description={t("settings.s.providerDescription")}><Segmented label={t("settings.s.provider")} value={provider} options={[{ value: "overview", label: t("settings.s.overview") }, { value: "claude", label: t("settings.s.claudeName") }, { value: "codex", label: t("settings.s.codexName") }]} onChange={setProvider} /></SettingsRow>}
      {enabled && <SettingsRow id="usage.scope" label={t("settings.s.scope")} description={t("settings.s.scopeDescription")}><select id="usage.scope" value={usage.scope} disabled={saving} onChange={e => void write({ scope: e.target.value as typeof usage.scope })}><option value="this_app">{t("settings.s.thisApp")}</option><option value="all">{t("settings.s.allLocal")}</option></select></SettingsRow>}
    </SettingsGroup>
    {saveError && <div role="alert" className="settings-error"><ErrorMessage error={saveError} /></div>}
    <SettingsGroup title={t("settings.s.total", { period: t(`settings.s.${usage.range}`) })} action={enabled && <button className="btn btn-outline btn-sm" disabled={loading} onClick={() => setRefresh(n => n + 1)}><Icon name="refresh" size={14} />{t("settings.s.refresh")}</button>}>
      {enabled && <div className="usage-cards usage-token-cards" aria-busy={loading}>
        {cards.map(card => <div key={card.label} className="usage-card" role="group" aria-label={card.label}><span>{card.label}</span><strong>{unavailable ? "-" : card.value}</strong></div>)}
      </div>}
      {!enabled ? <p className="settings-description settings-empty">{t("settings.s.empty")}</p> : loading ? <p role="status" className="settings-description settings-empty">{t("settings.s.loading")}</p> : result?.error ? <div role="alert" className="settings-error"><Icon name="alert" size={14} /><ErrorMessage error={result.error} /></div> : !days.length ? <p className="settings-description settings-empty">{t("settings.s.noData")}</p> : <div className="usage-data">
        <strong className="usage-total">{number.format(days.reduce((sum, d) => sum + columns.reduce((n, c) => n + d[c], 0), 0))}</strong>
        <UsageChart days={days} number={number} locale={locale} />
        <div className="usage-table-scroll"><table><caption>{t("settings.s.models")}</caption><thead><tr>{["provider", "model", "input", "output", "cacheRead", "cacheWrite", ...(showReasoning ? ["reasoning"] : [])].map(c => <th key={c} scope="col" className={c === "provider" || c === "model" ? "usage-text" : undefined}>{t(`settings.s.${c}`)}</th>)}</tr></thead>
          <tbody>{[...models].sort(([a], [b]) => a.localeCompare(b)).map(([id, row]) => <tr key={id}><td>{t(`settings.s.${row.provider}Name`)}</td><th scope="row" className="usage-text">{row.model}</th>{modelColumns.map(c => <td key={c}>{number.format(row[c])}</td>)}</tr>)}</tbody>
        </table></div>
      </div>}
      {!unavailable && providers.filter(p => p.errors.length > 0).map(p => <div key={p.provider} role="status" aria-label={t("settings.s.scanWarnings", { provider: t(`settings.s.${p.provider}Name`) })} className="usage-scan-warning">
        <p><Icon name="alert" size={14} />{t("settings.s.scanWarning", { provider: t(`settings.s.${p.provider}Name`) })}</p>
        <ul>{p.errors.map((error, index) => <li key={index}>{t("settings.s.scanError", { file: error.file, reason: error.reason })}</li>)}</ul>
      </div>)}
      {enabled && !unavailable && projects.length > 0 && <div className="usage-table-scroll"><table>
        <caption>{t("settings.s.projectBreakdown")}</caption>
        <thead><tr>{["provider", "project", "input", "output", "cacheRead", "cacheWrite", ...(showReasoning ? ["reasoning"] : [])].map(c => <th key={c} scope="col" className={c === "provider" || c === "project" ? "usage-text" : undefined}>{t(`settings.s.${c}`)}</th>)}</tr></thead>
        <tbody>{projects.map(project => <tr key={JSON.stringify([project.provider, project.cwd])}>
          <td>{t(`settings.s.${project.provider}Name`)}</td><th scope="row" className="usage-text">{project.cwd === null ? t("settings.s.otherProjects") : project.cwd}</th>
          {modelColumns.map(c => <td key={c}>{number.format(project[c])}</td>)}
        </tr>)}</tbody>
      </table>{groupedProjects && <p className="settings-description">{t("settings.s.projectLimit")}</p>}</div>}
    </SettingsGroup>
  </div>;
}

export const pane = { id: "stats", group: "machines", icon: "activity", order: 2, titleKey: "settings.s.stats", descKey: "settings.s.statsDescription",
  entries: [
    { id: "usage.claude_enabled", titleKey: "settings.s.claude", descKey: "settings.s.privacy", keywords: ["tokens", "analytics", "thống kê"] },
    { id: "usage.codex_enabled", titleKey: "settings.s.codex", descKey: "settings.s.privacy", keywords: ["tokens", "analytics", "thống kê"] },
    // ponytail: provider/range/scope rows exist only after an opt-in, so they are not search targets.
  ], Component: StatsPane } satisfies SettingsPane;
