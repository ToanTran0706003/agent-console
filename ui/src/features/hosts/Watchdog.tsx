import { useEffect, useId, useRef, useState } from "react";
import { create } from "zustand";
import type { ActReport } from "../../bindings/ActReport";
import type { Host } from "../../bindings/Host";
import type { ProcIdentity } from "../../bindings/ProcIdentity";
import type { ProcInfo } from "../../bindings/ProcInfo";
import type { Rule } from "../../bindings/Rule";
import type { Session } from "../../bindings/Session";
import type { SessionLimits } from "../../bindings/SessionLimits";
import type { WatchAction } from "../../bindings/WatchAction";
import type { WatchdogReport } from "../../bindings/WatchdogReport";
import type { WatchTarget } from "../../bindings/WatchTarget";
import { useT } from "../../i18n";
import type { Api } from "../../ipc/api";
import { useApi } from "../../ipc/context";
import { describeError, type DescribedError } from "../../ipc/errorText";
import { useHosts } from "../../state/hosts";
import { formatRam } from "../../state/monitor";
import { resetters } from "../../state/registry";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { ErrorMessage } from "../../ui/ErrorState";
import { SettingsGroup } from "../../next/settings/primitives/SettingsGroup";
import { SettingsRow } from "../../next/settings/primitives/SettingsRow";
import "./host-panel.css";

const SCAN_MS = 20_000;
const FORCE_AFTER_MS = 10_000;
const unknown = (hostId: string): WatchdogReport => ({ hostId, ok: false, procs: [], owner: [], findings: [], skipped: 0 });

/** The last watchdog report of each host (S-UB-9). The core scans every 20 s; this only reads its cache. */
export const useWatchdog = create<{ reports: Record<string, WatchdogReport>; poll(api: Api, hostId: string): Promise<void> }>()(set => ({
  reports: {},
  poll: async (api, hostId) => {
    const report = await api.watchdogReport(hostId).catch(() => unknown(hostId));
    set(s => ({ reports: { ...s.reports, [hostId]: report } }));
  },
}));
resetters.push(() => useWatchdog.setState({ reports: {} }));

// One timer per host, shared by every card and panel that needs that host's report.
const watchers = new Map<string, { count: number; timer: ReturnType<typeof setInterval> }>();
export function useWatchdogHost(hostId: string, active: boolean) {
  const api = useApi();
  useEffect(() => {
    if (!active) return;
    let w = watchers.get(hostId);
    if (!w) {
      const poll = () => void useWatchdog.getState().poll(api, hostId);
      poll();
      w = { count: 0, timer: setInterval(poll, SCAN_MS) };
      watchers.set(hostId, w);
    }
    const mine = w;
    mine.count++;
    return () => { if (--mine.count === 0) { clearInterval(mine.timer); watchers.delete(hostId); } };
  }, [api, hostId, active]);
}

const LIMIT_RULES = { SessionRam: "ram", TeamRam: "ram", SessionCpu: "cpu", TeamCpu: "cpu" } as const;
const hasLimit = (l: SessionLimits | undefined) => !!(l?.ram_mb || l?.cpu_pct);

/** Which limits (S-UB-11) the session is over right now, from its host's last report. */
export function useLimitChips(s: Session): ("ram" | "cpu")[] {
  const limited = hasLimit(s.limits) || hasLimit(s.team_limits);
  useWatchdogHost(s.host_id, limited);
  const report = useWatchdog(w => limited ? w.reports[s.host_id] : undefined);
  if (!report?.ok) return [];
  const over = new Set(report.findings.flatMap(f => f.sessionId === s.id && typeof f.rule === "string" && f.rule in LIMIT_RULES
    ? [LIMIT_RULES[f.rule as keyof typeof LIMIT_RULES]] : []));
  return (["ram", "cpu"] as const).filter(k => over.has(k));
}

const pad = (n: number) => String(n).padStart(2, "0");
const elapsed = (s: number) => {
  const h = Math.floor(s / 3600), m = Math.floor(s / 60) % 60;
  return h ? `${h}:${pad(m)}:${pad(s % 60)}` : `${m}:${pad(s % 60)}`;
};

