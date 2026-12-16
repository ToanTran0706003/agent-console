import type { CSSProperties } from "react";
import { useT } from "../../i18n";
import { Icon } from "../../ui/Icon";
import { SETTINGS_GROUPS, type SettingsPane } from "./registry";
import { SetupGuideNavEntry } from "../onboarding/SetupGuideEntry";

/** `noProjects`: the project list is loaded and empty, so the Projects group says so instead of vanishing like any other empty group. */
export function SettingsNav({ section, onSelect, panes, noProjects = false, next = false }: { section: string; onSelect: (section: string) => void; panes: SettingsPane[]; noProjects?: boolean; next?: boolean }) {
  const t = useT();
  return <nav className="settings-nav" aria-label={t("sidebar.settings")}>
    {!next && panes.some(pane => pane.id === "setup-guide") && <SetupGuideNavEntry active={section === "setup-guide"} onSelect={() => onSelect("setup-guide")} />}
    {SETTINGS_GROUPS.map(group => {
      const items = panes.filter(pane => pane.group === group && (next || pane.id !== "setup-guide"));
      const empty = noProjects && group === "repositories" && !items.length;
      return items.length || empty ? <div className="settings-nav-group" key={group} role="group" aria-label={t(`settings.group.${group}`)}>
        {group !== "start" && group !== "about" && <p className="settings-nav-heading section-label">{t(`settings.group.${group}`)}</p>}
        {empty && <p className="settings-description settings-nav-empty">{t("settings.nav.noProjects")}</p>}
        {items.map(pane => <button key={pane.id} className="settings-nav-item" type="button" aria-label={pane.title ?? t(pane.titleKey)} aria-current={section === pane.id ? "page" : undefined} onClick={() => onSelect(pane.id)}>
          {/* a project is its sidebar tile: same class, same colour (`--project-color`, drawn through projectDisplayColor; none for no colour), first letter only */}
          {pane.monogram ? <span className="mono" style={pane.monogram.color ? { "--project-color": pane.monogram.color } as CSSProperties : undefined} aria-hidden="true">{pane.monogram.letter}</span> : <Icon name={next && pane.id === "setup-guide" ? "sparkles" : pane.icon} />}
          <span>{pane.title ?? t(pane.titleKey)}</span>
        </button>)}
      </div> : null;
    })}
  </nav>;
}
