import { useEffect, useState, useSyncExternalStore } from "react";
import type { Provider } from "../bindings/Provider";
import type { Session } from "../bindings/Session";
import { providerChip } from "../features/statusbar/chips";
import { MonitorChips } from "../features/statusbar/MonitorChips";
import { UsagePopover } from "../features/statusbar/UsagePopover";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { SETTINGS_BLOCK_DEFAULTS } from "../ipc/seed";
import { openDevServer, useHostDevServers } from "../state/devservers";
import { useHosts } from "../state/hosts";
import { useSettings } from "../state/settings";
import { useUsage } from "../state/usage";
import { flash } from "../ui/flash";
import { Icon } from "../ui/Icon";
import { Menu, type MenuItem } from "../ui/Menu";
import "../features/statusbar/statusbar.css";

type StatusMenu = { kind: "usage"; anchor: HTMLElement; provider?: Provider; compact: boolean }
  | { kind: "attention" | "awake"; anchor: HTMLElement }
  | { kind: "ports"; anchor: HTMLElement; hostId: string };
const compactUsage = () => window.innerWidth < 560;
function subscribeWidth(update: () => void) {
  window.addEventListener("resize", update);
  return () => window.removeEventListener("resize", update);
}

export function StatusBar({ onAccounts, sessions, selected, onSession }: {
  onAccounts: () => void; sessions: Session[]; selected?: Session; onSession: (id: string) => void;
}) {
  const t = useT();
  const api = useApi();
  const settings = useSettings(s => s.settings?.statusbar) ?? SETTINGS_BLOCK_DEFAULTS.statusbar;
  const awake = useSettings(s => s.settings?.keep_awake) ?? "auto";
  const readings = useUsage(s => s.byKey);
  const host = useHosts(s => s.hosts.find(host => host.enabled && host.id === selected?.host_id));
  const ports = useHostDevServers(host?.id ?? null);
  const compact = useSyncExternalStore(subscribeWidth, compactUsage);
  const [loaded, setLoaded] = useState(false);
  const [menu, setMenu] = useState<StatusMenu>();
  useEffect(() => {
    let live = true;
    void useUsage.getState().load().then(() => { if (live) setLoaded(true); }).catch(error => {
      console.error("could not read the usage", error);
    });
    return () => { live = false; };
  }, [api]);

  const chips = providerChip(Object.values(readings)).filter(({ provider }) =>
    provider === "claude" ? settings.show_claude : settings.show_codex);
  const showUsage = settings.show_claude || settings.show_codex;
  const remaining = settings.usage_display === "remaining";
  const display = t(remaining ? "settings.u.remaining" : "settings.u.used");
  const percent = (used: number) => remaining ? 100 - used : used;
  const usageMenu = menu?.kind === "usage" && menu.compact === compact && (menu.provider
    ? chips.some(chip => chip.provider === menu.provider) : chips.length > 0) ? menu : undefined;
  const portMenu = menu?.kind === "ports" && host?.id === menu.hostId ? menu : undefined;
  useEffect(() => {
    if (menu?.kind === "usage" && !usageMenu || menu?.kind === "ports" && !portMenu) setMenu(undefined);
  }, [menu, usageMenu, portMenu]);
  const awaiting = sessions.filter(({ state }) => state === "needs_permission" || state === "waiting_input");
  const awakeLabel = t("status.p8.awakeLabel", { value: t(`status.p8.awake.${awake}`) });
  const attentionLabel = t("next.status.attention");
  const portsLabel = t("vm22.ports");

  return <footer className="next-status" aria-label={t("statusbar.label")}>
    <div className="status-usage">
      {chips.length ? compact
        ? <button type="button" className="status-segment" aria-haspopup="menu" aria-expanded={!!usageMenu}
            onClick={event => setMenu(usageMenu ? undefined : { kind: "usage", anchor: event.currentTarget, compact })}>
            <Icon name="activity" size={14} /><span>{t("status.usage")}</span>
          </button>
        : chips.map(({ provider, percent: used, level }) => {
            const name = t(`status.provider.${provider}`);
            return <button key={provider} type="button" className="status-segment" aria-haspopup="menu"
              aria-label={`${name} · ${percent(used)}% ${display}`}
              aria-expanded={usageMenu?.provider === provider}
              onClick={event => setMenu(usageMenu?.provider === provider ? undefined : { kind: "usage", anchor: event.currentTarget, provider, compact })}>
              <Icon name={provider} size={14} /><span>{name}</span>
              <span className="status-percent" data-level={level}>{percent(used)}%</span>
            </button>;
          })
      : loaded && showUsage && <button type="button" className="status-segment" onClick={onAccounts}>
          <Icon name="activity" size={14} /><span>{t("next.status.connect")}</span>
        </button>}
    </div>
    <div className="status-middle">
      <button type="button" className="status-segment" aria-label={awakeLabel} title={awakeLabel}
        aria-haspopup="menu" aria-expanded={menu?.kind === "awake"}
        onClick={event => setMenu(menu?.kind === "awake" ? undefined : { kind: "awake", anchor: event.currentTarget })}>
        <Icon name={awake === "off" ? "moon" : "sun"} size={14} />
      </button>
      {settings.show_monitor && <MonitorChips />}
      {host && <button type="button" className="status-segment" aria-label={`${portsLabel} · ${ports.length}`}
        aria-haspopup="menu" aria-expanded={!!portMenu}
        onClick={event => setMenu(portMenu ? undefined : { kind: "ports", anchor: event.currentTarget, hostId: host.id })}>
        <Icon name="link" size={14} /><span>{ports.length}</span>
      </button>}
    </div>
    <button type="button" className="status-segment status-attention" aria-label={t("sidebar.needsYou", { n: awaiting.length })}
      aria-haspopup="menu" aria-expanded={menu?.kind === "attention"}
      onClick={event => setMenu(menu?.kind === "attention" ? undefined : { kind: "attention", anchor: event.currentTarget })}>
      <Icon name="bell" size={14} /><span>{awaiting.length}</span>
    </button>
    {usageMenu && (usageMenu.provider
      ? <UsagePopover provider={usageMenu.provider} anchor={usageMenu.anchor} onClose={() => setMenu(undefined)} />
      : <Menu label={t("status.usage")} anchor={usageMenu.anchor} placement="above" gap={6}
          className="workspace-session-menu" returnFocusOnTab showClippedLabels onClose={() => setMenu(undefined)}
          items={chips.map(({ provider, percent: used }) => ({
            kind: "item", id: provider, icon: provider,
            label: `${t(`status.provider.${provider}`)} · ${percent(used)}% ${display}`, keepOpen: true,
            onSelect: () => setMenu({ ...usageMenu, provider }),
          }))} />)}
    {menu?.kind === "awake" && <Menu label={awakeLabel} anchor={menu.anchor} placement="above" gap={6}
      className="workspace-session-menu" returnFocusOnTab onClose={() => setMenu(undefined)} items={
        (["on", "auto", "off"] as const).map(mode => ({
          kind: "item", id: mode, label: t(`status.p8.awake.${mode}`), checked: mode === awake,
          onSelect: () => {
            if (mode !== awake) void api.settingsSet({ keep_awake: mode }).then(useSettings.getState().set)
              .catch(error => flash(describeError(error)));
          },
        }))
      } />}
    {portMenu && host && <Menu label={portsLabel} anchor={portMenu.anchor} placement="above" gap={6}
      className="workspace-session-menu" returnFocusOnTab showClippedLabels onClose={() => setMenu(undefined)}
      items={ports.length ? ports.map(port => ({
        kind: "item", id: String(port.port), label: t("vm22.openPort", { port: String(port.port) }), description: port.program ?? undefined,
        onSelect: () => void openDevServer(api, host, port.port).catch(error => flash(describeError(error))),
      })) : [{ kind: "head", label: t("vm22.emptyPorts") }]} />}
    {menu?.kind === "attention" && <Menu label={attentionLabel} anchor={menu.anchor} placement="above" align="end" gap={6} heightLimit="32rem"
      className="workspace-session-menu status-attention-menu" returnFocusOnTab showClippedLabels onClose={() => setMenu(undefined)}
      items={awaiting.length ? [
        { kind: "head", label: t("palette.sessions") },
        ...awaiting.map<MenuItem>(session => ({
          kind: "item", id: session.id, label: session.title, description: t(`state.${session.state}`),
          icon: session.state === "needs_permission" ? "alert" : "chat",
          onSelect: () => onSession(session.id),
        })),
      ] : [{ kind: "head", label: t("next.frame.activityEmpty") }]} />}
  </footer>;
}
