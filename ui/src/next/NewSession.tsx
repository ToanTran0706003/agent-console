import { useEffect, useRef, useState } from "react";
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

type Props = { initial: AgentKind; selected?: Session; close: () => void };

export function NewSession({ initial, selected, close }: Props) {
  const t = useT();
  const api = useApi();
  const projects = useProjects(s => s.projects).filter(p => !p.hidden);
  const hosts = useHosts(s => s.hosts);
  const [adding, add] = useState(false);
  const [projectId, pick] = useState(selected?.project_id);
  const [hostId, choose] = useState(selected?.host_id ?? "local");
  const [repoId, select] = useState(selected?.worktree?.repo_id);
  const [agent, setAgent] = useState(initial);
  const [busy, lock] = useState(false);
  const [creating, setCreating] = useState(false);
  const project = projects.find(p => p.id === projectId) ?? projects[0];
  const repo = project?.repos.find(r => r.id === repoId) ?? project?.repos[0];
  const host = hosts.find(h => h.id === hostId);
  const [places, show] = useState<HostChoice[]>([]);
  const [refresh, retry] = useState(0);
  useEffect(() => {
    let live = true;
    show([]);
    if (repo) void api.placementSuggest(agent, repo.id).then(rows => { if (live) show(rows); }, () => {});
    return () => { live = false; };
  }, [api, repo, agent, refresh]);
  const place = places.find(p => p.hostId === hostId);
  return <>
  <Modal variant="palette" title={t("next.create.title")} onClose={close} closeDisabled={creating}>
    <div className="session-create">
      <div className="create-row">
        <h2>{t("next.create.title")}</h2>
        <button disabled={busy} onClick={() => add(true)}>{t("sidebar.addProject")}</button>
      </div>
      <div className="create-grid">
        <label>{t("details.project")}<select disabled={busy} value={project?.id ?? ""} onChange={e => pick(e.target.value)}>
          {projects.map(p => <option key={p.id} value={p.id}>{p.name}</option>)}
        </select></label>
        {repo && <label>{t("next.create.repo")}<select disabled={busy} value={repo.id} onChange={e => select(e.target.value)}>
          {project!.repos.map(r => <option key={r.id} value={r.id}>{r.name}</option>)}
        </select></label>}
      </div>
      <div className="create-row">
        <label>{t("next.create.machine")}<select disabled={busy} value={hostId} onChange={e => choose(e.target.value)}>
          {hosts.map(h => <option key={h.id} disabled={!h.enabled} value={h.id}>{h.name}{places.some(p => p.hostId === h.id && p.suggested) ? " · " + t("next.create.suggested") : ""}</option>)}
        </select></label>
        <button disabled={busy} onClick={() => retry(refresh + 1)}>{t("changes.refresh")}</button>
      </div>
      {repo && <small>{place && !place.blocked && place.freeRamMb !== null && place.freeDiskGb !== null
        ? t("next.create.resources", { ram: place.freeRamMb, disk: place.freeDiskGb }) : t("next.create.stale")}</small>}
      <div className="create-agents">{(["claude", "codex", "blank"] as const).map(a =>
        <label key={a}><input type="radio" name="agent" aria-label={t("next.terminal." + a)} checked={agent === a}
          disabled={busy} onChange={() => setAgent(a)} /><ProviderMark agent={a} />{t("next.terminal." + a)}</label>)}</div>
      {project && host?.enabled && (host.kind === "local" || (repo && host.work_root)) ?
        <Draft key={JSON.stringify([project.id, repo?.id, host])} host={host} project={project} repo={repo} refresh={refresh}
          agent={agent} busy={busy} lock={lock} creating={creating} setCreating={setCreating} close={close} /> :
        <><div role="alert">{t(project ? "next.create.mapping" : "next.create.empty")}</div>
          <button onClick={close}>{t("common.cancel")}</button></>}
    </div>
  </Modal>
  {adding && <AddProject onClose={() => add(false)} onDone={(added, machine, repository) => {
    pick(added[0]?.id);
    select(repository);
    if (machine) { choose(machine); retry(value => value + 1); }
    add(false);
  }} />}
  </>;
}

