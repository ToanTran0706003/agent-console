import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { Host } from "../bindings/Host";
import type { Project } from "../bindings/Project";
import type { ProjectRemovalPreview } from "../bindings/ProjectRemovalPreview";
import { workspaceKey } from "../features/sidebar/worktreeGroups";
import { useT } from "../i18n";
import type { Api } from "../ipc/api";
import { useApi } from "../ipc/context";
import { describeError, type DescribedError } from "../ipc/errorText";
import { useProjects } from "../state/projects";
import { Modal } from "../ui/Modal";
import { flash } from "../ui/flash";
import type { WriteLock } from "./Projects";

type Workspace = {
  key: string;
  path: string | undefined;
  sessions: { id: string; title: string }[];
  terminals: string[];
};
type Machine = { id: string; workspaces: Workspace[] };
type Review = { machines: Machine[]; preview: ProjectRemovalPreview };

async function readReview(api: Api, id: string, kind: Project["kind"]): Promise<Review> {
  const [sessions, tabs, preview] = await Promise.all([api.sessionsList(), api.tabsGet(), api.projectRemovePreview(id)]);
  const workspaces = new Map(tabs.workspaces.map(workspace => [workspace.key, workspace.tabs]));
  const folderIds = new Set(kind === "folder" ? [id] : []);
  const affected = sessions.filter(session => session.project_id === id);
  const sessionIds = new Set(affected.map(session => session.id));
  if (sessionIds.size !== preview.session_ids.length || preview.session_ids.some(session => !sessionIds.has(session))) {
    throw new Error("Project removal review changed while reading");
  }
  // Keep the review stable when only the API list order changes.
  affected.sort((a, b) => a.id.localeCompare(b.id));
  const machines = new Map<string, Machine>();
  for (const session of affected) {
    let machine = machines.get(session.host_id);
    if (!machine) {
      machine = { id: session.host_id, workspaces: [] };
      machines.set(machine.id, machine);
    }
    const key = workspaceKey(session, folderIds);
    let workspace = machine.workspaces.find(workspace => workspace.key === key);
    if (!workspace) {
      const terminals = (workspaces.get(key) ?? [])
        .filter(tab => tab.kind === "terminal" && sessionIds.has(tab.session_id))
        .map(tab => tab.id).sort();
      workspace = { key, path: session.worktree?.path, sessions: [], terminals };
      machine.workspaces.push(workspace);
    }
    workspace.sessions.push({ id: session.id, title: session.title });
  }
  return { machines: [...machines.values()], preview };
}

