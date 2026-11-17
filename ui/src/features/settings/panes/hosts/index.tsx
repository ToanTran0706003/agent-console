import type { SettingsPane } from "../../registry";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { useEffect, useState } from "react";
import type { Host } from "../../../../bindings/Host";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { errorText } from "../../../../ipc/errorText";
import { useHosts } from "../../../../state/hosts";
import { Icon } from "../../../../ui/Icon";
import { Field } from "../../Field";
import type { SectionProps } from "../../controls";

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
  return <>
    {visible("hosts.list") && <Field id="hosts.list" label={t("settings.hosts.list")} error={error}>{hosts.map(h => <div key={h.id} className={`settings-host ${h.kind === "wsl" ? "unsupported" : ""}`}><Icon name={h.kind === "local" ? "monitor" : "terminal"} /><strong>{h.name}</strong><span>{t(h.kind === "local" ? "settings.hosts.local" : "settings.hosts.wsl")}</span><span>{t(h.kind === "local" ? "settings.hosts.enabled" : "settings.hosts.unsupported")}</span></div>)}</Field>}
    {visible("hosts.detect") && <Field id="hosts.detect" label={t("settings.detect")} error={!visible("hosts.list") ? error : undefined}><button id="hosts.detect" className="btn btn-outline" type="button" disabled={pending} onClick={async () => {
      setPending(true);
      try { const found = await api.hostsDetect(); setHosts(found); useHosts.setState({ hosts: found }); setError(""); }
      catch (e) { setError(errorText(e)); }
      finally { setPending(false); }
    }}>{t("settings.detect")}</button></Field>}
  </>;
}

export const pane = {
  id: "hosts", group: "advanced", icon: "server", order: 0,
  titleKey: "settings.section.hosts", descKey: "settings.pane.hosts.description",
  entries: [
    { id: "hosts.list", titleKey: "settings.hosts.list", keywords: ["WSL", "local"] },
    { id: "hosts.detect", titleKey: "settings.detect" },
  ],
  Component: props => <SettingsGroup><HostsSection {...props} /></SettingsGroup>,
} satisfies SettingsPane;
