import { useEffect, useId, useState } from "react";
import { SetupGuideNavEntry, SetupProgressRing } from "../../features/onboarding/SetupGuideEntry";
import { useSetupProgress } from "../../features/onboarding/setupGuide";
import { useT } from "../../i18n";
import { statusKey, useAccounts } from "../../state/accounts";
import { Icon } from "../../ui/Icon";
import { SETTINGS_GROUPS, type SettingsPane } from "../settingsSections";

type Navigation = { section: string; onSelect: (section: string) => void };

/** `noProjects`: the project list is loaded and empty, so the Projects group says so instead of vanishing like any other empty group. */
export function SettingsNav({ section, onSelect, panes, noProjects, next, projectsExpanded, onToggleProjects }: Navigation & {
  panes: SettingsPane[]; noProjects: boolean; next: boolean; projectsExpanded: boolean; onToggleProjects: () => void;
}) {
  const t = useT();
  const projectsId = useId();
  return <nav className="settings-nav" aria-label={t("sidebar.settings")}>
    {!next && panes.some(pane => pane.id === "setup-guide") && <SetupGuideNavEntry active={section === "setup-guide"} onSelect={() => onSelect("setup-guide")} />}
    {SETTINGS_GROUPS.map(group => {
      const items = panes.filter(pane => pane.group === group && pane.id !== "setup-guide" && (!next || pane.id !== "projects"));
      const repositories = group === "repositories";
      const empty = noProjects && repositories && !items.length;
      if (!items.length && !empty) return null;
      const title = t(`settings.group.${group}`);
      const rows = items.map(pane => {
        const label = pane.title ?? t(pane.titleKey);
        return <button key={pane.id} className="settings-nav-item" type="button" aria-label={label} title={next ? pane.title : undefined} aria-current={section === pane.id ? "page" : undefined} onClick={() => onSelect(pane.id)}>
          {/* a project is its sidebar tile: same class, same colour (`--project-color`, drawn through projectDisplayColor; none for no colour), first letter only */}
          {pane.monogram ? <span className="mono" data-project-swatch={pane.monogram.color} aria-hidden="true">{pane.monogram.letter}</span> : <Icon name={pane.icon} />}
          <span>{label}</span>
        </button>;
      });
      return <div className="settings-nav-group" key={group} role="group" aria-label={title}>
        {next && repositories && !empty ? <>
          <button className="settings-nav-item settings-nav-expander" type="button" aria-expanded={projectsExpanded} aria-controls={projectsId} onClick={onToggleProjects}>
            <Icon name="folder" /><span>{title}</span><span className="settings-nav-end"><Icon name={projectsExpanded ? "chevd" : "chevr"} size={12} /></span>
          </button>
          <div className="settings-nav-projects" id={projectsId} hidden={!projectsExpanded}>{projectsExpanded && rows}</div>
        </> : <>
          {group !== "start" && group !== "about" && <p className="settings-nav-heading section-label">{title}</p>}
          {rows}
        </>}
        {empty && <p className="settings-description settings-nav-empty">{t("settings.nav.noProjects")}</p>}
      </div>;
    })}
  </nav>;
}

export function SettingsNavFooter({ section, onSelect, count, showSetup, disabled }: Navigation & {
  count: number | undefined; showSetup: boolean; disabled: boolean;
}) {
  const t = useT();
  const progress = useSetupProgress();
  const [signInChecked, setSignInChecked] = useState(false);
  useEffect(() => {
    if (!showSetup) return;
    let live = true;
    void useAccounts.getState().load().then(() => {
      if (!live) return;
      const { check, list, status } = useAccounts.getState();
      return Promise.all((["claude", "codex"] as const).map(provider => {
        const configDir = list.find(account => account.provider === provider && account.is_default)?.config_dir ?? null;
        const known = status[statusKey(provider, configDir)];
        if (!known || known === "failed") return check(provider, configDir);
      }));
    }).catch(() => undefined).finally(() => { if (live) setSignInChecked(true); });
    return () => { live = false; };
  }, [showSetup]);
  const setupIncomplete = showSetup && signInChecked && progress.done < progress.total;
  if (count === undefined && !setupIncomplete) return null;
  return <div className="settings-nav-footer">
    {count !== undefined && <button className="settings-nav-item" type="button" disabled={disabled}
      aria-current={section === "projects" ? "page" : undefined} onClick={() => onSelect("projects")}>
      <Icon name="folders" /><span>{t("project.settings")}</span>{" "}<span className="settings-nav-end">{count}</span>
    </button>}
    {setupIncomplete && <button className="settings-nav-item" type="button" disabled={disabled}
      aria-label={t("sg.sidebar", { done: progress.done, total: progress.total })}
      aria-current={section === "setup-guide" ? "page" : undefined} onClick={() => onSelect("setup-guide")}>
      <SetupProgressRing done={progress.done} total={progress.total} />
      <span>{t("sg.title")}</span>{" "}<span className="settings-nav-end">{progress.done}/{progress.total}</span>
    </button>}
  </div>;
}
