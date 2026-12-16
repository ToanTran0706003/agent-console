import { useEffect } from "react";
import { useAccounts } from "../state/accounts";
import { Icon } from "../ui/Icon";
import { flash } from "../ui/flash";
import { describeError } from "../ipc/errorText";
import { SessionNote } from "../features/details/DetailsPane";
import type { Action } from "./shortcuts";
import type { Session } from "../bindings/Session";
import { formatDateTime, useT } from "../i18n";
import { useHosts } from "../state/hosts";
import { useProjects } from "../state/projects";
import { ProviderMark } from "./ProviderMark";

export function SessionDetails({ session, actions }: { session: Session; actions: Action[] }) {
  const t = useT();
  const project = useProjects(s => s.projects.find(p => p.id === session.project_id));
  const host = useHosts(s => s.hosts.find(h => h.id === session.host_id));
  const tree = session.worktree;
  const path = tree?.path ?? session.cwd;
  const account = useAccounts(s => s.list.find(a => a.id === session.account_id)?.label);
  useEffect(() => {
    if (session.account_id) void useAccounts.getState().load().catch(e => flash(describeError(e)));
  }, [session.account_id]);
  async function copyPath() {
    try { await navigator.clipboard.writeText(path); flash(t("details.copied")); }
    catch (e) { flash(describeError(e)); }
  }
  const repo = project?.repos.find(r => r.id === tree?.repo_id);
  return <>
    <div className="summary"><ProviderMark agent={session.agent} /><span title={session.title}>{session.title}</span></div>
    <dl>
      <dt>{t("details.project")}</dt><dd title={project?.name}>{project?.name}</dd>
      <dt>{t("details.host")}</dt><dd title={host?.name}>{host?.name}</dd>
      {repo && <><dt>{t("details.repo")}</dt><dd title={repo.name}>{repo.name}</dd></>}
      {tree && <><dt>{t("details.branch")}</dt><dd title={tree.branch}>{tree.branch}</dd>
        <dt>{t("details.base")}</dt><dd title={tree.base_ref}>{tree.base_ref}</dd></>}
      <dt>{t("details.worktree")}</dt><dd className="chat-folder">
        <span className="chat-path" title={path}><bdi>{path}</bdi></span>
        <button title={t("details.copy")} onClick={() => void copyPath()}><Icon name="copy" size={14} /></button>
      </dd>
      <dt>{t("details.agent")}</dt><dd>{t("agent." + session.agent)}</dd>
      {session.agent !== "blank" && <><dt>{t("details.account")}</dt>
        <dd title={account ?? session.account_id ?? undefined}>{account ?? session.account_id ?? t("details.accountDefault")}</dd></>}
      <dt>{t("details.created")}</dt><dd title={formatDateTime(session.created_at)}>{formatDateTime(session.created_at)}</dd>
      {session.ticket && <><dt>{t("details.ticket")}</dt><dd title={session.ticket}>{session.ticket}</dd></>}
    </dl>
    <span className="session-state">
      <span className="indicator" data-state={session.state} aria-hidden="true" />
      {t("state." + session.state)}
    </span>
    {actions.length > 0 && <div className="chat-actions">
      {actions.map(action => <button key={action.id} disabled={!!action.reason} title={action.reason} onClick={action.run}>
        {action.icon && <Icon name={action.icon} size={16} />}{action.label}
      </button>)}
    </div>}
    <SessionNote sessionId={session.id} note={session.note} />
  </>;
}
