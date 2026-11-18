import { useT } from "../../i18n";
import { Icon } from "../../ui/Icon";
import { SETTINGS_GROUPS, type SettingsPane } from "./registry";
import { SetupGuideNavEntry } from "../onboarding/SetupGuideEntry";

export function SettingsNav({ section, onSelect, panes }: { section: string; onSelect: (section: string) => void; panes: SettingsPane[] }) {
  const t = useT();
  return <nav className="settings-nav" aria-label={t("sidebar.settings")}>
    {panes.some(pane => pane.id === "setup-guide") && <SetupGuideNavEntry active={section === "setup-guide"} onSelect={() => onSelect("setup-guide")} />}
    {SETTINGS_GROUPS.map(group => {
      const items = panes.filter(pane => pane.group === group && pane.id !== "setup-guide");
      return items.length ? <div className="settings-nav-group" key={group} role="group" aria-label={t(`settings.group.${group}`)}>
        <p className="settings-nav-heading">{t(`settings.group.${group}`)}</p>
        {items.map(pane => <button key={pane.id} className="settings-nav-item" type="button" aria-label={pane.title ?? t(pane.titleKey)} aria-current={section === pane.id ? "page" : undefined} onClick={() => onSelect(pane.id)}><Icon name={pane.icon} /><span>{pane.title ?? t(pane.titleKey)}</span></button>)}
      </div> : null;
    })}
  </nav>;
}
