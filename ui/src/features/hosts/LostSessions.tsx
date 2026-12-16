import { ErrorMessage } from "../../ui/ErrorState";
import { useEffect, useState, type SetStateAction } from "react";
import { createStore, useStore } from "zustand";
import type { LostEntry } from "../../bindings/LostEntry";
import type { PendingCount } from "../../bindings/PendingCount";
import type { RestoreOutcome } from "../../bindings/RestoreOutcome";
import type { TeamRestoreReport } from "../../bindings/TeamRestoreReport";
import { formatDateTime, useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import type { Api } from "../../ipc/api";
import { describeError, type DescribedError } from "../../ipc/errorText";
import { useHosts } from "../../state/hosts";
import { useMonitor } from "../../state/monitor";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";

// Local invalidation for recovery actions that also update shared view state.
const changes = new EventTarget();
export const invalidate = () => changes.dispatchEvent(new Event("change"));
const lossKey = (entry: LostEntry) => JSON.stringify([entry.sessionId, entry.hostId, entry.foundAt, entry.reason]);

type TeamResult = { key: string; report?: TeamRestoreReport; busy: boolean; error: DescribedError | ""; discarded?: boolean };
type RestoreResult = RestoreOutcome | { kind: "IpcFailure"; error: DescribedError };
type RecoveryState = {
  retained: Record<string, LostEntry>;
  dismissed: string[];
  results: Record<string, RestoreResult>;
  busy: string[];
  teams: Record<string, TeamResult>;
};
// Api-scoped so both entry points share in-flight work and reports, even while unmounted.
const stores = new WeakMap<Api, ReturnType<typeof makeStore>>();
function makeStore() {
  return { state: createStore<RecoveryState>(() => ({ retained: {}, dismissed: [], results: {}, busy: [], teams: {} })), pending: { current: new Set<string>() }, teamPending: new Set<string>() };
}
function shared(api: Api) {
  let store = stores.get(api);
  if (!store) { store = makeStore(); stores.set(api, store); }
  return store;
}
function useRecoveryField<K extends keyof RecoveryState>(api: Api, key: K): [RecoveryState[K], (value: SetStateAction<RecoveryState[K]>) => void] {
  const store = shared(api).state;
  const value = useStore(store, s => s[key]);
  return [value, next => store.setState(s => ({ ...s, [key]: typeof next === "function" ? next(s[key]) : next }))];
}
const restoreErrors = new Set(["session_not_found", "host_maintenance", "host_offline", "already_running", "session_not_lost", "restore_unavailable", "ledger_write_failed", "ledger_read_failed", "restore_timed_out", "restore_failed", "preflight_failed", "delivery_uncertain", "remote_team_not_supported", "team_paused", "lead_restore_failed", "lead_not_restored", "session_deleted", "worker_restore_failed", "worker_not_running"]);
function recoveryError(error: DescribedError, t: ReturnType<typeof useT>): DescribedError {
  return {
    ...error,
    title: error.code === null ? error.title : t(`error.code.${error.code}`),
    detail: restoreErrors.has(error.detail) ? error.detail : "",
  };
}

function restoreError(t: ReturnType<typeof useT>, code: string) {
  return t(code === "delivery_uncertain" ? "ub21.uncertain" : `ub21.restoreError.${restoreErrors.has(code) ? code : "restore_failed"}`);
}
/** One line for one session's restore result. */
export function outcomeText(t: ReturnType<typeof useT>, outcome: RestoreOutcome) {
  if (outcome.kind === "StartedNotRecorded") return t("m33.startedNotRecorded");
  return outcome.kind === "Failed" ? t("ub21.notRestored", { reason: restoreError(t, outcome.reason) }) : t(`ub21.outcome.${outcome.kind}`);
}

export function useLostEntries() {
  const api = useApi();
  const hosts = useHosts(s => JSON.stringify(s.hosts));
  const states = useMonitor(s => JSON.stringify(Object.values(s.snapshots).map(h => [h.host_id, h.state, h.health?.bootId]).sort()));
  const [entries, setEntries] = useState<LostEntry[]>([]);
  const [error, setError] = useState<DescribedError | "">("");
  useEffect(() => {
    let active = true;
    let version = 0;
    const refresh = () => {
      const request = ++version;
      void api.lostList().then(rows => { if (active && request === version) { setEntries(rows); setError(""); } }, e => {
        if (active && request === version) setError(describeError(e));
      });
    };
    refresh();
    const off = api.on("lost-changed", refresh);
    changes.addEventListener("change", refresh);
    return () => { active = false; off(); changes.removeEventListener("change", refresh); };
  }, [api, hosts, states]);
  return { entries, error };
}

function TeamEntry({ leadId, entries, onRestore, startDistro }: { leadId: string; entries: LostEntry[]; onRestore: (entries: LostEntry[]) => void; startDistro?: string }) {
  const api = useApi();
  const t = useT();
  const sessions = useSessions(s => s.byId);
  const [teams, setTeams] = useRecoveryField(api, "teams");
  const key = JSON.stringify(entries.map(lossKey).sort());
  const result = teams[leadId]?.key === key ? teams[leadId] : undefined;
  const report = result?.report;
  const busy = !!teams[leadId]?.busy;
  const pending = shared(api).teamPending;
  // The counts the confirm names are the backend's, read when it opens: exactly what the discard deletes.
  const [confirm, setConfirm] = useState<{ report: TeamRestoreReport; count: PendingCount }>();
  const workers = Object.values(sessions).filter(s => s.team?.role === "worker" && s.team.lead_id === leadId);
  const title = t("ub21.team", { lead: sessions[leadId]?.title ?? leadId });
  async function restore() {
    if (pending.has(leadId) || entries.some(e => shared(api).pending.current.has(e.sessionId))) return;
    pending.add(leadId);
    const ids = entries.map(e => e.sessionId);
    ids.forEach(id => shared(api).pending.current.add(id));
    shared(api).state.setState({ busy: [...shared(api).pending.current] });
    setTeams(old => ({ ...old, [leadId]: { key, busy: true, error: "" } }));
    setConfirm(undefined);
    try {
      onRestore(entries);
      const result = await api.teamRestore(leadId);
      setTeams(old => ({ ...old, [leadId]: { key, report: result, busy: false, error: "" } }));
      invalidate();
    } catch (e) { setTeams(old => ({ ...old, [leadId]: { key, busy: false, error: describeError(e) } })); }
    finally {
      pending.delete(leadId);
      ids.forEach(id => shared(api).pending.current.delete(id));
      shared(api).state.setState({ busy: [...shared(api).pending.current] });
    }
  }
  async function discard() {
    if (!report || pending.has(leadId) || result?.discarded) return;
    pending.add(leadId);
    setTeams(old => ({ ...old, [leadId]: { ...old[leadId]!, busy: true, error: "" } }));
    const readCount = async () => setConfirm({ report, count: await api.teamPendingCount(leadId) });
    let error: DescribedError | "" = "";
    let discarded = false;
    try {
      if (confirm?.report !== report) await readCount();
      else {
        try {
          await api.teamPendingDiscard(leadId, confirm.count);
          discarded = true;
          setConfirm(undefined);
          invalidate();
        } catch (e) {
          error = describeError(e);
          // The rows changed since the confirm opened: nothing was deleted; show the new counts for a fresh press.
          if (error.detail === "pending_changed") await readCount(); else setConfirm(undefined);
        }
      }
    } catch (e) { error = describeError(e); setConfirm(undefined); }
    finally {
      pending.delete(leadId);
      setTeams(old => ({ ...old, [leadId]: { ...old[leadId]!, busy: false, error, ...(discarded ? { discarded: true } : {}) } }));
    }
  }
  return <article aria-label={title} style={{ borderBottom: "1px solid var(--border)", paddingBlock: "var(--space-2)", overflowWrap: "anywhere" }}>
    <h4>{title}</h4>
    <p>{t("ub21.workers", { n: workers.length })}</p>
    {entries.map(entry => <SessionFacts key={entry.sessionId} entry={entry} />)}
    <button type="button" className="btn btn-default btn-sm" disabled={busy} aria-busy={busy} onClick={() => void restore()}>{t(startDistro ? "ub21.startWslTeam" : "ub21.restoreTeam", { distro: startDistro ?? "" })}</button>
    {result?.error && <div role="alert"><ErrorMessage error={recoveryError(result.error, t)} title={result.error.detail === "pending_changed" ? t("ub21.pendingChanged") : t("ub21.error", { reason: restoreError(t, result.error.detail) })} /></div>}
    {report && <section aria-label={t("ub21.teamReport")}>
      <h4>{t("ub21.teamReport")}</h4>
      <p>{t("ub21.queueReport", { n: report.queueRestored, m: report.queueTotal })}</p>
      <p>{t("ub21.messageReport", { n: report.messagesDelivered, m: report.messagesTotal })}</p>
      <p>{t("ub21.undelivered", { n: report.messagesTotal - report.messagesDelivered })}</p>
      <ul>{report.members.map(([id, outcome]) => <li key={id}>
        {sessions[id]?.title ?? id}{" · "}{outcome.kind === "NotRestored" ? outcome.reason === "delivery_uncertain" ? t("ub21.uncertain") : t("ub21.notRestored", { reason: restoreError(t, outcome.reason) }) : t(`ub21.member.${outcome.kind}`)}
      </li>)}</ul>
      {!result?.discarded && <button type="button" className="btn btn-ghost btn-sm" disabled={busy} onClick={() => void discard()}>{confirm?.report === report ? t("ub21.confirmDiscard", { team: title, tasks: confirm.count.tasks, messages: confirm.count.messages }) : t("ub21.dismiss")}</button>}
    </section>}
  </article>;
}

function SessionFacts({ entry }: { entry: LostEntry }) {
  const t = useT();
  const session = useSessions(s => s.byId[entry.sessionId]);
  const host = useHosts(s => s.hosts.find(h => h.id === entry.hostId));
  const project = useProjects(s => s.projects.find(p => p.id === session?.project_id));
  return <div>
    <p>{[session?.title ?? entry.sessionId, project?.name ?? session?.project_id, session ? t(`ub21.agent.${session.agent}`) : t("ub21.unknown"), host?.name ?? entry.hostId].filter(Boolean).join(" · ")}</p>
    <p>{t(`ub21.reason.${entry.reason}`)}</p>
    <p>{t("ub21.found", { at: formatDateTime(entry.foundAt) })}</p>
    {entry.conversation !== null && <p>{t(entry.conversation ? "ub21.conversationFound" : "ub21.conversationMissing")}</p>}
  </div>;
}

export function LostSessions({ hostId, hideHeading = false }: { hostId?: string; hideHeading?: boolean }) {
  const api = useApi();
  const t = useT();
  const { entries, error } = useLostEntries();
  const sessions = useSessions(s => s.byId);
  const hosts = useHosts(s => s.hosts);
  const snapshots = useMonitor(s => s.snapshots);
  const [retained, setRetained] = useRecoveryField(api, "retained");
  const [dismissed, setDismissed] = useRecoveryField(api, "dismissed");
  const [results, setResults] = useRecoveryField(api, "results");
  const [actionErrors, setActionErrors] = useState<Record<string, DescribedError | "">>({});
  const [busy, setBusy] = useRecoveryField(api, "busy");
  const pending = shared(api).pending;
  const [pages, setPages] = useState<Record<string, number>>({});
  const rows = [...new Map([...Object.values(retained), ...entries].map(e => [e.sessionId, e])).values()].filter(e => (!hostId || e.hostId === hostId) && !dismissed.includes(lossKey(e)));
  const groups = [...new Set(rows.map(e => e.hostId))].sort();
  const outcomeFor = (entry: LostEntry) => retained[entry.sessionId] && lossKey(retained[entry.sessionId]!) === lossKey(entry) ? results[entry.sessionId] : undefined;
  const finished = (entry: LostEntry) => ["Restored", "AlreadyRunning", "StartedNotRecorded"].includes(outcomeFor(entry)?.kind ?? "");
  async function restore(items: LostEntry[], fresh = false) {
    // Do not partially repeat a batch while any of its sessions is still pending.
    if (items.some(e => pending.current.has(e.sessionId))) return;
    const selected = items.filter(e => !finished(e));
    if (!selected.length) return;
    const ids = selected.map(e => e.sessionId);
    ids.forEach(id => pending.current.add(id)); setBusy([...pending.current]);
    setResults(old => Object.fromEntries(Object.entries(old).filter(([id]) => !ids.includes(id))));
    setRetained(old => ({ ...old, ...Object.fromEntries(selected.map(e => [e.sessionId, e])) }));
    try {
      const restored = await api.lostRestore(ids, fresh);
      setResults(old => ({ ...old, ...Object.fromEntries(restored.map(r => [r.sessionId, r.outcome])) }));
    } catch (e) {
      const failure: RestoreResult = { kind: "IpcFailure", error: describeError(e) };
      setResults(old => ({ ...old, ...Object.fromEntries(ids.map(id => [id, failure])) }));
    } finally { ids.forEach(id => pending.current.delete(id)); setBusy([...pending.current]); }
  }
  async function dismissOne(entry: LostEntry) {
    if (pending.current.has(entry.sessionId)) return;
    pending.current.add(entry.sessionId); setBusy([...pending.current]);
    setActionErrors(old => ({ ...old, [lossKey(entry)]: "" }));
    try { await api.lostDismiss([entry.sessionId]); setDismissed(old => [...old, lossKey(entry)]); }
    catch (e) { setActionErrors(old => ({ ...old, [lossKey(entry)]: describeError(e) })); }
    finally { pending.current.delete(entry.sessionId); setBusy([...pending.current]); }
  }
  return <section className="host-panel" aria-label={t("ub21.title")}>
    {!hideHeading && <h3>{t("ub21.title")}</h3>}
    {error && <div role="alert"><ErrorMessage error={recoveryError(error, t)} title={t("ub21.loadFailed")} /></div>}
    {rows.length === 0 && !error && <p>{t("ub21.empty")}</p>}
    {groups.map(id => {
      const host = hosts.find(h => h.id === id);
      const name = host?.name ?? id;
      const startDistro = host?.kind === "wsl" && snapshots[id]?.state === "stopped" ? host.distro ?? name : undefined;
      const group = rows.filter(e => e.hostId === id);
      const teams = [...new Set(group.flatMap(e => e.teamLeadId ? [e.teamLeadId] : []))];
      const singles = group.filter(e => !e.teamLeadId);
      const items = [...teams.map(leadId => ({ key: leadId, team: true })), ...singles.map(e => ({ key: e.sessionId, team: false }))];
      const page = Math.min(pages[id] ?? 0, Math.max(0, Math.ceil(items.length / 50) - 1));
      const anyBusy = group.some(e => busy.includes(e.sessionId));
      return <section key={id} aria-label={t("ub21.hostCount", { host: name, n: group.length })}>
        <h4>{t("ub21.hostCount", { host: name, n: group.length })}</h4>
        {singles.length > 0 && <>
          <button type="button" className="btn btn-default btn-sm" disabled={anyBusy || singles.every(finished)} aria-busy={anyBusy} onClick={() => void restore(singles)}>{t(startDistro ? "ub21.startWslAll" : "ub21.restoreAll", { distro: startDistro ?? "" })}</button>
        </>}
        {items.slice(page * 50, (page + 1) * 50).map(item => {
          if (item.team) return <TeamEntry key={item.key} leadId={item.key} startDistro={startDistro} entries={group.filter(e => e.teamLeadId === item.key)} onRestore={items => setRetained(old => ({ ...old, ...Object.fromEntries(items.map(e => [e.sessionId, e])) }))} />;
          const entry = singles.find(e => e.sessionId === item.key)!;
          const session = sessions[entry.sessionId];
          const outcome = outcomeFor(entry);
          const title = session?.title ?? entry.sessionId;
          const actionError = actionErrors[lossKey(entry)];
          return <article key={entry.sessionId} aria-label={title} style={{ borderBottom: "1px solid var(--border)", paddingBlock: "var(--space-2)", overflowWrap: "anywhere" }}>
            <h4>{title}</h4>
            <SessionFacts entry={entry} />
            {outcome?.kind === "StartedNotRecorded"
              ? <button type="button" className="btn btn-default btn-sm" onClick={() => useUi.getState().openSession(entry.sessionId)}>{t("m33.openTerminal")}</button>
              : <button type="button" className="btn btn-default btn-sm" disabled={busy.includes(entry.sessionId) || finished(entry)} aria-busy={busy.includes(entry.sessionId)} onClick={() => void restore([entry])}>{t(startDistro ? "ub21.startWsl" : "ub21.restore", { distro: startDistro ?? "" })}</button>}{" "}
            <button type="button" className="btn btn-ghost btn-sm" disabled={busy.includes(entry.sessionId)} onClick={() => void dismissOne(entry)}>{t("ub21.dismiss")}</button>
            {outcome?.kind === "IpcFailure"
              ? <div role="status"><ErrorMessage error={recoveryError(outcome.error, t)} title={t("ub21.notRestored", { reason: restoreError(t, outcome.error.detail) })} /></div>
              : outcome && <p role="status">{outcomeText(t, outcome)}{outcome.kind === "StartedNotRecorded" && <><br />{t("m33.startedNotRecordedDetail")}</>}</p>}
            {actionError && <div role="alert"><ErrorMessage error={recoveryError(actionError, t)} title={t("ub21.dismissFailed")} /></div>}
            {outcome?.kind === "NoConversation" && <button type="button" className="btn btn-ghost btn-sm" disabled={busy.includes(entry.sessionId)} onClick={() => void restore([entry], true)}>{t("ub21.fresh")}</button>}
          </article>;
        })}
        {items.length > 50 && <nav aria-label={t("ub21.paging")}>
          <button type="button" className="btn btn-ghost btn-sm" disabled={page === 0} onClick={() => setPages(old => ({ ...old, [id]: page - 1 }))}>{t("ub21.previous")}</button>
          <span>{t("ub21.page", { n: page + 1, m: Math.ceil(items.length / 50) })}</span>
          <button type="button" className="btn btn-ghost btn-sm" disabled={(page + 1) * 50 >= items.length} onClick={() => setPages(old => ({ ...old, [id]: page + 1 }))}>{t("ub21.next")}</button>
        </nav>}
      </section>;
    })}
  </section>;
}
