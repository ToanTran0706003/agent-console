import { useEffect, useId, useMemo, useState, type ReactNode } from "react";
import { onSessionListKeyDown } from "../../app/sessionKeys";
import type { Project } from "../../bindings/Project";
import type { Session } from "../../bindings/Session";
import type { WorkStatus } from "../../bindings/WorkStatus";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { needsYouCount, useSessions, visibleSessions } from "../../state/sessions";
import { DEFAULT_SIDEBAR, useSettings } from "../../state/settings";
import { sidebarIsCollapsed, useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import { Icon, type IconName } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { HostsSection } from "./HostsSection";
import { ProjectRow } from "./ProjectRow";
import { SessionCard, cardTree } from "./SessionCard";
import { SessionMenu } from "./SessionMenu";
import { needsYou, workStatusKey } from "./status";
import { WorkspacesHeader } from "./WorkspacesHeader";
import { SetupGuideSidebarEntry } from "../onboarding/SetupGuideEntry";
import "./cards.css";
import "./sidebar.css";

const WORK_STATUSES: WorkStatus[] = ["todo", "in_progress", "in_review", "done"];
const PROJECT_SESSION_LIMIT = 10;

function NavButton(props: { icon: IconName; label: string; active?: boolean; badge?: number; badgeTestId?: string; healthIssues?: number; onClick: () => void }) {
  const t = useT();
  const badgeId = useId();
  const healthId = useId();
  const collapsed = useUi(sidebarIsCollapsed);
  const button = (
    <button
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
        <span id={badgeId} className="ncount chip-count" data-testid={props.badgeTestId} aria-label={t("sidebar.needsYou", { n: props.badge })}>
          {props.badge}
        </span>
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
  const host = useHosts(s => s.hosts).find(h => h.id === hostFilter);
  const byId = useSessions(s => s.byId);
  const prefs = useSettings(s => s.settings?.sidebar) ?? DEFAULT_SIDEBAR;
  const repeatPinned = useSettings(s => s.settings?.appearance.show_pinned_in_groups ?? false);
  const hidden = projects.filter(p => p.hidden);
  const all = useMemo(() => Object.values(byId), [byId]);
  // the session whose menu is open, and where
  const [menu, setMenu] = useState<{ id: string; x: number; y: number } | null>(null);
  const menuSession = menu ? byId[menu.id] : undefined;
  const [healthIssues, setHealthIssues] = useState(0);
  useEffect(() => {
    let live = true;
    const check = () => {
      void api.healthCheck().then(h => {
        if (live) setHealthIssues(Number(h.git === null) + Number(h.claude === null && h.codex === null));
      }, () => { /* An unavailable report does not imply a missing tool. */ });
    };
    check();
    const unlisten = api.on("settings-changed", check);
    return () => { live = false; unlisten(); };
  }, [api]);

  /** The cards of a list: parents with their children, the second line showing the project when the list is not under one. */
  function cards(list: Session[], showProject: boolean, rows = cardTree(list)): ReactNode {
    return rows.map(({ session, child, depth }) => (
      <SessionCard
        key={session.id}
        session={session}
        child={child}
        depth={depth}
        showProject={showProject}
        childCount={list.filter(s => s.parent_id === session.id).length}
        layout={prefs.layout}
        onOpen={id => useUi.getState().openSession(id)}
        onContextMenu={(id, x, y) => setMenu({ id, x, y })}
      />
    ));
  }

  /** What one project shows: its sessions, and its finished ones too when the project's menu says so. */
  function projectRow(p: Project) {
    const projectSessions = visibleSessions(
      all.filter(s => s.project_id === p.id),
      { ...prefs, show_done: prefs.show_done || showDoneProjects.has(p.id) },
      hostFilter,
    );
    const list = projectSessions.filter(s => !s.pinned || repeatPinned);
    const expanded = expandedSessionProjects.has(p.id);
    const rows = cardTree(list);
    const capped = rows.filter(({ session }, index) => index < PROJECT_SESSION_LIMIT || needsYou(session));
    const hiddenCount = rows.length - capped.length;
    return (
      <ProjectRow key={p.id} project={p} needsYou={needsYouCount(projectSessions)} sessionCount={projectSessions.length}>
        {list.length > 0 ? <>
          {cards(list, false, expanded ? rows : capped)}
          {hiddenCount > 0 && <button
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
    const shown = new Set(projects.filter(p => !p.hidden).map(p => p.id));
    const list = visibleSessions(
      all.filter(s => shown.has(s.project_id) && (!s.pinned || repeatPinned)),
      prefs,
      hostFilter,
    );
    if (list.length === 0) return <div className="nsempty">{t("sidebar.noSessions")}</div>;
    if (prefs.group_by === "none") return <div className="nss flat">{cards(list, true)}</div>;
    return WORK_STATUSES.map(status => {
      const group = list.filter(s => s.work_status === status);
      if (group.length === 0) return null;
      return (
        <div key={status}>
          <div className="wgh">
            {t(workStatusKey(status))} <b>{group.length}</b>
          </div>
          <div className="nss flat">{cards(group, true)}</div>
        </div>
      );
    });
  }

  const shownProjects = new Set(projects.filter(p => !p.hidden).map(p => p.id));
  const pinned = visibleSessions(
    all.filter(s => s.pinned && shownProjects.has(s.project_id) && (s.state !== "done" || prefs.show_done || showDoneProjects.has(s.project_id))),
    { ...prefs, show_done: true }, hostFilter,
  );

  return (
    <nav className="sidebar" aria-label={t("sidebar.label")}>
      <div className="side-scroll">
        <NavButton
          icon="grid"
          label={t("sidebar.splitView")}
          active={view === "grid"}
          badge={needsYouCount(all)}
          badgeTestId="splitview-badge"
          onClick={() => setView("grid")}
        />
        <HostsSection />
        <WorkspacesHeader hostName={host?.name} />
        <div className="ngrp" onKeyDown={onSessionListKeyDown}>
          {pinned.length > 0 && <section className="pinned-section" aria-label={t("settings.u.pinnedHeading")}>
            <div className="wgh pinned-heading">{t("settings.u.pinnedHeading")}</div>
            <div className="nss flat">{cards(pinned, true)}</div>
          </section>}
          {prefs.group_by === "project" ? projects.filter(p => !p.hidden).map(projectRow) : flat()}
          {hidden.length > 0 ? (
            <button
              type="button"
              className="nhid btn btn-ghost btn-xs"
              onClick={() => {
                for (const p of hidden) api.projectUpdate(p.id, { hidden: false }).catch(e => flash(errorText(e)));
              }}
            >
              {hidden.length === 1 ? t("sidebar.hiddenProject") : t("sidebar.hiddenProjects", { n: hidden.length })}
            </button>
          ) : null}
        </div>
      </div>
      {menu && menuSession ? <SessionMenu session={menuSession} x={menu.x} y={menu.y} onClose={() => setMenu(null)} /> : null}
      <div className="side-bottom">
        <SetupGuideSidebarEntry />
        <NavButton icon="gear" label={t("sidebar.settings")} active={view === "settings"} healthIssues={healthIssues} onClick={() => openSettings()} />
        <NavButton
          icon={collapsed ? "chevr" : "chevl"}
          label={collapsed ? t("sidebar.expand") : t("sidebar.collapse")}
          onClick={() => setCollapsed(!collapsed)}
        />
      </div>
    </nav>
  );
}