function useRuleText() {
  const t = useT();
  return (rule: Rule) => typeof rule === "string" ? t(`ub23.rule.${rule}`)
    : "RamMb" in rule ? t("ub23.rule.ram", { value: formatRam(t, rule.RamMb) })
    : "CpuPctFor" in rule ? t("ub23.rule.cpu", { pct: rule.CpuPctFor.pct, secs: rule.CpuPctFor.secs })
    : t("ub23.rule.compilers", { max: rule.CompilerCount.max });
}

const identity = (p: ProcInfo | undefined): ProcIdentity | null =>
  p && p.pid > 1 && p.fingerprint ? { pid: p.pid, start_ticks: p.startTicks, fingerprint: p.fingerprint } : null;

type Pending = { target: WatchTarget; action: WatchAction; name: string; count: number | null };

/** The host panel's watchdog (S-UB-9, S-UB-10): findings, their owner, and the confirmed actions. */
export function WatchdogSection({ host }: { host: Host }) {
  const t = useT();
  const api = useApi();
  const ruleText = useRuleText();
  useWatchdogHost(host.id, true);
  const report = useWatchdog(w => w.reports[host.id]);
  const sessions = useSessions(s => s.byId);
  const [pending, setPending] = useState<Pending | null>(null);
  const [armed, setArmed] = useState(false);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<ActReport | null>(null);
  const [error, setError] = useState<DescribedError | string | null>(null);
  const [force, setForce] = useState<Pending | null>(null);
  const forceTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(forceTimer.current), []);
  const local = host.kind === "local";

  const ask = (p: Pending) => { setPending(p); setArmed(false); setError(null); setResult(null); };
  async function run(p: Pending) {
    if (busy) return;
    if ((p.action === "stop" || p.action === "force_stop") && !armed) { setArmed(true); return; }
    setBusy(true);
    try {
      const r = await api.watchdogAct(host.id, p.target, p.action);
      setResult(r);
      clearTimeout(forceTimer.current);
      setForce(null);
      // S-UB-10: Buộc dừng only for a target still alive 10 s after Dừng.
      if (p.action === "stop" && r.still_alive_after_stop) forceTimer.current = setTimeout(() => setForce({ ...p, action: "force_stop" }), FORCE_AFTER_MS);
    } catch (e) {
      setError(String(e).includes("[watchdog_processes_changed]") ? t("ub23.changed") : describeError(e));
    } finally {
      setPending(null); setArmed(false); setBusy(false);
      void useWatchdog.getState().poll(api, host.id);
    }
  }

  const owner = (id: string | null) => {
    const s = id ? sessions[id] : undefined;
    return s ? t("ub23.owner", { title: s.title, agent: t(`agent.${s.agent}`) }) : t("ub23.outside");
  };
  const sessionTarget = (id: string): Pending | null => {
    const procs = report!.owner.filter(([, o]) => o === id).map(([pid]) => identity(report!.procs.find(p => p.pid === pid)));
    if (procs.some(p => !p) || (!local && !procs.length)) return null;
    const title = sessions[id]?.title ?? id;
    return { target: { kind: "session", session_id: id, procs: procs as ProcIdentity[] }, action: "stop", name: t("ub23.sessionName", { title }), count: local ? null : procs.length };
  };
  const actions: WatchAction[] = local ? ["stop"] : ["freeze", "continue", "stop"];

  return <section className="wd" aria-label={t("ub23.title")}>
    <h3>{t("ub23.title")}</h3>
    <p className="wd-note">{t(local ? "ub23.noteLocal" : "ub23.note")}</p>
    {!report ? <p>{t("ub23.loading")}</p> : !report.ok ? <p>{t("ub23.failed")}</p> : report.findings.length === 0 ? <p>{t("ub23.none")}</p> :
      <ul className="wd-list">{(seen => report.findings.map((f, i) => {
        const procs = f.pids.map(pid => report.procs.find(p => p.pid === pid)).filter((p): p is ProcInfo => !!p);
        const label = procs.length === 1 ? t("ub23.procLabel", { comm: procs[0]!.comm, pid: String(procs[0]!.pid) })
          : procs.length > 1 ? t("ub23.procsLabel", { comm: procs[0]!.comm, n: procs.length })
          : f.sessionId ? sessions[f.sessionId]?.title ?? f.sessionId : ruleText(f.rule);
        // A session's tree actions are offered once, on its first finding.
        const tree = f.sessionId && !seen.has(f.sessionId) ? sessionTarget(f.sessionId) : null;
        if (f.sessionId) seen.add(f.sessionId);
        return <li key={i} role="group" aria-label={label} className="wd-finding">
          <div className="wd-head"><strong>{ruleText(f.rule)}</strong><span>{f.sessionId ? owner(f.sessionId) : owner(report.owner.find(([pid]) => pid === f.pids[0])?.[1] ?? null)}</span></div>
          {procs.map(p => {
            const id = identity(p);
            return <div key={p.pid} className="wd-proc">
              <div className="wd-facts">
                <strong>{p.comm}</strong>
                <span>{t("ub23.pid", { pid: String(p.pid) })}</span>
                <span>{t("ub23.uid", { uid: String(p.uid) })}</span>
                <span>{t("ub23.ram", { value: formatRam(t, p.rssMb) })}</span>
                <span>{t("ub23.cpu", { value: Math.round(p.cpuPct) })}</span>
                <span>{elapsed(p.elapsedS)}</span>
              </div>
              {p.args && <code className="wd-args">{p.args}</code>}
              {!local && id && <div className="wd-actions">{actions.map(a => <button key={a} type="button" className="btn btn-ghost btn-sm" disabled={busy}
                onClick={() => ask({ target: { kind: "process", ...id }, action: a, name: t("ub23.procName", { comm: p.comm, pid: String(p.pid) }), count: 1 })}>{t(`ub23.action.${a}`)}</button>)}</div>}
            </div>;
          })}
          {tree && <div className="wd-actions">{actions.map(a => <button key={a} type="button" className="btn btn-outline btn-sm" disabled={busy}
            onClick={() => ask({ ...tree, action: a })}>{t(`ub23.tree.${a}`)}</button>)}</div>}
        </li>;
      }))(new Set<string>())}</ul>}
    {pending && <div role="group" aria-label={t("ub23.confirmTitle")} className="wd-confirm">
      <p>{pending.count === null ? t("ub23.confirmLocal", { action: t(`ub23.action.${pending.action}`), name: pending.name })
        : t("ub23.confirm", { action: t(`ub23.action.${pending.action}`), name: pending.name, n: pending.count })}</p>
      <div className="modal-footer">
        {/* Focus lands on Huỷ: it brings the confirm into view, and a stray Enter never signals. */}
        <button type="button" className="btn btn-outline btn-sm" disabled={busy} autoFocus onClick={() => setPending(null)}>{t("ub23.cancel")}</button>
        <button type="button" className={`btn btn-sm ${pending.action === "stop" || pending.action === "force_stop" ? "btn-destructive" : ""}`} disabled={busy} aria-busy={busy}
          onClick={() => void run(pending)}>{t(armed ? `ub23.again.${pending.action}` : `ub23.action.${pending.action}`)}</button>
      </div>
    </div>}
    {result && <p role="status">{[
      result.signalled.length ? t("ub23.result.sent", { n: result.signalled.length }) : "",
      result.skipped_changed.length ? t("ub23.result.changed", { n: result.skipped_changed.length }) : "",
      result.refused.length ? t("ub23.result.refused", { n: result.refused.length }) : "",
      result.still_alive_after_stop ? t("ub23.result.alive") : "",
    ].filter(Boolean).join(" ") || t("ub23.result.nothing")}</p>}
    {force && !pending && <button type="button" className="btn btn-destructive btn-sm" onClick={() => ask(force)}>{t("ub23.action.force_stop")}</button>}
    {error && <div className="modal-error" role="alert"><ErrorMessage error={error} /></div>}
  </section>;
}

