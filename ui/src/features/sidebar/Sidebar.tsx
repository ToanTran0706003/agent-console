import { useCallback, useEffect, useId, useMemo, useRef, useState, type CSSProperties, type ReactNode, type Ref } from "react";
import { useShallow } from "zustand/react/shallow";
import { onSessionListKeyDown, openSessionWorkspace, showSession } from "../../app/sessionKeys";
import type { Project } from "../../bindings/Project";
import type { Session } from "../../bindings/Session";
import type { WorkStatus } from "../../bindings/WorkStatus";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { needsYouCount, sessionsListReady, useSessions, visibleSessions } from "../../state/sessions";
import { DEFAULT_SIDEBAR, useSettings } from "../../state/settings";
import { useTabs } from "../../state/tabs";
import { useTeam } from "../../state/team";
import { sidebarIsCollapsed, useUi } from "../../state/ui";
import { SidebarLoadError } from "../../ui/ErrorState";
import { flash } from "../../ui/flash";
import { composing, isLocalEscape } from "../../ui/hotkeys";
import { Icon, type IconName } from "../../ui/Icon";
import { anyOpen } from "../../ui/overlay";
import { Tooltip } from "../../ui/Tooltip";
import { StateGlyph } from "../../ui/StateGlyph";
import { fold } from "../../next/settings/filter";
import { BulkDeleteSessionDialog, DeleteSessionDialog } from "./DeleteSessionDialog";
import { EditDetails } from "./EditDetails";
import { HostsSection } from "./HostsSection";
import { ProjectRow } from "./ProjectRow";
import { SessionCard, cardTree, type CardRow } from "./SessionCard";
import { SidebarTop } from "./SidebarTop";
import { CAN_SLEEP, SessionMenu } from "./SessionMenu";
import { BulkSleepDialogs, runBulk, useBulkSleep } from "./bulkSleep";
import { needsYou, workStatusKey, type TeamCounts } from "./status";
import { WorkspacesHeader } from "./WorkspacesHeader";
import { WorktreeCard, setAgentList, useAgentLists } from "./WorktreeCard";
import { groupSessionsByWorktree, type SidebarEntry } from "./worktreeGroups";
import { SetupGuideSidebarEntry } from "../onboarding/SetupGuideEntry";
import "./cards.css";
import "./sidebar.css";

const WORK_STATUSES: WorkStatus[] = ["todo", "in_progress", "in_review", "done"];
const PROJECT_SESSION_LIMIT = 10;
/** How many of a lead's workers are drawn before the rest fold into "+k worker". */
const CREW_SHOWN = 3;

type KeyboardDialog = { kind: "edit" | "delete"; session: Session } | { kind: "bulkDelete"; sessions: Session[] };

export function countChildren(list: Session[]): Map<string, number> {
  const childCounts = new Map<string, number>();
  for (const { parent_id } of list) {
    if (parent_id !== null) childCounts.set(parent_id, (childCounts.get(parent_id) ?? 0) + 1);
  }
  return childCounts;
}

/**
 * A list's cards (M27-T06b): `heads` has one session per card, the first session of a worktree its sessions share standing
 * for its worktree card (`worktrees`, by that session's id). Pinned keeps one card per session (`byWorktree` off).
 */
function cardList(list: Session[], byWorktree = true) {
  const worktrees = new Map<string, Extract<SidebarEntry, { kind: "worktree" }>>();
  const heads = byWorktree ? groupSessionsByWorktree(list).map(entry => {
    if (entry.kind === "session") return entry.session;
    worktrees.set(entry.sessions[0]!.id, entry);
    return entry.sessions[0]!;
  }) : list;
  return { list, heads, worktrees, childCounts: countChildren(list) };
}

