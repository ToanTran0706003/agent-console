import { useEffect, useState } from "react";
import type { HostHealth as Health } from "../../bindings/HostHealth";
import type { DiskUsage } from "../../bindings/DiskUsage";
import { useT } from "../../i18n";

export function HostHealth({ health, disks: probeDisks }: { health: Health | null; disks: DiskUsage[] }) {
  const t = useT();
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 5000);
    return () => clearInterval(timer);
  }, []);
  const unknown = t("ub20.unknown");
  const disks = health?.disks.length ? health.disks : probeDisks;
  const age = health ? Math.max(0, Math.floor((now - health.readAtMs) / 1000)) : 0;
  const other = health?.updates != null && health.securityUpdates != null ? Math.max(0, health.updates - health.securityUpdates) : null;
  return <section aria-label={t("ub20.health")}>
    <h3>{t("ub20.health")}</h3>
    {age > 60 && <p role="status">{t("ub20.stale", { n: age })}</p>}
    <dl>
      <dt>{t("ub20.os")}</dt><dd>{health?.os ?? unknown}</dd>
      <dt>{t("ub20.reboot")}</dt><dd>{health?.rebootRequired == null ? unknown : t(health.rebootRequired ? "ub20.yes" : "ub20.no")}
        {health?.rebootRequired && health.rebootPackages.length > 0 && <ul>{health.rebootPackages.map(pkg => <li key={pkg}>{pkg}</li>)}</ul>}
      </dd>
      <dt>{t("ub20.updates")}</dt><dd>{health?.updates ?? unknown}
        <p>{t("ub20.security", { value: health?.securityUpdates ?? unknown })}</p>
        <p>{t("ub20.other", { value: other ?? unknown })}</p>
      </dd>
      <dt>{t("ub20.failed")}</dt><dd>{health?.failedUnits == null ? unknown : health.failedUnits.length === 0 ? 0 : <ul>{health.failedUnits.map(unit => <li key={unit}>{unit}</li>)}</ul>}</dd>
    </dl>
    <h3>{t("ub20.disks")}</h3>
    {disks.length === 0 ? <p>{unknown}</p> : disks.map(disk => <p key={disk.mount}>{t("ub20.disk", { mount: disk.mount, free: Math.round(disk.free_gb * 10) / 10, total: Math.round(disk.total_gb * 10) / 10 })}</p>)}
  </section>;
}
