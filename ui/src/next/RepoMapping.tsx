import { useEffect, useState } from "react";
import type { Project } from "../bindings/Project";
import type { Host } from "../bindings/Host";
import { useApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { useT } from "../i18n";
import { ErrorMessage } from "../ui/ErrorState";

export type Mapping = { repo: string; host: string; path: string };
export const remoteHost = (host: Host) => host.kind === "ssh" || host.kind === "wsl";

export function validRepoPath(path: string) {
  const parts = path.split("/");
  return /^\/(?!\/)/.test(path) && !/[\\\x00-\x1f\x7f-\x9f]/.test(path) && !parts.includes("..") &&
    parts.some(part => part && part !== ".") && new TextEncoder().encode(path).length <= 4096;
}

export function RepoMapping({ projects, hosts, mapping, done, cancel, busy, lock }: {
  projects: Project[]; hosts: Host[]; mapping?: Mapping; done: (project: Project, host: string, repo: string) => void;
  cancel: () => void; busy: boolean; lock: (value: boolean) => void;
}) {
  const t = useT();
  const [projectId, select] = useState(projects[0]?.id);
  const project = projects.find(p => p.id === projectId);
  const [repoId, pick] = useState(mapping?.repo);
  const [hostId, choose] = useState(mapping?.host ?? hosts.find(h => h.enabled)?.id);
  const repo = project?.repos.find(r => r.id === repoId) ?? project?.repos[0];
  const host = hosts.find(h => h.id === hostId);
  return <div className="machine-stack mapping-form">
    {projects.length > 1 && <label>{t("details.project")}<select value={projectId} disabled={busy} onChange={e => select(e.target.value)}>
      {projects.map(p => <option key={p.id} value={p.id}>{p.name}</option>)}
    </select></label>}
    <div className="machine-fields">
      <label>{t("next.create.repo")}<select value={repo?.id} disabled={busy || !!mapping} onChange={e => pick(e.target.value)}>
        {project?.repos.map(r => <option key={r.id} value={r.id}>{r.name}</option>)}
      </select></label>
      <label>{t("next.create.machine")}<select value={hostId} disabled={busy || !!mapping} onChange={e => choose(e.target.value)}>
        {hosts.map(h => <option key={h.id} value={h.id} disabled={!h.enabled}>{h.name}</option>)}
      </select></label>
    </div>
    {project && repo && host?.enabled ? <PathField key={JSON.stringify([repo.id, host.id])} host={host.id} repo={repo.id}
      busy={busy} lock={lock} cancel={cancel} done={() => done(project, host.id, repo.id)} /> :
      <button onClick={cancel}>{t("common.cancel")}</button>}
  </div>;
}

function PathField({ host, repo, busy, lock, cancel, done }: {
  host: string; repo: string; busy: boolean; lock: (busy: boolean) => void; cancel: () => void; done: () => void;
}) {
  const api = useApi();
  const t = useT();
  const [saved, setSaved] = useState<string>();
  const [draft, edit] = useState("");
  const [attempt, retry] = useState(0);
  const [error, fail] = useState<ReturnType<typeof describeError>>();
  useEffect(() => {
    let live = true;
    fail(undefined);
    void api.hostRepoPath(host, repo).then(value => {
      if (live) { setSaved(value ?? ""); edit(value ?? ""); }
    }, cause => { if (live) fail(describeError(cause)); });
    return () => { live = false; };
  }, [api, host, repo, attempt]);
  async function save() {
    lock(true);
    fail(undefined);
    try {
      await api.hostSetRepoPath(host, repo, draft.trim());
      done();
    } catch (cause) { fail(describeError(cause)); }
    finally { lock(false); }
  }
  return <>
    <label>{t("vm22.repoPath")}<input value={draft} disabled={busy || saved === undefined} onChange={e => edit(e.target.value)} /></label>
    {saved === undefined && !error && <span role="status">{t("next.frame.loading")}</span>}
    {error && <div role="alert"><ErrorMessage error={error} />
      {saved === undefined && <button onClick={() => retry(attempt + 1)}>{t("next.frame.retry")}</button>}
    </div>}
    <div className="machine-row machine-actions">
      <button disabled={busy} onClick={cancel}>{t("common.cancel")}</button>
      <button className="primary" disabled={busy || saved === undefined || saved === draft.trim() || !validRepoPath(draft.trim())}
        aria-busy={busy} onClick={() => void save()}>{t("common.save")}</button>
    </div>
  </>;
}
