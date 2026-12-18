import { useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import type { Project } from "../bindings/Project";
import type { Session } from "../bindings/Session";
import type { TranscriptItem } from "../bindings/TranscriptItem";
import { ROLLUP, workspaceKey } from "../features/sidebar/worktreeGroups";
import { statusVisual } from "../features/sidebar/status";
import { projectDisplayColor, projectSwatchName } from "../features/sidebar/colors";
import { callLabel } from "../features/chat/ToolRunGroup";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { useHosts } from "../state/hosts";
import { useMonitor } from "../state/monitor";
import { useProjects } from "../state/projects";
import { useSessions } from "../state/sessions";
import { useTranscript } from "../state/transcript";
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
export type PendingCreation = { projectId: string; hostId: string | null; title: string; target: CreationTarget };
export type SessionListActions = {
  onSelect: (id: string) => void;
  sessionActions: (session: Session) => Action[];
};

export function useSessionRows({ onSelect, sessionActions }: SessionListActions, active: boolean, current: string | null, pendingCurrent = false) {
  const t = useT();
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

  function actionButton(s: Session) {
    const label = t("next.frame.actionsFor", { name: s.title });
    return <Tooltip content={label} side="right" dismissOnEscape={false}>
      <button type="button" className="sidebar-item-actions" aria-label={label} aria-haspopup="menu"
        aria-expanded={menu?.id === s.id && menu.anchor.dataset.session === undefined}
        onClick={event => setMenu(menu?.anchor === event.currentTarget ? undefined : { id: s.id, anchor: event.currentTarget })}>
        <Icon name="dots" size={14} />
      </button>
    </Tooltip>;
  }
  function row(s: Session, showActions = true, activity?: { text: string; attention: boolean }) {
    const state = t("state." + s.state);
    return <div className="workspace-agent" key={s.id}>
      <button type="button" data-session={s.id} className="session-row" aria-haspopup="menu"
        aria-expanded={menu?.id === s.id && menu.anchor.dataset.session === s.id}
        aria-label={s.title} aria-current={s.id === current && !pendingCurrent} title={s.title + " · " + state}
        onFocus={() => { focused.current = s.id; updateTabStop(); }}
        onClick={() => { setMenu(undefined); onSelect(s.id); }}
        onContextMenu={event => { event.preventDefault(); setMenu({ id: s.id, anchor: event.currentTarget }); }}
        onKeyDown={event => rowKey(event, s.id)}>
        {activity ? <><ProviderMark agent={s.agent} /><span data-attention={activity.attention} title={activity.text}>{activity.text}</span></>
          : <><span className="indicator" data-state={s.state} role="img" aria-label={state} /><span>{s.title}</span><ProviderMark agent={s.agent} /></>}
      </button>
      {showActions && actionButton(s)}
    </div>;
  }

  const session = menu && sessions[menu.id];
  const popup = menu && session && <Menu key={menu.id} anchor={menu.anchor} label={session.title}
    className="workspace-session-menu" showClippedLabels returnFocusOnTab onClose={() => setMenu(undefined)}
    items={sessionActions(session).map(action => ({
      kind: "item", id: action.id, icon: action.icon, label: action.label, danger: action.id === "delete-session",
      disabled: !!action.reason, onSelect: action.run,
    }))} />;
  return { nav, row, popup, actionButton };
}

function sessionActivity(session: Session, items: TranscriptItem[] | undefined, t: ReturnType<typeof useT>): { text: string; attention: boolean; fallback?: boolean } {
  const waiting = session.state === "needs_permission" || session.state === "waiting_input";
  if (waiting) {
    const resolved = new Set<string>();
    for (let index = (items?.length ?? 0) - 1; index >= 0; index--) {
      const { event } = items![index]!;
      if (event.type === "question_resolved") resolved.add(`question:${event.request_id}`);
      if (event.type === "permission_resolved") resolved.add(`permission:${event.request_id}`);
      if (event.type === "question_asked" && !resolved.has(`question:${event.request_id}`)) {
        const question = event.questions[0]?.question;
        return { text: question || t("needs.title"), attention: true, fallback: !question };
      }
      if (event.type === "permission_requested" && !resolved.has(`permission:${event.request_id}`)) {
        const label = callLabel(event.tool, event.input, t);
        return { text: event.reason || [label.verb, label.target].filter(Boolean).join(" "), attention: true };
      }
    }
    if (statusVisual(session) === "attention") return { text: t("needs.title"), attention: true, fallback: true };
  }
  if (session.state === "working") {
    const finished = new Set<string>();
    for (let index = (items?.length ?? 0) - 1; index >= 0; index--) {
      const { event } = items![index]!;
      if (["turn_completed", "session_started", "error", "exited"].includes(event.type)) break;
      if (event.type === "tool_finished") finished.add(event.id);
      if (event.type === "tool_started" && !finished.has(event.id)) {
        const label = callLabel(event.name, event.input, t);
        return { text: [label.verb, label.target].filter(Boolean).join(" "), attention: false };
      }
    }
  }
  return { text: t("state." + session.state), attention: false };
}

function relativeTime(iso: string, language: string, t: ReturnType<typeof useT>) {
  const minutes = Math.round((Date.parse(iso) - Date.now()) / 60000);
  if (!Number.isFinite(minutes)) return { compact: "", full: "" };
  const age = Math.abs(minutes);
  const unit = age < 60 ? "minute" : age < 1440 ? "hour" : "day";
  const value = unit === "minute" ? minutes : Math.round(minutes / (unit === "hour" ? 60 : 1440));
  return {
    compact: age === 0 ? t("next.sidebar.time.now") : t(`next.sidebar.time.${unit}`, { n: Math.abs(value) }),
    full: new Intl.RelativeTimeFormat(language, { numeric: "auto", style: "long" }).format(value, unit),
  };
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
const projectKey = (projectId: string, hostId?: string) => hostId ? `${projectId}\0${hostId}` : projectId;

export function WorkspaceList({ active, currentId, start, add, startProject, actions, pendingCreation, pendingCurrent,
  revealPending, openProjectSettings }: {
  active: boolean; start: Action; add: Action; startProject: (projectId: string) => void; pendingCreation?: PendingCreation;
  currentId: string | null;
  actions: SessionListActions;
  pendingCurrent: boolean; revealPending: () => void;
  openProjectSettings: (projectId: string, anchor: HTMLButtonElement) => void;
}) {
  const t = useT();
  const language = useUi(s => s.language);
  const transcripts = useTranscript(s => s.bySession);
  const snapshots = useMonitor(s => s.snapshots);
  const { projects, sessions, hosts, status, refresh } = useWorkspaceStatus();
  const { nav, row, popup, actionButton } = useSessionRows(actions, active, currentId, pendingCurrent);
  const [collapsed, setCollapsed] = useState<string[]>([]);
  const [collapsedCards, setCollapsedCards] = useState<string[]>([]);
  const [collapsedMachines, setCollapsedMachines] = useState<string[]>([]);
  const [listOpen, setListOpen] = useState(true);
  const [groupBy, setGroupBy] = useState<typeof workspaceGroups[number]>("project");
  const [showHidden, setShowHidden] = useState(false);
  const [optionsOpen, setOptionsOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [projectMenu, setProjectMenu] = useState<{ key: string; project: Project; anchor: HTMLButtonElement }>();
  const optionsButton = useRef<HTMLButtonElement>(null);
  const optionsPanel = useRef<HTMLDivElement>(null);
  const searchInput = useRef<HTMLInputElement>(null);
  const hiddenListId = useId();
  const pendingStatusId = useId();
  const pendingProjectId = pendingCreation?.projectId;
  useEffect(() => {
    if (!pendingProjectId) return;
    setCollapsed(ids => ids.filter(id => id !== pendingProjectId && id !== projectKey(pendingProjectId, pendingCreation?.hostId ?? undefined)));
    setCollapsedMachines(ids => ids.filter(id => id !== pendingCreation?.hostId));
    setListOpen(true);
  }, [pendingProjectId, pendingCreation?.hostId]);
  useEffect(() => {
    if (active) return;
    setOptionsOpen(false);
    setProjectMenu(undefined);
  }, [active]);
  useEffect(() => {
    if (!optionsOpen) return;
    searchInput.current?.focus();
    function outside(event: PointerEvent) {
      const target = event.target as Node;
      if (!optionsPanel.current?.contains(target) && !optionsButton.current?.contains(target)) setOptionsOpen(false);
    }
    document.addEventListener("pointerdown", outside);
    return () => document.removeEventListener("pointerdown", outside);
  }, [optionsOpen]);
  if (!active) return null;
  const visibleProjects = projects.filter(p => !p.hidden);
  const hiddenProjects = projects.filter(p => p.hidden);
  const visibleIds = new Set(visibleProjects.map(p => p.id));
  const visibleSessions = sessions.filter(s => visibleIds.has(s.project_id));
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
  const machineIds = [...new Set(visibleSessions.map(session => session.host_id))];
  const multiMachine = machineIds.length > 1;
  if (multiMachine && pendingCreation?.hostId && !machineIds.includes(pendingCreation.hostId)) machineIds.push(pendingCreation.hostId);
  const term = query.trim().toLocaleLowerCase();
  const filterLabel = t("next.sidebar.filterDisplay");
  function closeOptions() {
    setOptionsOpen(false);
    optionsButton.current?.focus();
  }
  function collapseAll() {
    if (grouped) setCollapsed(visibleProjects.flatMap(p => multiMachine ? machineIds.map(id => projectKey(p.id, id)) : [p.id]));
    else setCollapsedCards(visibleProjects.flatMap(p => Array.from(cardsByProject.get(p.id)!.keys())));
  }
  const cardsFor = (project: Project, hostId?: string) => Array.from(cardsByProject.get(project.id)!).filter(([, members]) =>
    (!hostId || members[0]!.host_id === hostId) && (!term || [project.name, ...members.flatMap(s => [s.title, s.worktree?.branch ?? ""])].some(value => value.toLocaleLowerCase().includes(term))));
  const pendingHost = pendingCreation?.hostId ?? machineIds[0];
  const hasPending = (project: Project, hostId?: string) => pendingProjectId === project.id && (!hostId || hostId === pendingHost);
  const workspaceCards = (project: Project, hostId?: string) => [hasPending(project, hostId) && pendingCreation &&
    <button type="button" key="creating" className="session-row pending-session-row" aria-current={pendingCurrent}
      aria-label={pendingCreation.title} aria-describedby={pendingStatusId} title={pendingCreation.title} onClick={revealPending}>
      <StateGlyph visual="work" size={12} />
      <span><strong>{pendingCreation.title}</strong><small id={pendingStatusId}>{t("next.create.creating")}</small></span>
    </button>, ...cardsFor(project, hostId).map(([key, members]) => {
    const first = members[0]!;
    const worktree = first.worktree;
    const title = first.title;
    const hostName = hosts.find(host => host.id === first.host_id)?.name ?? first.host_id;
    const open = !!term || !collapsedCards.includes(key);
    const activities = members.map(s => sessionActivity(s, transcripts[s.id], t));
    const fallbackIndex = activities.some(activity => activity.attention && !activity.fallback)
      ? -1 : activities.findIndex(activity => activity.fallback);
    const visuals = members.map((s, index) => activities[index]!.attention ? "attention" : statusVisual(s));
    const visual = ROLLUP.find(value => visuals.includes(value)) ?? "idle";
    const menuSession = members.find(s => s.id === currentId) ?? first;
    const latest = members.reduce((a, b) => Date.parse(a.updated_at) >= Date.parse(b.updated_at) ? a : b);
    const time = relativeTime(latest.updated_at, language, t);
    const facts = [
      [t("details.project"), project.name],
      [t("details.repo"), project.repos.find(repo => repo.id === worktree?.repo_id)?.name],
      [t("details.branch"), worktree?.branch],
      [t("details.base"), worktree?.base_ref],
      [t("details.host"), hostName],
      [t(worktree ? "details.worktree" : "next.frame.folderPath"), worktree?.path ?? project.root_path],
    ];
    return <div key={key} className="workspace-card" role="group" aria-label={title}
      data-current={!pendingCurrent && members.some(session => session.id === currentId)} data-visual={visual}>
      <div className="workspace-title-row"><Tooltip side="right" content={<div className="workspace-facts">
        <strong>{title}</strong>
        {facts.map(([name, value]) => value && <div key={name}><strong>{name}</strong><span>{value}</span></div>)}
      </div>}>
        <button type="button" className="workspace-card-heading" aria-label={t("next.sidebar.toggleCard", { name: title })} aria-expanded={open} aria-disabled={!!term}
          onClick={() => { if (!term) setCollapsedCards(keys => open ? [...keys, key] : keys.filter(item => item !== key)); }}>
          <span className="workspace-state-dot" data-visual={visual} role="img" aria-label={visual === "attention" ? t("needs.title") : t("state." + members[visuals.indexOf(visual)]!.state)} />
          <span>{title}</span>
        </button>
      </Tooltip><div className="workspace-title-end"><time dateTime={latest.updated_at} title={time.full}>{time.compact}</time>{actionButton(menuSession)}</div></div>
      {open && members.map((s, index) => {
        const activity = activities[index]!;
        return row(s, s.id !== menuSession.id, activity.fallback && index !== fallbackIndex
          ? { text: s.title === title ? t("state." + s.state) : s.title, attention: false } : activity);
      })}
      {open && worktree && <div className="workspace-branch" title={worktree.branch}><Icon name="branch" size={12} /><span>{worktree.branch}</span></div>}
    </div>;
  })];
  const projectSection = (project: Project, hidden = false, hostId?: string) => {
    const hasCards = cardsFor(project, hostId).length > 0 || hasPending(project, hostId);
    if ((hostId && !hasCards && (cardsByProject.get(project.id)!.size > 0 || hostId !== machineIds[0])) || (term && !hasCards)) return null;
    const key = projectKey(project.id, hostId);
    const open = hidden || !!term || !collapsed.includes(key);
    const actions = t("next.frame.actionsFor", { name: project.name });
    const mark = <span className="workspace-project-mark" data-project-swatch={projectSwatchName(projectDisplayColor(project.color))} aria-hidden="true">
      {[...project.name.trim()][0]?.toLocaleUpperCase(language) || "P"}</span>;
    return <section key={key} aria-label={project.name}>
      <div className="workspace-project-header">
        {hasCards && !hidden ? <button type="button" className="project-row" aria-expanded={open} aria-disabled={!!term} title={project.name}
          onClick={() => { if (!term) setCollapsed(ids => open ? [...ids, key] : ids.filter(id => id !== key)); }}>
          <Icon name="chevd" size={14} />{mark}<span>{project.name}</span>
        </button> : <h2 className="project-row" title={project.name}>{mark}<span>{project.name}</span></h2>}
        {!hidden && <Tooltip content={t("next.sidebar.createIn", { name: project.name })} side="right">
          <button type="button" className="sidebar-item-actions project-add" aria-label={t("next.sidebar.createIn", { name: project.name })}
            disabled={!!start.reason} onClick={() => startProject(project.id)}><Icon name="plus" size={14} /></button>
        </Tooltip>}
        <Tooltip content={actions} side="right" dismissOnEscape={false}>
          <button type="button" className="sidebar-item-actions" aria-label={actions} aria-haspopup="menu"
            aria-expanded={projectMenu?.key === key}
            onClick={event => setProjectMenu(projectMenu?.key === key ? undefined : { key, project, anchor: event.currentTarget })}>
            <Icon name="dots" size={14} />
          </button>
        </Tooltip>
      </div>
      {open && workspaceCards(project, hostId)}
    </section>;
  };
  const visibleSections = (hostId?: string) => grouped ? visibleProjects.map(p => projectSection(p, false, hostId)) : visibleProjects.flatMap(p => workspaceCards(p, hostId));
  const machineSection = (hostId: string) => {
    const host = hosts.find(h => h.id === hostId);
    if (term && !visibleProjects.some(p => cardsFor(p, hostId).length || hasPending(p, hostId))) return null;
    const members = visibleSessions.filter(s => s.host_id === hostId);
    const open = !!term || !collapsedMachines.includes(hostId);
    const state = snapshots[hostId]?.state;
    const connection = host?.kind === "ssh" || host?.kind === "wsl"
      ? !host.enabled || host.ssh_checked === false || state === "stopped" || state === "unreachable" ? "disconnected"
      : state === "running" ? "connected"
      : members.some(s => s.reconnect || s.state === "starting") ? "connecting"
      : members.length > 0 && members.every(s => s.state === "disconnected") ? "disconnected" : "connected" : undefined;
    const name = host?.name ?? hostId;
    const connectionLabel = connection && connection !== "connected" ? t("next.sidebar." + connection) : undefined;
    const workspaceCount = new Set(members.map(s => workspaceKey(s, folderIds))).size;
    return <div className="workspace-machine" key={hostId}>
      <button type="button" className="machine-heading" aria-label={[name, connectionLabel, t("next.sidebar.workspaceCount", { n: workspaceCount })].filter(Boolean).join(" · ")}
        aria-expanded={open} aria-disabled={!!term} onClick={() => { if (!term) setCollapsedMachines(ids => open ? [...ids, hostId] : ids.filter(id => id !== hostId)); }}>
        <Icon name="chevd" size={14} /><Icon name={host?.kind === "local" ? "monitor" : "server"} size={16} />
        <span>{name}</span>{connectionLabel && <small>{connectionLabel}</small>}<small>{workspaceCount}</small>
      </button>
      {open && <div className="machine-projects">{visibleSections(hostId)}</div>}
    </div>;
  };
  return <nav ref={nav} id={listId} className="project-list" aria-label={label}>
    {popup}
    {projectMenu && <Menu anchor={projectMenu.anchor} label={projectMenu.project.name}
      className="workspace-session-menu" showClippedLabels returnFocusOnTab onClose={() => setProjectMenu(undefined)}
      items={[{ kind: "item", id: "project-settings", icon: "gear", label: t("next.frame.projectSettings"),
        onSelect: () => openProjectSettings(projectMenu.project.id, projectMenu.anchor) }]} />}
    <div className="workspace-controls" onBlur={event => {
      if (optionsOpen && !event.currentTarget.contains(event.relatedTarget)) setOptionsOpen(false);
    }} onKeyDown={event => {
      if (optionsOpen && event.key === "Escape" && !composing(event)) { event.stopPropagation(); closeOptions(); }
    }}>
      <div className="workspace-header">
        <h2><button type="button" className="workspace-fold" aria-expanded={listOpen} onClick={() => setListOpen(!listOpen)}>
          <Icon name="chevd" size={12} />{label}</button></h2>
        <Tooltip content={filterLabel} side="right" dismissOnEscape={false}>
          <button type="button" className="workspace-options-trigger" ref={optionsButton} data-filtered={!!term}
            aria-label={filterLabel} aria-haspopup="dialog" aria-expanded={optionsOpen}
            onClick={() => setOptionsOpen(!optionsOpen)}>
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinejoin="round" aria-hidden="true"><path d="M3 4h18l-7 8v7l-4 2v-9Z" /></svg>
          </button>
        </Tooltip>
        <Tooltip content={start.reason ?? `${start.label} · Ctrl+N`} side="right">
          <button type="button" aria-label={start.label} title={start.reason ?? `${start.label} · Ctrl+N`} disabled={!!start.reason}
            onClick={start.run}><Icon name={start.icon!} /></button>
        </Tooltip>
      </div>
      {optionsOpen && <div className="workspace-options" ref={optionsPanel} role="dialog" aria-label={filterLabel}>
        <input ref={searchInput} type="search" className="input input-compact" aria-label={t("next.sidebar.search")}
          placeholder={t("next.sidebar.search")} value={query} onChange={event => { setQuery(event.target.value); setListOpen(true); }} />
        <div className="workspace-option-group" role="group" aria-label={t("sidebar.groupBy")}>
          <span>{t("sidebar.groupBy")}</span>
          {workspaceGroups.map(value => <button key={value} type="button" aria-pressed={value === groupBy}
            onClick={() => { setGroupBy(value); closeOptions(); }}>{t(value === "project" ? "sidebar.groupProject" : "sidebar.groupNone")}</button>)}
        </div>
        <button type="button" onClick={() => { collapseAll(); closeOptions(); }}>{t("files.collapseAll")}</button>
        <button type="button" className="workspace-add-project" onClick={() => { closeOptions(); add.run(); }}><Icon name={add.icon!} size={14} />{add.label}</button>
      </div>}
    </div>
    {status}
    <div className="sidebar-scroll" hidden={!listOpen}>
      {!status && empty && <div className="empty-list">{t("sidebar.noSessions")}
        <button type="button" onClick={refresh}>{t("changes.refresh")}</button>
      </div>}
      {!status && !empty && term && !pendingCreation && !visibleProjects.some(p => cardsFor(p).length) && <div className="empty-list">
        {t("next.activity.noMatches")}<button type="button" onClick={() => setQuery("")}>{t("next.activity.clear")}</button>
      </div>}
      {multiMachine ? machineIds.map(machineSection) : visibleSections()}
    </div>
    {listOpen && hiddenProjects.length > 0 && <div className="hidden-workspaces">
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
