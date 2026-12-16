import { ErrorMessage } from "../../ui/ErrorState";
import { useEffect, useRef, useState, type Ref } from "react";
import type { OpJob } from "../../bindings/OpJob";
import type { OpKind } from "../../bindings/OpKind";
import type { Session } from "../../bindings/Session";
import type { Busy } from "../../bindings/Busy";
import { t, useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError, withErrorTitle, type DescribedError } from "../../ipc/errorText";
import { SettingsGroup } from "../../next/settings/primitives/SettingsGroup";
import { SettingsRow } from "../../next/settings/primitives/SettingsRow";
import { formatSize } from "../files/tree";
import { useUi } from "../../state/ui";

export const opsErrorKeys = [
  "op_backup_status_failed", "op_backup_failed", "op_backup_too_big", "op_backup_archive_invalid", "backup_host_unsupported", "backup_manifest_invalid", "backup_path_refused", "backup_required", "backup_nothing_to_save", "backup_not_found",
  "distro_not_running", "distro_not_stopped", "count_changed", "distro_exists", "distro_name",
  "not_enough_space", "distro_size_unknown", "folder_in_use", "import_left_registered", "op_cancelled",
  "ops_busy", "wsl_path_refused", "file_exists", "free_space_unknown", "import_folder_not_empty",
  "wsl_transfer_failed", "wsl_export_failed", "import_tar_refused", "distro_list_failed",
  "distro_start_failed", "distro_stop_failed", "backup_not_usable", "backup_has_skipped", "not_found",
  "ops_job_failed", "op_process_failed", "op_output_limit",
  "disk_scan_host", "disk_scan_work_root", "op_disk_scan_failed", "cleanup_items", "cleanup_too_many", "cleanup_scan_stale",
  "cleanup_not_scanned", "cleanup_total_changed", "cleanup_session_live", "op_cleanup_failed", "unknown",
] as const;

function opsBusyExplanation(raw: string, sessions: Session[]): string {
  try {
    const busy = JSON.parse(raw.slice("ops_busy:".length)) as Busy;
    const names = busy.working.map(id => {
      const session = sessions.find(s => s.id === id);
      return session ? session.team?.role === "lead" ? t("op15.team", { name: session.title || session.creature }) : session.title || session.creature : t("op15.unnamedSession");
    }).join(", ");
    return [names && t("op15.busyNames", { names }), busy.opRunning && t("op15.jobBusy"), busy.held && t("op15.held")].filter(Boolean).join(" ");
  } catch { return ""; }
}

/** Stable core errors only; arbitrary process output is never displayed. */
export function opsErrorText(error: unknown, sessions: Session[] = []): string {
  const raw = describeError(error).detail;
  const key = opsErrorKeys.find(key => raw === key || raw.startsWith(`${key}:`));
  if (key === "not_enough_space") {
    const [, need, free] = raw.split(":");
    if (need && free && /^\d+(\.\d+)?$/.test(need) && /^\d+(\.\d+)?$/.test(free)) return t("op15.error.not_enough_space", { need, free });
  }
  if (key === "ops_busy") {
    return [t("op15.error.ops_busy"), opsBusyExplanation(raw, sessions)].filter(Boolean).join(" ");
  }
  if (raw === "not found: distro" || raw === "not found: ops job") return t("op15.error.not_found");
  return t(`op15.error.${key && key !== "not_enough_space" ? key : "unknown"}`);
}

/** Ops also has legacy domain markers. Only retain recognized diagnostics, never unknown process output. */
export function describeOpsError(e: unknown, sessions: Session[] = []): DescribedError {
  const error = describeError(e);
  const raw = error.detail;
  const marker = opsErrorKeys.find(key => raw === key || raw.startsWith(`${key}:`));
  const missingResource = raw === "not found: distro" || raw === "not found: ops job";
  const detail = raw === marker || /^not_enough_space:\d+(?:\.\d+)?:\d+(?:\.\d+)?$/.test(raw)
    || missingResource ? raw : marker === "ops_busy" ? marker : "";
  const filtered = { ...error, detail };
  if (marker === "ops_busy") {
    const explanation = opsBusyExplanation(raw, sessions);
    const shown = withErrorTitle(filtered, [t("op15.error.ops_busy"), explanation].filter(Boolean).join(" "));
    return shown === filtered ? { ...shown, explanation } : shown;
  }
  if (!marker && !missingResource && error.code) return filtered;
  return withErrorTitle(filtered, opsErrorText(e, sessions));
}

