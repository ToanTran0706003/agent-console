import { useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import type { Project } from "../bindings/Project";
import type { Session } from "../bindings/Session";
import { workspaceKey } from "../features/sidebar/worktreeGroups";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { useHosts } from "../state/hosts";
import { useProjects } from "../state/projects";
import { useSessions } from "../state/sessions";
import { useUi } from "../state/ui";
import { composing } from "../ui/hotkeys";
import { Icon } from "../ui/Icon";
import { Menu } from "../ui/Menu";
import { StateGlyph } from "../ui/StateGlyph";
import { Tooltip } from "../ui/Tooltip";
import type { CreationTarget } from "./Pane";
import { ProviderMark } from "./ProviderMark";
import type { Action } from "./shortcuts";

export const listId = "workspace-list";
export type PendingCreation = { projectId: string; title: string; target: CreationTarget };
export type SessionListActions = {
  onSelect: (id: string) => void;
  sessionActions: (session: Session) => Action[];
};

export function useSessionRows({ onSelect, sessionActions }: SessionListActions, active: boolean, pendingCurrent = false) {
  const t = useT();
  const current = useUi(s => s.currentSessionId);
  const sessions = useSessions(s => s.byId);
  const nav = useRef<HTMLElement>(null);
  const focused = useRef<string>(undefined);
  const [menu, setMenu] = useState<{ id: string; anchor: HTMLButtonElement }>();
  const buttons = () => Array.from(nav.current?.querySelectorAll<HTMLButtonElement>("button[data-session]") ?? []);
  function updateTabStop() {
    const rows = buttons();
    const stop = rows.find(row => row.dataset.session === focused.current)
      ?? rows.find(row => row.getAttribute("aria-current") === "true") ?? rows[0];
    rows.forEach(row => { row.tabIndex = row === stop ? 0 : -1; });
  }
  useLayoutEffect(updateTabStop);
  useEffect(() => { if (!active) setMenu(undefined); }, [active]);

  function rowKey(event: KeyboardEvent<HTMLButtonElement>, id: string) {
    if (composing(event)) return;
    if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) {
      event.preventDefault();
      setMenu({ id, anchor: event.currentTarget });
      return;
    }
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key)) return;
    const rows = buttons();
    const index = rows.indexOf(event.currentTarget);
    const next = event.key === "Home" ? 0 : event.key === "End" ? rows.length - 1
      : (index + (event.key === "ArrowDown" ? 1 : -1) + rows.length) % rows.length;
    event.preventDefault();
    rows[next]?.focus();
  }

  function row(s: Session, showActions = true) {
    const label = t("next.frame.actionsFor", { name: s.title });
    const state = t("state." + s.state);
    return <div className="workspace-agent" key={s.id}>
      <button type="button" data-session={s.id} className="session-row" aria-haspopup="menu"
        aria-expanded={menu?.id === s.id && menu.anchor.dataset.session === s.id}
        aria-label={s.title} aria-current={s.id === current && !pendingCurrent} title={s.title + " · " + state}
        onFocus={() => { focused.current = s.id; updateTabStop(); }}
        onClick={() => { setMenu(undefined); onSelect(s.id); }}
        onContextMenu={event => { event.preventDefault(); setMenu({ id: s.id, anchor: event.currentTarget }); }}
        onKeyDown={event => rowKey(event, s.id)}>
        <span className="indicator" data-state={s.state} role="img" aria-label={state} />
        <span>{s.title}</span><ProviderMark agent={s.agent} />
      </button>
      {showActions && <Tooltip content={label} side="right" dismissOnEscape={false}>
        <button type="button" className="sidebar-item-actions" aria-label={label} aria-haspopup="menu"
          aria-expanded={menu?.id === s.id && menu.anchor.dataset.session === undefined}
          onClick={event => setMenu(menu?.anchor === event.currentTarget ? undefined : { id: s.id, anchor: event.currentTarget })}>
          <Icon name="dots" size={14} />
        </button>
      </Tooltip>}
    </div>;
  }

  const session = menu && sessions[menu.id];
  const popup = menu && session && <Menu key={menu.id} anchor={menu.anchor} label={session.title}
    className="workspace-session-menu" returnFocusOnTab onClose={() => setMenu(undefined)}
    items={sessionActions(session).map(action => ({
      kind: "item", id: action.id, icon: action.icon, label: action.label, danger: action.id === "delete-session",
      disabled: !!action.reason, onSelect: action.run,
    }))} />;
  return { nav, row, popup };
}