function NavButton(props: { icon: IconName; label: string; active?: boolean; badge?: number; badgeTestId?: string; healthIssues?: number; onClick: () => void; buttonRef?: Ref<HTMLButtonElement> }) {
  const t = useT();
  const badgeId = useId();
  const healthId = useId();
  const collapsed = useUi(sidebarIsCollapsed);
  const button = (
    <button
      ref={props.buttonRef}
      type="button"
      className={`nv${props.active ? " on" : ""}${collapsed ? " btn btn-ghost btn-icon" : ""}`}
      aria-label={props.label}
      aria-current={props.active ? "page" : undefined}
      aria-describedby={props.healthIssues ? healthId : props.badge ? badgeId : undefined}
      onClick={props.onClick}
    >
      <Icon name={props.icon} size={16} />
      <span className="nl">{props.label}</span>
      {props.healthIssues ? <><span className="sd settings-health" data-testid="settings-health-dot" aria-hidden="true" /><span id={healthId} hidden>{t(props.healthIssues === 1 ? "settings.health.issue" : "settings.health.issues", { n: props.healthIssues })}</span></> : null}
      {props.badge ? (
        <><span className="ncount chip-count" data-testid={props.badgeTestId} aria-label={t("sidebar.needsYou", { n: props.badge })}>
          <StateGlyph visual="attention" />{props.badge}
        </span><span id={badgeId} hidden>{t("sidebar.needsYou", { n: props.badge })}</span></>
      ) : null}
    </button>
  );
  // the open sidebar shows the label already; only the icon rail needs it as a tooltip (UI_AUDIT_2 A4)
  return collapsed ? <Tooltip content={props.label} side="right">{button}</Tooltip> : button;
}

/**
 * The sidebar: Split view with the count of sessions that need you, the hosts, then the Workspaces header and the
 * sessions grouped by project, by status, or as one list (`settings.sidebar`). The middle scrolls; Settings and
 * Collapse stay at the bottom.
 */
