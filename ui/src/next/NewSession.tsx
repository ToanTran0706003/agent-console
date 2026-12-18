import { useCallback, useEffect, useId, useRef, useState } from "react";
import { createPortal } from "react-dom";
import type { AgentKind } from "../bindings/AgentKind";
import type { BranchPlan } from "../bindings/BranchPlan";
import type { CreateSessionInput } from "../bindings/CreateSessionInput";
import type { Host } from "../bindings/Host";
import type { HostChoice } from "../bindings/HostChoice";
import type { Project } from "../bindings/Project";
import type { Repo } from "../bindings/Repo";
import type { Session } from "../bindings/Session";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { useAccounts } from "../state/accounts";
import { useHosts } from "../state/hosts";
import { useProjects } from "../state/projects";
import { useSessions } from "../state/sessions";
import { useTabs } from "../state/tabs";
import { useUi } from "../state/ui";
import { composing } from "../ui/hotkeys";
import { Modal } from "../ui/Modal";
import { AddProject } from "./AddProject";
import { validRepoPath } from "./RepoMapping";
import { ProviderMark } from "./ProviderMark";
import "./NewSession.css";

type Props = {
  initial: AgentKind;
  selected?: Session;
  initialProjectId?: string;
  creating: boolean;
  create: (input: CreateSessionInput) => Promise<void>;
  close: () => void;
};

type Location = { projectId: string; repoId?: string; hostId: string };

