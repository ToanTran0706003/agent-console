import { useEffect, useRef, useState } from "react";
import type { OpJob } from "../../bindings/OpJob";
import type { OpKind } from "../../bindings/OpKind";
import type { Session } from "../../bindings/Session";
import type { Busy } from "../../bindings/Busy";
import { t, useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { SettingsGroup } from "../settings/primitives/SettingsGroup";
import { SettingsRow } from "../settings/primitives/SettingsRow";

export const opsErrorKeys = [
  "distro_not_running", "distro_not_stopped", "count_changed", "distro_exists", "distro_name",
  "not_enough_space", "distro_size_unknown", "folder_in_use", "import_left_registered", "op_cancelled",
  "ops_busy", "wsl_path_refused", "file_exists", "free_space_unknown", "import_folder_not_empty",
  "wsl_transfer_failed", "wsl_export_failed", "import_tar_refused", "distro_list_failed",
  "distro_start_failed", "distro_stop_failed", "backup_not_usable", "backup_has_skipped", "not_found",
  "ops_job_failed", "op_process_failed", "op_output_limit", "unknown",
] as const;

/** Stable core errors only; arbitrary process output is never displayed. */
export function opsErrorText(error: unknown, sessions: Session[] = []): string {
  const raw = errorText(error);
  const key = opsErrorKeys.find(key => raw === key || raw.startsWith(`${key}:`));
  if (key === "not_enough_space") {
    const [, need, free] = raw.split(":");
    if (need && free && /^\d+(\.\d+)?$/.test(need) && /^\d+(\.\d+)?$/.test(free)) return t("op15.error.not_enough_space", { need, free });
  }
  if (key === "ops_busy") {
    try {
      const busy = JSON.parse(raw.slice("ops_busy:".length)) as Busy;
      const names = busy.working.map(id => {
        const session = sessions.find(s => s.id === id);
        return session ? session.team?.role === "lead" ? t("op15.team", { name: session.title || session.creature }) : session.title || session.creature : t("op15.unnamedSession");
      }).join(", ");
      return [t("op15.error.ops_busy"), names, busy.opRunning && t("op15.jobBusy"), busy.held && t("op15.held")].filter(Boolean).join(" ");
    } catch { return t("op15.error.ops_busy"); }
  }
  if (raw === "not found: distro" || raw === "not found: ops job") return t("op15.error.not_found");
  return t(`op15.error.${key && key !== "not_enough_space" ? key : "unknown"}`);
}

const wslKinds: OpKind[] = ["distro_export", "distro_import", "distro_clone"];
export function JobProgress({ kinds = wslKinds, visible = true, refreshKey = 0, onJobs, sessions = [] }: {
  kinds?: readonly OpKind[]; visible?: boolean; refreshKey?: number;
  onJobs?: (jobs: OpJob[]) => void; sessions?: Session[];
}) {
  const api = useApi();
  const t = useT();
  const [jobs, setJobs] = useState<OpJob[]>([]);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const [cancelling, setCancelling] = useState<Set<string>>(new Set());
  const cancelLock = useRef(new Set<string>());
  const dismissed = useRef(new Set<string>());
  const finished = useRef(new Map<string, number>());
  const onJobsRef = useRef(onJobs);
  onJobsRef.current = onJobs;
  const region = useRef<HTMLDivElement>(null);
  const [onScreen, setOnScreen] = useState(true);
  useEffect(() => {
    if (typeof IntersectionObserver === "undefined" || !region.current) return;
    const observer = new IntersectionObserver(entries => setOnScreen(entries.some(entry => entry.isIntersecting)));
    observer.observe(region.current);
    return () => observer.disconnect();
  }, []);
  useEffect(() => {
    let live = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let inFlight = false;
    async function poll() {
      if (!live || !visible || !onScreen || document.hidden || inFlight) return;
      inFlight = true;
      try {
        const next = await api.opsJobs();
        if (!live) return;
        setError("");
        onJobsRef.current?.(next);
        const now = Date.now();
        for (const job of next) if (job.phase !== "running" && !finished.current.has(job.id)) finished.current.set(job.id, now);
        setJobs(next.filter(job => !dismissed.current.has(job.id) && (job.phase === "running" || now - (finished.current.get(job.id) ?? now) < 600_000)));
      } catch (e) { if (live) setError(opsErrorText(e)); }
      finally {
        inFlight = false;
        if (live) {
          setLoading(false);
          if (visible && onScreen && !document.hidden) timer = setTimeout(() => void poll(), 1000);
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
  }, [api, visible, onScreen, refreshKey]);

  return <div ref={region} hidden={!visible} aria-live="polite">
    <SettingsGroup title={t("op15.jobs")} description={t("op15.jobsDescription")}>
      {loading && <p className="settings-description" role="status">{t("op15.loadingJobs")}</p>}
      {error && <p className="settings-error" role="alert">{error}</p>}
      {!loading && !error && !jobs.some(job => kinds.includes(job.kind)) && <p className="settings-empty settings-description">{t("op15.noJobs")}</p>}
      {jobs.filter(job => kinds.includes(job.kind)).map(job => <SettingsRow key={job.id}
        label={t(`op15.kind.${job.kind}`, { name: job.distro ?? t("op15.backupTarget") })}
        description={t("op15.progress", { phase: t(`op15.phase.${job.phase}`), seconds: job.elapsedS })}
        hint={job.bytesDone !== null ? t("op15.bytes", { bytes: job.bytesDone }) : undefined}>
        {(job.error || job.phase === "failed") && <p className="settings-error">{opsErrorText(job.error ?? "ops_job_failed", sessions)}</p>}
        {job.phase === "running" ? <button type="button" className="btn btn-outline btn-sm"
          disabled={cancelling.has(job.id)} onClick={() => {
            if (cancelLock.current.has(job.id)) return;
            cancelLock.current.add(job.id);
            setCancelling(new Set(cancelLock.current));
            void api.opsJobCancel(job.id).catch(e => {
              setError(opsErrorText(e, sessions));
              cancelLock.current.delete(job.id);
              setCancelling(new Set(cancelLock.current));
            });
          }}>{t(cancelling.has(job.id) ? "op15.cancelling" : "op15.cancel")}</button>
          : <button type="button" className="btn btn-ghost btn-sm" onClick={() => {
            dismissed.current.add(job.id); setJobs(previous => previous.filter(item => item.id !== job.id));
          }}>{t("op15.dismiss")}</button>}
      </SettingsRow>)}
    </SettingsGroup>
  </div>;
}
