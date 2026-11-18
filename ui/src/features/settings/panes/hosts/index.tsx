import type { SettingsPane } from "../../registry";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { SettingsRow } from "../../primitives/SettingsRow";
import { useEffect, useState } from "react";
import type { Host } from "../../../../bindings/Host";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { errorText } from "../../../../ipc/errorText";
import { useHosts } from "../../../../state/hosts";
import { Icon } from "../../../../ui/Icon";
import type { SectionProps } from "../../controls";

/** One row per host, as the account rows: name, its kind as the description, its state as a badge (Settings audit, finding 11). */
export function HostsSection({ visible }: SectionProps) {
  const api = useApi();
  const t = useT();
  const [hosts, setHosts] = useState<Host[]>([]);
  const [error, setError] = useState("");
  const [pending, setPending] = useState(false);
  useEffect(() => {
    let live = true;
    api.hostsList().then(h => { if (live) setHosts(h); }, e => { if (live) setError(errorText(e)); });
    return () => { live = false; };
  }, [api]);
  const detect = async () => {
    setPending(true);
    try { const found = await api.hostsDetect(); setHosts(found); useHosts.setState({ hosts: found }); setError(""); }
    catch (e) { setError(errorText(e)); }
    finally { setPending(false); }
  };
  return <SettingsGroup title={t("settings.hosts.detected")} action={visible("hosts.detect") && <button type="button" className="btn btn-outline btn-sm" data-row="hosts.detect" data-settings-section="hosts.detect" data-settings-search-title={t("settings.a.detect")} disabled={pending} aria-busy={pending} onClick={() => void detect()}><Icon name="refresh" />{t("settings.a.detect")}</button>}>
    {visible("hosts.list") && <div data-row="hosts.list" data-settings-section="hosts.list" data-settings-search-title={t("settings.hosts.list")}>
      {hosts.map(h => <SettingsRow key={h.id} label={h.name} description={t(h.kind === "local" ? "settings.hosts.localDescription" : "settings.hosts.wslDescription")}>
        <span className="badge badge-outline">{t(h.kind === "local" ? "settings.hosts.enabled" : "settings.hosts.unsupported")}</span>
      </SettingsRow>)}
    </div>}
    {error && <p className="settings-error" role="alert"><Icon name="alert" size={12} />{error}</p>}
  </SettingsGroup>;
}

export const pane = {
  id: "hosts", group: "advanced", icon: "server", order: 0,
  titleKey: "settings.section.hosts", descKey: "settings.pane.hosts.description",
  entries: [
    { id: "hosts.list", titleKey: "settings.hosts.list", descKey: "settings.hosts.localDescription", keywords: ["WSL", "local"] },
    { id: "hosts.detect", titleKey: "settings.a.detect", keywords: ["detect", "phát hiện"] },
  ],
  Component: HostsSection,
} satisfies SettingsPane;
