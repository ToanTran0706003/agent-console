import { useEffect, useRef, useState } from "react";
import type { BigItem } from "../../bindings/BigItem";
import type { CleanupReport } from "../../bindings/CleanupReport";
import type { DiskReport } from "../../bindings/DiskReport";
import type { Host } from "../../bindings/Host";
import type { OpJob } from "../../bindings/OpJob";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import type { DescribedError } from "../../ipc/errorText";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { copy } from "../../ui/copy";
import { ErrorMessage } from "../../ui/ErrorState";
import { Icon } from "../../ui/Icon";
import { Modal } from "../../ui/Modal";
import { Tooltip } from "../../ui/Tooltip";
import { formatSize } from "../files/tree";
import { BackupStep, type BackupStepHandle } from "../ops/BackupStep";
import { describeOpsError } from "../ops/JobProgress";
import { HostTerminal } from "./HostTerminal";

/** POSIX shell quoting: the path stays one word whatever it holds. */
export const shellQuote = (path: string) => `'${path.replaceAll("'", "'\\''")}'`;

/** S-OPS-12/13: the Đĩa tab of a WSL or SSH host. Nothing is scanned or deleted without a press. */
export function DiskTab({ host, eligible }: { host: Host; eligible: boolean }) {
  const api = useApi();
  const t = useT();
  const language = useUi(s => s.language);
  const sessions = useSessions(s => s.byId);
  const [report, setReport] = useState<DiskReport | null>(null);
  const [job, setJob] = useState<OpJob | null>(null);
  const [error, setError] = useState<string | DescribedError>("");
  const [picked, setPicked] = useState<ReadonlySet<string>>(new Set());
  const [confirming, setConfirming] = useState(false);
  const [result, setResult] = useState<CleanupReport | null>(null);
  const [terminal, setTerminal] = useState<{ path: string; n: number } | null>(null);
  const live = useRef(true);
  const size = (kb: number) => formatSize(kb * 1024, language);
  const sessionText = (id: string | null) => id ? t("op18.session", { title: sessions[id]?.title || id }) : "";
  const running = job?.phase === "running";

  useEffect(() => {
    live.current = true;
    // The last report and a scan still running (the tab may have been closed meanwhile); reading them asks nothing of the host.
    void api.diskReport(host.id).then(last => { if (live.current && last) setReport(last); }, () => {});
    void api.opsJobs().then(jobs => {
      const scan = jobs.find(j => j.kind === "disk_scan" && j.hostId === host.id && j.phase === "running");
      if (live.current && scan) setJob(scan);
    }, () => {});
    return () => { live.current = false; };
  }, [api, host.id]);

  async function finish(done: OpJob) {
    setJob(done);
    if (done.phase === "failed") setError(describeOpsError(done.error ?? "op_disk_scan_failed"));
    try {
      const next = await api.diskReport(host.id);
      if (live.current) setReport(next);
    } catch (e) { if (live.current) setError(describeOpsError(e)); }
  }

  useEffect(() => {
    if (!job || job.phase !== "running") return;
    let active = true;
    const timer = setInterval(() => {
      void api.opsJobs().then(jobs => {
        if (!active) return;
        const found = jobs.find(j => j.id === job.id);
        if (!found) { setJob(null); setError(describeOpsError("ops_job_failed")); }
        else if (found.phase !== "running") void finish(found);
        else setJob(found);
      }, e => { if (active) setError(describeOpsError(e)); });
    }, 1000);
    return () => { active = false; clearInterval(timer); };
    // One poller per running job: it restarts only when the job or its phase changes.
  }, [api, job?.id, job?.phase]);

  async function scan() {
    if (running || !eligible) return;
    setError(""); setResult(null); setPicked(new Set()); setJob(null);
    try {
      const started = await api.diskScan(host.id);
      if (!live.current) return;
      if (started.phase === "running") setJob(started);
      else await finish(started);
    } catch (e) { if (live.current) setError(describeOpsError(e)); }
  }

  const shownError = error || (report && !report.ok ? describeOpsError("op_disk_scan_failed") : "");
  const toggle = (path: string) => setPicked(current => {
    const next = new Set(current);
    if (next.has(path)) next.delete(path); else next.add(path);
    return next;
  });
  const chosen = report?.cleanable.filter(item => picked.has(item.path) && item.category !== null) ?? [];
  const chosenKb = chosen.reduce((sum, item) => sum + item.kb, 0);
  const scannedAt = report && !Number.isNaN(Date.parse(report.scannedAt))
    ? new Date(report.scannedAt).toLocaleTimeString(language === "vi" ? "vi-VN" : "en-US", { hour: "2-digit", minute: "2-digit" }) : null;
  const elapsed = job ? t(job.elapsedS < 60 ? "op15.elapsed.sec" : "op15.elapsed.min", { m: Math.floor(job.elapsedS / 60), s: job.elapsedS % 60 }) : "";

  return <div className="disk-tab">
    <p className="disk-note">{t("op18.intro")}</p>
    {host.kind === "wsl" && <p className="disk-note">{t("op18.wslNote")}</p>}
    <div className="disk-bar">
      {running ? <>
        <span role="status">{t("op18.scanning", { time: elapsed })}</span>
        <button type="button" className="btn btn-outline btn-sm" aria-label={t("op18.cancelScan")} onClick={() => {
          void api.opsJobCancel(job.id).catch(e => setError(describeOpsError(e)));
        }}>{t("op18.cancel")}</button>
      </> : <button type="button" className="btn btn-primary btn-sm" disabled={!eligible} onClick={() => void scan()}>{t(report || result ? "op18.rescan" : "op18.scan")}</button>}
      {!eligible && <span className="disk-note">{t("op18.notEligible")}</span>}
      {!running && job?.phase === "cancelled" && <span className="disk-note" role="status">{t("op18.cancelled")}</span>}
      {!running && scannedAt && <span className="disk-note">{t("op18.scannedAt", { time: scannedAt })}</span>}
    </div>
    {shownError && <div className="modal-error" role="alert"><ErrorMessage error={shownError} /></div>}
    {terminal && <section className="disk-terminal" aria-label={t("op18.quick")}>
      <div className="disk-terminal-head">
        <span className="disk-path">{terminal.path}</span>
        <button type="button" className="btn btn-ghost btn-xs" onClick={() => setTerminal(null)}>{t("op18.closeTerminal")}</button>
      </div>
      <HostTerminal key={terminal.n} hostId={host.id} open={(cols, rows, onData) => api.hostQuickTerminal(host.id, cols, rows, onData).then(async key => {
        // A failed cd leaves the terminal in the home folder; the terminal itself stays usable (and closable).
        await api.ptyWrite(key, `cd ${shellQuote(terminal.path)}\r`).catch(() => {});
        return key;
      })} />
    </section>}
    {result && <CleanupResult result={result} size={size} />}
    {report?.ok && <>
      {!report.complete && <p className="disk-note" role="status">{t("op18.partial")}</p>}
      <fieldset className="disk-group">
        <legend>{t("op18.cleanable")}</legend>
        {report.cleanable.length === 0 ? <p className="disk-note">{t("op18.noCleanable")}</p> : <ul className="disk-list">
          {report.cleanable.map(item => <li key={item.path} className="disk-item">
            <div className="disk-main">
              <label className="disk-check">
                <input type="checkbox" className="checkbox" checked={picked.has(item.path)} onChange={() => toggle(item.path)} />
                <span className="disk-path">{item.path}</span>
              </label>
              <span className="disk-meta disk-indent">{[item.category && t(`op18.kind.${item.category}`), sessionText(item.sessionId)].filter(Boolean).join(" · ")}</span>
            </div>
            <span className="disk-size">{size(item.kb)}</span>
          </li>)}
        </ul>}
        <div className="disk-foot">
          <span>{t("op18.cleanableTotal", { size: size(report.cleanableKb) })}{chosen.length > 0 && ` · ${t("op18.picked", { n: chosen.length, size: size(chosenKb) })}`}</span>
          <button type="button" className="btn btn-outline btn-sm" disabled={!chosen.length || !eligible} onClick={() => setConfirming(true)}>{t("op18.cleanOpen")}</button>
        </div>
      </fieldset>
      <section className="disk-group">
        <h4>{t("op18.top")}</h4>
        {report.top.length === 0 ? <p className="disk-note">{t("op18.noTop")}</p> : <ul className="disk-list" aria-label={t("op18.top")}>
          {report.top.map(item => <li key={item.path} className="disk-item">
            <div className="disk-main">
              <span className="disk-path">{item.path}</span>
              {item.sessionId && <span className="disk-meta">{sessionText(item.sessionId)}</span>}
            </div>
            <div className="disk-end">
              <span className="disk-size">{size(item.kb)}</span>
              <Tooltip content={t("op18.copyPath")}><button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("op18.copyPathOf", { path: item.path })}
                onClick={() => copy(item.path, t("op18.copied"))}><Icon name="copy" size={12} /></button></Tooltip>
              <Tooltip content={t("op18.quick")}><button type="button" className="btn btn-ghost btn-icon-xs" aria-label={`${t("op18.quick")} · ${item.path}`} disabled={!eligible}
                onClick={() => setTerminal(current => ({ path: item.path, n: (current?.n ?? 0) + 1 }))}><Icon name="terminal" size={12} /></button></Tooltip>
            </div>
          </li>)}
        </ul>}
      </section>
    </>}
    {confirming && <CleanupConfirm host={host} items={chosen} totalKb={chosenKb} size={size} onClose={() => setConfirming(false)} onDone={done => {
      // Whatever the host did, the scan is used up (core): the next cleanup needs a new scan.
      setConfirming(false); setResult(done); setReport(null); setPicked(new Set());
    }} />}
  </div>;
}

