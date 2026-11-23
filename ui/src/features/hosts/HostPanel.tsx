import { useEffect, useRef, useState } from "react";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import type { Host } from "../../bindings/Host";
import type { HostInfo } from "../../bindings/HostInfo";
import type { Sample } from "../../bindings/Sample";
import type { ListeningPort } from "../../bindings/ListeningPort";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useHosts } from "../../state/hosts";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { terminalTheme } from "../terminal/theme";
import { flash } from "../../ui/flash";
import { formatGb, formatRam, useMonitor, useMonitorPolling, useMonitorWatch } from "../../state/monitor";
import { useSessions } from "../../state/sessions";
import { FOCUSABLE, Modal } from "../../ui/Modal";
import { Sparkline } from "../../ui/Sparkline";
import { Tooltip } from "../../ui/Tooltip";
import { HostHealth } from "./HostHealth";
import { LostSessions } from "./LostSessions";
import "./host-panel.css";
import "@xterm/xterm/css/xterm.css";

export const monitorHostId = (host: Host): string => host.id;

const validPort = (port: number) => Number.isInteger(port) && port > 0 && port <= 65535;
const posixPath = (path: string | null | undefined): path is string => !!path && /^\/(?!\/)/.test(path) && !/[\\\x00-\x1f\x7f]/.test(path) && !path.split("/").includes("..");

/** An ephemeral PTY belongs to this mount, including an open that finishes after close. */
function QuickTerminal({ hostId }: { hostId: string }) {
  const api = useApi();
  const t = useT();
  const container = useRef<HTMLDivElement>(null);
  const settings = useSettings(s => s.settings?.terminal ?? SETTINGS_BLOCK_DEFAULTS.terminal);
  const [opening, setOpening] = useState(true);
  const [failed, setFailed] = useState(false);
  const [retry, setRetry] = useState(0);
  const initialSettings = useRef(settings);
  const terminal = useRef<Terminal | null>(null);
  useEffect(() => { terminal.current?.textarea?.setAttribute("aria-label", t("terminal.inputLabel")); }, [t]);
  useEffect(() => {
    if (!container.current) return;
    let live = true;
    let key: string | null = null;
    let killed = false;
    setOpening(true); setFailed(false);
    const options = initialSettings.current;
    Terminal.strings.promptLabel = t("terminal.inputLabel");
    const term = new Terminal({ fontSize: options.font_size, fontFamily: options.font_family, cursorBlink: options.cursor_blink, scrollback: options.scrollback, theme: terminalTheme(options) });
    terminal.current = term;
    const fit = new FitAddon();
    term.loadAddon(fit); term.open(container.current); fit.fit();
    term.textarea?.setAttribute("aria-label", t("terminal.inputLabel"));
    const el = container.current;
    term.attachCustomKeyEventHandler(e => {
      if (e.ctrlKey && e.key === "Tab") {
        if (e.type === "keydown") {
          e.preventDefault();
          const items = [...(el.closest('[role="dialog"]') ?? document).querySelectorAll<HTMLElement>(FOCUSABLE)].filter(item => item.tabIndex >= 0 && !el.contains(item) && !item.closest("[hidden], [inert]"));
          const after = (item: HTMLElement) => (el.compareDocumentPosition(item) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
          (e.shiftKey ? items.filter(item => !after(item)).at(-1) ?? items.at(-1) : items.find(after) ?? items[0])?.focus();
        }
        return false;
      }
      return true;
    });
    const kill = () => {
      if (!key || killed) return;
      killed = true;
      void api.ptyKill(key).catch(e => flash(errorText(e)));
    };
    let resizeFrame: number | undefined;
    let resizeTimer: number | undefined;
    let ptySize = { cols: term.cols, rows: term.rows };
    const resize = () => {
      if (!live || resizeFrame !== undefined) return;
      resizeFrame = window.requestAnimationFrame(() => {
        resizeFrame = undefined;
        if (!live) return;
        fit.fit();
        window.clearTimeout(resizeTimer);
        resizeTimer = window.setTimeout(() => {
          if (!key || !live || (ptySize.cols === term.cols && ptySize.rows === term.rows)) return;
          ptySize = { cols: term.cols, rows: term.rows };
          void api.ptyResize(key, ptySize.cols, ptySize.rows).catch(() => {});
        }, 100);
      });
    };
    const observer = new ResizeObserver(resize);
    observer.observe(container.current);
    const input = term.onData(data => { if (key && live) void api.ptyWrite(key, data).catch(e => flash(errorText(e))); });
    queueMicrotask(() => {
      if (!live) return;
      ptySize = { cols: term.cols, rows: term.rows };
      void api.hostQuickTerminal(hostId, ptySize.cols, ptySize.rows, data => { if (live) term.write(data); }).then(id => {
        key = id;
        if (!live) kill();
        else { setOpening(false); resize(); term.focus(); }
      }, e => { if (live) { setOpening(false); setFailed(true); flash(errorText(e)); } });
    });
    return () => {
      live = false; observer.disconnect();
      if (resizeFrame !== undefined) window.cancelAnimationFrame(resizeFrame);
      window.clearTimeout(resizeTimer);
      input?.dispose(); kill(); term.dispose(); terminal.current = null;
    };
  }, [api, hostId, retry]);
  return <section>
    {opening && <p role="status">{t("vm22.opening")}</p>}
    {failed && <button type="button" className="btn btn-ghost btn-sm" onClick={() => setRetry(n => n + 1)}>{t("vm22.retry")}</button>}
    <div ref={container} data-modal-terminal style={{ height: 220, minWidth: 0 }} />
  </section>;
}

function HostActions({ host, eligible }: { host: Host; eligible: boolean }) {
  const api = useApi();
  const t = useT();
  const sessions = useSessions(s => s.byId);
  const selectedId = useUi(s => s.currentSessionId);
  const [ports, setPorts] = useState<ListeningPort[] | null>(null);
  const [failed, setFailed] = useState(false);
  const [retry, setRetry] = useState(0);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState("");
  const busyRef = useRef(false);
  const [quick, setQuick] = useState(false);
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
    try { await run(); } catch (e) { if (stillAllowed()) setError(errorText(e)); }
    finally { busyRef.current = false; if (live.current) setBusy(null); }
  }
  return <section style={{ display: "grid", gap: 8 }}>
    <div style={{ display: "flex", flexWrap: "wrap", gap: 8 }}>
      <button type="button" className="btn btn-ghost btn-sm" disabled={!eligible || !!busy || !path} aria-busy={busy === "vscode"} onClick={() => void act("vscode", () => api.hostOpenVscode(host.id, path!))}>{t(busy === "vscode" ? "vm22.opening" : "vm22.vscode")}</button>
      <button type="button" className="btn btn-ghost btn-sm" disabled={!eligible || !!busy} aria-expanded={quick} onClick={() => setQuick(open => !open)}>{t(quick ? "vm22.closeQuick" : "vm22.quick")}</button>
    </div>
    {quick && eligible && <QuickTerminal hostId={host.id} />}
    {error && <p className="modal-error" role="alert">{error}</p>}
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
    </div>))}
    </div>
  </section>;
}