export function RemoveProject({ project, hosts, write, close }: {
  project: Project; hosts: Host[]; write: WriteLock; close: () => void;
}) {
  const t = useT();
  const api = useApi();
  const { id, kind, name } = project;
  const activeId = useRef<string | undefined>(undefined);
  const cancel = useRef<HTMLButtonElement>(null);
  const [review, setReview] = useState<Review>();
  const [loading, setLoading] = useState(true);
  const [attempt, retry] = useState(0);
  const [readFailed, setReadFailed] = useState(false);
  const [changed, setChanged] = useState(false);
  const [removing, setRemoving] = useState(false);
  const [failure, setFailure] = useState<DescribedError>();

  useLayoutEffect(() => {
    activeId.current = id;
    return () => { activeId.current = undefined; };
  }, [id]);

  useLayoutEffect(() => {
    if (changed && !write.busy) cancel.current?.focus();
  }, [changed, write.busy]);

  useEffect(() => {
    let live = true;
    void readReview(api, id, kind).then(
      latest => { if (live && activeId.current === id) setReview(latest); },
      () => { if (live && activeId.current === id) setReadFailed(true); },
    ).finally(() => { if (live && activeId.current === id) setLoading(false); });
    return () => { live = false; };
  }, [api, id, kind, attempt]);

  async function removeReviewed() {
    const current = () => activeId.current === id && useProjects.getState().projects.some(item => item.id === id);
    if (!review || !current() || !write.lock(true)) return;
    setChanged(false);
    setFailure(undefined);
    async function reread() {
      try {
        return await readReview(api, id, kind);
      } catch {
        if (current()) {
          setReview(undefined);
          setReadFailed(true);
        }
      }
    }
    try {
      const latest = await reread();
      if (!latest || !current()) return;
      if (latest.preview.token !== review.preview.token || JSON.stringify(latest.machines) !== JSON.stringify(review.machines)) {
        setReview(latest);
        setChanged(true);
        return;
      }
      setRemoving(true);
      const result = await api.projectRemove(id, review.preview.token);
      if (result.cleanup_pending) flash(t("m33.projectCleanupPending"));
      if (activeId.current === id) close();
    } catch (cause) {
      if (!current()) return;
      const error = describeError(cause);
      if (error.code === "session_changed_during_deletion") {
        setRemoving(false);
        const latest = await reread();
        if (latest && current()) {
          setReview(latest);
          setChanged(true);
        }
      } else {
        setFailure(error);
      }
    } finally {
      if (activeId.current === id) setRemoving(false);
      write.lock(false);
    }
  }

  function refresh() {
    setReadFailed(false);
    setLoading(true);
    retry(attempt => attempt + 1);
  }

  const description = review ? t("m33.projectRemovalLoss", {
    sessions: review.preview.session_ids.length, messages: review.preview.queued_messages,
    items: review.preview.transcript_items,
  }) : t("next.projects.removeDescription");
  return <Modal size="confirm" title={t("next.projects.removeTitle", { name })}
    description={description} onClose={close} closeDisabled={write.busy}
    footer={<>
      <button type="button" className="btn btn-ghost" ref={cancel} autoFocus disabled={write.busy} onClick={close}>{t("common.cancel")}</button>
      {readFailed
        ? <button type="button" className="btn btn-outline" onClick={refresh}>{t("next.frame.retry")}</button>
        : <button type="button" className="btn btn-destructive" disabled={!review || write.busy}
          aria-busy={write.busy} onClick={event => { if (event.detail < 2) void removeReviewed(); }}>{t("project.remove")}</button>}
    </>}>
    <div className="project-removal-review">
      {loading ? <p role="status">{t("next.frame.loading")}</p> :
        write.busy && <p role="status">{t(removing ? "next.projects.removing" : "next.projects.removeChecking")}</p>}
      {changed && <p className="project-removal-changed" role="alert">{t("next.projects.removeChanged")}</p>}
      {readFailed && <p role="alert">{t("next.projects.removeReadFailed")}</p>}
      {failure && <div role="alert"><strong>{failure.title}</strong>{failure.detail && <p>{failure.detail}</p>}</div>}
      {review?.machines.length === 0 && <p>{t("next.projects.removeEmpty")}</p>}
      {!!review?.machines.length && <ul className="project-removal-machines" tabIndex={0}>
        {review.machines.map(machine => <li key={machine.id}>
          <strong>{machine.id === "local" ? t("next.machine.local") : hosts.find(host => host.id === machine.id)?.name ?? machine.id}</strong>
          <ul className="project-removal-workspaces">
            {machine.workspaces.map(workspace => <li key={workspace.key}>
              {workspace.path
                ? <span className="project-path"><code title={workspace.path}><bdi>{workspace.path}</bdi></code></span>
                : <span className="project-removal-no-worktree">{t("next.projects.removeNoWorktree")}</span>}
              <ul>{workspace.sessions.map(session => <li key={session.id} title={session.title}><bdi>{session.title}</bdi></li>)}</ul>
              {!!workspace.terminals.length && <small>{t("next.projects.removeTerminals", { n: workspace.terminals.length })}</small>}
            </li>)}
          </ul>
        </li>)}
      </ul>}
    </div>
  </Modal>;
}