function CleanupConfirm({ host, items, totalKb, size, onClose, onDone }: {
  host: Host; items: BigItem[]; totalKb: number; size(kb: number): string; onClose(): void; onDone(result: CleanupReport): void;
}) {
  const api = useApi();
  const t = useT();
  const backup = useRef<BackupStepHandle>(null);
  const [backs, setBacks] = useState<boolean>();
  const [armed, setArmed] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | DescribedError>("");
  const live = useRef(true);
  // Set again on mount: StrictMode mounts twice, and a stale false would drop the result.
  useEffect(() => { live.current = true; return () => { live.current = false; }; }, []);
  useEffect(() => {
    if (!armed) return;
    const timer = setTimeout(() => setArmed(false), 5000);
    return () => clearTimeout(timer);
  }, [armed]);
  const total = size(totalKb);
  const label = busy ? t("op18.deleting") : t(backs ? armed ? "op18.confirmBackupArmed" : "op18.confirmBackup" : armed ? "op18.confirmArmed" : "op18.confirm", { size: total });
  const close = () => { if (backup.current?.requestClose() !== false) onClose(); };
  async function press() {
    if (busy || backs === undefined) return;
    if (!armed) { setArmed(true); return; }
    setArmed(false); setBusy(true); setError("");
    try {
      await backup.current?.execute(async id => {
        // Sends the total this dialog showed; the core refuses when the scan no longer has it.
        const done = await api.diskCleanup(host.id, items.map(item => ({ path: item.path, category: item.category! })), totalKb, id);
        if (live.current) onDone(done);
      });
    } catch (e) { if (live.current) setError(describeOpsError(e)); }
    finally { if (live.current) setBusy(false); }
  }
  return <Modal title={t("op18.confirmTitle", { n: items.length })} role="alertdialog" size="form" description={t("op18.confirmIntro", { host: host.name })}
    onClose={close} footer={<>
      <button type="button" className="btn btn-outline" onClick={close}>{t("common.cancel")}</button>
      <button type="button" className="btn btn-destructive" disabled={busy || backs === undefined} aria-busy={busy} onClick={() => void press()}>{label}</button>
    </>}>
    <div className="disk-tab">
      <ul className="disk-list disk-confirm-list">
        {items.map(item => <li key={item.path} className="disk-item">
          <span className="disk-path">{item.path}</span>
          <span className="disk-size">{size(item.kb)}</span>
        </li>)}
      </ul>
      <p className="disk-total">{t("op18.confirmTotal", { size: total })}</p>
      <p className="sr-only" role="status">{armed ? label : ""}</p>
      <BackupStep ref={backup} hostId={host.id} action="cleanup" onPlan={setBacks} />
      {error && <div className="modal-error" role="alert"><ErrorMessage error={error} /></div>}
    </div>
  </Modal>;
}