export function NewSession({ initial, selected, initialProjectId, creating, create, close }: Props) {
  const t = useT();
  const api = useApi();
  const locationReasonId = useId();
  const projects = useProjects(s => s.projects).filter(p => !p.hidden);
  const hosts = useHosts(s => s.hosts);
  const [adding, add] = useState(false);
  const [projectId, pick] = useState(initialProjectId ?? selected?.project_id);
  const [repoId, select] = useState(selected?.worktree?.repo_id);
  const [location, choose] = useState<Location | undefined>(() => selected && {
    projectId: selected.project_id, repoId: selected.worktree?.repo_id, hostId: selected.host_id,
  });
  const [agent, setAgent] = useState(initial);
  const [busy, lock] = useState(false);
  const [fields, setFields] = useState<HTMLDivElement | null>(null);
  const project = projects.find(p => p.id === projectId) ?? projects[0];
  const repo = project?.repos.find(r => r.id === repoId) ?? project?.repos[0];
  const key = JSON.stringify([project?.id, repo?.id, hosts]);
  const repoKey = repo?.id;
  const [locations, show] = useState<{ key: string; paths: Map<string, string | null>; places: HostChoice[] }>();
  const [refresh, retry] = useState(0);
  useEffect(() => {
    if (!repoKey) return;
    let live = true;
    const mapped = hosts.filter(h => h.kind !== "local" && h.enabled && h.work_root);
    void Promise.all([
      Promise.all(mapped.map(async h => [h.id, await api.hostRepoPath(h.id, repoKey).catch(() => null)] as const)),
      api.placementSuggest(agent, repoKey).catch((): HostChoice[] => []),
    ]).then(([paths, places]) => { if (live) show({ key, paths: new Map(paths), places }); });
    return () => { live = false; };
  }, [api, repoKey, hosts, key, agent, refresh]);
  const available = locations?.key === key ? locations : undefined;
  const places = available?.places ?? [];
  const pending = !!repo && !available && hosts.some(h => h.kind !== "local" && h.enabled && h.work_root);
  const eligible = hosts.filter(h => {
    if (!h.enabled || !project) return false;
    if (h.kind === "local") return !!(project.kind === "folder" ? project.root_path : repo?.path);
    const blocked = places.find(p => p.hostId === h.id)?.blocked;
    return !!available?.paths.get(h.id) && blocked !== "stopped" && blocked !== "offline" && blocked !== "held";
  });
  const requested = location?.projectId === project?.id && location?.repoId === repo?.id ? location : undefined;
  const hostId = requested?.hostId ?? (!pending && eligible.length === 1 ? eligible[0]?.id : undefined);
  const host = eligible.find(h => h.id === hostId);
  const place = places.find(p => p.hostId === hostId);
  const locationReason = t(pending ? "next.frame.loading" : !project ? "next.create.empty" : requested || !eligible.length
    ? "next.projects.hostUnavailable" : "next.projects.selectLocation");
  const currentProjectId = project?.id;
  useEffect(() => {
    if (!requested && currentProjectId && hostId) choose({ projectId: currentProjectId, repoId: repoKey, hostId });
  }, [requested, currentProjectId, repoKey, hostId]);
  return <>
  {!creating && <Modal variant="palette" title={t("next.create.title")} onClose={close}>
    <div className="session-create">
      <div className="create-row">
        <h2>{t("next.create.title")}</h2>
        <button disabled={busy} onClick={() => add(true)}>{t("sidebar.addProject")}</button>
      </div>
      <div className="create-grid">
        <label>{t("details.project")}<select disabled={busy} value={project?.id ?? ""} onChange={e => {
          pick(e.target.value); select(undefined); choose(undefined);
        }}>
          {projects.map(p => <option key={p.id} value={p.id}>{p.name}</option>)}
        </select></label>
        {repo && <label>{t("next.create.repo")}<select disabled={busy} value={repo.id} onChange={e => {
          select(e.target.value); choose(undefined);
        }}>
          {project!.repos.map(r => <option key={r.id} value={r.id}>{r.name}</option>)}
        </select></label>}
      </div>
      <div className="create-row">
        <label>{t("next.create.machine")}<select disabled={busy || !project || pending} value={hostId ?? ""} onChange={e => {
          if (project) choose({ projectId: project.id, repoId: repo?.id, hostId: e.target.value });
        }}>
          <option value="" disabled>{t("next.projects.selectLocation")}</option>
          {hosts.map(h => <option key={h.id} disabled={!eligible.includes(h)} value={h.id}>{h.name}{places.some(p => p.hostId === h.id && p.suggested) ? " · " + t("next.create.suggested") : ""}</option>)}
          {hostId && !hosts.some(h => h.id === hostId) && <option value={hostId} disabled>{t("next.projects.hostUnavailable")}</option>}
        </select></label>
        <button disabled={busy} onClick={() => retry(refresh + 1)}>{t("changes.refresh")}</button>
      </div>
      {repo && <small>{place && !place.blocked && place.freeRamMb !== null && place.freeDiskGb !== null
        ? t("next.create.resources", { ram: place.freeRamMb, disk: place.freeDiskGb }) : t("next.create.stale")}</small>}
      <div className="create-agents">{(["claude", "codex", "blank"] as const).map(a =>
        <label key={a}><input type="radio" name="agent" aria-label={t("next.terminal." + a)} checked={agent === a}
          disabled={busy} onChange={() => setAgent(a)} /><ProviderMark agent={a} />{t("next.terminal." + a)}</label>)}</div>
      {project && host ? <div ref={setFields} /> :
        <><div id={locationReasonId} role="status">{locationReason}</div>
          <div className="create-row create-end">
            <button onClick={close}>{t("common.cancel")}</button>
            <button className="primary" disabled title={locationReason}
              aria-describedby={locationReasonId}>{t("next.create.submit")}</button>
          </div></>}
    </div>
  </Modal>}
  {/* Keep Draft mounted while the pending pane takes the modal's place. */}
  {project && host &&
    <Draft key={JSON.stringify([project.id, repo?.id, host.id])} host={host} project={project} repo={repo}
      path={available?.paths.get(host.id) ?? null} refresh={refresh} onMapped={path => {
        show(current => current?.key === key ? { ...current, paths: new Map(current.paths).set(host.id, path) } : current);
      }} agent={agent} busy={busy} lock={lock} create={create} close={close} fields={fields} />}
  {adding && <AddProject onClose={() => add(false)} onDone={(added, machine, repository) => {
    pick(added[0]?.id);
    select(repository);
    choose(machine && added[0] ? { projectId: added[0].id, repoId: repository, hostId: machine } : undefined);
    if (machine) retry(value => value + 1);
    add(false);
  }} />}
  </>;
}

const reasons: Record<string, string> = { no_work_root: "noWorkRoot", work_missing: "workMissing", timeout: "timeout",
  unreachable: "unreachable", no_git: "noGit", no_tmux: "noTmux", bad_output: "badOutput" };

function preflightError(reason: string | null, t: ReturnType<typeof useT>) {
  return { location: true, text: reason === "unreachable" ? t("next.projects.hostUnavailable") :
    t("vm21.failure." + (reasons[reason ?? ""] ?? "unknown")) };
}

function draftError(e: unknown, t: ReturnType<typeof useT>) {
  const error = describeError(e);
  const repair = error.code === "remote_repository_invalid" || error.code === "remote_repository_path_missing";
  return {
    text: String(e).includes("[setup_failed]") ? t("next.create.setupFailed") :
      error.code === "host_unreachable" ? t("next.projects.hostUnavailable") : error.title,
    repair,
    location: repair || error.code === "host_unreachable" || error.code === "invalid_host_work_folder" ||
      error.code === "invalid_host_target" || error.code === "remote_host_preflight_failed" ||
      error.code === "remote_git_operation_refused" || error.code === "timeout",
  };
}

