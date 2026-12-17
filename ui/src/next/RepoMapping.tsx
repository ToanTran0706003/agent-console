import { useEffect, useId, useState } from "react";
import type { Project } from "../bindings/Project";
import type { Host } from "../bindings/Host";
import { useApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { useT } from "../i18n";
import { ErrorMessage } from "../ui/ErrorState";
import { Modal } from "../ui/Modal";

export type Mapping = { repo: string; host: string; path: string };
export const remoteHost = (host: Host) => host.kind === "ssh" || host.kind === "wsl";

export function validRepoPath(path: string) {
  const parts = path.split("/");
  return /^\/(?!\/)/.test(path) && !/[\\\x00-\x1f\x7f-\x9f]/.test(path) && !parts.includes("..") &&
    parts.some(part => part && part !== ".") && new TextEncoder().encode(path).length <= 4096;
}

type LocationAction = "attachRepo" | "mapCopy" | "editPath" | "addLocalCopy";

export function RepoMapping({ projects, hosts, mapping, repository, action, setup, done, cancel, busy, lock }: {
  projects: Project[]; hosts: Host[]; mapping?: Mapping; done: (project: Project, host: string, repo: string) => void;
  repository?: string; action?: LocationAction; setup?: () => void;
  cancel: () => void; busy: boolean; lock: (value: boolean) => void;
}) {
  const t = useT();
  const api = useApi();
  const enabledHosts = hosts.filter(host => host.enabled);
  const [projectId, select] = useState(projects[0]?.id);
  const project = projects.find(p => p.id === projectId);
  const [repoId, pick] = useState<string>();
  const [hostId, choose] = useState(mapping?.host ?? enabledHosts[0]?.id ?? "");
  const fixedRepo = mapping?.repo ?? repository;
  const selectedRepo = project?.repos.find(r => r.id === (fixedRepo ?? repoId));
  const repo = selectedRepo ?? (fixedRepo ? undefined : project?.repos[0]);
  const host = enabledHosts.find(h => h.id === hostId);
  const attach = action === "attachRepo";
  const showMachine = !mapping && action !== "addLocalCopy";

  async function save(path: string) {
    if (!project || !host) return;
    if (attach) {
      const updated = await api.projectAttachRepo({ project_id: project.id, host_id: host.id, path });
      const added = updated.repos.find(member => !project.repos.some(previous => previous.id === member.id));
      if (added) done(updated, host.id, added.id);
    } else if (repo) {
      if (host.kind === "local") done(await api.projectSetLocalRepoPath(project.id, repo.id, path), host.id, repo.id);
      else {
        await api.hostSetRepoPath(host.id, repo.id, path);
        done(project, host.id, repo.id);
      }
    }
  }

  return <div className="machine-stack mapping-form">
    {action && <h3>{t(`next.projects.${action}`)}{!attach && repo && <span title={repo.name}> · {repo.name}</span>}</h3>}
    {mapping && host && <p>{host.kind === "local" ? t("next.machine.local") : host.name}</p>}
    {projects.length > 1 && <label>{t("details.project")}<select value={projectId} disabled={busy} onChange={e => select(e.target.value)}>
      {projects.map(p => <option key={p.id} value={p.id}>{p.name}</option>)}
    </select></label>}
    <div className={action ? "machine-stack" : "machine-fields"}>
      {!action && <label>{t("next.create.repo")}<select value={repo?.id} disabled={busy} onChange={e => pick(e.target.value)}>
        {project?.repos.map(r => <option key={r.id} value={r.id}>{r.name}</option>)}
      </select></label>}
      {showMachine && enabledHosts.length > 0 && <label>{t(action ? "next.projects.chooseMachine" : "next.create.machine")}<select value={host?.id ?? ""}
        autoFocus={!!action} disabled={busy} onChange={e => choose(e.target.value)}>
        {!host && <option value="" disabled>{t("next.projects.chooseMachine")}</option>}
        {enabledHosts.map(h => <option key={h.id} value={h.id}>{h.kind === "local" ? t("next.machine.local") : h.name}</option>)}
      </select></label>}
    </div>
    {project && (attach || repo) && host ? <PathField key={JSON.stringify([repo?.id, host.id])} host={host}
      repo={attach ? undefined : repo?.id} initial={attach ? "" : repo?.path ?? ""} action={action}
      busy={busy} lock={lock} cancel={cancel} save={save} /> : <>
      {setup && !enabledHosts.length && <p>{t("next.projects.noCopyMachines")}</p>}
      <div className="machine-row machine-actions">
        <button autoFocus={!setup} onClick={cancel}>{t("common.cancel")}</button>
        {setup && <button autoFocus className="primary" onClick={setup}>{t("sshAdd.add")}</button>}
      </div>
    </>}
  </div>;
}

function PathField({ host, repo, initial, action, busy, lock, cancel, save }: {
  host: Host; repo?: string; initial: string; action?: LocationAction; busy: boolean; lock: (busy: boolean) => void;
  cancel: () => void; save: (path: string) => Promise<void>;
}) {
  const api = useApi();
  const t = useT();
  const local = host.kind === "local";
  const read = !local && !!repo;
  const [saved, setSaved] = useState(read ? undefined : initial);
  const [draft, edit] = useState(read ? "" : initial);
  const [attempt, retry] = useState(0);
  const [error, fail] = useState<ReturnType<typeof describeError>>();
  useEffect(() => {
    if (!read || !repo) return;
    let live = true;
    fail(undefined);
    void api.hostRepoPath(host.id, repo).then(value => {
      if (live) { setSaved(value ?? ""); edit(value ?? ""); }
    }, cause => { if (live) fail(describeError(cause)); });
    return () => { live = false; };
  }, [api, host.id, read, repo, attempt]);
  async function run(action: () => Promise<void>) {
    if (busy) return;
    lock(true);
    fail(undefined);
    try { await action(); }
    catch (cause) { fail(describeError(cause)); }
    finally { lock(false); }
  }
  const valid = local ? !!draft : validRepoPath(draft.trim());
  const alreadyMapped = action === "mapCopy" && !!saved;
  const ready = !busy && valid && saved !== undefined && saved !== draft.trim() && !alreadyMapped;
  return <form className="machine-stack" onSubmit={e => { e.preventDefault(); if (ready) void run(() => save(draft.trim())); }}>
    <div className={local ? "machine-fields" : undefined}>
      <label>{t(action ? "next.projects.repoPath" : "vm22.repoPath")}<input value={draft} readOnly={local}
        autoComplete="off" spellCheck={false} autoFocus={action === "editPath" && !local}
        disabled={busy || saved === undefined} onChange={e => edit(e.target.value)} /></label>
      {local && <button type="button" disabled={busy} onClick={() => void run(async () => {
        const path = await api.pickFolder();
        if (path) edit(path);
      })}>{t("addProject.chooseFolder")}</button>}
    </div>
    {saved === undefined && !error && <span role="status">{t("next.frame.loading")}</span>}
    {alreadyMapped && <p role="alert">{t("next.projects.copyAlreadyMapped")}</p>}
    {error && <div role="alert"><ErrorMessage error={error} />
      {saved === undefined && <button type="button" onClick={() => retry(attempt + 1)}>{t("next.frame.retry")}</button>}
    </div>}
    <div className="machine-row machine-actions">
      <button type="button" disabled={busy} onClick={cancel}>{t("common.cancel")}</button>
      <button type="submit" className="primary" disabled={!ready} aria-busy={busy}>
        {t(action && action !== "editPath" ? `next.projects.${action}` : "common.save")}
      </button>
    </div>
  </form>;
}

type RepoRemoval = "detachRepo" | "unlinkCopy";

export function RepoRemovalButton({ kind, disabled, reason, onClick }: {
  kind: RepoRemoval; disabled?: boolean; reason?: string; onClick: () => void;
}) {
  const t = useT();
  const reasonId = useId();
  return <>
    <button className="danger" disabled={disabled || !!reason} title={reason}
      aria-describedby={reason ? reasonId : undefined} onClick={onClick}>{t(`next.projects.${kind}`)}</button>
    {reason && <span hidden id={reasonId}>{reason}</span>}
  </>;
}

export function ConfirmRepoLocation({ kind, name, locations, cancel, change }: {
  kind: RepoRemoval; name: string;
  locations: { machine: string; path: string }[]; cancel: () => void; change: () => Promise<void>;
}) {
  const t = useT();
  const [busy, lock] = useState(false);
  const [error, fail] = useState<ReturnType<typeof describeError>>();
  async function submitRemoval() {
    if (busy) return;
    lock(true);
    fail(undefined);
    try { await change(); }
    catch (cause) { fail(describeError(cause)); }
    finally { lock(false); }
  }
  const detach = kind === "detachRepo";
  return <Modal size="confirm" title={t(detach ? "next.projects.confirmDetach" : "next.projects.confirmUnlink", { name })}
    onClose={cancel} closeDisabled={busy} footer={<>
      <button type="button" autoFocus className="btn btn-ghost" disabled={busy} onClick={cancel}>{t("common.cancel")}</button>
      <button type="button" className="btn btn-destructive" disabled={busy} aria-busy={busy} onClick={() => void submitRemoval()}>{t(`next.projects.${kind}`)}</button>
    </>}>
    <div className="repo-confirm">
      {detach && <p>{t("next.projects.detachScope")}</p>}
      <p>{t("next.projects.filesStay")}</p>
      {locations.length > 0 && <ul>{locations.map(({ machine, path }, index) => <li key={index}>
        <strong>{machine}</strong><code><bdi>{path}</bdi></code>
      </li>)}</ul>}
      {error && <div role="alert"><ErrorMessage error={error} /></div>}
    </div>
  </Modal>;
}