function CleanupResult({ result, size }: { result: CleanupReport; size(kb: number): string }) {
  const t = useT();
  return <section className="disk-group" aria-label={t("op18.reportTitle")}>
    <h4>{t("op18.reportTitle")}</h4>
    <p role="status">{t("op18.freed", { n: result.deleted.length, size: size(result.freedKb) })}</p>
    {!result.complete && <p className="disk-note">{t("op18.reportPartial")}</p>}
    {result.deleted.length > 0 && <ul className="disk-list">
      {result.deleted.map(item => <li key={item.path} className="disk-item">
        <span className="disk-path">{item.path}</span>
        <span className="disk-size">{size(item.kb)}</span>
      </li>)}
    </ul>}
    {result.skipped.length > 0 && <>
      <p>{t("op18.skippedTitle", { n: result.skipped.length })}</p>
      <ul className="disk-list">
        {result.skipped.map(({ item, reason }) => <li key={item.path} className="disk-item">
          <div className="disk-main">
            <span className="disk-path">{item.path}</span>
            <span className="disk-meta">{t(`op18.skip.${reason}`)}</span>
          </div>
          <span className="disk-size">{size(item.kb)}</span>
        </li>)}
      </ul>
    </>}
    <p className="disk-note">{t("op18.rescanHint")}</p>
  </section>;
}