function Draft({ project, host, repo, path, refresh, onMapped, agent, busy, lock, create, close, fields }: {
  project: Project; host: Host; repo?: Repo; path: string | null; refresh: number; onMapped: (path: string) => void;
  agent: AgentKind; busy: boolean; lock: (value: boolean) => void; close: () => void;
  create: Props["create"]; fields: HTMLDivElement | null;
}) {
  const api = useApi();
  const t = useT();
  const locationReasonId = useId();
  const remote = host.kind !== "local";
  const info = useAccounts(s => s.appInfo);
  const sessions = useSessions(s => s.byId);
  const trees = new Map(Object.values(sessions).filter(s => s.host_id === host.id && s.project_id === project.id &&
    s.worktree && s.worktree.repo_id === repo?.id && s.team?.role !== "worker").map(s => [s.worktree!.id, s.worktree!]));
  const [chat, setChat] = useState(false);
  const canChat = !remote && agent !== "blank";
  const [tree, join] = useState("");
  const [repairing, repair] = useState(false);
  const [draft, edit] = useState("");
  const [name, rename] = useState("");
  const [branch, change] = useState("");
  const [base, from] = useState(project.config.workflow.base_ref ?? "");
  const [setup, run] = useState(true);
  const [existing, reuse] = useState<boolean>();
  const [plan, preview] = useState<{ key: string; value: BranchPlan | null }>();
  const [branches, list] = useState<string[]>([]);
  const [branchesRequested, requestBranches] = useState(!remote);
  const [error, fail] = useState<{ text: string; repair?: boolean; location?: boolean }>();
  useEffect(() => fail(current => current?.location ? current : undefined), [agent]);
  const [attempt, retry] = useState(0);
  const [validated, validate] = useState<string>();
  const submitting = useRef(false);
  const live = useRef(true);
  const ready = !repairing;
  const checkoutKey = JSON.stringify([path, refresh]);
  const checkoutReady = !remote || validated === checkoutKey;
  const locationError = remote && error?.location ? error.text : undefined;
  const locationReason = ready ? locationError ?? (!checkoutReady ? t("next.frame.loading") : undefined) : undefined;
  const ask = !remote && !tree && !!project.config.workflow.setup_script.trim() && project.config.workflow.setup_policy === "ask";
  const input: CreateSessionInput = { project_id: project.id, repo_id: repo?.id ?? null, host_id: host.id,
    agent, mode: canChat && chat ? "chat" : "terminal", name: name.trim() || null, branch: !tree && branch.trim() || null, base_ref: !tree && base || null,
    account_id: null, note: null, parent_id: null };
  if (tree) input.worktree_id = tree;
  if (ask) input.run_setup = setup;
  const key = JSON.stringify(input);
  const previewKey = JSON.stringify([key, path]);
  const passive = ready && !locationReason && host.kind !== "wsl";
  const needsPlan = !!repo && !tree && !!(input.name || input.branch);
  const current = plan?.key === previewKey ? plan.value : undefined;
  const useExisting = existing ?? !!branch.trim();
  const blocked = current?.exists && useExisting && !!current.checked_out_at;
  useEffect(() => {
    live.current = true;
    return () => { live.current = false; lock(false); };
  }, [lock]);
  const repoId = repo?.id;
  const checkCheckout = useCallback(() => api.sessionBranchPlan({
    project_id: project.id, repo_id: repoId ?? null, host_id: host.id, agent: "blank", mode: "terminal",
    name: null, branch: null, base_ref: null, account_id: null, note: null, parent_id: null,
  }), [api, project.id, repoId, host.id]);
  useEffect(() => {
    if (!remote || !repoId || !path || repairing) return;
    let active = true;
    validate(undefined);
    fail(current => current?.location ? undefined : current);
    // The empty plan checks the exact checkout through the read-only host gate, which does not start WSL.
    void checkCheckout().then(() => {
      if (active) validate(checkoutKey);
    }, e => {
      if (active) fail({ ...draftError(e, t), location: true });
    });
    return () => { active = false; };
  }, [remote, repoId, path, repairing, checkoutKey, checkCheckout, t]);
  useEffect(() => {
    if (!repo || !passive || !branchesRequested) return;
    let active = true;
    list([]);
    void api.repoBranches(repo.id, remote ? host.id : undefined).then(refs => {
      if (active) list(refs);
    }, e => { if (active) fail(current => current?.location ? current : draftError(e, t)); });
    return () => { active = false; };
  }, [api, project.id, host.id, repo, remote, path, passive, branchesRequested, attempt, refresh, t]);
  useEffect(() => {
    if (!needsPlan || !passive) return;
    let active = true;
    const timer = setTimeout(() => void api.sessionBranchPlan(JSON.parse(key)).then(value => {
      if (active) preview({ key: previewKey, value });
    }, e => { if (active) fail(current => current?.location ? current : draftError(e, t)); }), 200);
    return () => { active = false; clearTimeout(timer); };
  }, [api, key, previewKey, needsPlan, passive, attempt, t]);

  async function retryError() {
    if (!locationError || repairing) {
      fail(undefined);
      retry(attempt + 1);
      return;
    }
    lock(true);
    try {
      const check = await api.hostPreflight(host.id);
      if (!live.current) return;
      if (!check.ok) return fail(preflightError(check.reason, t));
      await checkCheckout();
      if (!live.current) return;
      validate(checkoutKey);
      fail(undefined);
      retry(attempt + 1);
    } catch (e) {
      if (live.current) fail({ ...draftError(e, t), location: true });
    } finally {
      if (live.current) lock(false);
    }
  }
  async function submit() {
    if (submitting.current || busy || (repairing ? !validRepoPath(draft.trim()) :
      blocked || locationReason || (tree && !trees.has(tree)))) return;
    submitting.current = true;
    lock(true);
    fail(undefined);
    try {
      if (repairing) {
        const newPath = draft.trim();
        if (repo && validRepoPath(newPath)) {
          await api.hostSetRepoPath(host.id, repo.id, newPath);
          const saved = await api.hostRepoPath(host.id, repo.id);
          if (!live.current) return;
          if (saved) {
            onMapped(saved);
            change("");
            from(project.config.workflow.base_ref ?? "");
            preview(undefined);
            reuse(undefined);
            join("");
            repair(false);
          } else fail({ text: t("next.projects.hostUnavailable") });
        }
        return;
      }
      if (remote && repo) {
        const check = await api.hostPreflight(host.id).catch(e => {
          if (live.current) fail({ ...draftError(e, t), location: true });
        });
        if (!check || !live.current) return;
        if (!check.ok) return fail(preflightError(check.reason, t));
        if (agent !== "blank") {
          if (!check[agent]) return fail({ text: t("vm22.missingCli", { agent: t("agent." + agent) }) });
          if (check.signed_in[agent] !== true) return fail({ text: t("vm21.failure." + agent + (check.signed_in[agent] === false ? "NotSignedIn" : "SignInUnknown")) });
        }
      } else if (agent !== "blank" && !info?.[agent === "claude" ? "claude_version" : "codex_version"]) {
        return fail({ text: t("vm22.missingCli", { agent: t("agent." + agent) }) });
      }
      if (needsPlan) {
        const fresh = await api.sessionBranchPlan(input);
        if (!live.current) return;
        preview({ key: previewKey, value: fresh });
        if (fresh?.exists && (JSON.stringify(fresh) !== JSON.stringify(current) || (useExisting && fresh.checked_out_at))) return;
        if (fresh?.exists) {
          input.branch = useExisting ? fresh.branch : fresh.free_name;
          if (useExisting) input.base_ref = null;
        }
      }
      if (!live.current) return;
      await create(input);
    } catch (e) {
      if (live.current) fail(draftError(e, t));
    } finally {
      submitting.current = false;
      if (live.current) lock(false);
    }
  }
  return fields && createPortal(<form onSubmit={e => { e.preventDefault(); void submit(); }} onKeyDown={e => {
    if (e.key === "Enter" && composing(e)) e.preventDefault();
    else if (e.key === "Enter" && e.ctrlKey) { e.preventDefault(); e.currentTarget.requestSubmit(); }
  }}>
    {path && !repairing && <small title={path}><bdi dir="ltr">{path}</bdi></small>}
    {repairing && <label>{t("next.create.path")}<input autoFocus value={draft} disabled={busy} onChange={e => edit(e.target.value)} /></label>}
    {ready && <>
      {canChat && <div className="create-agents">{[false, true].map(value =>
        <label key={String(value)}><input type="radio" name="mode" checked={chat === value} disabled={busy}
          onChange={() => setChat(value)} />{t(value ? "create.modeMessages" : "create.modeTerminal")}</label>)}</div>}
      {trees.size > 0 && <label>{t("next.create.worktree")}<select disabled={busy} value={tree} onChange={e => join(e.target.value)}>
        <option value="">{t("next.create.newTree")}</option>
        {Array.from(trees.values(), w => <option key={w.id} value={w.id}>{w.branch}</option>)}
      </select></label>}
      <div className="create-grid">
        <label>{t("next.create.name")}<input disabled={busy} value={name} onChange={e => { rename(e.target.value); reuse(undefined); }} /></label>
        {repo && !tree && <label>{t("next.create.branch")}<input list="create-branches" disabled={busy} value={branch} onFocus={() => requestBranches(true)}
          onChange={e => { change(e.target.value); reuse(undefined); }} /></label>}
      </div>
      {repo && !tree && <>
        <datalist id="create-branches">{branches.map(b => <option key={b} value={b} />)}</datalist>
        <label>{t("next.create.base")}<input list="create-branches" disabled={busy || (current?.exists && useExisting)} onFocus={() => requestBranches(true)}
          placeholder={remote ? undefined : repo.default_branch} value={base} onChange={e => from(e.target.value)} /></label>
        {current && <div className="create-row">
          <span>{current.exists && useExisting
            ? t("next.create.existingHint", { name: current.local_branch ?? current.branch })
            : t("next.create.branchHint", { name: current.exists ? current.free_name : current.local_branch ?? current.branch })}</span>
          {current.exists && <label><input type="checkbox" disabled={busy} checked={useExisting}
            onChange={e => reuse(e.target.checked)} />{t("next.create.existing", { name: current.free_name })}</label>}</div>}
        {blocked && <span role="alert">{t("next.create.busy", { path: current.checked_out_at! })}</span>}
      </>}
      {ask && <label><input type="checkbox" disabled={busy} checked={setup} onChange={e => run(e.target.checked)} />{t("next.create.setup")}</label>}
    </>}
    {locationReason && !locationError && <div id={locationReasonId} role="status">{locationReason}</div>}
    {error && <div role="alert"><span id={locationError ? locationReasonId : undefined}>{error.text}</span> {error.repair && !repairing &&
      <button type="button" disabled={busy} onClick={() => { validate(undefined); edit(path ?? ""); repair(true); fail(undefined); }}>{t("next.projects.repairMapping")}</button>}
      <button type="button" disabled={busy} onClick={() => void retryError()}>{t("next.frame.retry")}</button></div>}
    <div className="create-row create-end">
       <button type="button" onClick={close}>{t("common.cancel")}</button>
      <button className="primary" type="submit" aria-busy={busy} title={locationReason}
        aria-describedby={locationReason ? locationReasonId : undefined}
        disabled={busy || (ready ? !!blocked || !!locationReason : !validRepoPath(draft.trim()))}>
        {t(ready ? "next.create.submit" : "common.save")}</button>
    </div>
  </form>, fields);
}

