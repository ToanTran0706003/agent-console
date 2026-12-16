import { useEffect, useState } from "react";
import type { Project } from "../bindings/Project";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { useHosts } from "../state/hosts";
import { useProjects } from "../state/projects";
import { ErrorMessage } from "../ui/ErrorState";
import { Icon } from "../ui/Icon";
import { Modal } from "../ui/Modal";
import { AddProject } from "./AddProject";
import { remoteHost, RepoMapping, type Mapping } from "./RepoMapping";
import "./Projects.css";

function Path({ path, label }: { path: string; label: string }) {
  return <span className="project-path">{label}<code title={path}><bdi>{path}</bdi></code></span>;
}

export function Projects({ initial, close }: { initial?: string; close: () => void }) {
  const t = useT();
  const api = useApi();
  const { projects, loading, error, load } = useProjects();
  const [id, select] = useState(initial ?? projects[0]?.id);
  const project = projects.find(p => p.id === id) ?? projects[0];
  const [busy, lock] = useState(false);
  const [adding, add] = useState(false);
  const [revision, reload] = useState(0);
  return <>
    <Modal variant="palette" title={t("next.frame.projects")} onClose={close} closeDisabled={busy}>
      <div className="machines machine-stack projects">
        <div className="machine-row">
          <h2>{t("next.frame.projects")}</h2>
          <button className="primary" disabled={busy} onClick={() => add(true)}>{t("sidebar.addProject")}</button>
          <button disabled={busy} onClick={close}>{t("common.close")}</button>
        </div>
        {loading && <p role="status">{t("next.frame.loading")}</p>}
        {error && <div className="startup-error" role="alert">
          <h1>{t("next.frame.failed")}</h1>
          <ErrorMessage error={describeError(error.cause)} />
          <button autoFocus={!project} className="primary" disabled={loading} onClick={() => void load(api).catch(() => undefined)}>{t("next.frame.retry")}</button>
        </div>}
        {!loading && !error && !project && <p>{t("next.create.empty")}</p>}
        <div className="machine-columns">
          <div className="machine-stack project-list">
            {projects.map(p => <button key={p.id} autoFocus={p.id === project?.id} aria-label={p.name} aria-pressed={p.id === project?.id}
              disabled={busy} onClick={() => select(p.id)}>
              <strong title={p.name}>{p.name}</strong>
              {p.root_path ? <Path label={t("next.worktrees.folder")} path={p.root_path} /> : <small>{t("next.projects.remoteOnly")}</small>}
              <small>{t("next.worktrees.count", { n: p.repos.length })}{p.hidden && " · " + t("next.worktrees.hidden")}</small>
            </button>)}
          </div>
          {project && <Editor key={project.id} project={project} busy={busy} lock={lock} revision={revision} />}
        </div>
      </div>
    </Modal>
    {adding && <AddProject onClose={() => add(false)} onDone={added => {
      select(added[0]?.id);
      reload(revision + 1);
      add(false);
    }} />}
  </>;
}