const NAME = /^[A-Za-z0-9._+-]{1,32}$/;
const positive = (v: string) => /^\d+$/.test(v.trim()) && Number(v) >= 1 && Number(v) <= 4294967295;

/** Settings › Hosts › Watchdog (S-UB-9): the global rules and the per-host off switch. */
export function WatchdogRules() {
  const watchdog = useSettings(s => s.settings?.hosts_ops.watchdog);
  if (!watchdog) return null;
  return <RulesEditor key={JSON.stringify(watchdog)} />;
}

function RulesEditor() {
  const t = useT();
  const api = useApi();
  const id = useId();
  const settings = useSettings(s => s.settings)!;
  const { rules, off_hosts } = settings.hosts_ops.watchdog;
  const hosts = useHosts(s => s.hosts).filter(h => h.kind === "ssh" || h.kind === "wsl");
  const ram = rules.find((r): r is { RamMb: number } => typeof r === "object" && "RamMb" in r);
  const cpu = rules.find((r): r is { CpuPctFor: { pct: number; secs: number } } => typeof r === "object" && "CpuPctFor" in r);
  const comp = rules.find((r): r is { CompilerCount: { names: string[]; max: number } } => typeof r === "object" && "CompilerCount" in r);
  const [d, setD] = useState({
    ramOn: !!ram, ramGb: String(Math.round((ram?.RamMb ?? 6144) / 1024 * 10) / 10),
    cpuOn: !!cpu, pct: String(cpu?.CpuPctFor.pct ?? 350), secs: String(cpu?.CpuPctFor.secs ?? 120),
    compOn: !!comp, names: (comp?.CompilerCount.names ?? ["cc1", "cc1plus", "clang", "rustc", "javac", "dotnet"]).join(", "), max: String(comp?.CompilerCount.max ?? 6),
  });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<DescribedError | null>(null);
  const names = d.names.split(/[\s,]+/).filter(Boolean);
  const gb = Number(d.ramGb.replace(",", "."));
  const valid = (!d.ramOn || (d.ramGb.trim() !== "" && gb > 0 && Math.round(gb * 1024) >= 1))
    && (!d.cpuOn || (positive(d.pct) && positive(d.secs)))
    && (!d.compOn || (positive(d.max) && names.length > 0 && names.every(n => NAME.test(n))));
  const others = rules.filter(r => typeof r === "string");
  async function save(watchdog: typeof settings.hosts_ops.watchdog) {
    setBusy(true); setError(null);
    try { useSettings.getState().set(await api.settingsSet({ hosts_ops: { ...settings.hosts_ops, watchdog } })); }
    catch (e) { setError(describeError(e)); }
    finally { setBusy(false); }
  }
  const field = (key: keyof typeof d, label: string, on: boolean, mode: "decimal" | "numeric" | "text" = "numeric") => <label className="wd-field">
    <span>{label}</span>
    <input className="input input-compact" inputMode={mode === "text" ? undefined : mode} aria-label={label} value={String(d[key])} disabled={!on || busy}
      onChange={e => setD({ ...d, [key]: e.currentTarget.value })} />
  </label>;
  const toggle = (key: "ramOn" | "cpuOn" | "compOn", label: string) => <label><input type="checkbox" className="checkbox" checked={d[key]} disabled={busy}
    onChange={e => setD({ ...d, [key]: e.currentTarget.checked })} /> {label}</label>;
  return <SettingsGroup title={t("ub23.title")}>
    <div data-row="hosts.watchdog" data-settings-section="hosts.watchdog" data-settings-search-title={t("ub23.title")} aria-busy={busy}>
      <SettingsRow label={t("ub23.rules")} description={t("ub23.rulesDescription")}>
        <form id={id} className="wd-rules" onSubmit={e => {
          e.preventDefault();
          if (!valid || busy) return;
          void save({ off_hosts, rules: [
            ...(d.ramOn ? [{ RamMb: Math.round(gb * 1024) }] : []),
            ...(d.cpuOn ? [{ CpuPctFor: { pct: Number(d.pct), secs: Number(d.secs) } }] : []),
            ...(d.compOn ? [{ CompilerCount: { names, max: Number(d.max) } }] : []),
            ...others,
          ] });
        }}>
          <fieldset>{toggle("ramOn", t("ub23.ruleRam"))}{field("ramGb", t("ub23.ramGb"), d.ramOn, "decimal")}</fieldset>
          <fieldset>{toggle("cpuOn", t("ub23.ruleCpu"))}{field("pct", t("ub23.cpuPct"), d.cpuOn)}{field("secs", t("ub23.cpuSecs"), d.cpuOn)}</fieldset>
          <fieldset>{toggle("compOn", t("ub23.ruleCompilers"))}{field("names", t("ub23.compNames"), d.compOn, "text")}{field("max", t("ub23.compMax"), d.compOn)}</fieldset>
          <button type="submit" className="btn btn-outline btn-sm" disabled={!valid || busy}>{t("ub23.saveRules")}</button>
        </form>
      </SettingsRow>
      {hosts.length > 0 && <SettingsRow label={t("ub23.hosts")} description={t("ub23.hostsDescription")}>
        <div className="wd-hosts">{hosts.map(h => <label key={h.id}><input type="checkbox" className="checkbox" checked={!off_hosts.includes(h.id)} disabled={busy}
          onChange={e => void save({ rules, off_hosts: e.currentTarget.checked ? off_hosts.filter(x => x !== h.id) : [...off_hosts, h.id] })} /> {t("ub23.watchHost", { name: h.name })}</label>)}</div>
      </SettingsRow>}
      {error && <div className="settings-error" role="alert"><ErrorMessage error={error} /></div>}
    </div>
  </SettingsGroup>;
}

