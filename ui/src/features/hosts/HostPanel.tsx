import { ErrorMessage } from "../../ui/ErrorState";
import { useEffect, useId, useRef, useState } from "react";
import type { Host } from "../../bindings/Host";
import type { HostInfo } from "../../bindings/HostInfo";
import type { Sample } from "../../bindings/Sample";
import type { ListeningPort } from "../../bindings/ListeningPort";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError, type DescribedError } from "../../ipc/errorText";
import { useHosts } from "../../state/hosts";
import { useHostDevServers } from "../../state/devservers";
import { useUi } from "../../state/ui";
import { formatGb, formatRam, useMonitor, useMonitorPolling, useMonitorWatch } from "../../state/monitor";
import { useSessions } from "../../state/sessions";
import { Modal } from "../../ui/Modal";
import { Sparkline } from "../../ui/Sparkline";
import { Tabs } from "../../ui/Tabs";
import { Tooltip } from "../../ui/Tooltip";
import { DiskTab } from "./DiskTab";
import { HostHealth } from "./HostHealth";
import { LostSessions } from "./LostSessions";
import { HostTerminal as QuickTerminal } from "./HostTerminal";
import { PrepareHost } from "./PrepareHost";
import { RebootDialog } from "./RebootDialog";
import { WatchdogSection } from "./Watchdog";
import { SshKeys } from "./SshKeys";
import { WslDistros } from "./WslDistros";
import { Backups } from "./Backups";
import "./host-panel.css";
import "@xterm/xterm/css/xterm.css";

export const monitorHostId = (host: Host): string => host.id;

const validPort = (port: number) => Number.isInteger(port) && port > 0 && port <= 65535;
const posixPath = (path: string | null | undefined): path is string => !!path && /^\/(?!\/)/.test(path) && !/[\\\x00-\x1f\x7f]/.test(path) && !path.split("/").includes("..");

