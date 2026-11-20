import { useEffect, useState } from "react";
import type { Alert } from "../../bindings/Alert";
import type { DiskUsage } from "../../bindings/DiskUsage";
import type { HostSnapshot } from "../../bindings/HostSnapshot";
import type { Sample } from "../../bindings/Sample";
import type { TeamSettings } from "../../bindings/TeamSettings";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { useMonitor, useMonitorPolling } from "../../state/monitor";
import { useSettings } from "../../state/settings";
import { ChipLabel } from "../../ui/ChipLabel";
import { Icon } from "../../ui/Icon";
import { Menu } from "../../ui/Menu";
import { Sparkline } from "../../ui/Sparkline";
import { Tooltip } from "../../ui/Tooltip";
import type { ChipLevel } from "./chips";
import { HostPanel } from "../hosts/HostPanel";
import { useHosts } from "../../state/hosts";

export function monitorLevel(metric: Alert, snapshot: HostSnapshot, team: TeamSettings, disk: DiskUsage | undefined): ChipLevel {
  if (!snapshot.alerts.includes(metric)) return "ok";
  if (metric === "high_cpu") return snapshot.sample && snapshot.sample.cpu_pct >= 98 ? "bad" : "warn";
  if (metric === "low_ram") {
    if (team.min_free_ram_mb <= 0) return "ok";
    const sample = snapshot.sample;
    return sample && sample.ram_total_mb - sample.ram_used_mb < team.min_free_ram_mb / 2 ? "bad" : "warn";
  }
  if (team.min_free_disk_gb <= 0) return "ok";
  return disk && disk.free_gb < team.min_free_disk_gb / 2 ? "bad" : "warn";
}

export function MonitorChips() {
  const t = useT();
  const snapshot = useMonitor(s => s.local);
  const team = useSettings(s => s.settings?.team) ?? SETTINGS_BLOCK_DEFAULTS.team;
  const root = useSettings(s => s.settings?.worktree_root);
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const [panel, setPanel] = useState(false);
  const localName = useHosts(s => s.hosts.find(h => h.kind === "local")?.name);
  useMonitorPolling();
  if (!snapshot?.sample) return null;
  const { sample } = snapshot;
  const letter = root?.match(/^(?:\\\\\?\\)?([A-Za-z]):/)?.[1]?.toUpperCase();
  const disk = letter ? snapshot.disks.find(d => d.mount.toUpperCase() === `${letter}:`) : undefined;
  const metrics = [
    { alert: "high_cpu" as const, text: t("monitor.cpu", { value: Math.round(sample.cpu_pct) }), longest: t("monitor.cpu", { value: 100 }) },
    { alert: "low_ram" as const, text: t("monitor.ram", { used: Math.round(sample.ram_used_mb / 1024), total: Math.round(sample.ram_total_mb / 1024) }), longest: t("monitor.ram", { used: Math.round(sample.ram_total_mb / 1024), total: Math.round(sample.ram_total_mb / 1024) }) },
    ...(disk ? [{ alert: "low_disk" as const, text: t("monitor.disk", { value: Math.round(disk.free_gb) }), longest: t("monitor.disk", { value: Math.round(disk.total_gb) }) }] : []),
  ];
  const label = metrics.map(metric => metric.text).join(" · ");
  const reasons = metrics.filter(metric => monitorLevel(metric.alert, snapshot, team, disk) !== "ok").map(metric => t(`monitor.reason.${metric.alert}`));
  const description = [label, ...reasons].join(" · ");
  return <>
    <Tooltip content={description} side="top"><button type="button" className="btn btn-ghost btn-xs sbi sbi-monitor" aria-label={description} aria-haspopup="menu" aria-expanded={!!anchor} onClick={e => { const target = e.currentTarget; setAnchor(current => current ? null : target); }}>
      <Icon name={reasons.length > 0 ? "alert" : "activity"} size={12} />
      {metrics.map((metric, index) => <span key={metric.alert} className={`monitor-metric ${monitorLevel(metric.alert, snapshot, team, disk)}`}>
        {index > 0 && <span aria-hidden="true"> · </span>}<ChipLabel value={metric.text} options={[metric.longest]} />
      </span>)}
    </button></Tooltip>
    {anchor && <MonitorPopover anchor={anchor} onClose={() => setAnchor(null)} onDetails={() => setPanel(true)} />}
    {panel && <HostPanel hostId="local" name={localName ?? t("host.local")} onClose={() => setPanel(false)} />}
  </>;
}

function MonitorPopover({ anchor, onClose, onDetails }: { anchor: HTMLElement; onClose: () => void; onDetails: () => void }) {
  const api = useApi();
  const t = useT();
  const [history, setHistory] = useState<Sample[] | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let live = true;
    void api.monitorHistory("local").then(samples => { if (live) setHistory(samples); }).catch(() => { if (live) setFailed(true); });
    return () => { live = false; };
  }, [api]);
  const close = () => {
    onClose();
    window.setTimeout(() => {
      if (anchor.isConnected && document.activeElement === document.body) anchor.focus({ preventScroll: true });
    }, 0);
  };
  return <Menu className="usage-popover" label={t("monitor.history")} anchor={anchor} placement="above" onClose={close} items={[
    { kind: "head", label: t("monitor.history") },
    { kind: "custom", node: <div className="usg monitor-history">
      {failed ? <p role="alert">{t("monitor.failed")}</p> : history === null ? <small>{t("monitor.loading")}</small> : history.length === 0 ? <small>{t("monitor.empty")}</small> : <>
        <span>{t("monitor.cpuHistory")}</span><Sparkline values={history.map(s => s.cpu_pct)} max={100} bucket="max" aria-label={t("monitor.cpuHistory")} />
        <span>{t("monitor.ramHistory")}</span><Sparkline values={history.map(s => s.ram_total_mb > 0 ? s.ram_used_mb / s.ram_total_mb * 100 : 0)} max={100} aria-label={t("monitor.ramHistory")} />
      </>}
    </div> },
    { kind: "item", label: t("vm09.details"), onSelect: onDetails },
  ]} />;
}