const limitValue = (v: string): number | null | undefined => v.trim() === "" ? null : positive(v) || v.trim() === "0" ? Number(v) || null : undefined;

/** S-UB-11: a RAM limit in MB and a CPU limit in % (60 s average); empty or 0 is off. Only ever warns. */
export function LimitsEditor({ label, limits, note, onSave }: { label: string; limits: SessionLimits | undefined; note?: boolean; onSave(l: SessionLimits): Promise<unknown> }) {
  const t = useT();
  const [draft, setDraft] = useState<{ ram: string; cpu: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<DescribedError | null>(null);
  const off = t("ub23.off");
  const summary = t("ub23.limits.summary", {
    ram: limits?.ram_mb ? t("ub23.limits.mb", { n: limits.ram_mb }) : off,
    cpu: limits?.cpu_pct ? t("ub23.limits.pct", { n: limits.cpu_pct }) : off,
  });
  const ram = draft && limitValue(draft.ram), cpu = draft && limitValue(draft.cpu);
  const valid = ram !== undefined && cpu !== undefined;
  async function save() {
    if (!draft || !valid || busy) return;
    setBusy(true); setError(null);
    try { await onSave({ ram_mb: ram ?? null, cpu_pct: cpu ?? null }); setDraft(null); }
    catch (e) { setError(describeError(e)); }
    finally { setBusy(false); }
  }
  return <div role="group" aria-label={label} className="limits">
    <span className="limits-label">{label}</span>
    {draft ? <form className="limits-form" onSubmit={e => { e.preventDefault(); void save(); }}>
      <label><span>{t("ub23.limits.ram")}</span><input className="input input-compact" inputMode="numeric" placeholder={off} aria-invalid={ram === undefined || undefined}
        value={draft.ram} disabled={busy} autoFocus onChange={e => setDraft({ ...draft, ram: e.currentTarget.value })} /></label>
      <label><span>{t("ub23.limits.cpu")}</span><input className="input input-compact" inputMode="numeric" placeholder={off} aria-invalid={cpu === undefined || undefined}
        value={draft.cpu} disabled={busy} onChange={e => setDraft({ ...draft, cpu: e.currentTarget.value })} /></label>
      <div className="limits-buttons">
        <button type="submit" className="btn btn-sm" disabled={!valid || busy}>{t("ub23.save")}</button>
        <button type="button" className="btn btn-outline btn-sm" disabled={busy} onClick={() => setDraft(null)}>{t("ub23.cancel")}</button>
      </div>
    </form> : <>
      <span className="limits-value">{summary}</span>
      <button type="button" className="btn btn-ghost btn-sm" onClick={() => setDraft({ ram: limits?.ram_mb ? String(limits.ram_mb) : "", cpu: limits?.cpu_pct ? String(limits.cpu_pct) : "" })}>{t("ub23.limits.edit")}</button>
    </>}
    {note && <span className="limits-note">{t("ub23.limits.note")}</span>}
    {error && <div role="alert" className="settings-error"><ErrorMessage error={error} /></div>}
  </div>;
}