const REOPEN_TIMEOUT_MS = 30_000;

export function HostPanel({ hostId, name, onClose }: { hostId: string; name: string; onClose: () => void }) {
  const t = useT();
  const api = useApi();
  const host = useHosts(s => s.hosts.find(row => row.id === hostId));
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
  const [reopenError, setReopenError] = useState("");
  useEffect(() => {
    reopenPending.current = null; setReopening(false); setReopenError("");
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
  async function reopen() {
    if (reopenPending.current) return;
    const request = {};
    reopenPending.current = request; setReopening(true); setReopenError("");
    try { await api.monitorReopen(hostId); }
    catch (e) {
      if (reopenPending.current !== request) return;
      setReopenError(errorText(e));
      reopenPending.current = null; setReopening(false);
    }
  }
  return <Modal title={name} onClose={onClose} closeLabel={t("vm09.close")} size="list" terminalKeys>
    <LostSessions key={`lost-${hostId}`} hostId={hostId} />
    {host && host.kind !== "local" && <HostActions key={host.id} host={host} eligible={host.enabled && (host.kind === "docker" || snapshot?.state === "running")} />}
    {!snapshot ? <p>{t("vm09.loading")}</p> : snapshot.state === "no_data" ? <section className="host-panel" aria-label={t("ub20.noData")}>
      <h3>{t("ub20.noData")}</h3>
      <button type="button" className="btn btn-ghost btn-sm" disabled={reopening} aria-busy={reopening} onClick={() => void reopen()}>{t("ub20.reopen")}</button>
      {reopenError && <p className="modal-error" role="alert">{t("ub20.reopenFailed", { detail: reopenError })}</p>}
    </section> : snapshot.state !== "running" ? <p>{t(snapshot.state === "stopped" ? "vm09.stoppedDescription" : "vm09.unavailable")}</p> : <div className="host-panel">
      {ubuntu && <HostHealth health={snapshot.health} disks={snapshot.disks} />}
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
  </Modal>;
}
