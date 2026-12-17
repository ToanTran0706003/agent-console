import { ErrorMessage } from "../ui/ErrorState";
import { createElement, useDeferredValue, useEffect, useEffectEvent, useId, useMemo, useRef, useState } from "react";
import { WindowControls } from "../app/WindowControls";
import type { SettingsPatch } from "../bindings/SettingsPatch";
import { setLanguage, t as translate, useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError, type DescribedError } from "../ipc/errorText";
import { useProjects } from "../state/projects";
import { useSettings } from "../state/settings";
import { applyLoadedSettings, useUi, type SettingsTarget } from "../state/ui";
import { anyOpen } from "../ui/overlay";
import { Icon } from "../ui/Icon";
import { clearFlash, flash } from "../ui/flash";
import { Tooltip } from "../ui/Tooltip";
import { composing, isLocalEscape, matchesHotkey, resolveCombo } from "../ui/hotkeys";
import "../ui/primitives.css";
import { capSettingsQuery, searchSettingsWithRemaining, settingsIndexFor, settingsPanesFor } from "./settings/filter";
import { nextSettingsRegistry, settingsRegistry, type SettingsRegistry } from "./settingsSections";
import { ProjectWriteLock, ProjectsOverview } from "./Projects";
import { SettingsGroup } from "./settings/primitives/SettingsGroup";
import { SettingsNav, SettingsNavFooter } from "./settings/SettingsNav";
import { scrollWithin } from "./settings/scrollWithin";
import { displayCombo, shortcutActions } from "./settings/panes/shortcuts/actions";
import "../ui/settings.css";
import "./Settings.css";
import { SettingsWriteMode, saveSettings, settingsSaveError } from "./settings/saveSettings";

export const SETTINGS_TARGET_HIGHLIGHT_MS = 3000;
const SHORTCUTS_ESCAPE_WINDOW_MS = 2200;
const SHORTCUTS_ESCAPE_HINT = "settings-shortcuts-escape";
const searchAction = shortcutActions.find(action => action.id === "settings.search")!;
const searchCombo = searchAction.defaults[0]!;

