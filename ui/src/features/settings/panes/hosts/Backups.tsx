import type { DescribedError } from "../../../../ipc/errorText";
import { ErrorMessage } from "../../../../ui/ErrorState";
import { useCallback, useEffect, useRef, useState } from "react";
import type { Backup } from "../../../../bindings/Backup";
import type { OpJob } from "../../../../bindings/OpJob";
import type { OpKind } from "../../../../bindings/OpKind";
import { t, useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { useHosts } from "../../../../state/hosts";
import { useUi } from "../../../../state/ui";
import { formatSize } from "../../../files/tree";
import { JobProgress, describeOpsError } from "../../../ops/JobProgress";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { SettingsRow } from "../../primitives/SettingsRow";

const kinds: OpKind[] = ["backup"];
const quote = (s: string) => `'${s.replaceAll("'", "'\\''")}'`;
function backupFolder(backup: Backup): string {
  if (backup.kind === "work") return backup.path;
  const separator = Math.max(backup.path.lastIndexOf("\\"), backup.path.lastIndexOf("/"));
  return backup.path.slice(0, separator === 2 && backup.path[1] === ":" ? 3 : separator === 0 ? 1 : separator);
}
// Mirrors backup.rs slug/available, including skipped statuses and basename collisions.
export function restoreCommands(backup: Backup, index: number): string {
  const used = new Set<string>();
  let folder = "";
  for (const [i, worktree] of backup.worktrees.entries()) {
    if (worktree.statusSkipped !== null) { if (i === index) return ""; continue; }
    const slug = "worktree-" + Array.from(worktree.path.split("/").at(-1) ?? "worktree").map(c => /^[a-zA-Z0-9._-]$/.test(c) ? c : "_").slice(0, 100).join("");
    let name = slug;
    let n = 2;
    while (used.has(name.toLowerCase())) name = `${slug}-${n++}`;
    used.add(name.toLowerCase());
    if (i === index) {
      const path = backup.hostId?.startsWith("wsl:")
        ? backup.path.replaceAll("\\", "/").replace(/^([a-zA-Z]):\//, (_, drive: string) => `/mnt/${drive.toLowerCase()}/`)
        : backup.path;
      folder = `${path.replace(/[\\/]$/, "")}/${name}`; break;
    }
  }
  const worktree = backup.worktrees[index];
  if (!folder || !worktree) return "";
  return [worktree.bundleCommits > 0 && `git fetch ${quote(`${folder}/repo.bundle`)} HEAD\n# ${t("op16.branchHint")}`,
    worktree.patchBytes > 0 && `git apply ${quote(`${folder}/changes.patch`)}`,
    worktree.untrackedFiles > 0 && `tar -xf ${quote(`${folder}/untracked.tar`)}`].filter(Boolean).join("\n");
}

export function Backups() {
  const api = useApi();
  const t = useT();
  const language = useUi(s => s.language);
  const hosts = useHosts(s => s.hosts);
  const [backups, setBackups] = useState<Backup[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | DescribedError>("");
  const [armed, setArmed] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [copied, setCopied] = useState("");
  const [copiedWorktrees, setCopiedWorktrees] = useState<Record<string, boolean>>({});
  const copyTimers = useRef(new Map<string, ReturnType<typeof setTimeout>>());
  const announceTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const root = useRef<HTMLDivElement>(null);
  const rows = useRef(new Map<string, HTMLElement>());
  const [focusAfter, setFocusAfter] = useState<string | null>();
  const [refreshKey, setRefreshKey] = useState(0);
  const [jobs, setJobs] = useState<OpJob[]>([]);
  const lock = useRef(false);
  const live = useRef(true);
  const phases = useRef(new Map<string, string>());
  const read = useCallback(async () => {
    const rows = await api.backupList();
    if (live.current) setBackups(rows.sort((a, b) => Date.parse(b.createdAt) - Date.parse(a.createdAt)));
  }, [api]);
  useEffect(() => {
    live.current = true;
    void read().catch(e => setError(describeOpsError(e))).finally(() => setLoading(false));
    return () => {
      live.current = false;
      copyTimers.current.forEach(clearTimeout);
      clearTimeout(announceTimer.current);
    };
  }, [read]);
  useEffect(() => {
    if (focusAfter === undefined || busy) return;
    (focusAfter ? rows.current.get(focusAfter) : undefined)?.focus();
    if (!focusAfter || !rows.current.has(focusAfter)) root.current?.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
    setFocusAfter(undefined);
  }, [focusAfter, busy]);
  useEffect(() => {
    if (!armed) return;
    const timer = setTimeout(() => setArmed(undefined), 5000);
    return () => clearTimeout(timer);
  }, [armed]);
  async function run(work: () => Promise<unknown>) {
    if (lock.current) return;
    lock.current = true; setBusy(true); setError("");
    try { await work(); await read(); }
    catch (e) { if (live.current) setError(describeOpsError(e)); }
    finally { lock.current = false; if (live.current) { setBusy(false); setLoading(false); } }
  }
  const onJobs = useCallback((next: OpJob[]) => {
    const ended = next.some(j => j.kind === "backup" && j.phase !== "running" && phases.current.get(j.id) !== j.phase);
    next.forEach(j => phases.current.set(j.id, j.phase));
    setJobs(next);
    if (ended) void read().catch(e => setError(describeOpsError(e)));
  }, [read]);
  function relative(value: string) {
    const minutes = Math.round((Date.parse(value) - Date.now()) / 60000);
    return new Intl.RelativeTimeFormat(language === "vi" ? "vi" : "en", { numeric: "auto" }).format(Math.abs(minutes) < 60 ? minutes : Math.abs(minutes) < 1440 ? Math.round(minutes / 60) : Math.round(minutes / 1440), Math.abs(minutes) < 60 ? "minute" : Math.abs(minutes) < 1440 ? "hour" : "day");
  }
  async function copy(backup: Backup, index: number) {
    const key = `${backup.id}-${index}`;
    setCopied("");
    clearTimeout(announceTimer.current);
    try {
      await navigator.clipboard.writeText(restoreCommands(backup, index));
      if (!live.current) return;
      setCopiedWorktrees(current => ({ ...current, [key]: true }));
      clearTimeout(copyTimers.current.get(key));
      copyTimers.current.set(key, setTimeout(() => {
        setCopiedWorktrees(current => ({ ...current, [key]: false }));
        copyTimers.current.delete(key);
      }, 2000));
      announceTimer.current = setTimeout(() => setCopied(t("op16.copied")), 50);
    } catch { if (live.current) setError(t("op16.copyFailed")); }
  }
  return <div ref={root} data-row="hosts.backups" data-settings-section="hosts.backups" data-settings-search-title={t("op16.title")}>
    <SettingsGroup title={t("op16.title")} description={t("op16.description")}>
      {hosts.filter(h => h.kind === "wsl" || h.kind === "ssh").map(host => {
        const reason = !host.enabled ? t("op16.hostDisabled") : busy || jobs.some(j => j.hostId === host.id && j.phase === "running") ? t("op16.running") : "";
        return <SettingsRow key={host.id} label={host.name} description={t("op16.manualHint")} hint={reason || undefined}>
          <button type="button" className="btn btn-outline btn-sm" aria-label={`${t("op16.backupNow")} ${host.name}`} disabled={!!reason} title={reason || undefined}
            onClick={() => void run(async () => { await api.backupCreate(host.id, "manual"); setRefreshKey(n => n + 1); })}>{t("op16.backupNow")}</button>
        </SettingsRow>;
      })}
      {loading && <p role="status">{t("op16.loading")}</p>}
      {error && <div role="alert" className="settings-error"><ErrorMessage error={error} /> <button type="button" className="btn btn-outline btn-sm" disabled={busy} title={busy ? t("op16.running") : undefined} onClick={() => void run(async () => {})}>{t("op15.retry")}</button></div>}
      {!loading && !error && !backups.length && <p className="settings-empty settings-description">{t("op16.empty")}</p>}
      {backups.map((backup, index) => {
        const missing = !backup.complete || backup.worktrees.some(w => w.statusSkipped !== null);
        const size = formatSize(backup.bytes, language);
        const title = `${backup.hostName} · ${t(`op16.kind.${backup.kind}`)}`;
        return <section key={backup.id} className="settings-field" aria-label={title} tabIndex={-1} ref={node => { if (node) rows.current.set(backup.id, node); else rows.current.delete(backup.id); }}>
          <div style={{ minWidth: 0, width: "100%" }}>
            <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}><strong>{title}</strong>
              <span className={`badge ${missing ? "badge-warning" : "badge-success"}`}>{t(missing ? "op16.missing" : "op16.complete")}</span></div>
            <p className="settings-description">{t(`op16.reason.${backup.reason}`)} · {backup.bytes > 0 && `${size} · `}<time dateTime={backup.createdAt} title={new Date(backup.createdAt).toLocaleString(language === "vi" ? "vi-VN" : "en-US")}>{relative(backup.createdAt)}</time></p>
            {missing && <p className="settings-description">{t("op16.missingLine", { n: backup.worktrees.filter(w => w.statusSkipped !== null).length })}</p>}
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
              <button type="button" className="btn btn-outline btn-sm" disabled={busy} title={busy ? t("op16.running") : undefined} aria-label={`${t("op15.openFolder")} ${title}`} onClick={() => void run(() => api.openFolder(backupFolder(backup)))}>{t("op15.openFolder")}</button>
              <button type="button" className="btn btn-outline btn-sm" disabled={busy} title={busy ? t("op16.running") : undefined} aria-label={`${t(armed === backup.id ? "op16.deleteSize" : "op16.delete", { size })} ${title}`}
                onClick={() => { if (armed !== backup.id) setArmed(backup.id); else void run(async () => { await api.backupDelete(backup.id); setArmed(undefined); setFocusAfter(backups[index + 1]?.id ?? null); }); }}>{t(armed === backup.id ? "op16.deleteSize" : "op16.delete", { size })}</button>
              {armed === backup.id && <button type="button" className="btn btn-ghost btn-sm" aria-label={`${t("common.cancel")} ${title}`} onClick={() => setArmed(undefined)}>{t("common.cancel")}</button>}
            </div>
            <p role="status" className="sr-only">{armed === backup.id ? t("op16.deleteArmed", { size }) : ""}</p>
            {backup.kind === "work" && <details><summary>{t("op16.contents", { n: backup.worktrees.length })}</summary>
              <p className="settings-description">{t("op16.restoreNote")}</p>
              {backup.hostId?.startsWith("ssh:") && <p className="settings-description">{t("op16.sshRestoreNote")}</p>}
              {backup.worktrees.map((worktree, i) => <div key={`${i}-${worktree.path}`} role="group" aria-label={worktree.path} style={{ marginBlock: 12, overflowWrap: "anywhere" }}>
                <strong>{worktree.path}</strong>
                {worktree.statusSkipped !== null ? <p className="settings-error">{t("op16.statusSkipped")}</p> : <>
                  <p className="settings-description">{t("op16.parts", { size: formatSize(worktree.patchBytes, language), files: worktree.untrackedFiles, commits: worktree.bundleCommits })}</p>
                  {restoreCommands(backup, i) ? <button type="button" className="btn btn-outline btn-sm" aria-label={`${t(copiedWorktrees[`${backup.id}-${i}`] ? "op16.copiedShort" : "op16.copy")} ${worktree.path}`} onClick={() => void copy(backup, i)}>{t(copiedWorktrees[`${backup.id}-${i}`] ? "op16.copiedShort" : "op16.copy")}</button> : <p className="settings-description">{t("op16.noParts")}</p>}
                </>}
                {worktree.skippedFiles.length > 0 && <><p className="settings-description">{t("op16.bigFiles")}</p><ul>{worktree.skippedFiles.map(path => <li key={path}>{path}</li>)}</ul></>}
              </div>)}
            </details>}
          </div>
        </section>;
      })}
      <p role="status" className="sr-only">{copied}</p>
    </SettingsGroup>
    <JobProgress kinds={kinds} refreshKey={refreshKey} onJobs={onJobs} />
  </div>;
}
