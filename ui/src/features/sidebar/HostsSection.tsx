import { useId, useRef, useState, type RefObject } from "react";
import type { Host } from "../../bindings/Host";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { useHosts } from "../../state/hosts";
import { sessionsListReady, useSessions } from "../../state/sessions";
import { DEFAULT_SIDEBAR, saveSidebarPrefs, useSettings } from "../../state/settings";
import { sidebarIsCollapsed, useUi } from "../../state/ui";
import { SidebarLoadError } from "../../ui/ErrorState";
import { Icon } from "../../ui/Icon";
import { flash } from "../../ui/flash";
import { Tooltip } from "../../ui/Tooltip";
import { useMonitor, useMonitorPolling, useMonitorWatch } from "../../state/monitor";
import { HostPanel, monitorHostId } from "../hosts/HostPanel";
import { useLostEntries } from "../hosts/LostSessions";

/**
 * The machines sessions run on: a heading and one row per enabled host, always, also when this computer is the only one
 * (S-SB-2). Pressing a row narrows the sessions below to it (`useUi.hostFilter`); pressing it again clears that. Each shows
 * how many of its sessions are not finished, its CPU/RAM, and an info button for the host panel.
 */
export function HostsSection({ fallbackFocus }: { fallbackFocus?: RefObject<HTMLElement | null> }) {
  const t = useT();
  const api = useApi();
  const error = useHosts(s => s.error);
  const loading = useHosts(s => s.loading);
  const collapsed = useUi(sidebarIsCollapsed);
  const hostsCollapsed = useSettings(s => s.settings?.sidebar.hosts_collapsed) ?? DEFAULT_SIDEBAR.hosts_collapsed;
  const listId = useId();
  const [saving, setSaving] = useState(false);
  async function toggleHosts() {
    setSaving(true);
    try { await saveSidebarPrefs(api, { hosts_collapsed: !hostsCollapsed }); }
    catch (error) { flash(describeError(error), { kind: "error" }); }
    finally { setSaving(false); }
  }
  const enabled = useHosts(s => s.hosts).filter(h => h.enabled);
  const { entries } = useLostEntries();
  if (!error && !loading && enabled.length === 0) return null;
  return (
    <>
      <button type="button" className="nsec section-label hosts-toggle" aria-expanded={!hostsCollapsed}
        aria-controls={listId} aria-disabled={saving} onClick={() => { if (!saving) void toggleHosts(); }}>
        <Icon name="chevr" size={12} /><span>{t("sidebar.hosts")}</span>
      </button>
      <div className="ngrp">
        {error ? <SidebarLoadError title={t("sidebar.hostsLoadFailed")} error={describeError(error.cause)}
          collapsed={collapsed} fallbackFocus={fallbackFocus} retrying={loading} onRetry={() => void useHosts.getState().load(api).catch(() => undefined)} /> : null}
        {loading && !error && enabled.length === 0 ? <div className="sidebar-load-placeholder" role="status" aria-label={t("sidebar.hostsLoading")} /> : null}
        <div id={listId} className="ngrp host-list" hidden={hostsCollapsed && !collapsed}>
          {enabled.map(h => <HostRow key={h.id} h={h} lost={entries.filter(e => e.hostId === h.id).length} />)}
        </div>
      </div>
    </>
  );
}

function HostRow({ h, lost }: { h: Host; lost: number }) {
  const t = useT();
  const filter = useUi(s => s.hostFilter);
  const sessions = useSessions(s => s.byId);
  const sessionsReady = useSessions(sessionsListReady);
  const collapsed = useUi(sidebarIsCollapsed);
  const [panel, setPanel] = useState(false);
  const row = useRef<HTMLDivElement>(null);
  const hostId = monitorHostId(h);
  const snapshot = useMonitor(s => s.snapshots[hostId]);
  useMonitorPolling();
  useMonitorWatch(hostId, row);
  const sample = snapshot?.state === "running" ? snapshot.sample : null;
  const cpu = sample ? Math.round(sample.cpu_pct) : 0;
  const ram = sample && sample.ram_total_mb > 0 ? Math.round(sample.ram_used_mb / sample.ram_total_mb * 100) : 0;
  const usage = snapshot?.state === "stopped" ? t("vm09.stopped") : sample ? t("look06.metrics", { cpu, ram }) : t("vm09.noData");
  const on = filter === h.id;
  const open = Object.values(sessions).filter(s => s.host_id === h.id && s.state !== "done").length;
  const health = snapshot?.state === "running" && (h.kind === "wsl" || h.kind === "ssh") ? snapshot.health : null;
  const badges = [
    ...(lost > 0 ? [t("ub21.badge", { n: lost })] : []),
    ...(health?.rebootRequired ? [t("ub20.reboot")] : []),
    ...(health?.updates ? [t("ub20.updatesBadge", { n: health.updates })] : []),
    ...(health?.failedUnits?.length ? [t("ub20.failedBadge", { n: health.failedUnits.length })] : []),
  ];
  const label = [h.kind === "local" ? t("host.local") : h.name, ...(sessionsReady ? [t("host.sessions", { n: open })] : []), ...(snapshot?.state === "running" ? [t("host.running")] : []), sample || snapshot?.state === "stopped" ? usage : t("vm09.noData"), ...badges].join(" · ");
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
          <span className="host-icon"><Icon name={h.kind === "local" ? "monitor" : "terminal"} size={16} />
            <span className={`sd${snapshot?.state === "running" ? " ok" : ""}`} aria-hidden="true" />
          </span>
          <span className="nl">
            <span className="host-row-name">{h.kind === "local" ? t("host.local") : h.name}</span>
            <span className={`host-meters${sample ? "" : " no-data"}`} aria-hidden="true">
              {[cpu, ram].map((percent, index) => <span key={index} className="host-meter"><i style={{ width: `${Math.max(0, Math.min(100, percent))}%` }} /></span>)}
            </span>
            <span className="hc">{sessionsReady && open > 0 ? open : null}</span>
            {badges.length > 0 && <span className="badge badge-host host-health-count" aria-hidden="true"><Icon name="alert" size={12} />{badges.length}</span>}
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