const wslKinds: OpKind[] = ["distro_export", "distro_import", "distro_clone"];
export function JobProgress({ kinds = wslKinds, visible = true, refreshKey = 0, onJobs, sessions = [], statusRef }: {
  kinds?: readonly OpKind[]; visible?: boolean; refreshKey?: number;
  onJobs?: (jobs: OpJob[]) => void; sessions?: Session[]; statusRef?: Ref<HTMLParagraphElement>;
}) {
  const api = useApi();
  const t = useT();
  const [jobs, setJobs] = useState<OpJob[]>([]);
  const [error, setError] = useState<string | DescribedError>("");
  const language = useUi(s => s.language);
  const [announcement, setAnnouncement] = useState("");
  const phases = useRef(new Map<string, OpJob["phase"]>());
  const [cancelling, setCancelling] = useState<Set<string>>(new Set());
  const cancelLock = useRef(new Set<string>());
  const dismissed = useRef(new Set<string>());
  const finished = useRef(new Map<string, number>());
  const onJobsRef = useRef(onJobs);
  onJobsRef.current = onJobs;
  useEffect(() => {
    let live = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let inFlight = false;
    async function poll() {
      if (!live || !visible || document.hidden || inFlight) return;
      inFlight = true;
      try {
        const next = await api.opsJobs();
        if (!live) return;
        setError("");
        onJobsRef.current?.(next);
        const changed = next.filter(job => kinds.includes(job.kind) && phases.current.get(job.id) !== job.phase);
        for (const job of next) phases.current.set(job.id, job.phase);
        if (changed.length) setAnnouncement(changed.map(job => job.phase === "done" && job.kind === "distro_export"
          ? t("op15.announce.exportDone", { name: job.distro ?? "" })
          : `${t(`op15.kind.${job.kind}`, { name: job.distro ?? t("op15.backupTarget") })}: ${t(`op15.phase.${job.phase}`)}`).join(". "));
        const now = Date.now();
        for (const job of next) if (job.phase !== "running" && !finished.current.has(job.id)) finished.current.set(job.id, now);
        setJobs(next.filter(job => !dismissed.current.has(job.id) && (job.phase === "running" || now - (finished.current.get(job.id) ?? now) < 600_000)));
      } catch (e) { if (live) setError(describeOpsError(e)); }
      finally {
        inFlight = false;
        if (live) {
          if (visible && !document.hidden) timer = setTimeout(() => void poll(), 1000);
        }
      }
    }
    function visibility() {
      clearTimeout(timer);
      if (!document.hidden) void poll();
    }
    void poll();
    document.addEventListener("visibilitychange", visibility);
    return () => { live = false; clearTimeout(timer); document.removeEventListener("visibilitychange", visibility); };
  }, [api, visible, refreshKey, kinds, t]);

  return <div hidden={!visible}>
    <p ref={statusRef} tabIndex={-1} className="sr-only" role="status">{announcement}</p>
    {(error || jobs.some(job => kinds.includes(job.kind))) && <SettingsGroup title={t("op15.jobs")} description={t("op15.jobsDescription")}>
      {error && <div className="settings-error" role="alert"><ErrorMessage error={error} /></div>}
      {jobs.filter(job => kinds.includes(job.kind)).map(job => <SettingsRow key={job.id}
        label={t(`op15.kind.${job.kind}`, { name: job.distro ?? t("op15.backupTarget") })}
        description={t("op15.progress", { phase: job.phase === "cancelled" ? "" : t(`op15.phase.${job.phase}`), time: t(job.elapsedS < 60 ? "op15.elapsed.sec" : "op15.elapsed.min", { m: Math.floor(job.elapsedS / 60), s: job.elapsedS % 60 }) }).replace(/^ · /, "")}
        hint={job.bytesDone !== null ? t("op15.bytes", { size: formatSize(job.bytesDone, language) }) : undefined}>
        {job.phase === "done" && <p>{t(job.kind === "distro_export" ? "op15.result.exportDone" : ["distro_import", "distro_clone"].includes(job.kind) ? "op15.result.created" : "op15.phase.done", { name: job.distro ?? "" })}</p>}
        {job.phase === "cancelled" && <p>{t(job.kind === "distro_export" ? "op15.result.exportCancelled" : "op15.phase.cancelled")}</p>}
        {(job.error || job.phase === "failed") && !(job.phase === "cancelled" && job.error === "op_cancelled") && <div className="settings-error"><ErrorMessage error={describeOpsError(job.error ?? "ops_job_failed", sessions)} /></div>}
        {job.kind === "distro_export" && job.phase === "done" && job.backupId && <button type="button" className="btn btn-outline btn-sm" onClick={() => {
          void api.backupList().then(backups => {
            const path = backups.find(backup => backup.id === job.backupId)?.path;
            if (path) {
              const separator = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
              const end = separator === 2 && path[1] === ":" ? separator + 1 : separator;
              return api.openFolder(path.slice(0, end));
            }
          }).catch(e => setError(describeOpsError(e, sessions)));
        }}>{t("op15.openFolder")}</button>}
        {job.phase === "running" ? <button type="button" className="btn btn-outline btn-sm"
          aria-label={`${t(cancelling.has(job.id) ? "op15.cancelling" : "op15.cancel")} ${t(`op15.kind.${job.kind}`, { name: job.distro ?? t("op15.backupTarget") })}`} disabled={cancelling.has(job.id)} onClick={() => {
            if (cancelLock.current.has(job.id)) return;
            cancelLock.current.add(job.id);
            setCancelling(new Set(cancelLock.current));
            void api.opsJobCancel(job.id).catch(e => {
              setError(describeOpsError(e, sessions));
              cancelLock.current.delete(job.id);
              setCancelling(new Set(cancelLock.current));
            });
          }}>{t(cancelling.has(job.id) ? "op15.cancelling" : "op15.cancel")}</button>
          : <button type="button" className="btn btn-ghost btn-sm" aria-label={`${t("op15.dismiss")} ${t(`op15.kind.${job.kind}`, { name: job.distro ?? t("op15.backupTarget") })}`} onClick={() => {
            dismissed.current.add(job.id); setJobs(previous => previous.filter(item => item.id !== job.id));
          }}>{t("op15.dismiss")}</button>}
      </SettingsRow>)}
    </SettingsGroup>}
  </div>;
}