const reasons: Record<string, string> = { no_work_root: "noWorkRoot", work_missing: "workMissing", timeout: "timeout",
  unreachable: "unreachable", no_git: "noGit", no_tmux: "noTmux", bad_output: "badOutput" };

function Draft({ project, host, repo, refresh, agent, busy, lock, creating, setCreating, close }: {
  project: Project; host: Host; repo?: Repo; refresh: number; agent: AgentKind; busy: boolean; creating: boolean; setCreating: (value: boolean) => void; lock: (value: boolean) => void; close: () => void;
}) {
  const api = useApi();
  const t = useT();
  const remote = host.kind !== "local";
  const info = useAccounts(s => s.appInfo);
  const sessions = useSessions(s => s.byId);
  const trees = new Map(Object.values(sessions).filter(s => s.host_id === host.id && s.project_id === project.id &&
    s.worktree && s.worktree.repo_id === repo?.id && s.team?.role !== "worker").map(s => [s.worktree!.id, s.worktree!]));
  const [chat, setChat] = useState(false);
  const canChat = !remote && agent !== "blank";
  const [tree, join] = useState("");
  const [path, map] = useState<string | null>();
  const [draft, edit] = useState("");
  const [name, rename] = useState("");
  const [branch, change] = useState("");
  const [base, from] = useState(project.config.workflow.base_ref ?? "");
  const [setup, run] = useState(true);
  const [existing, reuse] = useState<boolean>();
  const [plan, preview] = useState<{ key: string; value: BranchPlan | null }>();
  const [branches, list] = useState<string[]>([]);
  const [error, fail] = useState("");
  useEffect(() => fail(""), [agent]);
  const [attempt, retry] = useState(0);
  const submitting = useRef(false);
  const live = useRef(true);
  const ready = !remote || !!path;
  const ask = !remote && !tree && !!project.config.workflow.setup_script.trim() && project.config.workflow.setup_policy === "ask";
  const input: CreateSessionInput = { project_id: project.id, repo_id: repo?.id ?? null, host_id: host.id,
    agent, mode: canChat && chat ? "chat" : "terminal", name: name.trim() || null, branch: !tree && branch.trim() || null, base_ref: !tree && base || null,
    account_id: null, note: null, parent_id: null };
  if (tree) input.worktree_id = tree;
  if (ask) input.run_setup = setup;
  const key = JSON.stringify(input);
  const passive = ready && host.kind !== "wsl";
  const needsPlan = !!repo && !tree && !!(input.name || input.branch);
  const current = plan?.key === key ? plan.value : undefined;
  const useExisting = existing ?? !!branch.trim();
  const blocked = current?.exists && useExisting && !!current.checked_out_at;
  useEffect(() => {
    live.current = true;
    return () => { live.current = false; lock(false); setCreating(false); };
  }, [lock, setCreating]);
  useEffect(() => {
    let active = true;
    if (remote && repo) void api.hostRepoPath(host.id, repo.id).then(v => { if (active) map(v); },
      e => { if (active) fail(describeError(e).title); });
    return () => { active = false; };
  }, [api, host.id, repo, remote, attempt, refresh]);
  useEffect(() => {
    let active = true;
    if (repo && passive) void api.repoBranches(repo.id, remote ? host.id : undefined).then(v => { if (active) list(v); },
      e => { if (active) fail(describeError(e).title); });
    return () => { active = false; };
  }, [api, host.id, repo, remote, passive, attempt]);
  useEffect(() => {
    if (!needsPlan || !passive) return;
    let active = true;
    const timer = setTimeout(() => void api.sessionBranchPlan(JSON.parse(key)).then(value => {
      if (active) preview({ key, value });
    }, e => { if (active) fail(describeError(e).title); }), 200);
    return () => { active = false; clearTimeout(timer); };
  }, [api, key, needsPlan, passive, attempt]);

  async function submit() {
    if (submitting.current || blocked || (tree && !trees.has(tree))) return;
    submitting.current = true;
    lock(true);
    fail("");
    try {
      if (remote && repo) {
        if (!path) {
          if (path === null && validRepoPath(draft.trim())) {
            await api.hostSetRepoPath(host.id, repo.id, draft.trim());
            if (live.current) map(draft.trim());
          }
          return;
        }
        const check = await api.hostPreflight(host.id);
        if (!live.current) return;
        if (!check.ok) return fail(t("vm21.failure." + (reasons[check.reason ?? ""] ?? "unknown")));
        if (agent !== "blank") {
          if (!check[agent]) return fail(t("vm22.missingCli", { agent: t("agent." + agent) }));
          if (check.signed_in[agent] !== true) return fail(t("vm21.failure." + agent + (check.signed_in[agent] === false ? "NotSignedIn" : "SignInUnknown")));
        }
      } else if (agent !== "blank" && !info?.[agent === "claude" ? "claude_version" : "codex_version"]) {
        return fail(t("vm22.missingCli", { agent: t("agent." + agent) }));
      }
      if (needsPlan) {
        const fresh = await api.sessionBranchPlan(input);
        if (!live.current) return;
        preview({ key, value: fresh });
        if (fresh?.exists && (JSON.stringify(fresh) !== JSON.stringify(current) || (useExisting && fresh.checked_out_at))) return;
        if (fresh?.exists) {
          input.branch = useExisting ? fresh.branch : fresh.free_name;
          if (useExisting) input.base_ref = null;
        }
      }
      if (!live.current) return;
      setCreating(true);
      const session = await api.sessionCreate(input);
      useSessions.getState().upsert(session);
      if (live.current) {
        close();
        useUi.getState().openSession(session.id);
      }
    } catch (e) {
      if (live.current) fail(String(e).includes("[setup_failed]") ? t("next.create.setupFailed") : describeError(e).title);
    } finally {
      submitting.current = false;
      if (live.current) { lock(false); setCreating(false); }
    }
  }
  return <form onSubmit={e => { e.preventDefault(); void submit(); }} onKeyDown={e => {
    if (e.key === "Enter" && composing(e)) e.preventDefault();
    else if (e.key === "Enter" && e.ctrlKey) { e.preventDefault(); e.currentTarget.requestSubmit(); }
  }}>
    {remote && path === undefined && !error && <span role="status">{t("next.frame.loading")}</span>}
    {remote && path === null && <label>{t("next.create.path")}<input value={draft} disabled={busy} onChange={e => edit(e.target.value)} /></label>}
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
        {repo && !tree && <label>{t("next.create.branch")}<input list="create-branches" disabled={busy} value={branch}
          onChange={e => { change(e.target.value); reuse(undefined); }} /></label>}
      </div>
      {repo && !tree && <>
        <datalist id="create-branches">{branches.map(b => <option key={b} value={b} />)}</datalist>
        <label>{t("next.create.base")}<input list="create-branches" disabled={busy || (current?.exists && useExisting)}
          placeholder={repo.default_branch} value={base} onChange={e => from(e.target.value)} /></label>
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
    {error && <div role="alert">{error} <button type="button" disabled={busy} onClick={() => { fail(""); retry(attempt + 1); }}>{t("next.frame.retry")}</button></div>}
    <div className="create-row create-end">
      <button type="button" disabled={creating} onClick={close}>{t("common.cancel")}</button>
      <button className="primary" type="submit" aria-busy={busy} disabled={busy || !!blocked || (!ready && (path !== null || !validRepoPath(draft.trim())))}>
        {t(ready ? "next.create.submit" : "common.save")}</button>
    </div>
  </form>;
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
