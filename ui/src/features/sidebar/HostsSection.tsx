import { useEffect, useRef, useState } from "react";
import type { Host } from "../../bindings/Host";
import type { LostEntry } from "../../bindings/LostEntry";
import { useApi } from "../../ipc/context";
import { useT } from "../../i18n";
import { useHosts } from "../../state/hosts";
import { useSessions } from "../../state/sessions";
import { sidebarIsCollapsed, useUi } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { useMonitor, useMonitorPolling, useMonitorWatch } from "../../state/monitor";
import { HostPanel, monitorHostId } from "../hosts/HostPanel";

/**
 * The machines sessions run on: a heading and one row per enabled host, always, also when this computer is the only one
 * (S-SB-2). Pressing a row narrows the sessions below to it (`useUi.hostFilter`); pressing it again clears that. Each shows
 * how many of its sessions are not finished, its CPU/RAM, and an info button for the host panel.
 */
export function HostsSection() {
  const t = useT();
  const api = useApi();
  const snapshots = useMonitor(s => s.snapshots);
  const [lost, setLost] = useState<LostEntry[]>([]);
  useEffect(() => {
    let live = true;
    void api.lostList().then(entries => { if (live) setLost(entries); }, () => { /* Keep the last known counts. */ });
    return () => { live = false; };
  }, [api, snapshots]);
  const enabled = useHosts(s => s.hosts).filter(h => h.enabled);
  if (enabled.length === 0) return null;
  return (
    <>
      <div className="nsec">{t("sidebar.hosts")}</div>
      <div className="ngrp">
        {enabled.map(h => <HostRow key={h.id} h={h} lostCount={lost.filter(entry => entry.hostId === h.id).length} />)}
      </div>
    </>
  );
}

function HostRow({ h, lostCount }: { h: Host; lostCount: number }) {
  const t = useT();
  const filter = useUi(s => s.hostFilter);
  const sessions = useSessions(s => s.byId);
  const collapsed = useUi(sidebarIsCollapsed);
  const [panel, setPanel] = useState(false);
  const row = useRef<HTMLDivElement>(null);
  const hostId = monitorHostId(h);
  const snapshot = useMonitor(s => s.snapshots[hostId]);
  useMonitorPolling();
  useMonitorWatch(hostId, row);
  const sample = snapshot?.state === "running" ? snapshot.sample : null;
  const usage = snapshot?.state === "stopped" ? t("vm09.stopped") : sample ? t("vm09.row", { cpu: Math.round(sample.cpu_pct), ram: sample.ram_total_mb > 0 ? Math.round(sample.ram_used_mb / sample.ram_total_mb * 100) : 0 }) : t("vm09.noData");
  const on = filter === h.id;
  const open = Object.values(sessions).filter(s => s.host_id === h.id && s.state !== "done").length;
  const health = h.kind === "wsl" || h.kind === "ssh" ? snapshot?.health : null;
  const badges = [
    ...(health?.rebootRequired ? [t("ub20.reboot")] : []),
    ...(health?.updates ? [t("ub20.updatesBadge", { n: health.updates })] : []),
    ...(health?.failedUnits?.length ? [t("ub20.failedBadge", { n: health.failedUnits.length })] : []),
    ...(lostCount > 0 ? [t("ub20.lostBadge", { n: lostCount })] : []),
  ];
  const label = [h.kind === "local" ? t("host.local") : h.name, t("host.sessions", { n: open }), ...(snapshot?.state === "running" ? [t("host.running")] : []), sample || snapshot?.state === "stopped" ? usage : t("vm09.noData"), ...badges].join(" · ");
  const infoLabel = h.kind === "local" ? t("vm09.infoButtonLocal") : t("vm09.infoButton", { name: h.name });
  const rowClass = `nv nh${collapsed ? " btn btn-ghost btn-icon" : badges.length > 0 ? " host-has-badges" : ""}`;
  return <>
    <div className="host-row" ref={row}>
      <Tooltip content={label} side="right">
        <button
          type="button"
          className={`${rowClass}${on ? " on" : ""}`}
          aria-pressed={on}
          aria-current={on ? "true" : undefined}
          aria-label={label}
          onClick={() => useUi.getState().setHostFilter(on ? null : h.id)}
        >
          <Icon name={h.kind === "local" ? "monitor" : "terminal"} size={16} />
          <span className="nl">
            <span className="host-row-name"><span>{h.kind === "local" ? t("host.local") : h.name}</span><span className="hc">{open > 0 ? open : null}</span><span className={`sd${snapshot?.state === "running" ? " ok" : ""}`} aria-hidden="true" /></span>
            <span className="host-row-usage">{usage}</span>
            {badges.length > 0 && <span className="host-row-badges">{badges.map(badge => <span key={badge} className="badge badge-host">{badge}</span>)}</span>}
          </span>
        </button>
      </Tooltip>
      <Tooltip content={infoLabel}>
        <button type="button" className="btn btn-ghost btn-icon-xs host-info-button" aria-label={infoLabel} onClick={() => setPanel(true)}><Icon name="info" size={12} /></button>
      </Tooltip>
    </div>
    {panel && <HostPanel hostId={hostId} name={h.name} onClose={() => setPanel(false)} />}
  </>;
}