export function useWorkspaceStatus() {
  const api = useApi();
  const t = useT();
  const projects = useProjects();
  const sessions = useSessions();
  const hosts = useHosts();
  const stores = [projects, sessions, hosts];
  const failed = stores.filter(store => store.error);
  const retryable = failed.filter(store => !store.loading);
  const loading = stores.some(store => store.loading);
  const status = failed.length ? <div className="workspace-error" role="alert">
    <span title={t("next.frame.failed")}>{t("next.frame.failed")}</span>
    <button type="button" className="btn btn-ghost" disabled={!retryable.length} aria-busy={!retryable.length}
      onClick={() => retryable.forEach(store => void store.load(api).catch(() => undefined))}>{t("next.frame.retry")}</button>
  </div> : loading ? <div className="workspace-status" role="status" aria-busy="true">{t("next.frame.loading")}</div> : null;
  const refresh = () => [projects, sessions].forEach(store => void store.load(api).catch(() => undefined));
  return { projects: projects.projects, sessions: Object.values(sessions.byId), hosts: hosts.hosts, status, refresh };
}

const workspaceGroups = ["none", "project"] as const;

export function WorkspaceList({ active, start, search, actions, pendingCreation, pendingCurrent,
  revealPending, openProjectSettings }: {
  active: boolean; start: Action; search: Action; pendingCreation?: PendingCreation;
  actions: SessionListActions;
  pendingCurrent: boolean; revealPending: () => void;
  openProjectSettings: (projectId: string, anchor: HTMLButtonElement) => void;
}) {
  const t = useT();
  const { projects, sessions, hosts, status, refresh } = useWorkspaceStatus();
  const current = useUi(s => s.currentSessionId);
  const { nav, row, popup } = useSessionRows(actions, active, pendingCurrent);
  const [collapsed, setCollapsed] = useState<string[]>([]);
  const [collapsedCards, setCollapsedCards] = useState<string[]>([]);
  const [groupBy, setGroupBy] = useState<typeof workspaceGroups[number]>("project");
  const [showHidden, setShowHidden] = useState(false);
  const [optionsOpen, setOptionsOpen] = useState(false);
  const [projectMenu, setProjectMenu] = useState<{ project: Project; anchor: HTMLButtonElement }>();
  const optionsButton = useRef<HTMLButtonElement>(null);
  const hiddenListId = useId();
  const pendingStatusId = useId();
  const pendingProjectId = pendingCreation?.projectId;
  useEffect(() => {
    if (pendingProjectId) setCollapsed(ids => ids.includes(pendingProjectId) ? ids.filter(id => id !== pendingProjectId) : ids);
  }, [pendingProjectId]);
  useEffect(() => {
    if (active) return;
    setOptionsOpen(false);
    setProjectMenu(undefined);
  }, [active]);
  if (!active) return null;
  const visibleProjects = projects.filter(p => !p.hidden);
  const hiddenProjects = projects.filter(p => p.hidden);
  const grouped = groupBy === "project";
  const label = t(grouped ? "next.frame.projects" : "next.frame.workspaces");
  const folderIds = new Set(projects.filter(p => p.kind === "folder").map(p => p.id));
  const cardsByProject = new Map(projects.map(project => [project.id, new Map<string, Session[]>()]));
  for (const session of sessions) {
    const cards = cardsByProject.get(session.project_id);
    if (!cards) continue;
    const key = workspaceKey(session, folderIds);
    const members = cards.get(key);
    if (members) members.push(session);
    else cards.set(key, [session]);
  }
  const empty = !pendingCreation && !visibleProjects.some(p => cardsByProject.get(p.id)!.size);
  function collapseAll() {
    if (grouped) setCollapsed(visibleProjects.map(p => p.id));
    else setCollapsedCards(visibleProjects.flatMap(p => Array.from(cardsByProject.get(p.id)!.keys())));
  }
  const workspaceCards = (project: Project) => [pendingCreation?.projectId === project.id &&
    <button type="button" key="creating" className="session-row pending-session-row" aria-current={pendingCurrent}
      aria-label={pendingCreation.title} aria-describedby={pendingStatusId} title={pendingCreation.title} onClick={revealPending}>
      <StateGlyph visual="work" size={12} />
      <span><strong>{pendingCreation.title}</strong><small id={pendingStatusId}>{t("next.create.creating")}</small></span>
    </button>, ...Array.from(cardsByProject.get(project.id)!, ([key, members]) => {
    const first = members[0]!;
    const worktree = first.worktree;
    const title = worktree?.branch ?? (project.kind === "folder" ? project.name : undefined);
    const hostName = hosts.find(host => host.id === first.host_id)?.name ?? first.host_id;
    const showHost = !worktree || first.host_id !== "local";
    const open = !title || !collapsedCards.includes(key);
    const facts = [
      [t("details.project"), project.name],
      [t("details.repo"), project.repos.find(repo => repo.id === worktree?.repo_id)?.name],
      [t("details.branch"), worktree?.branch],
      [t("details.base"), worktree?.base_ref],
      [t("details.host"), hostName],
      [t(worktree ? "details.worktree" : "next.frame.folderPath"), worktree?.path ?? project.root_path],
    ];
    return <div key={key} className="workspace-card" role="group" aria-label={title ?? first.title}
      data-current={members.some(session => session.id === current)}>
      {title && <Tooltip side="right" content={<div className="workspace-facts">
        {facts.map(([name, value]) => value && <div key={name}><strong>{name}</strong><span>{value}</span></div>)}
      </div>}>
        <button type="button" className="workspace-card-heading" aria-label={title} aria-expanded={open}
          onClick={() => setCollapsedCards(keys => open ? [...keys, key] : keys.filter(item => item !== key))}>
          <Icon name="chevd" size={12} />
          <Icon name={worktree ? "branch" : "folder"} size={14} />
          <span>{title}</span>
          {showHost && <small title={hostName}>{hostName}</small>}
        </button>
      </Tooltip>}
      {open && members.map(s => row(s))}
    </div>;
  })];
  const projectSection = (project: Project, hidden = false) => {
    const hasCards = cardsByProject.get(project.id)!.size > 0 || pendingProjectId === project.id;
    const open = hidden || !collapsed.includes(project.id);
    const actions = t("next.frame.actionsFor", { name: project.name });
    return <section key={project.id} aria-label={project.name}>
      <div className="workspace-project-header">
        {hasCards && !hidden ? <button type="button" className="project-row" aria-expanded={open} title={project.name}
          onClick={() => setCollapsed(ids => open ? [...ids, project.id] : ids.filter(id => id !== project.id))}>
          <Icon name="chevd" size={14} /><span>{project.name}</span>
        </button> : <h2 className="project-row" title={project.name}><span>{project.name}</span></h2>}
        <Tooltip content={actions} side="right" dismissOnEscape={false}>
          <button type="button" className="sidebar-item-actions" aria-label={actions} aria-haspopup="menu"
            aria-expanded={projectMenu?.project.id === project.id}
            onClick={event => setProjectMenu(projectMenu?.project.id === project.id ? undefined : { project, anchor: event.currentTarget })}>
            <Icon name="dots" size={14} />
          </button>
        </Tooltip>
      </div>
      {open && workspaceCards(project)}
    </section>;
  };
  return <nav ref={nav} id={listId} className="project-list" aria-label={label}>
    {popup}
    {projectMenu && <Menu anchor={projectMenu.anchor} label={projectMenu.project.name}
      className="workspace-session-menu" returnFocusOnTab onClose={() => setProjectMenu(undefined)}
      items={[{ kind: "item", id: "project-settings", icon: "gear", label: t("next.frame.projectSettings"),
        onSelect: () => openProjectSettings(projectMenu.project.id, projectMenu.anchor) }]} />}
    <div className="workspace-controls">
      <button type="button" className="workspace-search" onClick={search.run}>
        <Icon name={search.icon!} size={14} />{search.label}
      </button>
      <div className="workspace-header">
        <h2>{label}</h2>
        <button type="button" className="workspace-options-trigger" ref={optionsButton} title={t("sidebar.options")}
          aria-label={t("sidebar.options")} aria-haspopup="menu" aria-expanded={optionsOpen}
          onClick={() => setOptionsOpen(!optionsOpen)}><Icon name="sliders" size={14} /></button>
        <button type="button" title={start.reason ?? start.label} aria-label={start.label} disabled={!!start.reason}
          onClick={start.run}><Icon name={start.icon!} /></button>
        {optionsOpen && optionsButton.current && <Menu anchor={optionsButton.current} align="end"
          label={t("sidebar.options")} className="workspace-options" returnFocusOnTab onClose={() => setOptionsOpen(false)}
          items={[
            { kind: "head", label: t("sidebar.groupBy") },
            ...workspaceGroups.map(value => ({
              kind: "item" as const, id: value, label: t(value === "project" ? "sidebar.groupProject" : "sidebar.groupNone"),
              checked: value === groupBy, onSelect: () => setGroupBy(value),
            })),
            { kind: "item", id: "collapse-all", label: t("files.collapseAll"), onSelect: collapseAll },
          ]} />}
      </div>
    </div>
    {status}
    <div className="sidebar-scroll">
      {!status && empty && <div className="empty-list">{t("sidebar.noSessions")}
        <button type="button" onClick={refresh}>{t("changes.refresh")}</button>
      </div>}
      {grouped ? visibleProjects.map(p => projectSection(p)) : visibleProjects.flatMap(workspaceCards)}
    </div>
    {hiddenProjects.length > 0 && <div className="hidden-workspaces">
      <button type="button" className="project-row" aria-expanded={showHidden} aria-controls={hiddenListId}
        onClick={() => setShowHidden(!showHidden)}>
        <span>{t("next.frame.hiddenProjects", { n: hiddenProjects.length })}</span><Icon name="chevd" size={14} />
      </button>
      <div id={hiddenListId} hidden={!showHidden}>
        {showHidden && hiddenProjects.map(p => projectSection(p, true))}
      </div>
    </div>}
  </nav>;
}
