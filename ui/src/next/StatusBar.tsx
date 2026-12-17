import { useEffect, useState, useSyncExternalStore } from "react";
import type { Provider } from "../bindings/Provider";
import { providerChip } from "../features/statusbar/chips";
import { UsagePopover } from "../features/statusbar/UsagePopover";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { SETTINGS_BLOCK_DEFAULTS } from "../ipc/seed";
import { useSettings } from "../state/settings";
import { useUsage } from "../state/usage";
import { Icon } from "../ui/Icon";
import { Menu } from "../ui/Menu";
import "../features/statusbar/statusbar.css";

type UsageMenu = { anchor: HTMLElement; provider?: Provider; compact: boolean };
const compactUsage = () => window.innerWidth < 560;
function subscribeWidth(update: () => void) {
  window.addEventListener("resize", update);
  return () => window.removeEventListener("resize", update);
}

export function StatusBar({ onAccounts }: { onAccounts: () => void }) {
  const t = useT();
  const api = useApi();
  const settings = useSettings(s => s.settings?.statusbar) ?? SETTINGS_BLOCK_DEFAULTS.statusbar;
  const readings = useUsage(s => s.byKey);
  const compact = useSyncExternalStore(subscribeWidth, compactUsage);
  const [loaded, setLoaded] = useState(false);
  const [menu, setMenu] = useState<UsageMenu>();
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
  const visibleMenu = menu?.compact === compact && (menu.provider
    ? chips.some(chip => chip.provider === menu.provider) : chips.length > 0) ? menu : undefined;
  useEffect(() => {
    if (menu && !visibleMenu) setMenu(undefined);
  }, [menu, visibleMenu]);

  return <footer className="next-status" aria-label={t("statusbar.label")}>
    <div className="status-usage">
      {chips.length ? compact
        ? <button type="button" className="status-segment" aria-haspopup="menu" aria-expanded={!!visibleMenu}
            onClick={event => setMenu(visibleMenu ? undefined : { anchor: event.currentTarget, compact })}>
            <Icon name="activity" size={14} /><span>{t("status.usage")}</span>
          </button>
        : chips.map(({ provider, percent: used, level }) => {
            const name = t(`status.provider.${provider}`);
            return <button key={provider} type="button" className="status-segment" aria-haspopup="menu"
              aria-label={`${name} · ${percent(used)}% ${display}`}
              aria-expanded={visibleMenu?.provider === provider}
              onClick={event => setMenu(visibleMenu?.provider === provider ? undefined : { anchor: event.currentTarget, provider, compact })}>
              <Icon name={provider} size={14} /><span>{name}</span>
              <span className="status-percent" data-level={level}>{percent(used)}%</span>
            </button>;
          })
      : loaded && showUsage && <button type="button" className="status-segment" onClick={onAccounts}>
          <Icon name="activity" size={14} /><span>{t("next.status.connect")}</span>
        </button>}
    </div>
    {visibleMenu && (visibleMenu.provider
      ? <UsagePopover provider={visibleMenu.provider} anchor={visibleMenu.anchor} onClose={() => setMenu(undefined)} />
      : <Menu label={t("status.usage")} anchor={visibleMenu.anchor} placement="above" gap={6}
          className="workspace-session-menu" returnFocusOnTab showClippedLabels onClose={() => setMenu(undefined)}
          items={chips.map(({ provider, percent: used }) => ({
            kind: "item", id: provider, icon: provider,
            label: `${t(`status.provider.${provider}`)} · ${percent(used)}% ${display}`, keepOpen: true,
            onSelect: () => setMenu({ ...visibleMenu, provider }),
          }))} />)}
  </footer>;
}