function Editor({ project, busy, lock, revision }: {
  project: Project; busy: boolean; lock: (value: boolean) => void; revision: number;
}) {
  const api = useApi();
  const t = useT();
  const { hosts, error, load } = useHosts();
  const remote = hosts.filter(remoteHost);
  const [name, rename] = useState(project.name);
  const [editing, edit] = useState<Mapping | "new">();
  const [confirm, ask] = useState<Mapping | "project">();
  const [paths, setPaths] = useState<Mapping[]>();
  const [failed, setFailed] = useState(false);
  const [attempt, retry] = useState(0);
  const [failure, fail] = useState<ReturnType<typeof describeError>>();
  useEffect(() => {
    let live = true;
    setPaths(undefined);
    setFailed(false);
    const reads = project.repos.flatMap(repo => hosts.filter(remoteHost).map(async host => {
      const path = await api.hostRepoPath(host.id, repo.id);
      return path ? [{ host: host.id, repo: repo.id, path }] : [];
    }));
    void Promise.all(reads).then(rows => { if (live) setPaths(rows.flat()); }, () => { if (live) setFailed(true); });
    return () => { live = false; };
  }, [api, hosts, project.repos, attempt, revision]);
  async function save() {
    if (busy) return;
    lock(true);
    fail(undefined);
    try {
      if (confirm === "project") await api.projectRemove(project.id);
      else if (confirm) {
        await api.hostSetRepoPath(confirm.host, confirm.repo, null);
        retry(attempt + 1);
      } else rename((await api.projectUpdate(project.id, { name: name.trim() })).name);
      ask(undefined);
    } catch (cause) { fail(describeError(cause)); }
    finally { lock(false); }
  }
  const alert = failure && <div role="alert"><ErrorMessage error={failure} /></div>;
  if (confirm) return <div className="machine-stack">
    <p>{confirm === "project" ? t("next.worktrees.remove", { name: project.name }) :
      t("next.worktrees.unlink", { name: hosts.find(h => h.id === confirm.host)?.name ?? confirm.host, path: confirm.path })}</p>
    {alert}
    <div className="machine-row machine-actions">
      <button autoFocus disabled={busy} onClick={() => { ask(undefined); fail(undefined); }}>{t("common.cancel")}</button>
      <button className="danger" disabled={busy} aria-busy={busy} onClick={() => void save()}>
        {t(confirm === "project" ? "project.remove" : "next.worktrees.removeMapping")}
      </button>
    </div>
  </div>;
  if (editing) return <RepoMapping projects={[project]} hosts={remote} mapping={editing === "new" ? undefined : editing}
    cancel={() => edit(undefined)} done={() => { edit(undefined); retry(attempt + 1); }} busy={busy} lock={lock} />;
  return <div className="machine-stack project-editor">
    <label>{t("settings.projects.name")}<input title={name} value={name} disabled={busy} onChange={e => rename(e.target.value)} /></label>
    {project.root_path ? <Path label={t("next.worktrees.folder")} path={project.root_path} /> : <small>{t("next.projects.remoteOnly")}</small>}
    <div className="machine-row">
      <strong>{t("next.worktrees.found")}</strong>
      {!!project.repos.length && remote.some(h => h.enabled) &&
        <button disabled={busy} onClick={() => edit("new")}>{t("next.worktrees.register")}</button>}
    </div>
    {!project.repos.length && <p>{t("addProject.noGit")}</p>}
    {(failed || error) ? <p role="alert">{t("next.frame.failed")}
      <button onClick={() => error ? void load(api).catch(() => undefined) : retry(attempt + 1)}>{t("next.frame.retry")}</button>
    </p> : !paths && <p role="status">{t("next.frame.loading")}</p>}
    {project.repos.map(repo => <div key={repo.id} className="machine-stack repo-row">
      <div className="machine-row">
        <strong title={repo.name}>{repo.name}</strong>
        <small>{t(repo.path ? "next.machine.local" : "next.projects.noLocalCopy")}</small>
      </div>
      {repo.path && <Path label={t("next.worktrees.path")} path={repo.path} />}
      {paths?.filter(p => p.repo === repo.id).map(p => {
        const host = hosts.find(h => h.id === p.host);
        return <div className="repo-mapping" key={p.host}>
          <Icon name="monitor" />
          <strong title={host?.name}>{host?.name}</strong>
          <Path label="" path={p.path} />
          {host?.enabled ? <button disabled={busy} onClick={() => edit(p)}>{t("next.worktrees.edit")}</button> : <small>{t("next.machine.offline")}</small>}
          <button className="danger" title={t("next.worktrees.removeMapping")} aria-label={t("next.worktrees.removeMapping")}
            disabled={busy} onClick={() => { fail(undefined); ask(p); }}><Icon name="trash" /></button>
        </div>;
      })}
    </div>)}
    <div className="machine-stack machine-danger">
      <p>{t("next.worktrees.kept")}</p>
      <button className="danger" disabled={busy} onClick={() => { fail(undefined); ask("project"); }}>{t("project.remove")}</button>
    </div>
    {alert}
    {name !== project.name && <div className="machine-row machine-actions project-save">
      <button disabled={busy} onClick={() => { rename(project.name); fail(undefined); }}>{t("common.cancel")}</button>
      <button className="primary" disabled={busy || !name.trim() || name.trim() === project.name} aria-busy={busy}
        onClick={() => void save()}>{t("common.save")}</button>
    </div>}
  </div>;
}
