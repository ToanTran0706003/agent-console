import { useT } from "../../i18n";
import { useHosts } from "../../state/hosts";
import { useSessions } from "../../state/sessions";
import { sidebarIsCollapsed, useUi } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";

/**
 * The machines sessions run on: one button per enabled host (this computer, WSL distros once set up).
 * Pressing one narrows the sessions below to it (`useUi.hostFilter`); pressing it again clears that. Each shows
 * how many of its sessions are not finished.
 */
export function HostsSection({ compact = false }: { compact?: boolean }) {
  const t = useT();
  const hosts = useHosts(s => s.hosts);
  const filter = useUi(s => s.hostFilter);
  const sessions = useSessions(s => s.byId);
  const collapsed = useUi(sidebarIsCollapsed);
  const enabled = hosts.filter(h => h.enabled);
  if (compact ? enabled.length !== 1 : enabled.length <= 1) return null;
  return (
    <>
      {!compact && <div className="nsec">{t("sidebar.hosts")}</div>}
      <div className={compact ? "host-chip" : "ngrp"}>
        {enabled
          .map(h => {
            const on = filter === h.id;
            const open = Object.values(sessions).filter(s => s.host_id === h.id && s.state !== "done").length;
            const label = `${h.kind === "local" ? t("host.local") : h.name} · ${h.name} · ${t("host.running")} · ${t("host.sessions", { n: open })}`;
            const rowClass = compact
              ? `host-filter btn btn-ghost ${collapsed ? "btn-icon" : "btn-xs"}`
              : `nv nh${collapsed ? " btn btn-ghost btn-icon" : ""}`;
            return (
              <Tooltip key={h.id} content={label} side="right">
              <button
                type="button"
                className={`${rowClass}${on ? " on" : ""}`}
                aria-pressed={on}
                aria-current={on ? "true" : undefined}
                aria-label={label}
                onClick={() => useUi.getState().setHostFilter(on ? null : h.id)}
              >
                <Icon name={h.kind === "local" ? "monitor" : "terminal"} size={16} />
                {!compact && <span className="nl">{h.kind === "local" ? t("host.local") : h.name}</span>}
                {open > 0 ? <span className="hc">{open}</span> : null}
                {!compact && <span className="sd ok" aria-hidden="true" />}
              </button>
              </Tooltip>
            );
          })}
      </div>
    </>
  );
}
