import { useId, useState, type ReactNode } from "react";
import { useT } from "../../../i18n";
import { useSessions } from "../../../state/sessions";
import { useProjects } from "../../../state/projects";
import { useUi } from "../../../state/ui";
import { Modal } from "../../../ui/Modal";
import { Tooltip } from "../../../ui/Tooltip";
import { fold } from "../../../next/settings/filter";

export function SessionPicker({ onClose, onPick, disabled, children, title }: { onClose(): void; onPick(id: string, name: string): void; disabled?: boolean; children?: ReactNode; title?: string }) {
  const t = useT(); const id = useId(); const [filter, setFilter] = useState("");
  const sessions = Object.values(useSessions(state => state.byId)).filter(session => session.mode === "chat")
    .sort((a, b) => Date.parse(b.updated_at) - Date.parse(a.updated_at));
  const projects = useProjects(state => state.projects);
  const project = (id: string) => projects.find(item => item.id === id)?.name ?? "";
  const agent = (name: string) => t(name === "codex" ? "agent.codex" : "agent.claude");
  const matches = sessions.filter(session => fold(`${session.title} ${project(session.project_id)} ${agent(session.agent)}`).includes(fold(filter)));
  return <Modal title={title ?? t("db.ask.pick")} size="list" description={t("db.ask.notice")} closeLabel={t("common.close")} onClose={onClose}>
    {children}
    {sessions.length === 0 ? <>
      <p>{t("db.ask.noChats")}</p>
      <button type="button" className="btn btn-primary btn-sm" onClick={() => { onClose(); useUi.getState().openCreate(); }}>{t("p4.empty.create")}</button>
    </> : <>
      <input className="input" aria-label={t("db.ask.filter")} placeholder={t("db.ask.filter")} value={filter} onChange={event => setFilter(event.target.value)} />
      {matches.length === 0 && <p role="status">{t("db.ask.noMatches")}</p>}
      <ul className="db-query-history">{matches.map(session => <li className="db-grid-session" key={session.id}>
        <Tooltip content={session.title} dismissOnEscape={false}>
          <button type="button" className="btn btn-ghost btn-sm" aria-label={session.title} aria-describedby={`${id}-${session.id}`} disabled={disabled} onClick={() => onPick(session.id, session.title)}>
            <span className="db-grid-clip">{session.title}</span>
            <span id={`${id}-${session.id}`} className="db-query-history-meta">
              <Tooltip content={project(session.project_id)} dismissOnEscape={false}><span className="db-grid-clip">{project(session.project_id)}</span></Tooltip>
              <span>{agent(session.agent)}</span>
              {session.state === "working" && <span>{t("db.ask.queued")}</span>}
            </span>
          </button>
        </Tooltip>
      </li>)}</ul>
    </>}
  </Modal>;
}
