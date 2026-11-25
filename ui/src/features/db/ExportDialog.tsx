import { useEffect, useId, useRef, useState } from "react";
import type { DbExportDone } from "../../bindings/DbExportDone";
import type { DbExportFormat } from "../../bindings/DbExportFormat";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { isDbError } from "../../ipc/dbError";
import { Modal } from "../../ui/Modal";
import { Tooltip } from "../../ui/Tooltip";
import { DbFailure } from "./requests";
import "./connection-dialog.css";

const extensions: Record<DbExportFormat, string> = { csv: "csv", json: "json", markdown: "md" };

export function ExportDialog({ tabId, connectionId, database, sql, disabled }: {
  tabId: string; connectionId: string; database: string; sql: string; disabled?: boolean;
}) {
  const api = useApi();
  const t = useT();
  const id = useId();
  const [shape, setShape] = useState<{ sql: string; valid: boolean }>();
  const [target, setTarget] = useState<string>();
  const [format, setFormat] = useState<DbExportFormat>("csv");
  const [phase, setPhase] = useState<"picker" | "export" | "cancel">();
  const [done, setDone] = useState<{ counts: DbExportDone; path: string }>();
  const [cancelled, setCancelled] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const [seconds, setSeconds] = useState(0);
  const live = useRef(false);
  const operation = useRef(false);
  const exporting = useRef(false);
  const cancelRequest = useRef<Promise<null> | null>(null);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
      if (exporting.current) void api.dbCancel(tabId).catch(() => {});
    };
  }, [api, tabId]);
  useEffect(() => {
    let current = true;
    if (sql.trim()) void api.dbSplit(sql).then(parts => {
      if (current) setShape({ sql, valid: parts.length === 1 && parts[0]?.kind === "read"
        && /^(SELECT|WITH|VALUES|TABLE)$/.test(parts[0].keyword) });
    }, () => { if (current) setShape({ sql, valid: false }); });
    return () => { current = false; };
  }, [api, sql]);
  const running = phase === "export" || phase === "cancel";
  useEffect(() => {
    if (!running) return;
    const start = Date.now();
    const timer = setInterval(() => setSeconds(Math.floor((Date.now() - start) / 1000)), 1000);
    return () => clearInterval(timer);
  }, [running]);

  async function start() {
    if (operation.current || target === undefined) return;
    operation.current = true;
    setPhase("picker"); setError(null);
    try {
      const path = await api.pickSavePath(`${t("db.export.filename")}.${extensions[format]}`, [{ name: t(`db.export.${format}`), extensions: [extensions[format]] }]);
      if (!path || !live.current) return;
      setDone(undefined); setCancelled(false); setSeconds(0);
      exporting.current = true; setPhase("export");
      const counts = await api.dbExport(tabId, connectionId, database, target, format, path);
      if (live.current) setDone({ counts, path });
    } catch (problem) {
      if (live.current) {
        if (isDbError(problem) && problem.kind === "cancelled") setCancelled(true);
        else setError(problem);
      }
    } finally {
      await cancelRequest.current?.catch(() => {});
      exporting.current = false; operation.current = false;
      if (live.current) setPhase(undefined);
    }
  }

  async function cancel() {
    if (!exporting.current || cancelRequest.current) return;
    setPhase("cancel"); setError(null);
    const request = api.dbCancel(tabId);
    cancelRequest.current = request;
    try { await request; }
    catch (problem) { if (live.current) { setError(problem); setPhase("export"); } }
    finally { cancelRequest.current = null; }
  }

  async function openFolder() {
    if (!done) return;
    setError(null);
    const separator = Math.max(done.path.lastIndexOf("/"), done.path.lastIndexOf("\\"));
    const folder = done.path.slice(0, separator === 2 && done.path[1] === ":" ? 3 : separator);
    try { await api.openFolder(folder); }
    catch (problem) { if (live.current) setError(problem); }
  }

  const reason = !sql.trim() ? t("db.export.noSql") : shape?.sql !== sql ? t("db.export.checking")
    : !shape.valid ? t("db.export.readOnly") : disabled ? t("db.export.busy") : "";
  const elapsed = `${String(Math.floor(seconds / 60)).padStart(2, "0")}:${String(seconds % 60).padStart(2, "0")}`;
  return <>
    <Tooltip content={reason}><button type="button" className="btn btn-outline btn-sm" disabled={!!reason}
      onClick={() => { setTarget(sql); setError(null); setDone(undefined); setCancelled(false); }}>{t("db.export.open")}</button></Tooltip>
    {target !== undefined && <Modal title={t("db.export.title")} size="form" closeLabel={t("db.export.close")}
      description={t("db.export.note")} onClose={() => setTarget(undefined)} closeDisabled={!!phase}
      footer={running ? <button className="btn btn-outline" type="button" disabled={phase === "cancel"} onClick={() => void cancel()}>{t("db.export.cancel")}</button>
        : <><button className="btn btn-outline" type="button" disabled={!!phase} onClick={() => setTarget(undefined)}>{t("db.export.close")}</button>
          {done ? <button className="btn" type="button" onClick={() => void openFolder()}>{t("db.export.openFolder")}</button> : <button className="btn" type="button" disabled={!!phase} onClick={() => void start()}>{t("db.export.save")}</button>}</>}>
      <div className="db-conn-form">
        <label className="db-conn-field" htmlFor={id}><span>{t("db.export.format")}</span>
          <span className="select-wrap"><select id={id} aria-label={t("db.export.format")} className="select" value={format} disabled={!!phase || !!done}
            onChange={event => setFormat(event.target.value as DbExportFormat)}>
            {(["csv", "json", "markdown"] as const).map(value => <option key={value} value={value}>{t(`db.export.${value}`)}</option>)}
          </select></span>
        </label>
        {running && <p role="status" className="db-query-running"><span className="db-query-spinner" aria-hidden="true" />{t("db.export.running", { elapsed })}</p>}
        {cancelled && <p role="status">{t("db.export.cancelled")}</p>}
        {done && <p role="status">{t("db.export.done", { rows: done.counts.rows, mb: Math.round(done.counts.bytes / 100_000) / 10 })}</p>}
        {error !== null && <DbFailure error={error} retry={() => { void (running ? cancel() : done ? openFolder() : start()); }} />}
      </div>
    </Modal>}
  </>;
}
