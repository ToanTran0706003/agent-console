import { ErrorMessage } from "../../../../ui/ErrorState";
import { useCallback, useEffect, useId, useRef, useState, type ReactNode } from "react";
import type { Distro } from "../../../../bindings/Distro";
import type { Host } from "../../../../bindings/Host";
import type { OpJob } from "../../../../bindings/OpJob";
import type { Session } from "../../../../bindings/Session";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { describeError, type DescribedError } from "../../../../ipc/errorText";
import { Modal } from "../../../../ui/Modal";
import { JobProgress, describeOpsError } from "../../../ops/JobProgress";
import { BackupStep, type BackupStepHandle } from "../../../ops/BackupStep";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { SettingsRow } from "../../primitives/SettingsRow";

type Action = { kind: "stop" | "export" | "clone" | "import"; distro?: string };
export function WslDistros({ backupStep, visible = true }: { backupStep?: ReactNode; visible?: boolean } = {}) {
  const api = useApi();
  const t = useT();
  const nameId = useId();
  const [distros, setDistros] = useState<Distro[]>([]);
  const [sessions, setSessions] = useState<Session[]>([]);
  const [hosts, setHosts] = useState<Host[]>([]);
  const [jobs, setJobs] = useState<OpJob[]>([]);
  const [loading, setLoading] = useState(true);
  const [listError, setListError] = useState<string | DescribedError>("");
  const [actionError, setActionError] = useState<string | DescribedError>("");
  const [pending, setPending] = useState<{ name: string; kind: "start" | "stop" }>();
  const [dialogError, setDialogError] = useState<string | DescribedError>("");
  const [action, setAction] = useState<Action>();
  const [name, setName] = useState("");
  const [folder, setFolder] = useState<string | null>(null);
  const [tar, setTar] = useState("");
  const [armed, setArmed] = useState(false);
  const [backs, setBacks] = useState(false);
  const [busy, setBusy] = useState(false);
  const [readingDialog, setReadingDialog] = useState(false);
  const [dialogReady, setDialogReady] = useState(false);
  const [refreshKey, setRefreshKey] = useState(0);
  const lock = useRef(false);
  const backup = useRef<BackupStepHandle>(null);
  const alive = useRef(false);
  const readSequence = useRef(0);
  const previousJobs = useRef<OpJob[]>([]);
  const cloneSources = useRef(new Map<string, string>());
  const rows = useRef(new Map<string, HTMLDivElement>());
  const jobStatus = useRef<HTMLParagraphElement>(null);
  const [focusAfter, setFocusAfter] = useState<string>();
  useEffect(() => {
    if (!action && focusAfter) {
      (rows.current.get(focusAfter) ?? jobStatus.current)?.focus();
      setFocusAfter(undefined);
    }
  }, [action, focusAfter]);
  useEffect(() => {
    if (!armed) return;
    const timer = setTimeout(() => setArmed(false), 5000);
    return () => clearTimeout(timer);
  }, [armed]);
  const refresh = useCallback(async () => {
    const seq = ++readSequence.current;
    const [next, currentSessions, currentHosts] = await Promise.all([api.wslDistros(), api.sessionsList(), api.hostsList()]);
    if (alive.current && seq === readSequence.current) {
      setDistros(next); setSessions(currentSessions); setHosts(currentHosts); setListError("");
      setArmed(false);
    }
  }, [api]);
  useEffect(() => {
    alive.current = true;
    void refresh().catch(e => { if (alive.current) setListError(describeOpsError(e)); }).finally(() => { if (alive.current) setLoading(false); });
    return () => { alive.current = false; readSequence.current++; };
  }, [refresh]);
  const onJobs = useCallback((next: OpJob[]) => {
    setJobs(next);
    const ended = next.some(job => job.phase !== "running" && !previousJobs.current.some(old => old.id === job.id && old.phase === job.phase));
    previousJobs.current = next;
    if (ended) void refresh().catch(e => setListError(describeOpsError(e)));
  }, [refresh]);
  const target = distros.find(d => d.name === action?.distro);
  const targetHost = target?.hostId ?? (target ? `wsl:${target.name}` : undefined);
  const cut = sessions.filter(s => s.host_id === targetHost && s.state !== "exited" && s.state !== "error");
  const runningJob = (d: Distro) => jobs.some(job => job.phase === "running" && (job.distro?.toLowerCase() === d.name.toLowerCase() || job.hostId === (d.hostId ?? `wsl:${d.name}`) || cloneSources.current.get(job.id)?.toLowerCase() === d.name.toLowerCase()));
  function disabledReason(d: Distro, kind: "start" | "stop" | "transfer") {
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
    lock.current = true; setBusy(true); setActionError(""); setDialogError("");
    let succeeded = false;
    try { succeeded = (await work()) !== false; }
    catch (e) {
      let current = sessions;
      if (describeError(e).detail.startsWith("ops_busy:")) {
        try { current = await api.sessionsList(); if (alive.current) setSessions(current); } catch { /* Keep the last known names. */ }
      }
      if (alive.current) (inDialog ? setDialogError : setActionError)(describeOpsError(e, current));
    }
    finally {
      try { await refresh(); }
      catch (e) {
        if (alive.current) {
          if (inDialog) setDialogReady(false);
          setListError(describeOpsError(e, sessions));
        }
      }
      lock.current = false;
      if (alive.current) {
        setBusy(false); setPending(undefined); setRefreshKey(n => n + 1);
        if (succeeded && inDialog) { setFocusAfter(action?.distro ?? name); setAction(undefined); }
      }
    }
  }
  function open(next: Action) {
    setBacks(false);
    const proposed = `${next.distro}-copy`;
    setAction(next); setDialogError(""); setName(next.kind === "clone" && validName(proposed) && !distros.some(d => d.name.toLowerCase() === proposed.toLowerCase()) ? proposed : ""); setFolder(null); setTar(""); setArmed(false);
    if (next.kind === "stop") void readDialog();
  }
  async function readDialog() {
    setDialogReady(false); setReadingDialog(true); setArmed(false);
    try { await refresh(); setDialogReady(true); setDialogError(""); }
    catch (e) { setDialogError(describeOpsError(e, sessions)); }
    finally { setReadingDialog(false); }
  }
  const isNamed = action?.kind === "clone" || action?.kind === "import";
  const validName = (value: string) => /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/.test(value) && !value.includes("..");
  const nameError = !name ? "" : !validName(name) ? t("op15.error.distro_name") : distros.some(d => d.name.toLowerCase() === name.toLowerCase()) ? t("op15.error.distro_exists") : "";
  const targetReason = target ? disabledReason(target, action?.kind === "stop" ? "stop" : "transfer") : action?.kind !== "import" ? t("op15.error.not_found") : "";
  const workingNames = sessions.filter(s => s.host_id === targetHost && ["starting", "working", "needs_permission"].includes(s.state)).map(s => s.title || s.creature);
  const blocked = busy || readingDialog || (action?.kind === "stop" && (!dialogReady || !!target?.working || workingNames.length > 0)) || !!targetReason || (isNamed && (!name || !!nameError)) || (action?.kind === "import" && !tar);
  const verb = action?.kind === "stop" ? "stop" : action?.kind === "export" ? "export" : action?.kind === "clone" ? "clone" : "import";
  const confirmKey = busy ? "op15.actionBusy" : action?.kind === "stop" && backs
    ? armed ? "op16.confirmArmed.distro_stop" : "op16.confirm.distro_stop"
    : armed ? "op15.stopArmed" : `op15.${verb}`;
  function submit() {
    if (!action || blocked || lock.current) return;
    if (action.kind === "stop" && target?.sessions !== cut.length) { void readDialog(); return; }
    if (action.kind === "stop" && !armed) { setArmed(true); return; }
    void run(async () => {
      if (action.kind === "stop") {
        setPending({ name: action.distro!, kind: "stop" });
        // Unconfigured distros have no app worktrees or backup host, matching core wsl_stop.
        if (!target!.hostId) { await api.wslStop(action.distro!, target!.sessions, null); return; }
        return backup.current?.execute(async id => {
          try { await api.wslStop(action.distro!, target!.sessions, id); }
          catch (e) { await refresh(); throw e; }
        }) ?? false;
      }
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
    } catch (e) { setDialogError(describeOpsError(e, sessions)); }
    finally { lock.current = false; setBusy(false); }
  }
  return <div data-row="hosts.wsl" data-settings-section="hosts.wsl" data-settings-search-title={t("op15.title")}>
    <SettingsGroup title={t("op15.title")} description={t("op15.description")} action={<div style={{ display: "flex", gap: 8 }}>
      <button type="button" className="btn btn-outline btn-sm" disabled={busy || loading || !!listError} onClick={() => open({ kind: "import" })}>{t("op15.importOpen")}</button>
      <button type="button" className="btn btn-outline btn-sm" disabled={busy || loading}
      onClick={() => void run(async () => {})}>{t("op15.refresh")}</button></div>}>
      {loading && <p className="settings-description" role="status">{t("op15.loading")}</p>}
      {listError && <div className="settings-error" role="alert"><ErrorMessage error={listError} /> <button type="button" className="btn btn-outline btn-sm" disabled={busy} onClick={() => void run(async () => {})}>{t("op15.retry")}</button></div>}
      {actionError && <div className="settings-error" role="alert"><ErrorMessage error={actionError} /> <button type="button" className="btn btn-ghost btn-sm" onClick={() => setActionError("")}>{t("op15.dismiss")}</button></div>}
      {!loading && !listError && !distros.length && <p className="settings-empty settings-description">{t("op15.empty")}</p>}
      {distros.map(d => {
        const unavailable = d.state !== "running" && d.state !== "stopped";
        const jobBusy = runningJob(d);
        const cloneBusy = jobs.some(j => j.phase === "running" && j.kind === "distro_clone" && !cloneSources.current.has(j.id));
        return <div key={d.name} className="settings-field" tabIndex={-1} ref={node => { if (node) rows.current.set(d.name, node); else rows.current.delete(d.name); }}>
          <div className="settings-label"><div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}><strong>{d.name}</strong>
            <span className={`badge ${d.state === "running" ? "badge-success" : d.state === "installing" ? "badge-warning" : "badge-outline"}`}>{t(`op15.state.${d.state}`)}</span>
            {d.isDefault && <span className="badge badge-outline">{t("op15.default")}</span>}
            {hosts.some(h => h.enabled && h.id === d.hostId) && <span className="badge badge-outline">{t("op15.appHost")}</span>}</div>
            <p className="settings-description">{[d.version !== null && t("op15.wslVersion", { version: d.version }), t(d.working > 0 ? "op15.sessionsWorking" : d.sessions === 0 ? "op15.sessions.none" : "op15.sessions", { n: d.sessions, k: d.working })].filter(Boolean).join(" · ")}</p>
            {pending?.name === d.name && <p role="status">{t(pending.kind === "start" ? "op15.starting" : "op15.stopping", { name: d.name })}</p>}
          </div>
          <div style={{ display: "flex", gap: 8, flexWrap: "nowrap", justifyContent: "flex-end", alignItems: "center" }}>
            {jobBusy || unavailable ? <p className="settings-description" role="status">{t(jobBusy ? "op15.jobBusy" : "op15.unavailableState")}</p> : <>
              {([d.state === "stopped" ? "start" : "stop", "export", "clone"] as const).map(kind => <button key={kind} type="button" className="btn btn-outline btn-sm" disabled={busy || cloneBusy}
                aria-label={`${t(`op15.${kind}`)} ${d.name}${kind === "export" || kind === "clone" ? "…" : ""}`}
                onClick={() => kind === "start" ? (setPending({ name: d.name, kind }), void run(() => api.wslStart(d.name))) : open({ kind, distro: d.name })}>{t(`op15.${kind === "export" || kind === "clone" ? `${kind}Open` : kind}`)}</button>)}
              {cloneBusy && <p role="status" className="settings-description">{t("op15.cloneBusy")}</p>}
            </>}
          </div>
        </div>;
      })}
    </SettingsGroup>
    <JobProgress visible={visible} statusRef={jobStatus} refreshKey={refreshKey} onJobs={onJobs} sessions={sessions} />
    {action && <Modal title={t(`op15.${verb}Title`, { name: action.distro ?? "" })} role={action.kind === "stop" ? "alertdialog" : "dialog"} size={action.kind === "stop" ? "confirm" : "form"}
      description={action.kind === "stop" ? t("op15.stopWarning", { name: action.distro! }) : undefined} onClose={() => { if (backup.current?.requestClose() !== false) setAction(undefined); }} footer={<>
      <button type="button" className="btn btn-outline" onClick={() => { if (backup.current?.requestClose() !== false) setAction(undefined); }}>{t("common.cancel")}</button>
      <button type="submit" form={`${nameId}-form`} className={action.kind === "stop" ? "btn btn-destructive" : "btn btn-primary"} disabled={blocked}>{t(confirmKey)}</button>
    </>}>
      <form id={`${nameId}-form`} onSubmit={event => { event.preventDefault(); submit(); }}>
      {action.kind === "stop" ? <>
        <p>{t(cut.length ? "op15.stopLost" : "op15.stopNone", { n: cut.length })}</p>
        {readingDialog ? <p role="status">{t("op15.loading")}</p> : cut.length > 0 && <><h3>{t("op15.stopListTitle")}</h3><ul style={{ maxHeight: 180, overflowY: "auto" }}>{cut.map(s => <li key={s.id}>{s.title || s.creature}</li>)}</ul></>}
        {(!!target?.working || workingNames.length > 0) && <p role="status">{t("op15.stopWorking", { names: workingNames.join(", ") || t("op15.unnamedSession") })}</p>}
        <p className="sr-only" role="status">{armed ? t(confirmKey === "op15.stopArmed" ? "op15.stopConfirm" : confirmKey) : ""}</p>
        <div data-backup-step>{backupStep ?? (target?.hostId && <BackupStep ref={backup} hostId={target.hostId} distro={action.distro} action="distro_stop" onPlan={setBacks} onSkip={() => { setFocusAfter(action.distro); setAction(undefined); void refresh().catch(e => setListError(describeOpsError(e))); }} />)}</div>
      </> : <>
        <p>{t(action.kind === "export" ? "op15.exportIntro" : action.kind === "clone" ? "op15.cloneIntro" : "op15.importDescription", { name: action.distro ?? "" })}</p>
        {isNamed && <SettingsRow id={nameId} label={t("op15.name")} hint={t("op15.nameHint")} error={nameError}>
          <input id={nameId} value={name} autoComplete="off" spellCheck={false} disabled={busy} onChange={e => setName(e.currentTarget.value)} />
        </SettingsRow>}
        {action.kind === "import" && <SettingsRow label={t("op15.tar")} description={tar || t("op15.chooseTar")}>
          <button type="button" className="btn btn-outline btn-sm" disabled={busy} onClick={() => void pick("tar")}>{t("op15.pickTar")}</button>
        </SettingsRow>}
        {action.kind !== "clone" && <SettingsRow label={t("op15.folder")} description={folder ?? t(action.kind === "export" ? "op15.defaultExport" : "op15.defaultImport")}>
          <button type="button" className="btn btn-outline btn-sm" disabled={busy} onClick={() => void pick("folder")}>{t("op15.pickFolder")}</button>
          {folder && <button type="button" className="btn btn-ghost btn-sm" disabled={busy} onClick={() => setFolder(null)}>{t("op15.useDefault")}</button>}
        </SettingsRow>}
      </>}
      {targetReason && <p className="settings-description">{targetReason}</p>}
      {dialogError && <div className="settings-error" role="alert"><ErrorMessage error={dialogError} /> <button type="button" className="btn btn-ghost btn-sm" onClick={() => setDialogError("")}>{t("op15.dismiss")}</button></div>}
      {action.kind === "stop" && !dialogReady && !readingDialog && <button type="button" className="btn btn-outline btn-sm" disabled={busy} onClick={() => void readDialog()}>{t("op15.retry")}</button>}
      </form>
    </Modal>}
  </div>;
}
