import { ErrorState } from "../ui/ErrorState";
import { useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import type { AddProjectInput } from "../bindings/AddProjectInput";
import type { Project } from "../bindings/Project";
import type { ScanResult } from "../bindings/ScanResult";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError, type DescribedError } from "../ipc/errorText";
import { Icon, type IconName } from "../ui/Icon";
import { Modal } from "../ui/Modal";
import { useHosts } from "../state/hosts";
import { useProjects } from "../state/projects";
import { Machines } from "./Machines";
import { remoteHost, RepoMapping, validRepoPath } from "./RepoMapping";
import "./Projects.css";

type Step = "start" | "group" | "nogit" | "clone" | "create" | "remote" | "remoteAdd";

/**
 * "Add a project" (S-AP-1..5): Browse folder (a repo is added at once, several repos ask whether to group
 * them, a folder without Git can be opened as a folder), add a remote checkout, clone, or create. Every
 * rejected call shows its message under the fields and the dialog stays open. `onDone` gets the new projects.
 */
export function AddProject(props: { onDone: (projects: Project[], machine?: string, repository?: string) => void; onClose: () => void }) {
  const { onDone, onClose } = props;
  const t = useT();
  const api = useApi();
  const uid = useId();
  const machineList = useHosts();
  const hosts = machineList.hosts.filter(remoteHost);
  const enabledHosts = hosts.filter(host => host.enabled);
  const projects = useProjects(s => s.projects).filter(p => !p.hidden && p.repos.length);
  const [step, setStep] = useState<Step>("start");
  const [scan, setScan] = useState<ScanResult | null>(null);
  const [url, setUrl] = useState("");
  const [dest, setDest] = useState("");
  const [name, setName] = useState("");
  const [loc, setLoc] = useState("");
  const [remoteName, setRemoteName] = useState("");
  const [remotePath, setRemotePath] = useState("");
  const [hostId, selectHost] = useState("");
  const [machineSetup, openMachineSetup] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<DescribedError | null>(null);
  // a call that finishes after the dialog was closed must not open anything
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  /** Runs one call: busy while it runs, its failure becomes the inline error. */
  async function run<T>(task: () => Promise<T>): Promise<T | undefined> {
    setBusy(true);
    setError(null);
    try {
      return await task();
    } catch (e) {
      if (alive.current) setError(describeError(e));
      return undefined;
    } finally {
      if (alive.current) setBusy(false);
    }
  }

  async function add(input: AddProjectInput) {
    const added = await run(() => api.projectAdd(input));
    if (added && alive.current) onDone(added);
  }

  async function browse() {
    const found = await run(async () => {
      const path = await api.pickFolder();
      return path === null ? null : await api.projectScanFolder(path);
    });
    if (!found || !alive.current) return;
    const repo = found.repos[0];
    if (found.kind === "repo" && repo) {
      await add({ path: repo.path, mode: "repo" });
      return;
    }
    setScan(found);
    setStep(found.kind === "multi_repo" ? "group" : "nogit");
  }

  async function choose(set: (path: string) => void) {
    const path = await run(() => api.pickFolder());
    if (path && alive.current) set(path);
  }

  async function submit() {
    const added = await run(() => (step === "clone" ? api.projectClone(url.trim(), dest) : api.projectCreate(name.trim(), loc)).then(p => [p]));
    if (added && alive.current) onDone(added);
  }

  function goTo(next: Step) {
    setError(null);
    setStep(next);
  }

  const asFolder = () => (scan ? add({ path: scan.path, mode: "folder" }) : undefined);
  const ready = step === "clone" ? url.trim() !== "" && dest !== "" : name.trim() !== "" && loc !== "";
  const remoteHostId = enabledHosts.find(host => host.id === hostId)?.id;
  const remoteReady = !!remoteHostId && validRepoPath(remotePath.trim()) && !!remoteName.trim();
  async function addRemote() {
    if (busy || !remoteHostId || !remoteReady) return;
    const project = await run(() => api.projectAddRemote({ name: remoteName.trim(), host_id: remoteHostId, path: remotePath.trim() }));
    if (project && alive.current) onDone([project], remoteHostId, project.repos[0]?.id);
  }
  const alert = error ? (
    <ErrorState error={error} />
  ) : null;

  let title = t("addProject.title");
  let body: ReactNode = null;
  let footer: ReactNode = null;

  if (step === "start") {
    body = (
      <>
        <p className="ap-sub">{t("addProject.startSub")}</p>
        <div className="ap-opts" onKeyDown={handleStartKeys}>
          <Option icon="folder" title={t("addProject.browse")} text={t("addProject.browseDesc")} disabled={busy} autoFocus onClick={() => void browse()} />
          <div>
            <p id={`${uid}-other-ways`} className="ap-opt-label">{t("addProject.otherWays")}</p>
            <ul className="ap-opt-list" aria-labelledby={`${uid}-other-ways`}>
              <li><Option icon="download" title={t("addProject.clone")} text={t("addProject.cloneDesc")} disabled={busy} onClick={() => goTo("clone")} /></li>
              <li><Option icon="server" title={t("next.projects.addRemote")} text={t("next.projects.addRemoteDesc")} disabled={busy} onClick={() => {
                if (!hostId && enabledHosts[0]) selectHost(enabledHosts[0].id);
                goTo("remoteAdd");
              }} /></li>
              <li><Option icon="plus" title={t("addProject.create")} text={t("addProject.createDesc")} disabled={busy} onClick={() => goTo("create")} /></li>
              {!!projects.length && hosts.some(h => h.enabled) && <li><Option icon="server" title={t("next.worktrees.register")}
                text={t("next.worktrees.remote")} disabled={busy} onClick={() => goTo("remote")} /></li>}
            </ul>
          </div>
        </div>
        {alert}
      </>
    );
  } else if (step === "remoteAdd") {
    title = t("next.projects.addRemote");
    body = <form className="ap-fields" onSubmit={e => { e.preventDefault(); void addRemote(); }}>
      {enabledHosts.length > 0 ? <Field label={t("next.projects.chooseMachine")} id={`${uid}-machine`}>
        <div className="ap-row">
          <select id={`${uid}-machine`} autoFocus disabled={busy} value={remoteHostId ?? ""} onChange={e => selectHost(e.target.value)}>
            <option value="" disabled>{t("next.projects.chooseMachine")}</option>
            {enabledHosts.map(host => <option key={host.id} value={host.id}>{host.name}</option>)}
          </select>
          <button type="button" className="btn btn-outline btn-sm" disabled={busy} onClick={() => openMachineSetup(true)}>{t("sshAdd.add")}</button>
        </div>
      </Field> : machineList.loading ? <p role="status">{t("next.frame.loading")}</p> : <div className="ap-field">
        {machineList.error ? <ErrorState error={describeError(machineList.error.cause)}
          onRetry={() => void machineList.load(api).catch(() => undefined)} /> : <p>{t("next.projects.noMachines")}</p>}
        <div><button type="button" autoFocus={!machineList.error} className="btn btn-outline" onClick={() => openMachineSetup(true)}>{t("sshAdd.add")}</button></div>
      </div>}
      {enabledHosts.length > 0 && <>
        <Field label={t("next.projects.repoPath")} id={`${uid}-remote-path`}>
          <input id={`${uid}-remote-path`} className="input" value={remotePath} disabled={busy} autoComplete="off" spellCheck={false} onChange={e => setRemotePath(e.target.value)} />
        </Field>
        <Field label={t("next.projects.projectName")} id={`${uid}-remote-name`}>
          <input id={`${uid}-remote-name`} className="input" value={remoteName} disabled={busy} onChange={e => setRemoteName(e.target.value)} />
        </Field>
        {alert}
        <div className="ap-foot"><button type="submit" className="btn btn-default ap-submit" disabled={busy || !remoteReady} aria-busy={busy}>{t("sidebar.addProject")}</button></div>
      </>}
    </form>;
  } else if (step === "remote") {
    title = t("next.worktrees.register");
    body = <div className="machines mapping-panel">
      <RepoMapping projects={projects} hosts={hosts} busy={busy} lock={setBusy} cancel={() => goTo("start")}
        done={(project, host, repo) => onDone([project], host, repo)} />
    </div>;
  } else if (step === "group" && scan) {
    body = (
      <>
        <p className="ap-sub">{t("addProject.groupText", { n: scan.repos.length, name: scan.name })}</p>
        <ul className="ap-repos">
          {scan.repos.map(r => (
            <li key={r.path}>
              <Icon name="branch" size={14} />
              <span title={r.name}>{r.name}</span>
            </li>
          ))}
        </ul>
        {alert}
      </>
    );
    footer = (
      <div className="ap-group-footer">
        <button type="button" className="btn btn-link btn-sm ap-link" disabled={busy} onClick={() => void asFolder()}>
          {t("addProject.asFolder")}
        </button>
        <div className="ap-group-choice"><button type="button" className="btn btn-outline" disabled={busy} onClick={() => void add({ path: scan.path, mode: "separate" })}>
          {t("addProject.groupNo")}
        </button>
        <button type="button" className="btn btn-default" disabled={busy} autoFocus onClick={() => void add({ path: scan.path, mode: "group" })}>
          {t("addProject.groupYes")}
        </button></div>
      </div>
    );
  } else if (step === "nogit" && scan) {
    body = (
      <>
        <p className="ap-sub">{t("addProject.noGit")}</p>
        {alert}
      </>
    );
    footer = (
      <>
        <button type="button" className="btn btn-link btn-sm ap-link" disabled={busy} onClick={() => void browse()}>
          {t("addProject.otherFolder")}
        </button>
        <button type="button" className="btn btn-default ap-submit" disabled={busy} autoFocus onClick={() => void asFolder()}>
          {t("addProject.asFolder")}
        </button>
      </>
    );
  } else if (step === "clone" || step === "create") {
    const cloning = step === "clone";
    title = cloning ? t("addProject.clone") : t("addProject.create");
    body = (
      <form
        className="ap-fields"
        onSubmit={e => {
          e.preventDefault();
          if (ready && !busy) void submit();
        }}
      >
        {cloning ? (
          <>
            <Field label={t("addProject.url")} id={`${uid}-url`}>
              <input
                id={`${uid}-url`}
                className="input"
                value={url}
                placeholder={t("addProject.urlPlaceholder")}
                autoFocus
                spellCheck={false}
                autoComplete="off"
                disabled={busy}
                onChange={e => setUrl(e.target.value)}
              />
            </Field>
            <Field label={t("addProject.dest")} id={`${uid}-dest`}>
              <FolderRow id={`${uid}-dest`} value={dest} button={t("addProject.chooseFolder")} busy={busy} onPick={() => void choose(setDest)} />
            </Field>
          </>
        ) : (
          <>
            <Field label={t("addProject.name")} id={`${uid}-name`}>
              <input
                id={`${uid}-name`}
                className="input"
                value={name}
                placeholder={t("addProject.namePlaceholder")}
                autoFocus
                spellCheck={false}
                autoComplete="off"
                disabled={busy}
                onChange={e => setName(e.target.value)}
              />
            </Field>
            <Field label={t("addProject.location")} id={`${uid}-loc`}>
              <FolderRow id={`${uid}-loc`} value={loc} button={t("addProject.change")} busy={busy} onPick={() => void choose(setLoc)} />
              <div className="ap-help">{t("addProject.createHelp")}</div>
            </Field>
          </>
        )}
        {alert}
        <div className="ap-foot">
          <button type="submit" className="btn btn-default ap-submit" disabled={!ready || busy} aria-busy={busy}>
            <Icon name={cloning ? "download" : "plus"} />
            {cloning ? (busy ? t("addProject.cloning") : t("addProject.cloneGo")) : t("addProject.createGo")}
          </button>
        </div>
      </form>
    );
  }

  if (machineSetup) return <Machines close={() => openMachineSetup(false)} />;
  return (
    <Modal
      title={title}
      size={step === "group" ? "list" : "form"}
      onClose={onClose}
      closeDisabled={busy && (step === "remote" || step === "remoteAdd")}
      closeLabel={t("common.close")}
      headerStart={
        step === "start" ? undefined : (
          <button type="button" className="btn btn-ghost btn-sm" disabled={busy} onClick={() => goTo("start")}>
            <Icon name="chevl" size={14} />
            {t("addProject.back")}
          </button>
        )
      }
      footer={footer}
    >
      {body}
    </Modal>
  );
}

