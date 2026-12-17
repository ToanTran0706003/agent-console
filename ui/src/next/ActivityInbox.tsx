import { useT } from "../i18n";
import { listId, useSessionRows, useWorkspaceStatus, type SessionListActions } from "./WorkspaceList";

export function ActivityInbox({ active, actions }: { active: boolean; actions: SessionListActions }) {
  const t = useT();
  const { projects, sessions, status, refresh } = useWorkspaceStatus();
  const { nav, row, popup } = useSessionRows(actions, active);
  if (!active) return null;
  const visibleIds = new Set(projects.filter(p => !p.hidden).map(p => p.id));
  const rows = sessions.filter(s => visibleIds.has(s.project_id) && (s.state === "needs_permission" || s.state === "waiting_input"));
  const label = t("next.frame.activity");
  return <nav ref={nav} id={listId} className="project-list" aria-label={label}>
    {popup}
    <div className="workspace-controls"><div className="workspace-header"><h2>{label}</h2></div></div>
    {status}
    <div className="sidebar-scroll">
      {!status && !rows.length && <div className="empty-list">{t("next.frame.activityEmpty")}
        <button type="button" onClick={refresh}>{t("changes.refresh")}</button>
      </div>}
      {rows.map(s => row(s, false))}
    </div>
  </nav>;
}