export function Sidebar() {
  const t = useT();
  const api = useApi();
  const view = useUi(s => s.view);
  const collapsed = useUi(sidebarIsCollapsed);
  const hostFilter = useUi(s => s.hostFilter);
  const showDoneProjects = useUi(s => s.showDoneProjects);
  const expandedSessionProjects = useUi(s => s.expandedSessionProjects);
  const setView = useUi(s => s.setView);
  const openSettings = useUi(s => s.openSettings);
  const setCollapsed = useUi(s => s.setSidebarCollapsed);
  const projects = useProjects(s => s.projects);
  const folderProjectIds = useMemo(() => new Set(projects.filter(p => p.kind === "folder").map(p => p.id)), [projects]);
  const workspaces = useTabs(s => s.workspaces);
  const terminalCounts = useMemo(() => {
    const counts = new Map<string, number>();
    for (const { key, tabs } of workspaces) {
      const count = tabs.filter(tab => tab.kind === "terminal").length;
      if (count) counts.set(key, count);
    }
    return counts;
  }, [workspaces]);
  const projectsError = useProjects(s => s.error);
  const projectsLoading = useProjects(s => s.loading);
  const host = useHosts(s => s.hosts).find(h => h.id === hostFilter);
  const byId = useSessions(s => s.byId);
  const sessionsError = useSessions(s => s.error);
  const sessionsLoading = useSessions(s => s.loading);
  const sessionsReady = useSessions(sessionsListReady);
  const requests = useTeam(s => s.pending);
  const selected = useUi(s => s.selectedSessions);
  const sidebarReveal = useUi(s => s.sidebarReveal);
  const agentLists = useAgentLists(s => s.open);
  const nav = useRef<HTMLElement>(null);
  const sidebarToggle = useRef<HTMLButtonElement>(null);
  const rangeAnchor = useRef<HTMLButtonElement | null>(null);
  const filterInput = useRef<HTMLInputElement>(null);
  const [filter, setFilter] = useState("");
  const [closedFilterProjects, setClosedFilterProjects] = useState<Set<string>>(() => new Set());
  const [deleteIds, setDeleteIds] = useState<string[] | null>(null);
  const [keyboardDialog, setKeyboardDialog] = useState<KeyboardDialog | null>(null);
  const keyboardFocus = useRef<{ dialog: KeyboardDialog; cards: HTMLButtonElement[]; deletedIds: string[] } | null>(null);
  const bulkBusy = useBulkSleep(s => s.busy);
  // the leads whose folded workers are drawn (S-TEAM-14)
  const [unfolded, setUnfolded] = useState<ReadonlySet<string>>(() => new Set());
  // the last session "Show in sidebar" revealed: the flat lists show it even when it is done and done sessions are hidden
  const [revealed, setRevealed] = useState<string | null>(null);
  const query = collapsed ? "" : fold(filter.trim());
  const selectedSessions = [...selected].map(id => byId[id]).filter((s): s is Session => s !== undefined);
  const bulkFromKeyboard = keyboardDialog?.kind === "bulkDelete";
  const deleteSessions = bulkFromKeyboard ? keyboardDialog.sessions
    : deleteIds?.map(id => byId[id]).filter((s): s is Session => s !== undefined) ?? [];
  const prefs = useSettings(s => s.settings?.sidebar) ?? DEFAULT_SIDEBAR;
  const repeatPinned = useSettings(s => s.settings?.appearance.show_pinned_in_groups ?? false);
  const hidden = projects.filter(p => p.hidden);
  const all = useMemo(() => Object.values(byId), [byId]);
  const teams = useMemo(() => {
    const counts = new Map<string, TeamCounts>();
    const forLead = (id: string) => {
      let team = counts.get(id);
      if (!team) {
        team = { n: 0, m: 0 };
        counts.set(id, team);
      }
      return team;
    };
    for (const { lead_id } of requests) forLead(lead_id).m++;
    for (const session of all) {
      if (session.team?.role !== "worker" || session.state === "done") continue;
      const team = forLead(session.team.lead_id);
      team.n++;
      if (needsYou(session)) team.m++;
    }
    return counts;
  }, [all, requests]);
  // the session whose menu is open, and where
  const [menu, setMenu] = useState<{ id: string; x: number; y: number } | null>(null);
  const menuSession = menu ? byId[menu.id] : undefined;
  const [healthIssues, setHealthIssues] = useState(0);
  const [claudePath, codexPath] = useSettings(useShallow(s => [
    s.settings?.claude_path ?? null,
    s.settings?.codex_path ?? null,
  ]));
  useEffect(() => {
    let live = true;
    void api.healthCheck().then(h => {
      if (live) setHealthIssues(Number(h.git === null) + Number(h.claude === null && h.codex === null));
    }, () => { /* An unavailable report does not imply a missing tool. */ });
    return () => { live = false; };
  }, [api, claudePath, codexPath]);

  useEffect(() => {
    const dismissSelection = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || composing(e) || isLocalEscape(e) || anyOpen() || (e.target === filterInput.current && filterInput.current?.value) ||
          !useUi.getState().selectedSessions.size) return;
      if (e.target instanceof Element && e.target.closest(".term-host, .xterm")) return;
      e.preventDefault();
      e.stopPropagation();
      useUi.getState().clearSelection();
    };
    document.addEventListener("keydown", dismissSelection, true);
    return () => document.removeEventListener("keydown", dismissSelection, true);
  }, []);

  useEffect(() => {
    if (deleteIds && !deleteSessions.length) setDeleteIds(null);
  }, [deleteIds, deleteSessions.length]);

  useEffect(() => {
    const restore = keyboardFocus.current;
    if (keyboardDialog || !restore) return;
    keyboardFocus.current = null;
    if (collapsed) {
      (nav.current?.querySelector<HTMLButtonElement>("button.np") ?? nav.current?.querySelector<HTMLButtonElement>("button.nv"))?.focus();
      return;
    }
    const visible = [...(nav.current?.querySelectorAll<HTMLButtonElement>("button[data-session-id]") ?? [])];
    for (const card of restore.cards) {
      if (restore.deletedIds.includes(card.dataset.sessionId!)) continue;
      const target = visible.includes(card) ? card : visible.find(row => row.dataset.sessionId === card.dataset.sessionId);
      if (target) {
        target.focus();
        return;
      }
    }
    filterInput.current?.focus();
  }, [collapsed, keyboardDialog]);

  function openKeyboardDialog(kind: "edit" | "delete", card: HTMLButtonElement) {
    const session = byId[card.dataset.sessionId!];
    if (!session) return;
    const visible = [...(nav.current?.querySelectorAll<HTMLButtonElement>("button[data-session-id]") ?? [])];
    // Always confirm keyboard deletion so one keystroke can never delete a session.
    const dialog: KeyboardDialog = kind === "delete" && selectedSessions.length > 1
      ? { kind: "bulkDelete", sessions: selectedSessions }
      : { kind, session };
    keyboardFocus.current = { dialog, cards: visible.slice(visible.indexOf(card)), deletedIds: [] };
    setKeyboardDialog(dialog);
  }

  const closeKeyboardDialog = () => setKeyboardDialog(current => current === keyboardDialog ? null : current);
  function recordKeyboardDeletion(ids: string[]) {
    const restore = keyboardFocus.current;
    if (restore && restore.dialog === keyboardDialog) restore.deletedIds = ids;
  }

  function changeFilter(value: string) {
    setFilter(value);
    setClosedFilterProjects(new Set());
  }

  useEffect(() => {
    if (sidebarReveal === null || collapsed) return;
    if (filter) {
      changeFilter("");
      return;
    }
    if (revealed !== sidebarReveal) {
      setRevealed(sidebarReveal);
      return;
    }
    const id = CSS.escape(sidebarReveal);
    let card = nav.current?.querySelector<HTMLButtonElement>(`button[data-session-id="${id}"]`);
    if (!card) {
      const { team, worktree } = byId[sidebarReveal] ?? {};
      if (team?.role === "worker" && !unfolded.has(team.lead_id)) {
        setUnfolded(new Set(unfolded).add(team.lead_id));
        return;
      }
      // an agent drawn as a row of a worktree card (M27-T06b): open the card's rows, then focus its row
      if (worktree && !agentLists.has(worktree.id) && nav.current?.querySelector(`.wtc[data-worktree-id="${CSS.escape(worktree.id)}"]`)) {
        setAgentList(worktree.id, true);
        return;
      }
      card = nav.current?.querySelector<HTMLButtonElement>(`button[data-agent-id="${id}"]`);
    }
    card?.focus({ preventScroll: true });
    card?.scrollIntoView?.({ block: "nearest" });
    useUi.setState({ sidebarReveal: null });
  }, [sidebarReveal, collapsed, filter, byId, unfolded, revealed, agentLists]);

  const rememberSelectionAnchor = useCallback((card: HTMLButtonElement) => { rangeAnchor.current = card; }, []);
  const toggleSelection = useCallback((id: string) => useUi.getState().toggleSelected(id), []);
  const openWorkspace = useCallback((id: string) => {
    useUi.getState().clearSelection();
    openSessionWorkspace(id);
  }, []);
  const openAgent = useCallback((id: string) => {
    useUi.getState().clearSelection();
    showSession(id);
  }, []);
  const openMenu = useCallback((id: string, x: number, y: number) => setMenu({ id, x, y }), []);
  const selectRange = useCallback((id: string, target: HTMLButtonElement) => {
    const ui = useUi.getState();
    const cards = [...(nav.current?.querySelectorAll<HTMLButtonElement>("button[data-session-id]") ?? [])];
    const ordered = cards.map(card => card.dataset.sessionId!);
    const anchor = rangeAnchor.current;
    // A pinned card can appear twice. Prefer the actual occurrence when it is still visible.
    const occurrence = anchor && anchor.dataset.sessionId === ui.selectionAnchor ? cards.indexOf(anchor) : -1;
    const from = occurrence >= 0 ? occurrence : ordered.findIndex(id => id === ui.selectionAnchor);
    ui.selectRange(id, ordered, { from, to: cards.indexOf(target) });
    if (from === -1) rangeAnchor.current = target;
  }, []);

  function deselectSessions(ids: string[]) {
    useUi.setState(state => {
      const remaining = new Set(state.selectedSessions);
      for (const id of ids) remaining.delete(id);
      return remaining.size === state.selectedSessions.size ? state : { selectedSessions: remaining };
    });
  }

  function runSelection(action: "sleep" | "read", sessions: Session[]) {
    runBulk({ source: "sidebar", action, sessions, onComplete: () => deselectSessions(sessions.map(s => s.id)) });
  }

  const { pinned, projectLists, flatSessions, flatCards, flatGroups } = useMemo(() => {
    const matches = (session: Session) =>
      !query || [session.title, session.worktree?.branch, session.ticket].some(text => text && fold(text).includes(query));
    const shownProjects = projects.filter(p => !p.hidden);
    const shownIds = new Set(shownProjects.map(p => p.id));
    const shown = all.filter(s => shownIds.has(s.project_id) && matches(s));
    const showDone = (s: Session) => s.state !== "done" || prefs.show_done || s.id === revealed;
    const pinned = cardList(visibleSessions(
      shown.filter(s => s.pinned && (showDone(s) || showDoneProjects.has(s.project_id))),
      { ...prefs, show_done: true }, hostFilter,
    ), false);
    const projectLists = new Map<string, { projectSessions: Session[]; cards: ReturnType<typeof cardList> }>();
    if (prefs.group_by === "project" && sessionsReady) {
      for (const p of shownProjects) {
        const projectSessions = visibleSessions(
          shown.filter(s => s.project_id === p.id),
          { ...prefs, show_done: prefs.show_done || showDoneProjects.has(p.id) },
          hostFilter,
        );
        projectLists.set(p.id, { projectSessions, cards: cardList(projectSessions.filter(s => !s.pinned || repeatPinned)) });
      }
    }
    const flatSessions = prefs.group_by === "project" ? [] : visibleSessions(
      shown.filter(s => (!s.pinned || repeatPinned) && showDone(s)), { ...prefs, show_done: true }, hostFilter,
    );
    const flatCards = prefs.group_by === "none" ? cardList(flatSessions) : null;
    // a worktree card goes under the work status of its first session, whose title and menu it shows (M27-T06b)
    const statusOf = new Map(prefs.group_by === "status" ? groupSessionsByWorktree(flatSessions).flatMap(entry =>
      entry.kind === "worktree" ? entry.sessions.map(s => [s.id, entry.sessions[0]!.work_status] as const) : []) : []);
    const flatGroups = prefs.group_by === "status" ? WORK_STATUSES.flatMap(status => {
      const group = flatSessions.filter(s => (statusOf.get(s.id) ?? s.work_status) === status);
      return group.length ? [{ status, cards: cardList(group) }] : [];
    }) : [];
    return { pinned, projectLists, flatSessions, flatCards, flatGroups };
  }, [all, hostFilter, prefs, projects, query, repeatPinned, revealed, sessionsReady, showDoneProjects]);

  /**
   * The cards of a list: parents with their children, the second line showing the project when the list is not under one.
   * A lead's workers (S-TEAM-14) past the third fold behind one "+k worker" button, all of them while the project's list is
   * `crowded` (capped), and what hangs under a folded worker folds with it. A worker that needs you, or has a session under
   * it that does, is never folded, and a filter shows every match.
   */
  function cards({ heads, worktrees, childCounts }: ReturnType<typeof cardList>, showProject: boolean, rows = cardTree(heads), crowded = false): ReactNode {
    const crews = new Map<string, CardRow[]>();
    for (const row of rows) if (row.worker) crews.set(row.lead!, [...(crews.get(row.lead!) ?? []), row]);
    // the worker each row of a team hangs under (a worker, under itself): its team's rows follow it
    let at: CardRow | undefined;
    const under = rows.map(row => {
      at = row.worker ? row : row.lead ? at : undefined;
      return at;
    });
    const asking = new Set<CardRow>();
    rows.forEach((row, i) => { if (under[i] && needsYou(row.session)) asking.add(under[i]!); });
    const foldable = (worker: CardRow) => !query && !asking.has(worker) && (crowded || crews.get(worker.lead!)!.indexOf(worker) >= CREW_SHOWN);
    const ends = new Map<string, number>(); // lead → the last row of its team
    rows.forEach((row, i) => { if (row.lead) ends.set(row.lead, i); });
    return rows.flatMap((row, i) => {
      const { session, child, depth, lead } = row;
      const team = session.team?.role === "lead" ? teams.get(session.id) : undefined;
      // Use the core's key even when the session itself has no tab in the shared workspace.
      const workspaceKey = session.worktree ? `wt:${session.worktree.id}`
        : folderProjectIds.has(session.project_id) ? `dir:${session.project_id}@${session.host_id}` : `s:${session.id}`;
      const open = lead !== undefined && unfolded.has(lead);
      const worker = under[i];
      const card = {
        child, depth, showProject,
        childCount: childCounts.get(session.id) ?? 0,
        terminalCount: terminalCounts.get(workspaceKey) ?? 0,
        teamWorkers: team?.n,
        teamWaiting: team?.m,
        layout: prefs.layout,
        selected: selected.has(session.id),
        onSelectionAnchor: rememberSelectionAnchor,
        onToggleSelection: toggleSelection,
        onSelectRange: selectRange,
        onOpen: openWorkspace,
        onContextMenu: openMenu,
      };
      const worktree = worktrees.get(session.id);
      const out: ReactNode[] = !open && worker && foldable(worker) ? [] : [worktree
        ? <WorktreeCard key={`wt:${worktree.worktreeId}`} entry={worktree} onOpenAgent={openAgent} {...card} />
        : <SessionCard key={session.id} session={session} {...card} />];
      // the fold row closes the lead's team: after the last row of it (a worker's own sessions included), drawn or not
      const crew = lead !== undefined && ends.get(lead) === i ? crews.get(lead) ?? [] : [];
      const more = crew.filter(foldable).length;
      if (more > 0) out.push(
        <button
          key={`fold:${lead}`}
          type="button"
          className="btn btn-ghost btn-xs team-fold"
          style={{ "--thread-depth": crew[0]!.depth } as CSSProperties}
          aria-expanded={open}
          onClick={() => setUnfolded(now => {
            const next = new Set(now);
            if (!next.delete(lead!)) next.add(lead!);
            return next;
          })}
        >
          {open ? t("team.foldLess") : t("team.foldMore", { n: more })}
        </button>,
      );
      return out;
    });
  }

  /** What one project shows: its sessions, and its finished ones too when the project's menu says so. */
  function projectRow(p: Project) {
    if (!sessionsReady) return <ProjectRow key={p.id} project={p} sessionsReady={false} />;
    const { projectSessions, cards: projectCards } = projectLists.get(p.id)!;
    const { list } = projectCards;
    if (query && !list.length) return null; // its only matches are already in Pinned
    const expanded = Boolean(query) || expandedSessionProjects.has(p.id);
    const expansion = query ? {
      open: !closedFilterProjects.has(p.id),
      toggle: () => setClosedFilterProjects(closed => {
        const next = new Set(closed);
        if (!next.delete(p.id)) next.add(p.id);
        return next;
      }),
    } : undefined;
    const rows = cardTree(projectCards.heads);
    // the cap counts cards (a worktree card once, M27-T06b), not a lead's workers (they fold with it); a lead with a
    // worker that needs you stays
    const asked = new Set(rows.flatMap(({ session, lead }) => lead && needsYou(session) ? [lead] : []));
    const mains = rows.filter(row => !row.lead);
    const kept = new Set(mains.filter(({ session }, index) => index < PROJECT_SESSION_LIMIT || needsYou(session) || asked.has(session.id)).map(row => row.session.id));
    const capped = rows.filter(row => kept.has(row.lead ?? row.session.id));
    const hiddenCount = mains.length - kept.size;
    return (
      <ProjectRow key={p.id} project={p} expansion={expansion} needsYou={needsYouCount(projectSessions)} sessionCount={projectSessions.length}>
        {list.length > 0 ? <>
          {cards(projectCards, false, expanded ? rows : capped, !expanded && hiddenCount > 0)}
          {!query && hiddenCount > 0 && <button
            type="button"
            className="btn btn-ghost btn-xs sessions-toggle"
            aria-expanded={expanded}
            onClick={() => useUi.getState().toggleProjectSessions(p.id)}
          >
            {expanded ? t("sidebar.a2b.showLess") : t("sidebar.a2b.showMore", { n: hiddenCount })}
          </button>}
        </> : null}
      </ProjectRow>
    );
  }

  /** Group by Status and None list the sessions of the projects that are in the sidebar, in one go. */
  function flat() {
    if (flatSessions.length === 0) return query ? null : <div className="nsempty">{t("sidebar.noSessions")}</div>;
    if (flatCards) return <div className="nss flat">{cards(flatCards, true)}</div>;
    return flatGroups.map(({ status, cards: group }) => {
      return (
        <div key={status}>
          <div className="wgh section-label">
            {t(workStatusKey(status))} <b>{group.list.length}</b>
          </div>
          <div className="nss flat">{cards(group, true)}</div>
        </div>
      );
    });
  }

  const groups = prefs.group_by === "project" ? projects.filter(p => !p.hidden).map(projectRow) : flat();
  const listsPending = projectsLoading || projectsError !== null || !sessionsReady;
  const noMatches = query && !pinned.list.length && (Array.isArray(groups) ? groups.every(group => group === null) : groups === null);
  const sleepable = selectedSessions.filter(s => CAN_SLEEP.includes(s.state));
  const unread = selectedSessions.filter(s => s.unread);

  return (
    <nav ref={nav} className="sidebar" aria-label={t("sidebar.label")} tabIndex={-1}>
      <SidebarTop />
      <div className="side-scroll">
        <NavButton
          icon="grid"
          label={t("sidebar.splitView")}
          active={view === "grid"}
          badge={sessionsReady ? needsYouCount(all) : undefined}
          badgeTestId="splitview-badge"
          onClick={() => setView("grid")}
        />
        <NavButton icon="database" label={t("db.title")} active={view === "db"} onClick={() => setView("db")} />
        <HostsSection fallbackFocus={sidebarToggle} />
        <WorkspacesHeader hostName={host?.name} />
        {!collapsed && <div className="session-filter">
          <input ref={filterInput} className="input input-compact" type="search"
            aria-label={t("sidebar.filter.placeholder")} placeholder={t("sidebar.filter.placeholder")}
            value={filter} onChange={e => changeFilter(e.target.value)}
            onKeyDown={e => {
              if (filter && e.key === "Escape" && !composing(e) && !anyOpen()) {
                e.preventDefault();
                changeFilter("");
              }
            }} />
          <Tooltip content={t("sidebar.filter.clear")}>
            <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("sidebar.filter.clear")} disabled={!filter}
              onClick={() => { changeFilter(""); filterInput.current?.focus(); }}>
              <Icon name="x" size={12} />
            </button>
          </Tooltip>
        </div>}
        <div className="ngrp" onKeyDown={event => onSessionListKeyDown(event, openKeyboardDialog)}>
          {projectsError ? <SidebarLoadError title={t("sidebar.projectsLoadFailed")} error={describeError(projectsError.cause)}
            collapsed={collapsed} fallbackFocus={sidebarToggle} retrying={projectsLoading} onRetry={() => void useProjects.getState().load(api).catch(() => undefined)} /> : null}
          {sessionsError ? <SidebarLoadError title={t("sidebar.sessionsLoadFailed")} error={describeError(sessionsError.cause)}
            collapsed={collapsed} fallbackFocus={sidebarToggle} retrying={sessionsLoading} onRetry={() => void useSessions.getState().load(api).catch(() => undefined)} /> : null}
          {((projectsLoading && !projectsError) || (sessionsLoading && !sessionsError))
            && <div className="sidebar-load-placeholder" role="status" aria-label={t("sidebar.workspacesLoading")} />}
          {sessionsReady && pinned.list.length > 0 && <section className="pinned-section" aria-label={t("settings.u.pinnedHeading")}>
            <div className="wgh section-label pinned-heading">{t("settings.u.pinnedHeading")}</div>
            <div className="nss flat">{cards(pinned, true)}</div>
          </section>}
          {(prefs.group_by === "project" || (sessionsReady && (!listsPending || flatSessions.length > 0))) && groups}
          {!listsPending && noMatches && <div className="nsempty" role="status">{t("sidebar.filter.noMatches")}</div>}
          {!query && hidden.length > 0 ? (
            <button
              type="button"
              className="nhid btn btn-ghost btn-xs"
              onClick={() => {
                for (const p of hidden) api.projectUpdate(p.id, { hidden: false }).catch(e => flash(describeError(e)));
              }}
            >
              {hidden.length === 1 ? t("sidebar.hiddenProject") : t("sidebar.hiddenProjects", { n: hidden.length })}
            </button>
          ) : null}
        </div>
      </div>
      {menu && menuSession ? <SessionMenu session={menuSession} x={menu.x} y={menu.y} onClose={() => setMenu(null)} /> : null}
      {keyboardDialog?.kind === "edit" && <EditDetails session={keyboardDialog.session} onClose={closeKeyboardDialog} />}
      {keyboardDialog?.kind === "delete" && <DeleteSessionDialog session={keyboardDialog.session} onClose={closeKeyboardDialog}
        onDeleted={() => recordKeyboardDeletion([keyboardDialog.session.id])} />}
      {deleteSessions.length > 0 && <BulkDeleteSessionDialog sessions={deleteSessions}
        onClose={bulkFromKeyboard ? closeKeyboardDialog : () => setDeleteIds(null)}
        onDone={deletedIds => {
          deselectSessions(deleteSessions.map(s => s.id));
          if (bulkFromKeyboard) recordKeyboardDeletion(deletedIds);
          else if (!useUi.getState().selectedSessions.size) filterInput.current?.focus();
        }} />}
      <BulkSleepDialogs source="sidebar" />
      <div className="side-bottom">
        {!collapsed && selected.size > 0 && <div className="session-bulk">
          <div className="session-bulk-heading">
            <Tooltip content={t("sidebar.selection.count", { n: selected.size })}>
              <span className="session-bulk-count">{t("sidebar.selection.count", { n: selected.size })}</span>
            </Tooltip>
            <Tooltip content={t("sidebar.selection.clear")}>
              <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("sidebar.selection.clear")}
                disabled={bulkBusy} onClick={() => {
                  useUi.getState().clearSelection();
                  filterInput.current?.focus();
                }}><Icon name="x" size={12} /></button>
            </Tooltip>
          </div>
          <div className="session-bulk-actions">
            <Tooltip content={t("sidebar.selection.sleep")}>
              <button type="button" className="btn btn-ghost btn-xs" aria-label={t("sidebar.selection.sleep")}
                disabled={bulkBusy || !sleepable.length} onClick={() => runSelection("sleep", sleepable)}>
                <Icon name="moon" size={12} /><span>{t("sidebar.selection.sleep")}</span>
              </button>
            </Tooltip>
            <Tooltip content={t("sidebar.selection.markRead")}>
              <button type="button" className="btn btn-ghost btn-xs" aria-label={t("sidebar.selection.markRead")}
                disabled={bulkBusy || !unread.length} onClick={() => runSelection("read", unread)}>
                <Icon name="eye" size={12} /><span>{t("sidebar.selection.markReadShort")}</span>
              </button>
            </Tooltip>
            <Tooltip content={t("sidebar.selection.delete")}>
              <button type="button" className="btn btn-ghost btn-xs session-bulk-danger" aria-label={t("sidebar.selection.delete")}
                disabled={bulkBusy} onClick={() => setDeleteIds([...selected])}>
                <Icon name="trash" size={12} /><span>{t("sidebar.selection.delete")}</span>
              </button>
            </Tooltip>
          </div>
        </div>}
        <SetupGuideSidebarEntry />
        <NavButton icon="gear" label={t("sidebar.settings")} active={view === "settings"} healthIssues={healthIssues} onClick={() => openSettings()} />
        <NavButton
          buttonRef={sidebarToggle}
          icon={collapsed ? "chevr" : "chevl"}
          label={collapsed ? t("sidebar.expand") : t("sidebar.collapse")}
          onClick={() => setCollapsed(!collapsed)}
        />
      </div>
    </nav>
  );
}