export function ShellPicker({ id, close }: { id: string; close: () => void }) {
  const api = useApi();
  const t = useT();
  const [options, set] = useState<string[]>();
  const [shell, choose] = useState("");
  const [busy, lock] = useState(false);
  const [attempt, retry] = useState(0);
  useEffect(() => {
    let live = true;
    void api.terminalAvailableShells().then(s => {
      if (live) set([s.windows_powershell && "powershell", s.powershell7 && "pwsh", s.cmd && "cmd", s.git_bash && "git-bash"].filter(Boolean) as string[]);
    }, () => { if (live) set([]); });
    return () => { live = false; };
  }, [api, attempt]);
  return <Modal variant="palette" title={t("settings.shortcut.new-terminal")} onClose={close} closeDisabled={busy}>
    <div className="session-create">
      <h2>{t("settings.shortcut.new-terminal")}</h2>
      {!options ? <span role="status">{t("next.frame.loading")}</span> : !options.length ?
        <div role="alert">{t("next.frame.failed")} <button onClick={() => retry(attempt + 1)}>{t("next.frame.retry")}</button></div> :
        <label>{t("next.terminal.shell")}<select disabled={busy} value={shell} onChange={e => choose(e.target.value)}>
          <option value="">{t("next.terminal.default")}</option>
          {options.map(o => <option key={o}>{o}</option>)}
        </select></label>}
      <div className="create-row create-end">
        <button disabled={busy} onClick={close}>{t("common.cancel")}</button>
        <button disabled={busy || !options?.length} className="primary" onClick={async () => {
          lock(true);
          const tab = await useTabs.getState().openTerminal(id, shell || undefined);
          lock(false);
          if (tab) { close(); useUi.getState().openTab(tab); }
        }}>{t("next.terminal.open")}</button>
      </div>
    </div>
  </Modal>;
}
