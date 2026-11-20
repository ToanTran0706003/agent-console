import { useRef, useState } from "react";
import type { Host } from "../../bindings/Host";
import { useT } from "../../i18n";
import { useHosts } from "../../state/hosts";
import { useSessions } from "../../state/sessions";
import { sidebarIsCollapsed, useUi } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { useMonitor, useMonitorPolling, useMonitorWatch } from "../../state/monitor";
import { HostPanel, monitorHostId } from "../hosts/HostPanel";

/**
 * The machines sessions run on: one button per enabled host (this computer, WSL distros once set up).
 * Pressing one narrows the sessions below to it (`useUi.hostFilter`); pressing it again clears that. Each shows
 * how many of its sessions are not finished.
 */
export function HostsSection({ compact = false }: { compact?: boolean }) {
  const t = useT();
  const hosts = useHosts(s => s.hosts);
  const enabled = hosts.filter(h => h.enabled);
  if (compact ? enabled.length !== 1 : enabled.length <= 1) return null;
  return (
    <>
      {!compact && <div className="nsec">{t("sidebar.hosts")}</div>}
      <div className={compact ? "host-chip" : "ngrp"}>
        {enabled.map(h => <HostRow key={h.id} h={h} compact={compact} />)}
      </div>
    </>
  );
}

function HostRow({ h, compact }: { h: Host; compact: boolean }) {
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
  const label = [h.kind === "local" ? t("host.local") : h.name, t("host.sessions", { n: open }), ...(snapshot?.state === "running" ? [t("host.running")] : []), sample || snapshot?.state === "stopped" ? usage : t("vm09.noData")].join(" · ");
  const rowClass = compact
    ? `host-filter btn btn-ghost ${collapsed ? "btn-icon" : "btn-xs"}`
    : `nv nh${collapsed ? " btn btn-ghost btn-icon" : ""}`;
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
          {!compact && <span className="nl">
            <span className="host-row-name"><span>{h.kind === "local" ? t("host.local") : h.name}</span><span className="hc">{open > 0 ? open : null}</span><span className={`sd${snapshot?.state === "running" ? " ok" : ""}`} aria-hidden="true" /></span>
            <span className="host-row-usage">{usage}</span>
          </span>}
          {compact && <span className="hc">{open > 0 ? open : null}</span>}
        </button>
      </Tooltip>
      {!compact && <Tooltip content={t("vm09.infoButton", { name: h.name })}>
        <button type="button" className="btn btn-ghost btn-icon-xs host-info-button" aria-label={t("vm09.infoButton", { name: h.name })} onClick={() => setPanel(true)}><Icon name="info" size={12} /></button>
      </Tooltip>}
    </div>
    {panel && <HostPanel hostId={hostId} name={h.name} onClose={() => setPanel(false)} />}
  </>;
}
