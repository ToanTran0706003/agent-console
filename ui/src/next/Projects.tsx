import { createContext, useEffect, useState, type ReactNode } from "react";
import type { Project } from "../bindings/Project";
import type { Repo } from "../bindings/Repo";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { useHosts } from "../state/hosts";
import { useProjects } from "../state/projects";
import { ErrorMessage } from "../ui/ErrorState";
import { Icon } from "../ui/Icon";
import { AddProject } from "./AddProject";
import { Machines } from "./Machines";
import { ConfirmRepoLocation, remoteHost, RepoMapping, RepoRemovalButton, type Mapping } from "./RepoMapping";
import { SettingsGroup } from "./settings/primitives/SettingsGroup";
import type { SettingsPane } from "./settingsSections";
import "./Projects.css";

function Path({ path, label, id }: { path: string; label?: string; id?: string }) {
  return <span className="project-path" id={id}>{label}<code title={path}><bdi>{path}</bdi></code></span>;
}

export function ProjectsOverview({ panes, onOpen }: { panes: SettingsPane[]; onOpen: (id: string) => void }) {
  const t = useT();
  const api = useApi();
  const { projects, loading, loaded, error, load } = useProjects();
  const [adding, add] = useState(false);
  const [createdId, setCreatedId] = useState<string>();
  const projectsById = new Map(projects.map(project => [project.id, project]));
  useEffect(() => {
    if (createdId && projects.some(project => project.id === createdId)) onOpen(`repo-${createdId}`);
  }, [createdId, onOpen, projects]);
  return <>
      <div className="projects-overview">
        <button data-project-add className="btn btn-default" type="button" onClick={() => { setCreatedId(undefined); add(true); }}>{t("sidebar.addProject")}</button>
        {!loaded && !error && <p role="status">{t("next.frame.loading")}</p>}
        {error && <div className="startup-error" role="alert">
          <ErrorMessage error={describeError(error.cause)} />
          <button autoFocus={!projects.length} data-project-retry className="btn btn-default" disabled={loading} onClick={() => void load(api).catch(() => undefined)}>{t("next.frame.retry")}</button>
        </div>}
        {loaded && !loading && !error && !projects.length && <p className="settings-description">{t("settings.nav.noProjects")}</p>}
        {!!projects.length && <ul className="projects-list">
          {panes.flatMap(pane => {
            const project = pane.projectId ? projectsById.get(pane.projectId) : undefined;
            if (!project) return [];
            const pathId = `project-path-${pane.id}`;
            const summaryId = `project-summary-${pane.id}`;
            return <li key={pane.id}>
              <button id={`project-row-${pane.id}`} type="button" className="btn project-overview-row" aria-label={pane.title}
                aria-describedby={`${pathId} ${summaryId}`}
                onClick={() => onOpen(pane.id)}>
                <span className="mono" data-project-swatch={pane.monogram?.color} aria-hidden="true">{pane.monogram?.letter}</span>
                <span className="project-overview-label">
                  <strong title={pane.title}>{pane.title}</strong>
                  {project.root_path ? <Path id={pathId} path={project.root_path} /> : <small id={pathId}>{t("next.projects.remoteOnly")}</small>}
                </span>
                <small id={summaryId} className="project-overview-summary">{t("next.worktrees.count", { n: project.repos.length })}</small>
                <Icon name="chevr" />
              </button>
            </li>;
          })}
        </ul>}
      </div>
    {adding && <AddProject onClose={() => add(false)} onDone={added => {
      add(false);
      const project = added[0];
      if (!project) return;
      setCreatedId(project.id);
      // The native event can reach Settings after the Add command resolves.
      if (!useProjects.getState().projects.some(item => item.id === project.id)) void load(api).catch(() => undefined);
    }} />}
  </>;
}

type WriteLock = { busy: boolean; lock: (busy: boolean) => boolean };
export const ProjectWriteLock = createContext<WriteLock | null>(null);

type Location = Mapping & { machine: string; enabled: boolean; local: boolean };
type LocationEdit = { kind: "attachRepo" } | { kind: "mapCopy" | "addLocalCopy"; repo: string } | { kind: "editPath"; location: Location };
type LocationRemoval = { kind: "detachRepo"; repo: Repo; locations: Location[] } |
  { kind: "unlinkCopy"; repo: Repo; location: Location };

