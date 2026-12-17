import { useEffect, useState } from "react";
import type { Project } from "../bindings/Project";
import type { Repo } from "../bindings/Repo";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { useHosts } from "../state/hosts";
import { useProjects } from "../state/projects";
import { ErrorMessage } from "../ui/ErrorState";
import { Icon } from "../ui/Icon";
import { Modal } from "../ui/Modal";
import { AddProject } from "./AddProject";
import { Machines } from "./Machines";
import { ConfirmRepoLocation, remoteHost, RepoMapping, RepoRemovalButton, type Mapping } from "./RepoMapping";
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
          <div className="machine-stack projects-list">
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
      reload(value => value + 1);
      add(false);
    }} />}
  </>;
}

type Location = Mapping & { machine: string; enabled: boolean; local: boolean };
type LocationEdit = { kind: "attachRepo" } | { kind: "mapCopy" | "addLocalCopy"; repo: string } | { kind: "editPath"; location: Location };
type LocationRemoval = { kind: "detachRepo"; repo: Repo; locations: Location[] } |
  { kind: "unlinkCopy"; repo: Repo; location: Location };

function Editor({ project, busy, lock, revision }: {
  project: Project; busy: boolean; lock: (value: boolean) => void; revision: number;
}) {
  const api = useApi();
  const t = useT();
  const { hosts, error, load } = useHosts();
  const local = hosts.find(host => host.kind === "local");
  const remote = hosts.filter(remoteHost);
  const [name, rename] = useState(project.name);
  const [editing, edit] = useState<LocationEdit>();
  const [confirm, ask] = useState<LocationRemoval | "project">();
  const [machineSetup, openMachineSetup] = useState(false);
  const [paths, setPaths] = useState<Mapping[]>();
  const [failed, setFailed] = useState(false);
  const [attempt, retry] = useState(0);
  const [failure, fail] = useState<ReturnType<typeof describeError>>();
  useEffect(() => {
    let live = true;
    setPaths(undefined);
    setFailed(false);
    const reads = project.repos.flatMap(repo => hosts.filter(host => host.kind !== "local").map(async host => {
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
      else rename((await api.projectUpdate(project.id, { name: name.trim() })).name);
      ask(undefined);
    } catch (cause) { fail(describeError(cause)); }
    finally { lock(false); }
  }
  function refreshLocations() { retry(value => value + 1); }
  function locationsFor(repo: Repo): Location[] {
    const locations: Location[] = [];
    if (repo.path) locations.push({ host: local?.id ?? "local", repo: repo.id, path: repo.path,
      machine: t("next.machine.local"), local: true, enabled: !!local?.enabled });
    for (const path of paths ?? []) {
      if (path.repo !== repo.id) continue;
      const host = hosts.find(host => host.id === path.host);
      locations.push({ ...path, machine: host?.name ?? path.host, local: false, enabled: !!host?.enabled });
    }
    return locations;
  }
  const alert = failure && <div role="alert"><ErrorMessage error={failure} /></div>;
  if (confirm === "project") return <div className="machine-stack">
    <p>{t("next.worktrees.remove", { name: project.name })}</p>
    {alert}
    <div className="machine-row machine-actions">
      <button autoFocus disabled={busy} onClick={() => { ask(undefined); fail(undefined); }}>{t("common.cancel")}</button>
      <button className="danger" disabled={busy} aria-busy={busy} onClick={() => void save()}>
        {t("project.remove")}
      </button>
    </div>
  </div>;
  if (machineSetup) return <Machines close={() => openMachineSetup(false)} />;
  if (editing) {
    const mapping = editing.kind === "editPath" ? editing.location : undefined;
    const available = editing.kind === "attachRepo" ? hosts.filter(host => host.kind === "local" || remoteHost(host)) :
      mapping ? hosts.filter(host => host.id === mapping.host) : editing.kind === "addLocalCopy" ? (local ? [local] : []) :
      remote.filter(host => editing.kind !== "mapCopy" || !paths?.some(path => path.host === host.id && path.repo === editing.repo));
    return <RepoMapping projects={[project]} hosts={available} mapping={mapping} action={editing.kind}
      repository={"repo" in editing ? editing.repo : undefined} setup={editing.kind === "mapCopy" ? () => openMachineSetup(true) : undefined}
      cancel={() => edit(undefined)} done={() => { edit(undefined); refreshLocations(); }} busy={busy} lock={lock} />;
  }
  return <div className="machine-stack project-editor">
    <label>{t("settings.projects.name")}<input title={name} value={name} disabled={busy} onChange={e => rename(e.target.value)} /></label>
    {project.root_path ? <Path label={t("next.worktrees.folder")} path={project.root_path} /> : <small>{t("next.projects.remoteOnly")}</small>}
    <div className="machine-row">
      <strong>{t("next.worktrees.found")}</strong>
      {project.kind !== "folder" && <button disabled={busy} onClick={() => edit({ kind: "attachRepo" })}>{t("next.projects.attachRepo")}</button>}
    </div>
    {!project.repos.length && <p>{t("addProject.noGit")}</p>}
    {(failed || error) ? <p role="alert">{t("next.frame.failed")}
      <button onClick={() => error ? void load(api).catch(() => undefined) : refreshLocations()}>{t("next.frame.retry")}</button>
    </p> : !paths && <p role="status">{t("next.frame.loading")}</p>}
    {project.repos.map(repo => {
      const locations = locationsFor(repo);
      const detachReason = project.repos.length === 1 ? t("error.code.last_repository") : undefined;
      const unlinkReason = paths && !error && locations.length === 1 ? t("error.code.last_location") : undefined;
      return <section key={repo.id} aria-label={repo.name} className="machine-stack repo-row">
        <div className="machine-row">
          <strong title={repo.name}>{repo.name}</strong>
          <div className="repo-actions">
            {!repo.path && local?.enabled && <button disabled={busy} onClick={() => edit({ kind: "addLocalCopy", repo: repo.id })}>{t("next.projects.addLocalCopy")}</button>}
            <button disabled={busy || !paths} onClick={() => edit({ kind: "mapCopy", repo: repo.id })}>{t("next.projects.mapCopy")}</button>
            <RepoRemovalButton kind="detachRepo" disabled={busy || !paths || !!error} reason={detachReason}
              onClick={() => ask({ kind: "detachRepo", repo, locations })} />
          </div>
        </div>
        {!repo.path && <small>{t("next.projects.noLocalCopy")}</small>}
        {locations.map(location => <div className="repo-mapping" key={location.host}>
          <Icon name="monitor" />
          <strong title={location.machine}>{location.machine}</strong>
          <div className="repo-actions">
            {location.enabled ? <button disabled={busy} onClick={() => edit({ kind: "editPath", location })}>{t("next.projects.editPath")}</button> :
              !location.local && <small>{t("next.machine.offline")}</small>}
            <RepoRemovalButton kind="unlinkCopy" disabled={busy || !paths || !!error} reason={unlinkReason}
              onClick={() => ask({ kind: "unlinkCopy", repo, location })} />
          </div>
          <Path label="" path={location.path} />
        </div>)}
      </section>;
    })}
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
    {confirm && <ConfirmRepoLocation kind={confirm.kind} name={confirm.repo.name}
      locations={confirm.kind === "detachRepo" ? confirm.locations : [confirm.location]} cancel={() => ask(undefined)}
      change={async () => {
        if (confirm.kind === "detachRepo") await api.projectDetachRepo(project.id, confirm.repo.id);
        else if (confirm.location.local) await api.projectSetLocalRepoPath(project.id, confirm.repo.id, null);
        else await api.hostSetRepoPath(confirm.location.host, confirm.repo.id, null);
        ask(undefined);
        refreshLocations();
      }} />}
  </div>;
}
