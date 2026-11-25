import { ErrorMessage } from "../../ui/ErrorState";
import { useEffect, useId, useImperativeHandle, useRef, useState, type Ref } from "react";
import type { OpKind } from "../../bindings/OpKind";
import type { BackupNeed } from "../../bindings/BackupNeed";
import type { OpJob } from "../../bindings/OpJob";
import { useApi } from "../../ipc/context";
import { describeError, type DescribedError } from "../../ipc/errorText";
import { useT } from "../../i18n";
import { JobProgress, describeOpsError } from "./JobProgress";

const kinds: OpKind[] = ["backup", "distro_export"];
export type BackupStepHandle = { execute: (action: (id: string | null) => Promise<void>) => Promise<boolean>; requestClose: () => boolean };
export function BackupStep({ hostId, distro, action, ref, onSkip, onPlan }: {
  hostId: string; distro?: string; action: OpKind; ref?: Ref<BackupStepHandle>; onSkip?: () => void; onPlan?: (backs: boolean) => void;
}) {
  const api = useApi();
  const t = useT();
  const descriptionId = useId();
  const [need, setNeed] = useState<BackupNeed>();
  const [work, setWork] = useState(true);
  const [exportDistro, setExportDistro] = useState(false);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<string | DescribedError>("");
  const [skipped, setSkipped] = useState<string[]>([]);
  const [askCancel, setAskCancel] = useState(false);
  const [refresh, setRefresh] = useState(0);
  const active = useRef(false);
  const cancelled = useRef(false);
  const currentJob = useRef<OpJob | null>(null);
  const live = useRef(true);
  const skipAction = useRef<((id: string | null) => Promise<void>) | null>(null);
  const cancelTrigger = useRef<HTMLElement | null>(null);
  const [readKey, setReadKey] = useState(0);
  useEffect(() => {
    // Only once the need is known: a caller may wait for this before enabling its action (execute refuses until then).
    if (need !== undefined) onPlan?.(need !== "none" && (work || (!!distro && exportDistro)));
  }, [need, work, exportDistro, distro, onPlan]);
  useEffect(() => {
    live.current = true;
    return () => { live.current = false; cancelled.current = true; };
  }, []);
  useEffect(() => {
    let valid = true;
    setNeed(undefined); setError("");
    void api.backupNeed(hostId, action).then(value => {
      if (valid) { setNeed(value); setWork(value !== "none"); }
    }, e => { if (valid) setError(describeOpsError(e)); });
    return () => { valid = false; };
  }, [api, hostId, action, readKey]);

  function fail(e: unknown) {
    setError(describeOpsError(e));
  }
  async function wait(job: OpJob) {
    currentJob.current = job;
    if (cancelled.current) { await api.opsJobCancel(job.id); throw new Error("op_cancelled"); }
    setRefresh(n => n + 1);
    let next = job;
    while (next.phase === "running") {
      if (cancelled.current || !live.current) throw new Error("op_cancelled");
      await new Promise(resolve => setTimeout(resolve, 1000));
      if (cancelled.current || !live.current) throw new Error("op_cancelled");
      const found = (await api.opsJobs()).find(item => item.id === job.id);
      if (!found) throw new Error("ops_job_failed");
      next = found;
    }
    if (cancelled.current || !live.current || next.phase !== "done") throw new Error(next.error ?? (next.phase === "cancelled" ? "op_cancelled" : "ops_job_failed"));
    currentJob.current = null;
    return next;
  }
  async function validate(id: string | null) {
    const backup = (await api.backupList()).find(b => b.id === id);
    if (!backup || backup.kind !== "work" || !backup.complete || backup.hostId !== hostId) throw new Error("backup_not_usable");
    const paths = backup.worktrees.filter(w => w.statusSkipped !== null).map(w => w.path);
    if (paths.length) { setSkipped(paths); throw new Error("backup_has_skipped"); }
    return backup.id;
  }
  async function execute(runAction: (id: string | null) => Promise<void>): Promise<boolean> {
    if (active.current || need === undefined) return false;
    // A failed attempt must be resolved with the separate skip button or a fresh backup.
    if (error && skipAction.current) return false;
    active.current = true; cancelled.current = false; setRunning(true); setError(""); setSkipped([]);
    skipAction.current = runAction;
    let id: string | null = null;
    try {
      if (need !== "none" && work) {
        const reason = action === "reboot" ? "before_reboot" : action === "cleanup" ? "before_cleanup" : "before_stop";
        const done = await wait(await api.backupCreate(hostId, reason));
        id = await validate(done.backupId);
      }
      if (cancelled.current || !live.current) throw new Error("op_cancelled");
      if (need !== "none" && distro && exportDistro) await wait(await api.wslExport(distro, null));
      if (cancelled.current || !live.current) throw new Error("op_cancelled");
    } catch (e) {
      if (live.current) { fail(e); setRunning(false); }
      active.current = false; currentJob.current = null;
      return false;
    }
    try {
      await runAction(id);
      skipAction.current = null;
      return true;
    } catch (e) {
      if (describeError(e).detail.startsWith("backup_has_skipped")) {
        try { if (id) await validate(id); } catch { /* The details, when available, are shown with the refusal. */ }
        if (id === null) setError(t("op16.skippedWithoutBackup"));
        else fail(e);
        return false;
      }
      skipAction.current = null;
      throw e;
    } finally {
      active.current = false;
      if (live.current) setRunning(false);
    }
  }
  useImperativeHandle(ref, () => ({ execute, requestClose() {
    if (!active.current) return true;
    cancelTrigger.current = document.activeElement as HTMLElement;
    setAskCancel(true);
    return false;
  } }));
  async function cancel() {
    cancelled.current = true;
    try {
      if (currentJob.current) await api.opsJobCancel(currentJob.current.id);
      setAskCancel(false);
    } catch (e) { fail(e); }
    cancelTrigger.current?.focus();
  }
  async function skip() {
    if (active.current || !skipAction.current || need === "required") return;
    active.current = true; setRunning(true);
    try { await skipAction.current(null); skipAction.current = null; onSkip?.(); }
    catch (e) { skipAction.current = null; fail(e); }
    finally { active.current = false; if (live.current) setRunning(false); }
  }
  if (need === "none" && !running && !error) return null;
  return <div aria-busy={running}>
    {need === undefined && !error && <p role="status">{t("op16.checking")}</p>}
    {need !== undefined && need !== "none" && <>
      <label className="settings-description" style={{ display: "flex", alignItems: "center", gap: 8 }}><input type="checkbox" className="checkbox" aria-describedby={`${descriptionId}-work`} checked={work} disabled={running || need === "required"}
        title={running ? t("op16.running") : need === "required" ? t("op16.required") : undefined} onChange={e => setWork(e.currentTarget.checked)} /> {t("op16.workFirst")}</label>
      <p id={`${descriptionId}-work`} className="settings-description">{t("op16.workReason")}</p>
      {distro && <div><label className="settings-description" style={{ display: "flex", alignItems: "center", gap: 8 }}><input type="checkbox" className="checkbox" aria-describedby={`${descriptionId}-distro`} checked={exportDistro} disabled={running}
        title={running ? t("op16.running") : undefined} onChange={e => setExportDistro(e.currentTarget.checked)} /> {t("op16.exportDistro")}</label>
        <p id={`${descriptionId}-distro`} className="settings-description">{t("op16.distroReason")}</p></div>}
      {need === "required" && <p>{t("op16.required")}</p>}
    </>}
    {running && <p role="status" aria-live="polite">{t("op16.running")}</p>}
    {(running || error) && <JobProgress kinds={kinds} refreshKey={refresh} />}
    {error && <><div className="settings-error" role="alert"><ErrorMessage error={error} /></div>
      {skipped.length > 0 && <><p>{t("op16.missing")}</p><p>{t("op16.statusSkipped")}</p><ul>{skipped.map(path => <li key={path}>{path}</li>)}</ul></>}
      {need === undefined ? <button type="button" className="btn btn-outline btn-sm" onClick={() => setReadKey(n => n + 1)}>{t("op15.retry")}</button>
        : <><button type="button" className="btn btn-outline btn-sm" disabled={running} title={running ? t("op16.running") : undefined} onClick={() => { setError(""); skipAction.current = null; }}>{t("op16.retryBackup")}</button>
        {need !== "required" && skipAction.current && <button type="button" className="btn btn-destructive btn-sm" disabled={running} title={running ? t("op16.running") : undefined} onClick={() => void skip()}>{t(`op16.skip.${action}`)}</button>}</>}
    </>}
    {askCancel && <div role="group" aria-label={t("op16.cancelQuestion")}>
      <p>{t("op16.cancelQuestion")}</p>
      <button type="button" autoFocus className="btn btn-outline btn-sm" onClick={() => { setAskCancel(false); cancelTrigger.current?.focus(); }}>{t("op16.keepWaiting")}</button>
      <button type="button" className="btn btn-destructive btn-sm" onClick={() => void cancel()}>{t("op16.cancelBackup")}</button>
    </div>}
  </div>;
}
