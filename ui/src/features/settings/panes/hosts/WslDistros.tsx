import { useCallback, useEffect, useId, useRef, useState, type ReactNode } from "react";
import type { Distro } from "../../../../bindings/Distro";
import type { Host } from "../../../../bindings/Host";
import type { OpJob } from "../../../../bindings/OpJob";
import type { Session } from "../../../../bindings/Session";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { errorText } from "../../../../ipc/errorText";
import { Modal } from "../../../../ui/Modal";
import { JobProgress, opsErrorText } from "../../../ops/JobProgress";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { SettingsRow } from "../../primitives/SettingsRow";

type Action = { kind: "stop" | "export" | "clone" | "import"; distro?: string };
export function WslDistros({ backupStep }: { backupStep?: ReactNode } = {}) {
  const api = useApi();
  const t = useT();
  const nameId = useId();
  const [distros, setDistros] = useState<Distro[]>([]);
  const [sessions, setSessions] = useState<Session[]>([]);
  const [hosts, setHosts] = useState<Host[]>([]);
  const [jobs, setJobs] = useState<OpJob[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [dialogError, setDialogError] = useState("");
  const [action, setAction] = useState<Action>();
  const [name, setName] = useState("");
  const [folder, setFolder] = useState<string | null>(null);
  const [tar, setTar] = useState("");
  const [armed, setArmed] = useState(false);
  const [busy, setBusy] = useState(false);
  const [readingDialog, setReadingDialog] = useState(false);
  const [dialogReady, setDialogReady] = useState(false);
  const [refreshKey, setRefreshKey] = useState(0);
  const lock = useRef(false);
  const alive = useRef(false);
  const readSequence = useRef(0);
  const previousJobs = useRef<OpJob[]>([]);
  const cloneSources = useRef(new Map<string, string>());
  const refresh = useCallback(async () => {
    const seq = ++readSequence.current;
    const [next, currentSessions, currentHosts] = await Promise.all([api.wslDistros(), api.sessionsList(), api.hostsList()]);
    if (alive.current && seq === readSequence.current) {
      setDistros(next); setSessions(currentSessions); setHosts(currentHosts); setError("");
      setArmed(false);
    }
  }, [api]);
  useEffect(() => {
    alive.current = true;
    void refresh().catch(e => { if (alive.current) setError(opsErrorText(e)); }).finally(() => { if (alive.current) setLoading(false); });
    return () => { alive.current = false; readSequence.current++; };
  }, [refresh]);
  const onJobs = useCallback((next: OpJob[]) => {
    setJobs(next);
    const ended = next.some(job => job.phase !== "running" && !previousJobs.current.some(old => old.id === job.id && old.phase === job.phase));
    previousJobs.current = next;
    if (ended) void refresh().catch(e => setError(opsErrorText(e)));
  }, [refresh]);
  const target = distros.find(d => d.name === action?.distro);
  const targetHost = target?.hostId ?? (target ? `wsl:${target.name}` : undefined);
  const cut = sessions.filter(s => s.host_id === targetHost && s.state !== "exited" && s.state !== "error");
  const runningJob = (d: Distro) => jobs.some(job => job.phase === "running" && (job.distro?.toLowerCase() === d.name.toLowerCase() || job.hostId === (d.hostId ?? `wsl:${d.name}`) || cloneSources.current.get(job.id)?.toLowerCase() === d.name.toLowerCase()));
  function disabledReason(d: Distro, kind: "start" | "stop" | "transfer") {
    if (busy) return t("op15.actionBusy");
    if (runningJob(d)) return t("op15.jobBusy");
    // The IPC job names the clone target only. After remount, do not guess its source.
    if (jobs.some(job => job.phase === "running" && job.kind === "distro_clone" && !cloneSources.current.has(job.id))) return t("op15.cloneBusy");
    if (kind === "start" && d.state !== "stopped") return t("op15.error.distro_not_stopped");
    if (kind === "stop" && d.state !== "running") return t("op15.error.distro_not_running");
    if (kind === "transfer" && d.state !== "running" && d.state !== "stopped") return t("op15.unavailableState");
    return "";
  }
  async function run(work: () => Promise<unknown>, inDialog = false) {
    if (lock.current) return;
    lock.current = true; setBusy(true); setError(""); setDialogError("");
    let succeeded = false;
    try { await work(); succeeded = true; }
    catch (e) {
      let current = sessions;
      if (errorText(e).startsWith("ops_busy:")) {
        try { current = await api.sessionsList(); if (alive.current) setSessions(current); } catch { /* Keep the last known names. */ }
      }
      if (alive.current) (inDialog ? setDialogError : setError)(opsErrorText(e, current));
    }
    finally {
      try { await refresh(); }
      catch (e) {
        if (alive.current) {
          if (inDialog) setDialogReady(false);
          (inDialog && !succeeded ? setDialogError : setError)(opsErrorText(e, sessions));
        }
      }
      lock.current = false;
      if (alive.current) {
        setBusy(false); setRefreshKey(n => n + 1);
        if (succeeded && inDialog) setAction(undefined);
      }
    }
  }
  function open(next: Action) {
    setAction(next); setDialogError(""); setName(""); setFolder(null); setTar(""); setArmed(false);
    if (next.kind === "stop") void readDialog();
  }
  async function readDialog() {
    setDialogReady(false); setReadingDialog(true); setArmed(false);
    try { await refresh(); setDialogReady(true); setDialogError(""); }
    catch (e) { setDialogError(opsErrorText(e, sessions)); }
    finally { setReadingDialog(false); }
  }
  const isNamed = action?.kind === "clone" || action?.kind === "import";
  const nameError = !/^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/.test(name) || name.includes("..")
    ? t("op15.error.distro_name") : distros.some(d => d.name.toLowerCase() === name.toLowerCase()) ? t("op15.error.distro_exists") : "";
  const targetReason = target ? disabledReason(target, action?.kind === "stop" ? "stop" : "transfer") : action?.kind !== "import" ? t("op15.error.not_found") : "";
  const blocked = busy || readingDialog || (action?.kind === "stop" && !dialogReady) || !!targetReason || (isNamed && !!nameError) || (action?.kind === "import" && !tar);
  const verb = action?.kind === "stop" ? "stop" : action?.kind === "export" ? "export" : action?.kind === "clone" ? "clone" : "import";
  function submit() {
    if (!action || blocked || lock.current) return;
    if (action.kind === "stop" && !armed) { setArmed(true); return; }
    void run(async () => {
      if (action.kind === "stop") await api.wslStop(action.distro!, cut.length, null);
      else {
        const job = action.kind === "export" ? await api.wslExport(action.distro!, folder)
          : action.kind === "clone" ? await api.wslClone(action.distro!, name) : await api.wslImport(name, tar, folder);
        if (action.kind === "clone") cloneSources.current.set(job.id, action.distro!);
        if (alive.current) setJobs(previous => [...previous.filter(item => item.id !== job.id), job]);
      }
    }, true);
  }
  async function pick(kind: "folder" | "tar") {
    if (lock.current) return;
    lock.current = true; setBusy(true);
    try {
      if (kind === "folder") { const selected = await api.pickFolder(); if (selected) setFolder(selected); }
      else {
        const selected = await api.pickFiles();
        if (selected.length) {
          if (selected.length !== 1 || !/\.tar$/i.test(selected[0]!)) { setTar(""); setDialogError(t("op15.error.import_tar_refused")); }
          else { setTar(selected[0]!); setDialogError(""); }
        }
      }
    } catch (e) { setDialogError(opsErrorText(e, sessions)); }
    finally { lock.current = false; setBusy(false); }
  }
  return <div data-row="hosts.wsl" data-settings-section="hosts.wsl" data-settings-search-title={t("op15.title")}>
    <SettingsGroup title={t("op15.title")} description={t("op15.description")} action={<button type="button" className="btn btn-outline btn-sm" disabled={busy || loading}
      onClick={() => void run(refresh)}>{t("op15.refresh")}</button>}>
      <SettingsRow label={t("op15.importTitle")} description={t("op15.importDescription")}>
        <button type="button" className="btn btn-outline btn-sm" disabled={busy || loading || !!error} onClick={() => open({ kind: "import" })}>{t("op15.importOpen")}</button>
        {(busy || loading || !!error) && <span className="settings-description">{t(busy ? "op15.actionBusy" : loading ? "op15.loading" : "op15.retryFirst")}</span>}
      </SettingsRow>
      {loading && <p className="settings-description" role="status">{t("op15.loading")}</p>}
      {error && <p className="settings-error" role="alert">{error} <button type="button" className="btn btn-outline btn-sm" disabled={busy} onClick={() => void run(refresh)}>{t("op15.retry")}</button></p>}
      {!loading && !error && !distros.length && <p className="settings-empty settings-description">{t("op15.empty")}</p>}
      {busy && !action && <p role="status">{t("op15.actionBusy")}</p>}
      {distros.map(d => <SettingsRow key={d.name} label={d.name}
        description={t("op15.distroDetails", { state: t(`op15.state.${d.state}`), version: d.version ?? t("op15.unknown"), n: d.sessions, k: d.working })}
        hint={<>{d.isDefault && <span className="badge badge-outline">{t("op15.default")}</span>} {hosts.some(h => h.enabled && h.kind === "wsl" && (h.id === d.hostId || h.id.toLowerCase() === `wsl:${d.name}`.toLowerCase())) && <span className="badge badge-outline">{t("op15.appHost")}</span>}</>}>
        {(["start", "stop", "export", "clone"] as const).map(kind => {
          const reason = disabledReason(d, kind === "start" || kind === "stop" ? kind : "transfer");
          return <span key={kind}><button type="button" className="btn btn-outline btn-sm" disabled={!!reason} aria-describedby={reason ? `${nameId}-${d.name}-${kind}` : undefined}
            onClick={() => kind === "start" ? void run(() => api.wslStart(d.name)) : open({ kind, distro: d.name })}>{t(`op15.${kind === "export" || kind === "clone" ? `${kind}Open` : kind}`)}</button>
            {reason && <span id={`${nameId}-${d.name}-${kind}`} className="settings-description">{reason}</span>}</span>;
        })}
      </SettingsRow>)}
    </SettingsGroup>
    <JobProgress refreshKey={refreshKey} onJobs={onJobs} sessions={sessions} />
    {action && <Modal title={t(`op15.${verb}Title`, { name: action.distro ?? "" })} size="form" onClose={() => setAction(undefined)} footer={<>
      <button type="button" className="btn btn-outline" onClick={() => setAction(undefined)}>{t("op15.close")}</button>
      <button type="submit" form={`${nameId}-form`} className={action.kind === "stop" ? "btn btn-destructive" : "btn btn-primary"} disabled={blocked}>{t(busy ? "op15.actionBusy" : armed ? "op15.stopArmed" : `op15.${verb}`)}</button>
    </>}>
      <form id={`${nameId}-form`} onSubmit={event => { event.preventDefault(); submit(); }}>
      {action.kind === "stop" ? <>
        <p>{t("op15.stopWarning", { name: action.distro!, n: cut.length })}</p>
        {readingDialog ? <p role="status">{t("op15.loading")}</p> : <ul>{cut.map(s => <li key={s.id}>{s.title || s.creature}</li>)}</ul>}
        <div data-backup-step>{backupStep}</div>
      </> : <>
        {isNamed && <SettingsRow id={nameId} label={t("op15.name")} error={nameError}>
          <input id={nameId} value={name} disabled={busy} onChange={e => setName(e.currentTarget.value)} />
        </SettingsRow>}
        {action.kind === "import" && <SettingsRow label={t("op15.tar")} description={tar || t("op15.chooseTar")}>
          <button type="button" className="btn btn-outline btn-sm" disabled={busy} onClick={() => void pick("tar")}>{t("op15.pickTar")}</button>
        </SettingsRow>}
        {action.kind !== "clone" && <SettingsRow label={t("op15.folder")} description={folder ?? t(action.kind === "export" ? "op15.defaultExport" : "op15.defaultImport")}>
          <button type="button" className="btn btn-outline btn-sm" disabled={busy} onClick={() => void pick("folder")}>{t("op15.pickFolder")}</button>
          {folder && <button type="button" className="btn btn-ghost btn-sm" disabled={busy} onClick={() => setFolder(null)}>{t("op15.useDefault")}</button>}
        </SettingsRow>}
      </>}
      {action.kind === "import" && !tar && <p className="settings-description">{t("op15.chooseTar")}</p>}
      {targetReason && <p className="settings-description">{targetReason}</p>}
      {dialogError && <p className="settings-error" role="alert">{dialogError}</p>}
      {action.kind === "stop" && !dialogReady && !readingDialog && <button type="button" className="btn btn-outline btn-sm" disabled={busy} onClick={() => void readDialog()}>{t("op15.retry")}</button>}
      </form>
    </Modal>}
  </div>;
}