function handleStartKeys(event: KeyboardEvent<HTMLDivElement>) {
  if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
  const buttons = Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>("button.ap-opt"));
  const current = buttons.findIndex(button => button === event.currentTarget.ownerDocument.activeElement);
  const delta = event.key === "ArrowDown" ? 1 : -1;
  const next = (current + delta + buttons.length) % buttons.length;
  event.preventDefault();
  buttons[next]?.focus();
}
function Option(props: { icon: IconName; title: string; text: string; disabled: boolean; autoFocus?: boolean; onClick: () => void }) {
  return (
    <button type="button" className="btn btn-outline ap-opt" disabled={props.disabled} autoFocus={props.autoFocus} onClick={props.onClick}>
      <Icon name={props.icon} size={16} />
      <span>
        <b>{props.title}</b>
        <small>{props.text}</small>
      </span>
      <Icon name="chevr" size={16} />
    </button>
  );
}

function Field(props: { label: string; id: string; children: ReactNode }) {
  return (
    <div className="ap-field">
      <label className="ap-label" htmlFor={props.id}>
        {props.label}
      </label>
      {props.children}
    </div>
  );
}

/** A folder the user picked: shown read-only, with the button that opens the folder picker. */
function FolderRow(props: { id: string; value: string; button: string; busy: boolean; onPick: () => void }) {
  const t = useT();
  return (
    <div className="ap-row">
      <input id={props.id} className="input" readOnly value={props.value} placeholder={t("addProject.noFolder")} spellCheck={false} />
      <button type="button" className="btn btn-outline btn-sm" disabled={props.busy} onClick={props.onPick}>
        <Icon name="folder" />
        {props.button}
      </button>
    </div>
  );
}
