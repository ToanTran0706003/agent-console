import { useEffect, useState } from "react";
import type { UsageDay } from "../../../../bindings/UsageDay";
import type { UsageSettings } from "../../../../bindings/UsageSettings";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { errorText } from "../../../../ipc/errorText";
import { useSessions } from "../../../../state/sessions";
import { useUi } from "../../../../state/ui";
import { Icon } from "../../../../ui/Icon";
import { Switch } from "../../../../ui/Switch";
import { UsageChart } from "../../../usage/UsageChart";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { SettingsRow } from "../../primitives/SettingsRow";
import { Segmented } from "../../primitives/Segmented";
import type { SettingsPane } from "../../registry";
import { useSettingsBlock } from "../../useSettingsBlock";
import "../../../usage/usage.css";

const columns = ["input", "output", "cache_read", "cache_write"] as const;

/** S-SE-14: token-only, opt-in local analytics. Session cards never read transcripts. */
export function StatsPane() {
  const t = useT(), api = useApi();
  const locale = useUi(s => s.language) === "vi" ? "vi-VN" : "en-US";
  const number = new Intl.NumberFormat(locale);
  const byId = useSessions(s => s.byId);
  const sessions = Object.values(byId).filter(s => s.agent !== "blank");
  const minutes = Math.floor(sessions.reduce((sum, s) => sum + Math.max(0, Date.parse(s.updated_at) - Date.parse(s.created_at) || 0), 0) / 60000);
  const [usage, setUsage] = useSettingsBlock("usage");
  const [saving, setSaving] = useState(false), [saveError, setSaveError] = useState("");
  const [provider, setProvider] = useState("overview");
  const [refresh, setRefresh] = useState(0);
  const [result, setResult] = useState<{ key: string; days: UsageDay[]; error: string }>();
  const enabled = usage.claude_enabled || usage.codex_enabled;
  const key = JSON.stringify([usage.claude_enabled, usage.codex_enabled, usage.range, usage.scope, refresh]);
  const loading = enabled && result?.key !== key;
  useEffect(() => {
    if (!enabled) return;
    let active = true;
    api.usageStats(usage.range).then(stats => { if (active) setResult({ key, days: stats.days, error: "" }); }, e => { if (active) setResult({ key, days: [], error: errorText(e) }); });
    return () => { active = false; };
  }, [api, enabled, key, usage.range]);
  const write = async (patch: Partial<UsageSettings>) => {
    setSaving(true); setSaveError("");
    try { await setUsage({ ...usage, ...patch }); } catch (e) { setSaveError(errorText(e)); } finally { setSaving(false); }
  };
  const days = enabled && result?.key === key ? result.days.filter(d => (provider === "overview" || d.provider === provider) && usage[`${d.provider}_enabled`]) : [];
  const models = new Map<string, { provider: string; model: string; input: number; output: number; cache_read: number; cache_write: number }>();
  for (const d of days) {
    const id = `${d.provider}:${d.model}`;
    const row = models.get(id) ?? { provider: d.provider, model: d.model, input: 0, output: 0, cache_read: 0, cache_write: 0 };
    for (const column of columns) row[column] += d[column];
    models.set(id, row);
  }
  return <div className="usage-pane">
    <div className="usage-cards">
      <div className="usage-card" role="group" aria-label={t("settings.s.agents")}><span><Icon name="users" />{t("settings.s.agents")}</span><strong>{number.format(sessions.length)}</strong></div>
      <div className="usage-card" role="group" aria-label={t("settings.s.time")}><span><Icon name="clock" />{t("settings.s.time")}</span><strong>{t("settings.s.duration", { hours: number.format(Math.floor(minutes / 60)), minutes: number.format(minutes % 60) })}</strong><p className="settings-description">{t("settings.s.timeDescription")}</p></div>
    </div>
    <SettingsGroup title={t("settings.s.analytics")} description={t("settings.s.privacy")}>
      {(["claude", "codex"] as const).map(p => <SettingsRow key={p} id={`usage.${p}_enabled`} label={t(`settings.s.${p}`)} description={t(`settings.s.${p}Source`)}>
        <Switch id={`usage.${p}_enabled`} checked={usage[`${p}_enabled`]} disabled={saving} onCheckedChange={v => void write({ [`${p}_enabled`]: v })} />
      </SettingsRow>)}
      {enabled && <SettingsRow id="usage.provider" label={t("settings.s.provider")} description={t("settings.s.providerDescription")}><Segmented label={t("settings.s.provider")} value={provider} options={[{ value: "overview", label: t("settings.s.overview") }, { value: "claude", label: t("settings.s.claudeName") }, { value: "codex", label: t("settings.s.codexName") }]} onChange={setProvider} /></SettingsRow>}
      {enabled && <SettingsRow id="usage.range" label={t("settings.s.range")} description={t("settings.s.rangeDescription")}><select id="usage.range" value={usage.range} disabled={saving} onChange={e => void write({ range: e.target.value as typeof usage.range })}>{(["d7", "d30", "d90", "all"] as const).map(value => <option key={value} value={value}>{t(`settings.s.${value}`)}</option>)}</select></SettingsRow>}
      {enabled && <SettingsRow id="usage.scope" label={t("settings.s.scope")} description={t("settings.s.scopeDescription")}><select id="usage.scope" value={usage.scope} disabled={saving} onChange={e => void write({ scope: e.target.value as typeof usage.scope })}><option value="this_app">{t("settings.s.thisApp")}</option><option value="all">{t("settings.s.allLocal")}</option></select></SettingsRow>}
    </SettingsGroup>
    {saveError && <p role="alert" className="settings-error">{saveError}</p>}
    {!enabled ? <div className="usage-empty"><h3>{t("settings.s.emptyTitle")}</h3><p className="settings-description">{t("settings.s.empty")}</p><div className="usage-actions">
      <button className="btn btn-outline btn-sm" disabled={saving} onClick={() => void write({ claude_enabled: true })}>{t("settings.s.enableClaude")}</button>
      <button className="btn btn-outline btn-sm" disabled={saving} onClick={() => void write({ codex_enabled: true })}>{t("settings.s.enableCodex")}</button>
    </div></div> : <SettingsGroup title={t("settings.s.total")} action={<button className="btn btn-outline btn-sm" disabled={loading} onClick={() => setRefresh(n => n + 1)}><Icon name="refresh" size={14} />{t("settings.s.refresh")}</button>}>
      {loading ? <p role="status" className="usage-empty">{t("settings.s.loading")}</p> : result?.error ? <p role="alert" className="settings-error">{result.error}</p> : !days.length ? <p className="usage-empty">{t("settings.s.noData")}</p> : <div className="usage-data">
        <strong className="usage-total">{number.format(days.reduce((sum, d) => sum + columns.reduce((n, c) => n + d[c], 0), 0))}</strong>
        <UsageChart days={days} number={number} locale={locale} />
        <div className="usage-table-scroll"><table><caption>{t("settings.s.models")}</caption><thead><tr>{["provider", "model", "input", "output", "cacheRead", "cacheWrite"].map(c => <th key={c} scope="col" className={c === "provider" || c === "model" ? "usage-text" : undefined}>{t(`settings.s.${c}`)}</th>)}</tr></thead>
          <tbody>{[...models].sort(([a], [b]) => a.localeCompare(b)).map(([id, row]) => <tr key={id}><td>{t(`settings.s.${row.provider}Name`)}</td><th scope="row" className="usage-text">{row.model}</th>{columns.map(c => <td key={c}>{number.format(row[c])}</td>)}</tr>)}</tbody>
        </table></div>
      </div>}
    </SettingsGroup>}
  </div>;
}

export const pane = { id: "stats", group: "advanced", icon: "activity", order: -1, titleKey: "settings.s.stats", descKey: "settings.s.statsDescription",
  entries: [
    { id: "usage.claude_enabled", titleKey: "settings.s.claude", descKey: "settings.s.privacy", keywords: ["tokens", "analytics", "thống kê"] },
    { id: "usage.codex_enabled", titleKey: "settings.s.codex", descKey: "settings.s.privacy", keywords: ["tokens", "analytics", "thống kê"] },
    // ponytail: provider/range/scope rows exist only after an opt-in, so they are not search targets.
  ], Component: StatsPane } satisfies SettingsPane;
