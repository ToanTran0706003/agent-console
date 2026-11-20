import { useEffect, useState } from "react";
import type { Host } from "../../bindings/Host";
import type { HostInfo } from "../../bindings/HostInfo";
import type { Sample } from "../../bindings/Sample";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { formatGb, formatRam, useMonitor, useMonitorPolling, useMonitorWatch } from "../../state/monitor";
import { useSessions } from "../../state/sessions";
import { Modal } from "../../ui/Modal";
import { Sparkline } from "../../ui/Sparkline";
import { Tooltip } from "../../ui/Tooltip";
import "./host-panel.css";

export const monitorHostId = (host: Host): string => host.kind === "local" ? "local" : `wsl:${host.distro ?? host.name}`;

export function HostPanel({ hostId, name, onClose }: { hostId: string; name: string; onClose: () => void }) {
  const t = useT();
  const api = useApi();
  const snapshot = useMonitor(s => s.snapshots[hostId]);
  const usage = useMonitor(s => s.sessions);
  const sessionsLoaded = useMonitor(s => s.sessionsLoaded);
  const sessions = useSessions(s => s.byId);
  const topSessions = Object.values(usage).filter(s => sessions[s.session_id]?.host_id === hostId).sort((a, b) => b.ram_mb - a.ram_mb).slice(0, 5);
  const [history, setHistory] = useState<Sample[] | null>(null);
  const [info, setInfo] = useState<HostInfo | null>(null);
  const [failed, setFailed] = useState(false);
  const [infoFailed, setInfoFailed] = useState(false);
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
  return <Modal title={name} onClose={onClose} closeLabel={t("vm09.close")} size="list">
    {!snapshot ? <p>{t("vm09.loading")}</p> : snapshot.state !== "running" ? <p>{t(snapshot.state === "stopped" ? "vm09.stoppedDescription" : "vm09.unavailable")}</p> : <div className="host-panel">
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
      <section><h3>{t("vm09.disks")}</h3>{snapshot.disks.map(disk => <p key={disk.mount}>{t("vm09.disk", { mount: disk.mount, free: Math.round(disk.free_gb * 10) / 10, total: Math.round(disk.total_gb * 10) / 10 })}</p>)}</section>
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
