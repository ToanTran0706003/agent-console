import { ErrorMessage } from "../../ui/ErrorState";
import { useCallback, useEffect, useRef, useState } from "react";
import type { Host } from "../../bindings/Host";
import type { ProvisionItem } from "../../bindings/ProvisionItem";
import type { ProvisionKey } from "../../bindings/ProvisionKey";
import type { ProvisionReport } from "../../bindings/ProvisionReport";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError, type DescribedError } from "../../ipc/errorText";
import { useSessions } from "../../state/sessions";
import { Modal } from "../../ui/Modal";
import { describeOpsError } from "../ops/JobProgress";
import { HostTerminal } from "./HostTerminal";

const groups: { title: string; keys: ProvisionKey[] }[] = [
  { title: "session", keys: ["git", "tmux", "work_root"] },
  { title: "agent", keys: ["claude", "codex", "claude_signed_in", "codex_signed_in"] },
  { title: "other", keys: ["git_identity", "disk", "apt", "sudo"] },
];
const installable: ProvisionKey[] = ["git", "tmux", "work_root"];
const quote = (value: string) => "'" + value.replace(/'/g, "'\\''") + "'";
function command(item: ProvisionItem, root: string | null): string | null {
  if (item.copyCommand) return item.copyCommand;
  if (item.key === "git" || item.key === "tmux") return `sudo apt-get update && sudo apt-get install --no-upgrade ${item.key}`;
  if (item.key === "work_root" && root) return `mkdir -p -- ${quote(root)}`;
  return null;
}

export function PrepareHost({ host, eligible, quickOpen, onQuickTerminal }: { host: Host; eligible: boolean; quickOpen: boolean; onQuickTerminal: (() => void) | undefined }) {
  const api = useApi();
  const t = useT();
  const sessions = useSessions(s => s.byId);
  const [report, setReport] = useState<ProvisionReport | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [loading, setLoading] = useState(true);
  const [refresh, setRefresh] = useState(0);
  const [confirm, setConfirm] = useState(false);
  const [install, setInstall] = useState<ProvisionKey[] | null>(null);
  const wasOpen = useRef(quickOpen);
  useEffect(() => {
    if (wasOpen.current && !quickOpen && eligible && !install && !confirm) setRefresh(n => n + 1);
    wasOpen.current = quickOpen;
  }, [quickOpen, eligible, install, confirm]);
  const [copied, setCopied] = useState<ProvisionKey | null>(null);
  const copyTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const copyGeneration = useRef(0);
  const region = useRef<HTMLElement>(null);
  const installButton = useRef<HTMLButtonElement>(null);
  const returnFocus = useRef(false);
  useEffect(() => () => { clearTimeout(copyTimer.current); copyGeneration.current++; }, []);
  useEffect(() => {
    let live = true;
    setConfirm(false); setInstall(null); setReport(null); setLoading(eligible); setError(null);
    if (eligible) void api.provisionCheck(host.id).then(value => {
      if (live) { setReport(value); setLoading(false); }
    }, e => { if (live) { setError(e); setLoading(false); } });
    return () => { live = false; };
  }, [api, host.id, eligible, refresh]);
  useEffect(() => {
    if (!loading && returnFocus.current) {
      returnFocus.current = false;
      (installButton.current ?? region.current)?.focus();
    }
  }, [loading, report]);
  const finish = useCallback(() => {
    returnFocus.current = true;
    setInstall(null); setRefresh(value => value + 1);
  }, []);
  const failed = useCallback((e: unknown) => {
    setInstall(null); setError(e);
    queueMicrotask(() => (installButton.current ?? region.current)?.focus());
  }, []);
  const open = useCallback((cols: number, rows: number, data: (chunk: string) => void) =>
    api.provisionTerminal(host.id, install ?? [], cols, rows, data), [api, host.id, install]);
  const sudo = report?.items.find(item => item.key === "sudo")?.detail;
  const fixes = report?.items.filter(item => item.state === "missing" && item.fixable && installable.includes(item.key)) ?? [];
  const packages = fixes.filter(item => item.key === "git" || item.key === "tmux").map(item => t(`op14.item.${item.key}`)).join(t("op14.and"));
  const canInstall = fixes.length > 0 && sudo !== "none" && eligible;
  const summary = report ? t(report.ready ? "op14.ready" : "op14.summary", { n: report.items.filter(item => item.state === "missing").length }) : "";
  function translatedError(e: unknown): DescribedError {
    const error = describeError(e);
    const raw = error.detail;
    if (raw === "provision_host" || raw === "distro_not_running") return { ...error, title: t(host.kind === "wsl" ? "op14.stopped" : "op14.unavailable"), detail: raw };
    if (/remote.refused/.test(raw)) return { ...error, title: t(host.kind === "wsl" ? "op14.stopped" : "op14.unavailable"), detail: "" };
    if (raw === "provision_key") return { ...error, title: t("op14.changed"), detail: raw };
    return describeOpsError(e, Object.values(sessions));
  }
  function detail(item: ProvisionItem) {
    if (item.key === "sudo" && ["password", "nopasswd", "none"].includes(item.detail ?? "")) return t(`op14.sudo.${item.detail}`);
    if (item.key === "work_root" && ["ok", "missing", "denied"].includes(item.detail ?? "")) return t(`op14.root.${item.detail}`);
    if (item.key === "disk" && item.detail) return t("op14.free", { value: item.detail });
    return item.detail;
  }
  return <section ref={region} tabIndex={-1} className="prepare-host" aria-label={t("op14.title")}>
    <h3>{t("op14.title")}</h3>
    <p className="prepare-description">{t("op14.description")}</p>
    <p className="sr-only" aria-live="polite">{install ? t("op14.installing") : loading ? t("op14.loading") : summary && t("op14.announcement", { summary })}</p>
    {!eligible ? <p>{t(host.kind === "wsl" ? "op14.stopped" : "op14.unavailable")}</p> : <>
      {loading && <p role="status">{t("op14.loading")}</p>}
      {error !== null && <div><div role="alert" className="modal-error"><ErrorMessage error={translatedError(error)} /></div><button type="button" className="btn btn-outline btn-sm" onClick={() => setRefresh(n => n + 1)}>{t("op14.retry")}</button></div>}
      {report && <>
        <p className={report.ready ? "prepare-summary ready" : "prepare-summary"}>{summary}</p>
        {groups.map(group => <section key={group.title}>
          <h4>{t(`op14.group.${group.title}`)}</h4>
          {group.title === "agent" && <>
            <p className="prepare-description">{t("op14.scope", { host: host.name })}</p>
            <button type="button" className="btn btn-outline btn-sm" disabled={!!install || confirm} onClick={() => setRefresh(n => n + 1)}>{t("op14.recheck")}</button>
          </>}
          {group.keys.map(key => {
            const item = report.items.find(row => row.key === key);
            if (!item) return null;
            const name = t(`op14.item.${key}`);
            const provider = key === "claude_signed_in" ? "claude" : key === "codex_signed_in" ? "codex" : null;
            const installed = !provider || report.items.some(row => row.key === provider && row.state === "ready");
            const copyCommand = installed && item.state !== "ready" && (!item.fixable || !installable.includes(key) || sudo === "none") ? command(item, host.work_root) : null;
            return <div key={key} role="group" aria-label={name} className="prepare-row">
              <div className="prepare-row-title"><strong>{name}</strong><span className={`badge ${item.state === "ready" ? "badge-success" : item.state === "missing" ? "badge-warning" : ""}`} aria-label={item.state === "unknown" ? t("op14.unknown") : undefined}>{item.state === "unknown" ? "—" : provider && item.state === "missing" ? t("op14.signedOut") : t(`op14.state.${item.state}`)}</span></div>
              {provider && installed && item.state !== "ready" && <p className="prepare-description">{t(item.state === "missing" ? "op14.login" : "op14.unverified", { agent: t(`agent.${provider}`), host: host.name })}</p>}
              {detail(item) && <p className="prepare-description">{detail(item)}</p>}
              {copyCommand && <>
                <pre className="prepare-command"><code>{copyCommand}</code></pre>
                <div className="prepare-actions"><button type="button" className="btn btn-outline btn-sm" aria-label={`${t(copied === key ? "op14.copied" : "op14.copy")} ${name}`} onClick={() => {
                  const generation = ++copyGeneration.current;
                  void navigator.clipboard.writeText(copyCommand).then(() => {
                    if (generation !== copyGeneration.current) return;
                    clearTimeout(copyTimer.current); setCopied(key);
                    copyTimer.current = setTimeout(() => setCopied(null), 2000);
                  }, () => { if (generation === copyGeneration.current) setError("unknown"); });
                }}>{t(copied === key ? "op14.copied" : "op14.copy")}</button>
                  {!install && onQuickTerminal && <button type="button" className="btn btn-ghost btn-sm" aria-label={`${t("op14.quick")} · ${name}`} onClick={onQuickTerminal}>{t("op14.quick")}</button>}</div>
              </>}
            </div>;
          })}
        </section>)}
        {sudo === "none" && fixes.length > 0 && <p className="prepare-summary">{t("op14.sudoRequired")}</p>}
        {canInstall && !install && <div className="prepare-install">
          <p>{t("op14.onlyThese")}</p>
          {fixes.map(item => <pre className="prepare-command" key={item.key}><code>{command(item, host.work_root)}</code></pre>)}
          <button ref={installButton} type="button" className="btn btn-primary btn-sm" onClick={() => setConfirm(true)}>{t("op14.install")}</button>
        </div>}
      </>}
      {install && <section aria-label={t("op14.terminal")}>
        <p role="status">{t("op14.installing")}</p>
        <p>{t("op14.notice")}</p>
        <HostTerminal hostId={host.id} open={open} onEnd={finish} onError={failed} />
      </section>}
    </>}
    {confirm && canInstall && <Modal title={t("op14.confirm", { name: host.name })} role="alertdialog" closeLabel={t("op14.cancel")} onClose={() => setConfirm(false)}>
      <p>{t("op14.onlyThese")}</p>
      {fixes.map(item => <pre className="prepare-command" key={item.key}><code>{command(item, host.work_root)}</code></pre>)}
      {packages && <p>{t("op14.aptUpdate", { names: packages })}</p>}
      {sudo === "password" && <p>{t("op14.notice")}</p>}
      <div className="prepare-actions"><button type="button" className="btn btn-outline" onClick={() => setConfirm(false)}>{t("op14.cancel")}</button><button type="button" className="btn btn-primary" onClick={() => { setConfirm(false); setError(null); setInstall(fixes.map(item => item.key)); }}>{t("op14.confirmInstall", { name: host.name })}</button></div>
    </Modal>}
  </section>;
}
