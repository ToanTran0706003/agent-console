import { useT } from "../../i18n";
import { useHosts } from "../../state/hosts";
import { useUi } from "../../state/ui";
import { Icon } from "../../ui/Icon";

/**
 * The machines sessions run on: one button per enabled host (this computer, WSL distros once set up).
 * Pressing one narrows the sessions below to it (`useUi.hostFilter`); pressing it again clears that.
 */
export function HostsSection() {
  const t = useT();
  const hosts = useHosts(s => s.hosts);
  const filter = useUi(s => s.hostFilter);
  return (
    <>
      <div className="nsec">{t("sidebar.hosts")}</div>
      <div className="ngrp">
        {hosts
          .filter(h => h.enabled)
          .map(h => {
            const on = filter === h.id;
            return (
              <button
                key={h.id}
                type="button"
                className={`nv nh${on ? " on" : ""}`}
                aria-pressed={on}
                title={`${h.name} · ${t("host.running")}`}
                onClick={() => useUi.getState().setHostFilter(on ? null : h.id)}
              >
                <Icon name={h.kind === "local" ? "monitor" : "terminal"} size={20} />
                <span className="nl">{h.kind === "local" ? t("host.local") : h.name}</span>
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