function HostActions({ host, eligible }: { host: Host; eligible: boolean }) {
  const api = useApi();
  const t = useT();
  const sessions = useSessions(s => s.byId);
  const selectedId = useUi(s => s.currentSessionId);
  const [ports, setPorts] = useState<ListeningPort[] | null>(null);
  // S-OPS-11: who listens on each port. No pid means the host did not say (SSH and WSL until M14-T11): nothing is claimed.
  const servers = useHostDevServers(eligible ? host.id : null);
  const owner = (port: number) => {
    const server = servers.find(d => d.port === port);
    const text = server?.sessionId ? t("op17.ownedBy", { title: sessions[server.sessionId]?.title ?? server.sessionId })
      : server && server.pid !== null ? t("op17.outsideApp") : null;
    return text && <span className="hp-port-owner">{text}</span>;
  };
  const [failed, setFailed] = useState(false);
  const [retry, setRetry] = useState(0);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<DescribedError | string>("");
  const busyRef = useRef(false);
  const [quick, setQuick] = useState(false);
  const [prepare, setPrepare] = useState(false);
  const [reboot, setReboot] = useState(false);
  const live = useRef(false);
  const allowed = useRef(eligible);
  allowed.current = eligible;
  const actionKey = JSON.stringify([host, eligible]);
  const actionContext = useRef({ key: actionKey });
  if (actionContext.current.key !== actionKey) actionContext.current = { key: actionKey };
  const stillAllowed = () => live.current && allowed.current && useHosts.getState().hosts.some(h => h.id === host.id && h.enabled)
    && (host.kind === "docker" || useMonitor.getState().snapshots[host.id]?.state === "running");
  useEffect(() => { live.current = true; return () => { live.current = false; }; }, []);
  useEffect(() => {
    let active = true;
    setPorts(null); setFailed(false);
    if (!eligible) { setQuick(false); return; }
    void api.hostPorts(host.id).then(rows => { if (active) setPorts(rows.filter(row => validPort(row.port))); }, () => { if (active) setFailed(true); });
    return () => { active = false; };
  }, [api, host.id, eligible, retry]);
  const selected = selectedId ? sessions[selectedId] : undefined;
  const root = posixPath(host.work_root) ? host.work_root.replace(/\/+$/, "") || "/" : null;
  const path = selected?.host_id === host.id && posixPath(selected.worktree?.path) && root && (selected.worktree.path === root || selected.worktree.path.startsWith(root === "/" ? root : `${root}/`)) ? selected.worktree.path : root;
  async function act(action: string, run: () => Promise<void>) {
    if (!allowed.current || busyRef.current) return;
    busyRef.current = true; setBusy(action); setError("");
    try { await run(); } catch (e) { if (stillAllowed()) setError(describeError(e)); }
    finally { busyRef.current = false; if (live.current) setBusy(null); }
  }
  return <section style={{ display: "grid", gap: 8 }}>
    <div style={{ display: "flex", flexWrap: "wrap", gap: 8 }}>
      <button type="button" className="btn btn-ghost btn-sm" disabled={!eligible || !!busy || !path} aria-busy={busy === "vscode"} onClick={() => void act("vscode", () => api.hostOpenVscode(host.id, path!))}>{t(busy === "vscode" ? "vm22.opening" : "vm22.vscode")}</button>
      {host.enabled && (host.kind === "wsl" || host.kind === "ssh") && <button type="button" className="btn btn-outline btn-sm" aria-expanded={prepare} onClick={() => setPrepare(open => !open)}>{t("op14.title")}</button>}
      {host.enabled && host.kind === "ssh" && <button type="button" className="btn btn-outline btn-sm" aria-haspopup="dialog" onClick={() => setReboot(true)}>{t("ub22.menu")}</button>}
      <button type="button" className="btn btn-ghost btn-sm" disabled={!eligible || !!busy || !root} aria-expanded={quick} onClick={() => setQuick(open => !open)}>{t(quick ? "vm22.closeQuick" : "vm22.quick")}</button>
    </div>
    {reboot && <RebootDialog host={host} onClose={() => setReboot(false)} />}
    {quick && eligible && root && <QuickTerminal hostId={host.id} />}
    {prepare && host.enabled && <PrepareHost host={host} eligible={eligible} quickOpen={quick} onQuickTerminal={!root || busy ? undefined : () => { if (!stillAllowed() || busyRef.current) return; setQuick(true); requestAnimationFrame(() => document.querySelector<HTMLElement>("[data-modal-terminal] textarea")?.focus()); }} />}
    {error && <div className="modal-error" role="alert"><ErrorMessage error={error} /></div>}
    <h3>{t("vm22.ports")}</h3>
    <div style={{ display: "flex", flexWrap: "wrap", gap: 8 }}>
    {eligible && (failed ? <button type="button" className="btn btn-ghost btn-sm" onClick={() => setRetry(n => n + 1)}>{t("vm22.retry")}</button> : ports === null ? <p>{t("vm22.loading")}</p> : ports.length === 0 ? <p>{t("vm22.emptyPorts")}</p> : ports.map(row => <div key={row.port}>
      <button type="button" className="btn btn-ghost btn-sm" disabled={!!busy} aria-busy={busy === String(row.port)} onClick={() => void act(String(row.port), async () => {
        const context = actionContext.current;
        const port = host.kind === "wsl" ? row.port : await api.portForward(host.id, row.port);
        if (!stillAllowed() || actionContext.current !== context) return;
        if (!validPort(port)) throw new Error(t("vm22.invalidForward"));
        await api.openUrl(`http://localhost:${port}`);
      })}>{t(busy === String(row.port) ? "vm22.opening" : "vm22.openPort", { port: String(row.port) })}</button>
      {owner(row.port)}
    </div>))}
    </div>
  </section>;
}

const REOPEN_TIMEOUT_MS = 30_000;
export type HostTab = "overview" | "disk" | "ssh" | "wsl" | "backups";