export function SettingsPage({ initialSection, next = false, registry = next ? nextSettingsRegistry : settingsRegistry, openMachines, openAccounts, onClose }: {
  initialSection?: string; registry?: SettingsRegistry; next?: boolean;
  openMachines?: () => void; openAccounts?: () => void; onClose?: () => void;
}) {
  const api = useApi(), t = useT();
  const language = useUi(s => s.language);
  const selected = useUi(s => s.settingsSection);
  const target = useUi(s => s.settingsTarget);
  const settings = useSettings(s => s.settings);
  const settingsLoadState = useSettings(s => s.loadState);
  const firstRead = next && !settings;
  const firstReadFailed = firstRead && settingsLoadState === "error";
  const projects = useProjects(s => s.projects);
  const projectsLoaded = useProjects(s => s.loaded);
  const [section, setSection] = useState(initialSection ?? selected ?? "general");
  const [query, setQuery] = useState("");
  const [activeResult, setActiveResult] = useState(-1);
  const [jump, setJump] = useState<(SettingsTarget & { projectRow?: string }) | null>(null);
  const [errors, setErrors] = useState<Record<string, string | DescribedError>>({});
  const [loadError, setLoadError] = useState<string | DescribedError>("");
  const [projectBusy, setProjectBusy] = useState(false);
  const [projectsExpanded, setProjectsExpanded] = useState(true);
  const projectWrite = useRef(false);
  const search = useRef<HTMLInputElement>(null), content = useRef<HTMLDivElement>(null);
  const listId = useId();
  const panes = settingsPanesFor(language, projects, registry);
  const hasOverview = next && registry.projectOverview;
  const missingRepo = section.startsWith("repo-") && !panes.some(p => p.id === section);
  const resolved = next ? (missingRepo && hasOverview ? "projects" : section) :
    section === "projects" || missingRepo ? panes.find(p => p.projectId)?.id ?? section : section;
  const pane = panes.find(p => p.id === resolved) ?? panes.find(p => p.id === "general") ?? panes[0];
  const activeSection = pane?.id ?? section;
  const isOverview = hasOverview && pane?.id === "projects";
  const overviewLoaded = isOverview && projectsLoaded;
  const repoPane = hasOverview && pane?.projectId ? pane : undefined;
  const deferredQuery = useDeferredValue(query);
  const searchPending = query !== deferredQuery;
  const resultsDisabled = next && searchPending;
  const searchIndex = settingsIndexFor(language, panes, registry);
  const { results, remaining } = useMemo(() => searchSettingsWithRemaining(deferredQuery, searchIndex), [deferredQuery, searchIndex]);
  const close = onClose ?? useUi.getState().closeSettings;
  const closeFromKeyboard = useEffectEvent(() => close());
  // Closing brings the shell back without the control that opened Settings (it went with the shell): a focus left on the
  // page goes to the sidebar's Settings entry, not to the top of the page (UI_AUDIT_3 finding 5).
  useEffect(() => () => void requestAnimationFrame(() => {
    if (next || document.activeElement && document.activeElement !== document.body) return;
    document.querySelector<HTMLElement>(`.sidebar .nv[aria-label="${CSS.escape(translate("sidebar.settings"))}"]`)?.focus();
  }), [next]);

  useEffect(() => { if (initialSection) setSection(initialSection); }, [initialSection]);
  useEffect(() => {
    if (next && pane?.projectId) setProjectsExpanded(true);
  }, [next, pane?.projectId, jump]);
  useEffect(() => {
    if (!target || projectBusy) return;
    setSection(target.pane);
    setJump(target);
    useUi.setState({ settingsTarget: null });
  }, [target, projectBusy]);
  useEffect(() => {
    if (!hasOverview || !projectsLoaded || !missingRepo) return;
    setSection("projects");
    setJump({ pane: "projects" });
    useUi.setState({ settingsSection: "projects" });
  }, [hasOverview, projectsLoaded, missingRepo]);
  useEffect(() => {
    let live = true;
    const state = useSettings.getState();
    if (!state.settings && state.loadState === "loading") {
      void state.load(api).catch(e => { if (live && !next) setLoadError(describeError(e)); });
    }
    const projectState = useProjects.getState();
    if (!projectState.loaded) {
      if (hasOverview) {
        if (!projectState.loading && !projectState.error) void projectState.load(api).catch(() => undefined);
      } else void projectState.load(api).catch(e => { if (live) setLoadError(describeError(e)); });
    }
    if (!next && !initialSection && !useUi.getState().settingsTarget) search.current?.focus();
    return () => { live = false; };
  }, [api, initialSection, next, hasOverview]);
  useEffect(() => {
    if (next && !firstRead && !initialSection) search.current?.focus();
  }, [api, firstRead, initialSection, next]);
  useEffect(() => {
    let escapeUntil: number | undefined;
    let escapeTimer: ReturnType<typeof setTimeout> | undefined;
    const clearEscapeHint = () => {
      if (escapeUntil === undefined) return;
      escapeUntil = undefined;
      clearTimeout(escapeTimer);
      clearFlash(SHORTCUTS_ESCAPE_HINT);
    };
    const keydown = (e: KeyboardEvent) => {
      if (e.defaultPrevented || composing(e) || isLocalEscape(e) || anyOpen() || document.querySelector('[role="dialog"], [role="alertdialog"], [role="menu"], [data-settings-key-recorder="armed"], [data-key-recorder-armed="true"]')) return;
      if (firstRead) {
        if (firstReadFailed && e.key === "Escape" && !e.repeat) {
          e.preventDefault();
          e.stopPropagation();
          closeFromKeyboard();
        }
        return;
      }
      if (matchesHotkey(searchCombo, e, searchAction.id)) {
        e.preventDefault(); search.current?.focus(); search.current?.select();
      } else if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        if (projectWrite.current || (next && e.repeat)) return;
        if (query) { setQuery(""); setActiveResult(-1); search.current?.focus(); return; }
        if (next && activeSection === "shortcuts") {
          const now = Date.now();
          const withinWindow = escapeUntil !== undefined && now < escapeUntil;
          clearEscapeHint();
          if (!withinWindow) {
            escapeUntil = now + SHORTCUTS_ESCAPE_WINDOW_MS;
            flash(t("next.settings.escapeAgain"), { key: SHORTCUTS_ESCAPE_HINT });
            escapeTimer = setTimeout(clearEscapeHint, SHORTCUTS_ESCAPE_WINDOW_MS);
            return;
          }
        }
        closeFromKeyboard();
      }
    };
    // Handle Escape before a focused control's tooltip can consume it.
    window.addEventListener("keydown", keydown, true);
    return () => {
      window.removeEventListener("keydown", keydown, true);
      clearEscapeHint();
    };
  }, [query, next, activeSection, t, firstRead, firstReadFailed]);

  useEffect(() => {
    const root = content.current;
    if (!jump || !root || !settings || pane?.id !== (jump.pane === "projects" ? resolved : jump.pane)) return;
    if (!jump.sectionId) {
      root.scrollTo?.({ top: 0 });
      if (isOverview) {
        const openingRow = jump.projectRow ? document.getElementById(`project-row-${jump.projectRow}`) : null;
        const retry = root.querySelector<HTMLButtonElement>("[data-project-retry]:enabled");
        const firstRow = root.querySelector<HTMLButtonElement>(".project-overview-row");
        const add = overviewLoaded ? root.querySelector<HTMLButtonElement>("[data-project-add]") : null;
        (openingRow ?? retry ?? firstRow ?? add)?.focus({ preventScroll: !openingRow });
      } else if (repoPane) root.querySelector<HTMLInputElement>('[id="projects.name"]')?.focus({ preventScroll: true });
      return;
    }
    let highlighted: HTMLElement | undefined;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let frame: number | undefined;
    const find = () => {
      const id = jump.sectionId!;
      const nodes = [...root.querySelectorAll<HTMLElement>("[data-settings-section]")];
      const el = nodes.find(node => id.startsWith("settings-title:") ? node.dataset.settingsSearchTitle === id.slice(15) : node.dataset.settingsSection === id);
      if (!el) return false;
      el.dispatchEvent(new CustomEvent("settings-target-reveal", { bubbles: true, detail: jump }));
      highlighted = el;
      el.classList.add("settings-target-highlight");
      const scroll = () => scrollWithin(root, el, "center");
      scroll();
      const control = [...el.querySelectorAll<HTMLElement>('select, input, textarea, button, [role="switch"], [tabindex]:not([tabindex="-1"])')]
        .find(node => node.tabIndex >= 0 && !node.matches(":disabled, [type=hidden]") && !node.closest("[hidden], [inert]"));
      if (!control) el.tabIndex = -1;
      (control ?? el).focus({ preventScroll: true });
      frame = requestAnimationFrame(scroll);
      timer = setTimeout(() => { el.classList.remove("settings-target-highlight"); }, SETTINGS_TARGET_HIGHLIGHT_MS);
      return true;
    };
    const observer = new MutationObserver(() => { if (!highlighted && find()) observer.disconnect(); });
    if (!find()) observer.observe(root, { subtree: true, childList: true });
    const timeout = setTimeout(() => observer.disconnect(), 5000);
    return () => { observer.disconnect(); clearTimeout(timeout); clearTimeout(timer); if (frame !== undefined) cancelAnimationFrame(frame); highlighted?.classList.remove("settings-target-highlight"); };
  }, [jump, settings !== null, pane?.id, resolved, hasOverview, overviewLoaded]);

  const navigate = (next: string, projectRow?: string) => {
    if (projectWrite.current) return;
    setSection(next); setQuery(""); setActiveResult(-1);
    const projectPage = hasOverview && (next === "projects" || next.startsWith("repo-"));
    setJump(projectPage ? { pane: next, projectRow } : null);
    useUi.setState({ settingsSection: next });
    if (!projectPage) content.current?.scrollTo?.({ top: 0 });
  };
  const lockProject = (busy: boolean) => {
    if (busy && projectWrite.current) return false;
    projectWrite.current = busy;
    setProjectBusy(busy);
    return true;
  };
  // the pane name only when it says something the row title does not (CEO 00:22: no "Terminal / Terminal")
  const paneTitle = (id: string) => { const p = panes.find(x => x.id === id)!; return p.title ?? t(p.titleKey); };
  const pick = (index: number) => {
    if (resultsDisabled) return;
    const result = results[index];
    if (result) useUi.getState().openSettingsTarget({ pane: result.pane, sectionId: result.sectionId });
  };
  const save = async (id: string, patch: SettingsPatch) => {
    try {
      if (next) await saveSettings(api, patch);
      else useSettings.getState().set(await api.settingsSet(patch));
      if (patch.language) setLanguage(patch.language);
      if (patch.theme) useUi.setState({ theme: patch.theme });
      setErrors(e => Object.assign({}, e, { [id]: "" }));
      return true;
    } catch (e) { setErrors(old => Object.assign({}, old, { [id]: next ? settingsSaveError(e) : describeError(e) })); return false; }
  };
  const Component = pane?.Component;
  const pref = settings ? { next, settings, errors, save, visible: () => true, projectId: pane?.projectId } : null;
  const link = next && (pane?.id === "accounts" ? openAccounts : pane?.id === "hosts" ? openMachines : null);
  const navigation = <SettingsNav next={next} section={activeSection} panes={panes} onSelect={navigate}
    projectsExpanded={projectsExpanded} onToggleProjects={() => setProjectsExpanded(expanded => !expanded)}
    noProjects={projectsLoaded && !projects.length && registry.panes.some(p => p.id === "projects")} />;
  return <div className={next ? "settings-page settings-view-shell next-settings" : "settings-page settings-view-shell"}>
    {!firstRead && <aside className="settings-sidebar">
      <div className="settings-back"><button className="btn btn-ghost btn-sm" type="button" disabled={projectBusy} onClick={close}><Icon name="chevl" />{t("settings.back")}</button></div>
      {next && <button className="btn btn-default btn-sm settings-skip" type="button" onClick={() => content.current?.focus()}>{t("next.settings.skipToContent")}</button>}
      <div className="settings-search">
        <Icon name="search" />
        <input ref={search} className="input" type="text" role="combobox" disabled={projectBusy} aria-label={t(next ? "next.settings.find" : "settings.search")} placeholder={t(next ? "next.settings.find" : "settings.search")} aria-autocomplete="list" aria-expanded={!!query} aria-controls={query ? listId : undefined} aria-activedescendant={query && !resultsDisabled && results[activeResult] ? `${listId}-${activeResult}` : undefined}
          value={query} onChange={e => { setQuery(capSettingsQuery(e.target.value)); setActiveResult(-1); }} onKeyDown={e => {
            if (composing(e) || !query) return;
            if (resultsDisabled) {
              if (["ArrowDown", "ArrowUp", "Enter"].includes(e.key)) e.preventDefault();
              return;
            }
            if (e.key === "ArrowDown" || e.key === "ArrowUp") {
              e.preventDefault();
              const count = results.length;
              const next = count ? activeResult < 0 ? e.key === "ArrowDown" ? 0 : count - 1 : (activeResult + (e.key === "ArrowDown" ? 1 : -1) + count) % count : -1;
              setActiveResult(next);
              document.getElementById(`${listId}-${next}`)?.scrollIntoView?.({ block: "nearest" });
            } else if (e.key === "Enter") { e.preventDefault(); pick(activeResult < 0 ? 0 : activeResult); }
          }} />
        {query ? <Tooltip content={t("settings.clearSearch")}><button className="btn btn-ghost btn-icon-xs settings-search-clear" type="button" aria-label={t("settings.clearSearch")} onClick={() => { setQuery(""); setActiveResult(-1); search.current?.focus(); }}><Icon name="x" size={12} /></button></Tooltip> : resolveCombo(searchCombo, searchAction.id)?.slice(0, 1).map(combo => <kbd className="kbd" key={combo} aria-label={displayCombo(combo)}>{displayCombo(combo)}</kbd>)}
      </div>
      {query ? <div className="settings-search-results">
        <div id={listId} role="listbox" aria-label={t("settings.searchResults")} aria-busy={next ? searchPending : undefined}>
          {results.map((result, i) => <button type="button" className="settings-search-result" role="option" key={result.id} id={`${listId}-${i}`}
            disabled={resultsDisabled} aria-selected={!resultsDisabled && i === activeResult}
            onMouseDown={e => e.preventDefault()} onMouseEnter={() => { if (!resultsDisabled) setActiveResult(i); }} onClick={() => pick(i)}><Icon name={result.icon} /><span><b>{result.title}</b>{paneTitle(result.pane) !== result.title && <small>{paneTitle(result.pane)}</small>}</span></button>)}
        </div>
        <div role="status" className="settings-description settings-search-status">{searchPending ? "" :
          !results.length ? t("settings.noMatches") : next && remaining > 0 ? t("next.settings.searchRemaining", { count: remaining }) : ""}</div>
      </div> : hasOverview ? <fieldset className="project-fields" disabled={projectBusy}>{navigation}</fieldset> : navigation}
      {next && <SettingsNavFooter section={activeSection} onSelect={navigate}
        count={hasOverview && panes.some(p => p.id === "projects") ? projects.length : undefined}
        showSetup={!!settings && panes.some(p => p.id === "setup-guide")} disabled={projectBusy} />}
    </aside>}
    <div className="settings-main">
      {/* App.tsx leaves the title bar out while Settings is open, and the window has no native frame: this header is the frame (S-SH-1) */}
      <header className="settings-header" data-tauri-drag-region="deep">
        {firstRead ? <span>{t("sidebar.settings")}</span> : <nav aria-label={t("settings.breadcrumb")}><span>{t("sidebar.settings")}</span><span aria-hidden="true">/</span>
          {repoPane && <><button type="button" className="btn btn-ghost btn-sm project-breadcrumb" disabled={projectBusy} onClick={() => navigate("projects", repoPane.id)}>{t("settings.section.projects")}</button><span aria-hidden="true">/</span></>}
          <span aria-current="page">{pane?.title ?? (pane ? t(pane.titleKey) : "")}</span></nav>}
        <div className="settings-header-actions">
          {!next && <><Tooltip content={t("settings.close")}><button className="btn btn-ghost btn-icon-sm" aria-label={t("settings.close")} type="button" onClick={close}><Icon name="x" /></button></Tooltip>
          <span className="settings-header-sep" aria-hidden="true" /></>}
          <WindowControls />
        </div>
      </header>
      {firstRead ? <div className="settings-first-read">
        {firstReadFailed ? <>
          <p role="alert">{t("next.settings.loadFailed")}</p>
          <div className="settings-first-read-actions">
            <button className="btn btn-outline" type="button" onClick={() => void useSettings.getState().load(api).then(applyLoadedSettings).catch(() => undefined)}>{t("next.frame.retry")}</button>
            <button className="btn btn-ghost" type="button" onClick={close}>{t("settings.back")}</button>
          </div>
        </> : <p role="status">{t("settings.loading")}</p>}
      </div> : <div className={`settings-content${pane?.id === "setup-guide" ? " settings-content-setup-guide" : ""}`} ref={content} tabIndex={next ? -1 : undefined}>
        <div className={`settings-column${pane?.id === "setup-guide" ? " settings-column-setup-guide" : ""}`}>
          {loadError && <div role="alert" className="settings-error"><ErrorMessage error={loadError} /></div>}
          {!settings && settingsLoadState === "loading" && !loadError && <p className="settings-description">{t("settings.loading")}</p>}
          {pane && Component && pref && <section aria-labelledby={`settings-${pane.id}`}>
            <header className="settings-pane-heading"><h2 id={`settings-${pane.id}`}>{pane.title ?? t(pane.id === "accounts" ? "accounts.pageTitle" : pane.titleKey)}</h2>
              {!isOverview && !repoPane && <p className="settings-description">{t(pane.descKey)}</p>}</header>
            {link && <button className="settings-destination" type="button" onClick={link}><Icon name="external-link" size={14} />{t(pane.id === "hosts" ? "next.settings.openMachines" : "next.settings.openAccounts")}</button>}
            {isOverview ? <ProjectsOverview panes={panes} onOpen={navigate} /> : <SettingsWriteMode.Provider value={next}>
              <ProjectWriteLock.Provider value={repoPane ? { busy: projectBusy, lock: lockProject } : null}>
                {createElement(Component, Object.assign({ key: pane.id }, pref))}
                {registry.contributions.filter(c => c.pane === (pane.projectId ? "projects" : pane.id)).map((contribution, i) => <SettingsGroup key={`${contribution.group}-${i}`} title={t(contribution.group)}>{createElement(contribution.Rows, pref)}</SettingsGroup>)}
              </ProjectWriteLock.Provider>
            </SettingsWriteMode.Provider>}
          </section>}
        </div>
      </div>}
    </div>
  </div>;
}
