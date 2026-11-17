import { useT } from "../../i18n";
import { useHosts } from "../../state/hosts";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { Icon } from "../../ui/Icon";

/**
 * The machines sessions run on: one button per enabled host (this computer, WSL distros once set up).
 * Pressing one narrows the sessions below to it (`useUi.hostFilter`); pressing it again clears that. Each shows
 * how many of its sessions are not finished.
 */
export function HostsSection() {
  const t = useT();
  const hosts = useHosts(s => s.hosts);
  const filter = useUi(s => s.hostFilter);
  const sessions = useSessions(s => s.byId);
  return (
    <>
      <div className="nsec">{t("sidebar.hosts")}</div>
      <div className="ngrp">
        {hosts
          .filter(h => h.enabled)
          .map(h => {
            const on = filter === h.id;
            const open = Object.values(sessions).filter(s => s.host_id === h.id && s.state !== "done").length;
            return (
              <button
                key={h.id}
                type="button"
                className={`nv nh${on ? " on" : ""}`}
                aria-pressed={on}
                title={`${h.name} · ${t("host.running")} · ${t("host.sessions", { n: open })}`}
                onClick={() => useUi.getState().setHostFilter(on ? null : h.id)}
              >
                <Icon name={h.kind === "local" ? "monitor" : "terminal"} size={20} />
                <span className="nl">{h.kind === "local" ? t("host.local") : h.name}</span>
                {open > 0 ? <span className="hc">{open}</span> : null}
                <span className="sd ok" aria-hidden="true" />
              </button>
            );
          })}
        <button type="button" className="nv nadd" title={t("sidebar.addHost")} onClick={() => useUi.getState().openSettings("hosts")}>
          <Icon name="plus" size={20} />
          <span className="nl">{t("sidebar.addHost")}</span>
        </button>
      </div>
    </>
  );
}