export function HostPanel({ hostId, name, onClose, initialTab = "overview" }: { hostId: string; name: string; onClose: () => void; initialTab?: HostTab }) {
  const t = useT();
  const api = useApi();
  const host = useHosts(s => s.hosts.find(row => row.id === hostId));
  const hasWslHost = useHosts(s => s.hosts.some(row => row.kind === "wsl"));
  const snapshot = useMonitor(s => s.snapshots[hostId]);
  const usage = useMonitor(s => s.sessions);
  const sessionsLoaded = useMonitor(s => s.sessionsLoaded);
  const sessions = useSessions(s => s.byId);
  const topSessions = Object.values(usage).filter(s => sessions[s.session_id]?.host_id === hostId).sort((a, b) => b.ram_mb - a.ram_mb).slice(0, 5);
  const [history, setHistory] = useState<Sample[] | null>(null);
  const [info, setInfo] = useState<HostInfo | null>(null);
  const [failed, setFailed] = useState(false);
  const [infoFailed, setInfoFailed] = useState(false);
  const [reopening, setReopening] = useState(false);
  const reopenPending = useRef<object | null>(null);
  const [reopenError, setReopenError] = useState<DescribedError | null>(null);
  // S-OPS-12: a WSL or SSH host gets a Đĩa tab beside the overview.
  const [tab, setTab] = useState<HostTab>(initialTab);
  const panelId = useId();
  useEffect(() => {
    reopenPending.current = null; setReopening(false); setReopenError(null);
    return () => { reopenPending.current = null; };
  }, [hostId]);
  useEffect(() => {
    if (snapshot?.state !== "no_data") {
      reopenPending.current = null; setReopening(false);
    }
  }, [snapshot?.state]);
  useEffect(() => {
    if (!reopening) return;
    const timer = setTimeout(() => {
      reopenPending.current = null; setReopening(false);
    }, REOPEN_TIMEOUT_MS);
    return () => clearTimeout(timer);
  }, [reopening]);
  useMonitorPolling({ sessions: hostId === "local" });
  useMonitorWatch(hostId);
  useEffect(() => {
    let live = true;
    setHistory(null); setInfo(null); setFailed(false); setInfoFailed(false);
    void api.monitorHistory(hostId).then(value => { if (live) setHistory(value); }).catch(() => { if (live) setFailed(true); });
    if (hostId === "local") void api.hostInfo("local").then(value => { if (live) setInfo(value); }).catch(() => { if (live) setInfoFailed(true); });
    return () => { live = false; };
  }, [api, hostId]);
  const rate = (value: number | null) => value === null ? t("vm09.unknown") : value >= 1024 * 1024 ? t("vm09.rateMB", { value: Math.round(value / (1024 * 1024) * 10) / 10 }) : value >= 1024 ? t("vm09.rateKB", { value: Math.round(value / 1024 * 10) / 10 }) : t("vm09.rateB", { value: Math.round(value) });
  const uptime = snapshot?.uptime_s;
  const sample = snapshot?.sample;
  const ubuntu = host?.kind === "wsl" || host?.kind === "ssh";
  const tabs: { value: HostTab; label: string }[] = [{ value: "overview", label: t("op18.tab.overview") }];
  if (ubuntu) tabs.push({ value: "disk", label: t("op18.tab.disk") });
  if (host?.kind === "local") {
    tabs.push({ value: "ssh", label: t("ub25.title") });
    if (hasWslHost || info?.wsl_version) tabs.push({ value: "wsl", label: t("settings.look17.tab.wsl") });
    tabs.push({ value: "backups", label: t("op16.title") });
  }
  const selected = tabs.find(item => item.value === tab) ?? tabs[0]!;
  const eligible = !!host && host.enabled && (host.kind === "docker" || snapshot?.state === "running");
  async function reopen() {
    if (reopenPending.current) return;
    const request = {};
    reopenPending.current = request; setReopening(true); setReopenError(null);
    try { await api.monitorReopen(hostId); }
    catch (e) {
      if (reopenPending.current !== request) return;
      setReopenError(describeError(e));
      reopenPending.current = null; setReopening(false);
    }
  }
  const overview = <>
    <LostSessions key={`lost-${hostId}`} hostId={hostId} />
    {host && host.kind !== "local" && <HostActions key={host.id} host={host} eligible={eligible} />}
    {!snapshot ? <p>{t("vm09.loading")}</p> : snapshot.state === "no_data" ? <section className="host-panel" aria-label={t("ub20.noData")}>
      <h3>{t("ub20.noData")}</h3>
      <button type="button" className="btn btn-ghost btn-sm" disabled={reopening} aria-busy={reopening} onClick={() => void reopen()}>{t("ub20.reopen")}</button>
      {reopenError && <div className="modal-error" role="alert"><ErrorMessage error={reopenError} title={t("ub20.reopenFailed")} /></div>}
    </section> : snapshot.state !== "running" ? <p>{t(snapshot.state === "stopped" ? "vm09.stoppedDescription" : "vm09.unavailable")}</p> : <div className="host-panel">
      {ubuntu && <HostHealth health={snapshot.health} disks={snapshot.disks} />}
      {host && (ubuntu || host.kind === "local") && <WatchdogSection host={host} />}
      {hostId.startsWith("wsl:") && <p>{t("vm09.sharedWsl")}</p>}
      <section><h3>{t("vm09.cpu")}</h3><div className="host-core-grid">
        {snapshot.per_core.map((value, index) => <div key={index}>
          <span>{t("vm09.core", { n: index + 1 })}</span>
          <div role="meter" aria-label={t("vm09.core", { n: index + 1 })} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.min(100, Math.max(0, value))} className="host-core-bar"><span style={{ width: `${Math.min(100, Math.max(0, value))}%` }} /></div>
          <span>{t("vm09.percent", { value: Math.round(value) })}</span>
        </div>)}
      </div></section>
      <dl>
        <dt>{t("vm09.ram")}</dt><dd>{sample ? t("vm09.memory", { used: formatGb(sample.ram_used_mb), total: formatGb(sample.ram_total_mb) }) : t("vm09.unknown")}</dd>
        <dt>{t("vm09.swap")}</dt><dd>{sample ? t("vm09.memory", { used: formatGb(sample.swap_used_mb), total: formatGb(sample.swap_total_mb) }) : t("vm09.unknown")}</dd>
        <dt>{t("vm09.receive")}</dt><dd>{rate(snapshot.net_rx_bps)}</dd>
        <dt>{t("vm09.send")}</dt><dd>{rate(snapshot.net_tx_bps)}</dd>
        <dt>{t("vm09.uptime")}</dt><dd>{uptime == null ? t("vm09.unknown") : t("vm09.duration", { d: Math.floor(uptime / 86400), h: Math.floor(uptime / 3600) % 24, m: Math.floor(uptime / 60) % 60 })}</dd>
      </dl>
      {!ubuntu && <section><h3>{t("vm09.disks")}</h3>{snapshot.disks.map(disk => <p key={disk.mount}>{t("vm09.disk", { mount: disk.mount, free: Math.round(disk.free_gb * 10) / 10, total: Math.round(disk.total_gb * 10) / 10 })}</p>)}</section>}
      {hostId === "local" && <section className="host-top-sessions"><h3>{t("vm10.topSessions")}</h3>
        {!sessionsLoaded ? <p>{t("vm10.loading")}</p> : topSessions.length === 0 ? <p className="host-sessions-empty">{t("vm10.empty")}</p> : <ul className="host-sessions" aria-label={t("vm10.topSessions")}>
          {topSessions.map(s => <li key={s.session_id}>
            <Tooltip content={sessions[s.session_id]!.title}><span className="host-session-title">{sessions[s.session_id]!.title}</span></Tooltip>
            <span>{t("vm10.sessionUsage", { cpu: Math.round(s.cpu_pct), ram: formatRam(t, s.ram_mb) })}</span>
          </li>)}
        </ul>}
      </section>}
      <section className="host-history"><h3>{t("monitor.history")}</h3>{failed ? <p role="alert">{t("monitor.failed")}</p> : history === null ? <p>{t("monitor.loading")}</p> : history.length === 0 ? <p>{t("monitor.empty")}</p> : <>
        <span>{t("monitor.cpuHistory")}</span><Sparkline values={history.map(s => s.cpu_pct)} max={100} bucket="max" aria-label={t("monitor.cpuHistory")} />
        <span>{t("monitor.ramHistory")}</span><Sparkline values={history.map(s => s.ram_total_mb > 0 ? s.ram_used_mb / s.ram_total_mb * 100 : 0)} max={100} aria-label={t("monitor.ramHistory")} />
      </>}</section>
      {hostId === "local" && <section className="host-info"><h3>{t("vm09.info")}</h3><div className="host-info-content">{infoFailed ? <p role="alert">{t("vm09.infoFailed")}</p> : !info ? <p>{t("vm09.infoLoading")}</p> : <dl>
        <dt>{t("vm09.os")}</dt><dd>{info.os}</dd>
        {info.kernel && <><dt>{t("vm09.kernel")}</dt><dd>{info.kernel}</dd></>}
        <dt>{t("vm09.cpu")}</dt><dd>{info.cpu_model ?? t("vm09.unknown")}</dd>
        <dt>{t("vm09.cores")}</dt><dd>{info.cores}</dd>
        <dt>{t("vm09.ram")}</dt><dd>{t("vm09.totalMemory", { total: formatGb(info.ram_total_mb) })}</dd>
        <dt>{t("vm09.ip")}</dt><dd>{info.ip ?? t("vm09.unknown")}</dd>
        <dt>{t("vm09.virtualization")}</dt><dd>{t(`vm09.virt.${info.virt}`)}</dd>
        <dt>{t("vm09.wslVersion")}</dt><dd>{info.wsl_version ?? t("vm09.unknown")}</dd>
        {info.wslconfig && <>
          <dt>{t("vm09.wslMemory")}</dt><dd>{info.wslconfig.memory_mb === null ? t("vm09.unknown") : t("vm09.totalMemory", { total: formatGb(info.wslconfig.memory_mb) })}</dd>
          <dt>{t("vm09.wslProcessors")}</dt><dd>{info.wslconfig.processors ?? t("vm09.unknown")}</dd>
          <dt>{t("vm09.wslSwap")}</dt><dd>{info.wslconfig.swap_mb === null ? t("vm09.unknown") : t("vm09.totalMemory", { total: formatGb(info.wslconfig.swap_mb) })}</dd>
        </>}
        {info.docker && <>
          <dt>{t("vm09.dockerCpus")}</dt><dd>{info.docker.engine_cpus ?? t("vm09.unknown")}</dd>
          <dt>{t("vm09.dockerMemory")}</dt><dd>{info.docker.engine_mem_mb === null ? t("vm09.unknown") : t("vm09.totalMemory", { total: formatGb(info.docker.engine_mem_mb) })}</dd>
        </>}
      </dl>}</div></section>}
    </div>}
  </>;
  return <Modal title={name} onClose={onClose} closeLabel={t("vm09.close")} size="list" width={hostId === "local" ? 720 : undefined} terminalKeys>
    {host && tabs.length > 1 ? <>
      <Tabs<HostTab> label={t("op18.tabs")} value={selected.value} controls={panelId} className="host-tabs" onChange={setTab} items={tabs} />
      <div id={panelId} role="tabpanel" aria-label={selected.label} className="host-tabpanel">
        {selected.value === "disk" ? <DiskTab key={host.id} host={host} eligible={eligible} />
          : selected.value === "ssh" ? <SshKeys /> : selected.value === "wsl" ? <WslDistros />
          : selected.value === "backups" ? <Backups /> : overview}
      </div>
    </> : overview}
  </Modal>;
}