export function ProjectEditor({ project, write, identity, configuration }: {
  project: Project; write: WriteLock; identity: ReactNode; configuration: ReactNode;
}) {
  const api = useApi();
  const t = useT();
  const { busy, lock } = write;
  const { hosts, error, load } = useHosts();
  const local = hosts.find(host => host.kind === "local");
  const remote = hosts.filter(remoteHost);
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
  }, [api, hosts, project.repos, attempt]);
  async function remove() {
    if (!lock(true)) return;
    fail(undefined);
    try {
      await api.projectRemove(project.id);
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
  let mappingForm: ReactNode;
  if (editing) {
    const mapping = editing.kind === "editPath" ? editing.location : undefined;
    const available = editing.kind === "attachRepo" ? hosts.filter(host => host.kind === "local" || remoteHost(host)) :
      mapping ? hosts.filter(host => host.id === mapping.host) : editing.kind === "addLocalCopy" ? (local ? [local] : []) :
      remote.filter(host => editing.kind !== "mapCopy" || !paths?.some(path => path.host === host.id && path.repo === editing.repo));
    mappingForm = <RepoMapping projects={[project]} hosts={available} mapping={mapping} action={editing.kind}
      repository={"repo" in editing ? editing.repo : undefined} setup={editing.kind === "mapCopy" ? () => openMachineSetup(true) : undefined}
      cancel={() => edit(undefined)} done={() => { edit(undefined); refreshLocations(); }} busy={busy} lock={lock} />;
  }
  const projectLocations = mappingForm ?? <>
    {project.root_path ? <Path label={t("next.worktrees.folder")} path={project.root_path} /> : <small>{t("next.projects.remoteOnly")}</small>}
    <div className="machine-row">
      <strong>{t("next.worktrees.found")}</strong>
      {project.kind !== "folder" && <button disabled={busy} onClick={() => edit({ kind: "attachRepo" })}>{t("next.projects.attachRepo")}</button>}
    </div>
    {!project.repos.length && <p>{t("addProject.noGit")}</p>}
    {(failed || error) ? <div className="machine-row" role="alert"><span>{t("next.projects.locationsFailed")}</span>
      <button autoFocus onClick={() => error ? void load(api).catch(() => undefined) : refreshLocations()}>{t("next.frame.retry")}</button>
    </div> : !paths && <p role="status">{t("next.frame.loading")}</p>}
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
          <Path path={location.path} />
        </div>)}
      </section>;
    })}
  </>;
  return <>
    {identity}
    <SettingsGroup title={t("next.projects.locations")}>
      <div className="machines machine-stack projects project-editor">{projectLocations}</div>
    </SettingsGroup>
    {configuration}
    <SettingsGroup title={t("next.projects.removal")}>
      <div className="machines machine-stack projects project-editor">
        {confirm === "project" ? <>
          <p>{t("next.worktrees.remove", { name: project.name })}</p>
          {alert}
          <div className="machine-row machine-actions">
            <button autoFocus disabled={busy} onClick={() => { ask(undefined); fail(undefined); }}>{t("common.cancel")}</button>
            <button className="danger" disabled={busy} aria-busy={busy} onClick={() => void remove()}>{t("project.remove")}</button>
          </div>
        </> : <>
          <p>{t("next.worktrees.kept")}</p>
          <button className="danger" disabled={busy} onClick={() => { fail(undefined); ask("project"); }}>{t("project.remove")}</button>
        </>}
      </div>
    </SettingsGroup>
    {machineSetup && <Machines close={() => openMachineSetup(false)} />}
    {confirm && confirm !== "project" && <ConfirmRepoLocation kind={confirm.kind} name={confirm.repo.name}
      locations={confirm.kind === "detachRepo" ? confirm.locations : [confirm.location]} cancel={() => ask(undefined)}
      change={async () => {
        if (!lock(true)) return;
        try {
          if (confirm.kind === "detachRepo") await api.projectDetachRepo(project.id, confirm.repo.id);
          else if (confirm.location.local) await api.projectSetLocalRepoPath(project.id, confirm.repo.id, null);
          else await api.hostSetRepoPath(confirm.location.host, confirm.repo.id, null);
          ask(undefined);
          refreshLocations();
        } finally { lock(false); }
      }} />}
  </>;
}
