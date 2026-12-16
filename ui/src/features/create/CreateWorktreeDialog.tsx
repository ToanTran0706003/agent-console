import { ErrorMessage, ErrorState } from "../../ui/ErrorState";
import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import type { AgentKind } from "../../bindings/AgentKind";
import type { BranchPlan } from "../../bindings/BranchPlan";
import type { CreateSessionInput } from "../../bindings/CreateSessionInput";
import type { Host } from "../../bindings/Host";
import type { HostChoice } from "../../bindings/HostChoice";
import type { SessionMode } from "../../bindings/SessionMode";
import type { SettingsPatch } from "../../bindings/SettingsPatch";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError, type DescribedError } from "../../ipc/errorText";
import { useHosts } from "../../state/hosts";
import { useAccounts } from "../../state/accounts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { formatGb, formatRam, useMonitor, useMonitorPolling, useMonitorWatch } from "../../state/monitor";
import { useUi, type CreateDialog } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { Modal } from "../../ui/Modal";
import { Tabs } from "../../ui/Tabs";
import { Segmented } from "../../next/settings/primitives/Segmented";
import { Tooltip } from "../../ui/Tooltip";
import { PromptLine } from "../../ui/PromptLine";
import { PriorAttemptsPanel } from "../ledger/PriorAttemptsPanel";
import { CAN_SLEEP, runningWorkers } from "../sidebar/SessionMenu";
import { BUSY } from "../sidebar/SleepConfirm";
import { defaultBase, resolveSmart } from "./smart";
import { composing } from "../../ui/hotkeys";
import "./create.css";

type Source = "smart" | "branch" | "name";
/** When the branch is taken (S-CW-10): make another one beside it, or work on that one. */
type BranchChoice = "new" | "existing";

/** After the last keystroke, how long before the core is asked about the branch (it reads git). */
const PLAN_DELAY_MS = 250;

/** The "Add a new project…" entry at the end of the Project picker. */
const ADD_PROJECT = "__add";

/** S-OPS-9: how often the open dialog asks for the hosts' load and suggestion again. */
const PLACEMENT_MS = 10_000;

/** S-OPS-9: while the dialog lists a remote host it keeps that host watched (the cost rule of S-VM-7). */
function WatchHost({ hostId }: { hostId: string }) {
  useMonitorWatch(hostId);
  return null;
}

/** "Create worktree" (S-CW-1..8), opened by Ctrl N, a project's + and "New child worktree…". Nothing in it is required. */
export function CreateWorktreeDialog() {
  const prefill = useUi(s => s.createDialog);
  return prefill.open ? <CreateForm prefill={prefill} /> : null;
}

function CreateForm({ prefill }: { prefill: CreateDialog }) {
  const t = useT();
  const api = useApi();
  const appInfo = useAccounts(s => s.appInfo);
  useEffect(() => {
    let live = true;
    if (appInfo === null) void api.appInfo().then(info => { if (live) useAccounts.setState({ appInfo: info }); }, () => undefined);
    return () => { live = false; };
  }, [api, appInfo]);
  const uid = useId();
  const projects = useProjects(s => s.projects);
  const hosts = useHosts(s => s.hosts);
  const sessions = useSessions(s => s.byId);
  const settings = useSettings(s => s.settings);
  const filtered = useUi(s => s.hostFilter);
  const suspended = useUi(s => s.dialog?.kind === "addProject");
  // Modal mounts again after Add project. Keep the opener from the original mount.
  const opener = useRef(document.activeElement);
  const agentSelect = useRef<HTMLSelectElement>(null);
  const inFlight = useRef(false);
  useMonitorPolling();
  const [resourceArmed, setResourceArmed] = useState(false);

  // A choice the user has made is kept here; until then the form shows what the settings and the data say,
  // so settings or lists that arrive late still apply.
  const [projectId, setProjectId] = useState(prefill.projectId ?? "");
  const [hostPick, setHostPick] = useState<string | null>(null);
  const [repoPick, setRepoPick] = useState<string | null>(null);
  const [fromPick, setFromPick] = useState<string | null>(null);
  const [source, setSource] = useState<Source>("smart");
  const [text, setText] = useState(prefill.name ?? "");
  const [agentPick, setAgentPick] = useState<AgentKind | null>(null);
  const [modePick, setModePick] = useState<SessionMode | null>(null);
  const [setDefault, setSetDefault] = useState(false);
  const [team, setTeam] = useState(false);
  const [advanced, setAdvanced] = useState(prefill.parentId !== undefined);
  const [branchName, setBranchName] = useState("");
  const [parentPick, setParentPick] = useState(prefill.parentId ?? "");
  const [note, setNote] = useState("");
  const [setupChoice, setSetupChoice] = useState<{ projectId: string; run: boolean } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<DescribedError | string>("");
  const [planned, setPlanned] = useState<{ key: string; plan: BranchPlan | null } | null>(null);
  const [choicePick, setChoicePick] = useState<{ branch: string; choice: BranchChoice } | null>(null);
  const [newName, setNewName] = useState("");

  // A branch typed for the previous project does not carry over to the new repository.
  useEffect(() => {
    if (!prefill.projectId) return;
    setProjectId(prefill.projectId);
    if (source === "branch") {
      setText("");
      setSource("smart");
    }
  }, [prefill.projectId]);

  const picked = projects.find(p => p.id === projectId);
  const project = picked ?? projects.find(p => !p.hidden);
  const runSetup = setupChoice && setupChoice.projectId === project?.id ? setupChoice.run : true;
  const choices = projects.filter(p => !p.hidden || p === picked);
  const repos = project?.repos ?? [];
  const repo = repos.find(r => r.id === repoPick) ?? repos[0];
  const enabledHosts = hosts.filter(h => h.enabled);
  const hostId =
    hostPick ??
    filtered ??
    (enabledHosts.find(h => h.kind === "local") ?? enabledHosts[0])?.id ??
    "";
  const host = enabledHosts.find(h => h.id === hostId);
  const invalidHost = !host && !(hosts.length === 0 && hostPick === null && (filtered === null || filtered === "local"));
  const remote = !!host && host.kind !== "local";
  const askSetup = !remote && !!project?.config.workflow.setup_script.trim() && project.config.workflow.setup_policy === "ask";
  const snapshot = useMonitor(s => s.snapshots[hostId]);
  const alerts = useMonitor(s => (remote ? s.snapshots[hostId] : s.local)?.alerts.join(",") ?? "");
  const resourceWarning = alerts !== "";
  const warningKey = JSON.stringify([hostId, alerts]);
  const armedWarning = useRef<string | null>(null);
  useEffect(() => { armedWarning.current = null; setResourceArmed(false); }, [warningKey]);
  const wslNeedsStart = host?.kind === "wsl" && snapshot?.state !== "running";
  const passiveReady = !remote || host?.kind !== "wsl" || snapshot?.state === "running";
  const defaultAgent = settings?.default_agent ?? "claude";
  const agent = agentPick ?? prefill.agent ?? defaultAgent;
  const blank = agent === "blank";
  useEffect(() => {
    if (blank) setTeam(false);
  }, [blank]);
  const mode = remote ? "terminal" : modePick ?? settings?.default_mode ?? "chat";
  const missingCli = !remote && !blank && appInfo !== null && appInfo[agent === "claude" ? "claude_version" : "codex_version"] === null;
  const cliBlocked = missingCli && mode === "chat";
  const siblings = Object.values(sessions).filter(s => s.project_id === project?.id);
  const parentId = siblings.some(s => s.id === parentPick) ? parentPick : "";
  // S-TEAM-14: a team runs while its lead can sleep and either works or has a worker that can sleep. Read from the sessions: no team call
  const otherTeams = !blank && team ? siblings.filter(s => s.team?.role === "lead" && CAN_SLEEP.includes(s.state) && (BUSY.includes(s.state) || runningWorkers(sessions, s.id).length > 0)).length : 0;

  // the branches of the repo, for the Branch from chip and the suggestions
  const [loaded, setLoaded] = useState<{ key: string; list: string[] } | null>(null);
  const repoId = repo?.id;
  // S-OPS-9: for a Terminal session, each enabled host's load and one suggestion; the selection only changes on a click
  const showLoads = mode === "terminal" && enabledHosts.length > 1 && !!repoId;
  const placementKey = showLoads ? JSON.stringify([agent, repoId]) : null;
  const [placement, setPlacement] = useState<{ key: string; list: HostChoice[] } | null>(null);
  useEffect(() => {
    if (!placementKey || !repoId) return;
    let live = true;
    const read = () => void api.placementSuggest(agent, repoId).then(
      list => { if (live) setPlacement({ key: placementKey, list }); },
      () => { if (live) setPlacement({ key: placementKey, list: [] }); },
    );
    read();
    const timer = setInterval(read, PLACEMENT_MS);
    return () => { live = false; clearInterval(timer); };
  }, [api, placementKey]);
  const loads = new Map((placement?.key === placementKey ? placement.list : []).map(c => [c.hostId, c]));
  const hostName = (h: Host) => h.kind === "local" ? t("host.local") : hosts.some(other => other.id !== h.id && other.name === h.name) ? `${h.name} · ${h.id}` : h.name;
  const loadText = (c: HostChoice) => c.blocked === "no_reading" || (c.cpuPct === null && c.freeRamMb === null && c.freeDiskGb === null) ? t("op17.noReading") : [
    c.cpuPct !== null ? t("op17.cpu", { n: Math.round(c.cpuPct) }) : "",
    c.freeRamMb !== null ? t("op17.ram", { ram: formatRam(t, c.freeRamMb) }) : "",
    c.freeDiskGb !== null ? t("op17.disk", { gb: formatGb(c.freeDiskGb * 1024) }) : "",
  ].filter(Boolean).join(" · ");
  const mappingKey = JSON.stringify([repoId, hostId]);
  const [mapping, setMapping] = useState<{ key: string; path: string | null } | null>(null);
  const [pathDraft, setPathDraft] = useState("");
  const [mappingError, setMappingError] = useState<DescribedError | string>("");
  const [savingPath, setSavingPath] = useState(false);
  const [retry, setRetry] = useState(0);
  const currentContext = useRef({ key: "" });
  const localRepoMissing = !invalidHost && !remote && repo !== undefined && !repo.path;
  const localFolderMissing = !invalidHost && !remote && project?.kind === "folder" && !project.root_path;
  const branchKey = JSON.stringify([repoId, hostId, remote ? mapping?.key === mappingKey ? mapping.path : null : repo?.path ?? null]);
  if (currentContext.current.key !== branchKey) currentContext.current = { key: branchKey };
  const remoteReady = !invalidHost && !localRepoMissing && !localFolderMissing && (!remote || (!!repoId && !!host?.work_root && mapping?.key === mappingKey && !!mapping.path && mapping.path === pathDraft && !savingPath && (host.kind === "wsl" || snapshot?.state !== "stopped")));
  useEffect(() => {
    let live = true;
    setMapping(null); setPathDraft(""); setMappingError(""); setSavingPath(false);
    if (remote && repoId) void api.hostRepoPath(hostId, repoId).then(path => {
      if (live) { setMapping({ key: mappingKey, path }); setPathDraft(path ?? ""); }
    }, e => { if (live) setMappingError(describeError(e)); });
    return () => { live = false; };
  }, [api, remote, hostId, repoId, mappingKey, retry]);
  useEffect(() => {
    setFromPick(null); setChoicePick(null); setNewName(""); setBranchName(""); setPlanned(null);
    if (remote) setTeam(false);
  }, [branchKey, remote]);
  async function savePath() {
    if (!repoId || !remote || savingPath) return;
    const context = currentContext.current;
    setSavingPath(true); setMappingError("");
    try {
      await api.hostSetRepoPath(hostId, repoId, pathDraft);
      if (currentContext.current === context) setMapping({ key: mappingKey, path: pathDraft });
    } catch (e) { if (currentContext.current === context) setMappingError(describeError(e)); }
    finally { if (currentContext.current === context) setSavingPath(false); }
  }
  useEffect(() => {
    if (!repoId || !remoteReady || !passiveReady) return;
    let live = true;
    (remote ? api.repoBranches(repoId, hostId) : api.repoBranches(repoId)).then(
      list => live && setLoaded({ key: branchKey, list }),
      () => undefined, // no suggestions; the session can still be made from the default branch
    );
    return () => {
      live = false;
    };
  }, [api, repoId, hostId, remote, remoteReady, passiveReady, branchKey, retry]);
  const branches = remoteReady && passiveReady && loaded?.key === branchKey ? loaded.list : [];
  const from = fromPick && branches.includes(fromPick) ? fromPick : project?.config.workflow.base_ref ?? (remote ? "" : branches.length > 0 && repo ? defaultBase(branches, repo.default_branch) : "");

  function changeProject(id: string) {
    if (id === ADD_PROJECT) {
      if (inFlight.current) return;
      // Suspend the modal while keeping this draft mounted; App selects the added project.
      useUi.getState().openDialog({ kind: "addProject", returnTo: "createWorktree" });
      return;
    }
    setProjectId(id);
    setRepoPick(null);
    setFromPick(null);
  }

  const tabs: { key: Source; icon: "zap" | "branch" | "file"; label: string }[] = [
    { key: "smart", icon: "zap", label: t("create.tabSmart") },
    ...(repo ? [{ key: "branch" as const, icon: "branch" as const, label: t("create.tabBranch") }] : []),
    { key: "name", icon: "file", label: t("create.tabName") },
  ];
  const active = tabs.some(tab => tab.key === source) ? source : "smart";

  // What the form leads to: a name for the workspace, and/or a branch the user named (typed as a branch, or in Advanced).
  const typed = text.trim();
  const smart = active === "smart" ? resolveSmart(text, branches, project?.config.ticket_pattern ?? null) : active === "branch" ? { branch: typed } : { name: typed };
  const named = smart.name || undefined;
  const asked = branchName.trim() || smart.branch || undefined;

  // S-CW-10: while there is something to name, the core says what that branch is, whether it exists and where it is checked out.
  const planInputKey = project && repo && remoteReady && (named || asked) ? JSON.stringify([project.id, branchKey, named ?? "", asked ?? "", agent, mode]) : null;
  const planKey = planInputKey === null ? null : JSON.stringify([planInputKey, host?.kind === "wsl" ? snapshot?.state : null]);
  const planFor = () =>
    api.sessionBranchPlan({
      project_id: project!.id,
      ...(remote ? { host_id: hostId } : {}),
      ...(repo ? { repo_id: repo.id } : {}),
      ...(named ? { name: named } : {}),
      ...(asked ? { branch: asked } : {}),
      agent,
      mode,
    } as CreateSessionInput);
  useEffect(() => {
    if (planKey === null || !passiveReady) return;
    let live = true;
    const timer = setTimeout(() => {
      planFor().then(
        plan => live && setPlanned({ key: planKey, plan }),
        () => live && setPlanned({ key: planKey, plan: null }), // no advice: Create goes ahead and git answers
      );
    }, PLAN_DELAY_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
    // the key holds everything the request is made of
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api, planKey, passiveReady]);
  const plan = planned !== null && planned.key === planKey ? planned.plan : null;
  // A taken branch asks for a choice. A branch the user named defaults to itself; a name that happens to collide, to a new branch.
  const taken = plan?.exists ? plan : null;
  const choice: BranchChoice = taken === null ? "new" : choicePick?.branch === taken.branch ? choicePick.choice : asked !== undefined ? "existing" : "new";
  // A new branch starts from `from`; the dialog says so under the name and lets Advanced change it (CEO 09:22 #4: one control in "Tạo từ").
  const branchesFrom = repo !== undefined && from !== "" && (active !== "branch" || (taken !== null && choice === "new"));
  const busyAt = taken !== null && choice === "existing" ? taken.checked_out_at : null; // git does not add a second worktree on it
  const newTaken = taken !== null && choice === "new" && newName.trim() !== "" && branches.includes(newName.trim());
  const blocked = busyAt !== null || newTaken;

  function input(): CreateSessionInput {
    const branch = taken === null ? asked : choice === "existing" ? taken.branch : newName.trim() || taken.free_name;
    return {
      project_id: project!.id,
      ...(repo ? { repo_id: repo.id } : {}),
      ...(hostId ? { host_id: hostId } : {}),
      ...(named ? { name: named } : {}),
      ...(from ? { base_ref: from } : {}),
      ...(branch ? { branch } : {}),
      agent,
      mode: blank ? "terminal" : mode,
      ...(parentId ? { parent_id: parentId } : {}),
      ...(note.trim() ? { note: note.trim() } : {}),
      ...(askSetup ? { run_setup: runSetup } : {}),
      ...(!remote && !blank && team ? { team: true } : {}),
    } as CreateSessionInput; // the optional keys are left out, not sent as null
  }

  // Invalidate an awaiting submit on any edit or readiness change, even if the user later reverts it.
  const submitKey = JSON.stringify([host, project?.id, branchKey, pathDraft, savingPath, remoteReady, blocked, cliBlocked, planInputKey, alerts, project ? input() : null, choice, newName]);
  const submitContext = useRef({ key: submitKey, state: snapshot?.state });
  if (submitContext.current.key !== submitKey || (submitContext.current.state !== snapshot?.state
    && !(inFlight.current && host?.kind === "wsl" && submitContext.current.state !== "running" && snapshot?.state === "running"))) {
    submitContext.current = { key: submitKey, state: snapshot?.state };
  } else submitContext.current.state = snapshot?.state;
  useEffect(() => () => { submitContext.current = { key: "closed", state: undefined }; }, []);

  async function submit() {
    if (inFlight.current || !project || blocked || cliBlocked || !remoteReady || (remote && !repo)) return;
    const context = submitContext.current;
    const valid = () => submitContext.current === context
      && JSON.stringify(useHosts.getState().hosts.find(h => h.id === hostId)) === JSON.stringify(host)
      && (useMonitor.getState().snapshots[hostId]?.state === context.state
        || (wslNeedsStart && useMonitor.getState().snapshots[hostId]?.state === "running"))
      && ((remote ? useMonitor.getState().snapshots[hostId] : useMonitor.getState().local)?.alerts.join(",") ?? "") === alerts;
    if (resourceWarning && armedWarning.current !== warningKey) {
      armedWarning.current = warningKey;
      setResourceArmed(true);
      return;
    }
    inFlight.current = true;
    setBusy(true);
    setError("");
    try {
      if (remote) {
        const check = await api.hostPreflight(hostId);
        if (!valid()) return;
        if (!check.ok) {
          // Bounded reuse of HostCheck's stable backend reason mapping (Settings > Hosts).
          const keys: Record<string, string> = {
            no_work_root: "noWorkRoot", timeout: "timeout", unreachable: "unreachable",
            bad_output: "badOutput", work_missing: "workMissing", no_git: "noGit", no_tmux: "noTmux",
          };
          setError(t(`vm21.failure.${keys[check.reason ?? ""] ?? "unknown"}`));
          return;
        }
        if (!blank) {
          const scope = { agent: t(`agent.${agent}`), host: hostName(host) };
          if (check[agent] === null) {
            setError(t("op14.installCli", scope));
            return;
          }
          const status = check.signed_in[agent];
          if (status !== true) {
            setError(t(status === false ? "op14.login" : "op14.unverified", scope));
            return;
          }
        }
      }
      // The plan may still be on its way (the user was quick): ask now. A taken branch lets them choose first, unless it is
      // the branch they named and it is free to use: that is what Create did before there was a choice.
      if (planKey !== null && planned?.key !== planKey) {
        const fresh = await planFor().catch(() => null);
        if (!valid()) return;
        setPlanned({ key: planKey, plan: fresh });
        if (fresh?.exists && (asked === undefined || fresh.checked_out_at !== null)) return;
      }
      if (!valid()) return;
      const session = await api.sessionCreate(input());
      useSessions.getState().upsert(session);
      // remember the form, and the agent when asked to; a failure here must not undo the session
      const patch: SettingsPatch = {};
      if (!remote && !blank && mode !== (settings?.default_mode ?? "chat")) patch.default_mode = mode;
      if (setDefault && agent !== defaultAgent) patch.default_agent = agent;
      if (Object.keys(patch).length > 0) api.settingsSet(patch).catch(e => console.error("could not save the defaults", patch, e));
      const ui = useUi.getState();
      ui.closeCreate();
      ui.openSession(session.id);
    } catch (e) {
      if (valid()) setError(describeError(e));
    } finally {
      inFlight.current = false;
      setBusy(false);
    }
  }

  // Ctrl+Enter anywhere in the dialog. React hands it the keys of the portal's content (not of a dialog stacked on top).
  function onKeyDown(e: KeyboardEvent) {
    if (e.key === "Enter" && e.repeat) {
      e.preventDefault();
      return;
    }
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && !composing(e)) {
      e.preventDefault();
      void submit();
    }
  }

  const placeholder = { smart: t("create.phSmart"), branch: t("create.phBranch"), name: t("create.phName") }[active];
  const agents: { key: AgentKind; label: string }[] = [
    { key: "claude", label: t("agent.claude") },
    { key: "codex", label: t("agent.codex") },
    { key: "blank", label: t("agent.blank") },
  ];

  // Preview the known container only; the core chooses the unique leaf when creating the session.
  const repoPath = repo?.path;
  const separator = repoPath?.includes("\\") ? "\\" : "/";
  const join = (base: string, child: string) => base.replace(/[\\/]+$/, "") + separator + child;
  // mirrors ac-core sessions/hooks/worktree.rs root(); change both together.
  const configuredRoot = project?.config.workflow.worktree_root ?? settings?.worktree_root;
  let previewRoot = remote ? host?.work_root : undefined;
  if (!remote && repoPath) {
    previewRoot = configuredRoot != null
      ? /^[\\/]|^[a-z]:[\\/]/i.test(configuredRoot.trim()) ? configuredRoot.trim() : join(repoPath, configuredRoot.trim())
      : join(repoPath.replace(/[\\/][^\\/]+[\\/]*$/, ""), ".worktrees");
    const projectPath = project?.kind === "group" ? repoPath : project?.root_path || repoPath;
    if (settings?.worktree.nest_by_project && projectPath) {
      previewRoot = join(previewRoot, projectPath.replace(/[\\/]+$/, "").split(/[\\/]/).at(-1) ?? "");
    }
  }
  const folder = project?.kind === "folder";
  const previewDir = folder ? project.root_path : previewRoot ? previewRoot.replace(/[\\/]+$/, "") + (remote ? "/" : separator) + "…" : "";
  const locationPreview = project && !invalidHost && !(remote && folder) && previewDir ? <div className="cw-preview" tabIndex={folder ? undefined : 0}>
    <PromptLine host={host ? hostName(host) : t("host.local")} remote={remote} dir={previewDir} branch={folder || planInputKey === null ? null : plan?.local_branch ?? plan?.branch ?? null} />
  </div> : null;

  const footer = (
    <div className="cw-foot">
      {folder ? locationPreview : locationPreview && previewRoot && <Tooltip content={t("look13.whereHint", { root: previewRoot })}>{locationPreview}</Tooltip>}
      <div className="cw-warn" role="status">{resourceWarning ? <>
        <Icon name="alert" size={14} />
        <div>
          <div>{t("vm11.warning")}</div>
          {alerts.split(",").map(alert => <div key={alert}>{t(`monitor.reason.${alert}`)}</div>)}
        </div>
      </> : null}</div>
      {error ? (
        typeof error === "string" ? <div className="modal-error" role="alert"><Icon name="alert" size={16} />{error}</div> : <ErrorState error={error} />
      ) : null}
      <button type="button" className="btn btn-default cw-submit" aria-busy={busy} disabled={busy || !project || blocked || cliBlocked || !remoteReady || (remote && !repo)} onClick={() => void submit()}>
        <Icon name="plus" size={16} />
        {busy ? t("create.creating") : resourceWarning && resourceArmed ? t("vm11.createAnyway") : t("create.submit")}
        <kbd className="kbd" aria-hidden="true">Ctrl+Enter</kbd>
      </button>
    </div>
  );

  const teamControl = (
    <label className="cw-def cw-setdef">
      <input type="checkbox" className="checkbox" disabled={remote} checked={team} onChange={e => setTeam(e.target.checked)} aria-describedby={`${uid}-team-hint`} />
      {t("create.team")}
    </label>
  );

  // Keep all draft state above mounted, but only Add project owns an overlay and focus.
  if (suspended) return null;

  return (
    <div className="cw-root" onKeyDown={onKeyDown}>
      <Modal size="form" title={t("create.title")} closeLabel={t("common.close")} footer={footer} onClose={() => {
        useUi.getState().closeCreate();
        if (opener.current instanceof HTMLElement && opener.current.isConnected) opener.current.focus();
      }}>
        <div className="cw-body">
          {choices.length === 0 ? <div className="cw-field">
            <div className="cw-help">{t("create.noProjects")}</div>
            <button type="button" className="btn btn-outline" disabled={busy} onClick={() => changeProject(ADD_PROJECT)}>
              <Icon name="plus" size={16} />{t("create.addProject")}
            </button>
          </div> : <div className="cw-field">
            <div className="cw-lab">
              <label htmlFor={`${uid}-project`}>{t("create.project")}</label>
              <Tooltip content={t("create.addProject")}><button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("create.addProject")} disabled={busy} onClick={() => changeProject(ADD_PROJECT)}>
                <Icon name="plus" size={16} />
              </button></Tooltip>
            </div>
            <span className="select-wrap"><select id={`${uid}-project`} className="select" value={project?.id ?? ""} onChange={e => changeProject(e.target.value)}>
              {choices.map(p => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
              <option disabled>──────────</option>
              <option value={ADD_PROJECT} disabled={busy}>{t("create.addProjectOption")}</option>
            </select></span>
            {repos.length > 1 ? (
              <span className="select-wrap"><select
                className="select cw-repo"
                aria-label={t("create.repo")}
                value={repo?.id ?? ""}
                onChange={e => {
                  setRepoPick(e.target.value);
                  setFromPick(null);
                }}
              >
                {repos.map(r => (
                  <option key={r.id} value={r.id}>
                    {t("create.repoOption", { name: r.name })}
                  </option>
                ))}
              </select></span>
            ) : null}
          </div>}
          {enabledHosts.length > 1 ? <div className="cw-field">
            <div className="cw-lab">
              <label htmlFor={`${uid}-host`}>{t("create.runOn")}</label>
            </div>
            <span className="select-wrap"><select id={`${uid}-host`} className="select" value={hostId} onChange={e => setHostPick(e.target.value)}>
              {invalidHost && <option value={hostId} disabled>{hostId}</option>}
              {enabledHosts.map(h => (
                <option key={h.id} value={h.id}>
                  {hostName(h)}
                </option>
              ))}
            </select></span>
            {invalidHost && <p className="cw-help" role="alert">{t("vm22.selectAnotherHost")}</p>}
            {showLoads && enabledHosts.filter(h => h.kind !== "local").map(h => <WatchHost key={h.id} hostId={h.id} />)}
            {showLoads && <ul className="cw-loads" aria-label={t("op17.loads")}>
              {enabledHosts.map(h => {
                const load = loads.get(h.id);
                return <li key={h.id} className="cw-load" aria-current={h.id === hostId ? "true" : undefined}>
                  <span className="cw-load-text">
                    <span className="cw-load-head">
                      <span className="cw-load-name">{hostName(h)}</span>
                      {load?.suggested && <span className="badge badge-success">{t("op17.suggested")}</span>}
                      {load?.blocked && load.blocked !== "no_reading" && <span className="cw-load-why">{t(`op17.block.${load.blocked}`)}</span>}
                    </span>
                    {load && <span className="cw-load-nums">{loadText(load)}</span>}
                  </span>
                  {load?.suggested && h.id !== hostId && <button type="button" className="btn btn-ghost btn-xs" onClick={() => {
                    setHostPick(h.id);
                    document.getElementById(`${uid}-host`)?.focus();
                  }}>{t("op17.useThis")}</button>}
                </li>;
              })}
            </ul>}
          </div> : invalidHost ? <div className="cw-field">
            <p className="cw-help" role="alert">{t("vm22.selectAnotherHost")}</p>
            {enabledHosts.map(h => <button key={h.id} type="button" className="btn btn-outline" onClick={() => {
              setHostPick(h.id);
              agentSelect.current?.focus();
            }}>
              {h.kind === "local" ? t("host.local") : h.name}
            </button>)}
          </div> : null}

          {localRepoMissing && <p className="cw-help" role="status">{t("next.projects.noLocalCopy")}</p>}
          {localFolderMissing && <p className="cw-help" role="status">{t("error.code.local_project_root_missing")}</p>}
          {remote && <div className="cw-field">
            <label htmlFor={`${uid}-remote-path`}>{t("vm22.repoPath")}</label>
            <div className="cw-agrow">
              <input id={`${uid}-remote-path`} className="input" style={{ minWidth: 0, flex: 1 }} disabled={mapping?.key !== mappingKey || savingPath} value={pathDraft} onChange={e => setPathDraft(e.target.value)} spellCheck={false} />
              <button type="button" className="btn btn-ghost btn-sm" disabled={!repoId || mapping?.key !== mappingKey || savingPath || pathDraft === mapping.path || !/^\/(?!\/)/.test(pathDraft) || /[\\\x00-\x1f\x7f]/.test(pathDraft) || pathDraft.split("/").includes("..")} aria-busy={savingPath} onClick={() => void savePath()}>{t(savingPath ? "vm22.saving" : "vm22.savePath")}</button>
              {mappingError && <button type="button" className="btn btn-ghost btn-sm" disabled={savingPath} onClick={() => setRetry(n => n + 1)}>{t("vm22.retry")}</button>}
            </div>
            <span className="cw-help" role="status">{t(mapping?.key !== mappingKey ? "vm22.loading" : mapping.path && mapping.path === pathDraft ? "vm22.saved" : "vm22.saveHint")}</span>
            {mappingError && <div role="alert"><ErrorMessage error={mappingError} /></div>}
            {!host?.work_root && <p className="cw-help" role="status">{t("vm21.failure.noWorkRoot")}</p>}
            {wslNeedsStart && <p className="cw-help" role="status">{t("vm22.startWsl")}</p>}
            <p className="cw-help">{t("vm22.terminalOnly")}</p>
          </div>}

          <div className="cw-field">
            <div className="cw-lab">
              <label htmlFor={`${uid}-name`}>
                {t("create.from")} <i>{t("p7.optional")}</i>
              </label>
            </div>
            <Tabs<Source> className="cw-tabs" label={t("p7.namingMode")} value={active} onChange={setSource}
              items={tabs.map(tab => ({ value: tab.key, label: <><Icon name={tab.icon} size={14} />{tab.label}</> }))} />
            <input
              id={`${uid}-name`}
              className="input cw-in"
              list={active === "name" ? undefined : `${uid}-list`}
              value={text}
              placeholder={placeholder}
              autoFocus
              autoComplete="off"
              spellCheck={false}
              onChange={e => setText(e.target.value)}
              onKeyDown={e => {
                // Enter goes on to the Agent picker (the reference app), it does not submit
                if (e.key === "Enter" && !e.repeat && !e.ctrlKey && !e.metaKey && !composing(e)) {
                  e.preventDefault();
                  agentSelect.current?.focus();
                }
              }}
            />
            {branchesFrom ? <div className="cw-help">{t("create.branchFromHelp", { base: from })}</div> : null}
            <datalist id={`${uid}-list`}>
              {branches.map(b => (
                <option key={b} value={b} />
              ))}
            </datalist>
          </div>

          {taken ? (
            <fieldset className="cw-bf" aria-describedby={`${uid}-bf-why`}>
              <legend>{t("create.branchFor")}</legend>
              <p className="cw-help" id={`${uid}-bf-why`}>
                {t("create.branchTaken", { branch: taken.branch })}
              </p>
              <div className={`cw-opt${choice === "new" ? " on" : ""}`}>
                <input
                  type="radio"
                  id={`${uid}-bf-new`}
                  name={`${uid}-bf`}
                  checked={choice === "new"}
                  aria-describedby={newTaken ? `${uid}-bf-new-d ${uid}-bf-new-bad` : `${uid}-bf-new-d`}
                  onChange={() => setChoicePick({ branch: taken.branch, choice: "new" })}
                />
                <div className="cw-opt-body">
                  <label className="cw-opt-t" htmlFor={`${uid}-bf-new`}>
                    {t("create.branchNew")}
                  </label>
                  <div className="cw-opt-d" id={`${uid}-bf-new-d`}>
                    {t("create.branchNewHelp")}
                  </div>
                  {choice === "new" ? (
                    <div className="cw-opt-sub">
                      <label htmlFor={`${uid}-bf-name`}>{t("create.newBranchName")}</label>
                      <input
                        id={`${uid}-bf-name`}
                        className="input cw-in"
                        value={newName}
                        placeholder={t("create.newBranchNamePh")}
                        autoComplete="off"
                        spellCheck={false}
                        aria-invalid={newTaken}
                        onChange={e => setNewName(e.target.value)}
                      />
                      {newTaken ? (
                        <div className="modal-error" id={`${uid}-bf-new-bad`} role="status">
                          <Icon name="alert" size={16} />{t("create.newBranchTaken", { branch: newName.trim() })}
                        </div>
                      ) : null}
                    </div>
                  ) : null}
                </div>
              </div>
              <div className={`cw-opt${choice === "existing" ? " on" : ""}`}>
                <input
                  type="radio"
                  id={`${uid}-bf-ex`}
                  name={`${uid}-bf`}
                  checked={choice === "existing"}
                  aria-describedby={busyAt !== null ? `${uid}-bf-ex-d ${uid}-bf-ex-bad` : `${uid}-bf-ex-d`}
                  onChange={() => setChoicePick({ branch: taken.branch, choice: "existing" })}
                />
                <div className="cw-opt-body">
                  <label className="cw-opt-t" htmlFor={`${uid}-bf-ex`}>
                    {t("create.branchExisting")}
                  </label>
                  <div className="cw-opt-d" id={`${uid}-bf-ex-d`}>
                    {/* S-CW-10: a remote-only branch is never detached; the core makes the local branch that tracks it */}
                    {taken.local_branch
                      ? t("m32t01.tracks", { local: taken.local_branch, branch: taken.branch })
                      : t("create.branchExistingHelp")}
                  </div>
                  {busyAt !== null ? (
                    <div className="modal-error" id={`${uid}-bf-ex-bad`} role="status">
                      <Icon name="alert" size={16} />{t("create.branchBusy", { branch: taken.branch, path: busyAt })}
                    </div>
                  ) : null}
                </div>
              </div>
            </fieldset>
          ) : null}

          {project ? <PriorAttemptsPanel projectId={project.id} text={text} /> : null}

          {askSetup && <div className="cw-field">
            <label className="cw-def">
              <input type="checkbox" className="checkbox" checked={runSetup} onChange={e => setSetupChoice({ projectId: project!.id, run: e.target.checked })} />
              {t("settings.g2.runSetup")}
            </label>
            <p className="cw-help">{t("settings.g2.runSetupDescription")}</p>
          </div>}

          {!blank && !remote && <div className="cw-field">
            <div className="cw-lab">{t("look13.sessionType")}</div>
            <Segmented<SessionMode> label={t("look13.sessionType")} value={mode} onChange={setModePick}
              options={[
                { value: "chat", label: t("create.modeMessages") },
                { value: "terminal", label: t("create.modeTerminal") },
              ]} />
          </div>}
          <div className="cw-field">
            <div className="cw-lab">
              <span>
                {t("create.agent")} <i>{t("p7.optional")}</i>
              </span>
              <span className="cw-lr">
                {!remote && <Tooltip content={t("create.agentSettingsTip")}><button
                  type="button"
                  className="btn btn-ghost btn-icon-sm"
                  aria-label={t("create.agentSettings")}
                  onClick={() => {
                    useUi.getState().closeCreate();
                    useUi.getState().openSettings("agents");
                  }}
                >
                  <Icon name="gear" size={16} />
                </button></Tooltip>}
              </span>
            </div>
            <div className="cw-agrow">
              <span className="select-wrap"><select
                ref={agentSelect}
                className="select"
                aria-label={t("create.agent")}
                value={agent}
                onChange={e => {
                  setAgentPick(e.target.value as AgentKind);
                  setSetDefault(false);
                }}
                onKeyDown={e => {
                  // Enter on the Agent picker creates (the reference app)
                  if (e.key === "Enter" && !e.repeat && !e.ctrlKey && !e.metaKey && !composing(e)) {
                    e.preventDefault();
                    void submit();
                  }
                }}
              >
                {agents.map(a => {
                  const version = appInfo?.[a.key === "claude" ? "claude_version" : "codex_version"];
                  return (
                    <option key={a.key} value={a.key}>
                      {a.label}
                      {a.key !== "blank" && ` · ${remote || appInfo === null ? t("look13.notChecked") : version?.match(/\d+(?:\.\d+)+/)?.[0] ?? version ?? t("look13.notInstalled")}`}
                      {a.key === defaultAgent ? t("create.agentDefault") : ""}
                    </option>
                  );
                })}
              </select></span>
              {agent !== defaultAgent ? (
                <label className="cw-def cw-setdef">
                  <input type="checkbox" className="checkbox" checked={setDefault} onChange={e => setSetDefault(e.target.checked)} />
                  {t("create.setDefault")}
                </label>
              ) : null}
            </div>
            {remote && !blank && <p className="cw-help">{t("op14.scope", { host: hostName(host) })}</p>}
            {missingCli ? <p className="settings-description settings-error" role="status"><Icon name="alert" size={12} /> {t(agent === "claude" ? "a2a.claudeMissing" : "a2a.codexMissing")}</p> : null}
            {!blank && !remote ? (
              <div className={team ? "cw-field" : undefined}>
                <Tooltip content={team ? null : t("create.teamHint")}>{teamControl}</Tooltip>
                <div className={team ? "cw-help" : "sr-only"} id={`${uid}-team-hint`}>{t("create.teamHint")}</div>
              </div>
            ) : null}
            <div role="status" className="cw-warn">{otherTeams > 0 ? <><Icon name="alert" size={14} />{t("create.otherTeam", { n: otherTeams })}</> : null}</div>
          </div>

          <button type="button" className="btn btn-ghost btn-sm cw-adv" aria-expanded={advanced} aria-controls={`${uid}-adv`} onClick={() => setAdvanced(a => !a)}>
            {t("create.advanced")}
            <Icon name="chevd" size={16} />
          </button>
          {advanced ? (
            <div className="cw-advb" id={`${uid}-adv`}>
              {(remote || branchesFrom) && repo && branches.length > 0 ? (
                <div className="cw-field">
                  <div className="cw-lab">
                    <label htmlFor={`${uid}-from`}>{t("create.branchFrom")}</label>
                  </div>
                  <span className="select-wrap"><select id={`${uid}-from`} className="select" value={from} onChange={e => setFromPick(e.target.value)}>
                    {remote && !from && <option value="">{t("vm22.remoteDefault")}</option>}
                    {(branches.includes(from) || remote && !from ? branches : [from, ...branches]).map(branch => <option key={branch} value={branch}>{branch}{!remote && branch === repo?.default_branch ? t("create.defaultSuffix") : ""}</option>)}
                  </select></span>
                </div>
              ) : null}
              {repo ? (
                <div className="cw-field">
                  <div className="cw-lab">
                    <label htmlFor={`${uid}-branch`}>{t("create.branchName")}</label>
                  </div>
                  <input
                    id={`${uid}-branch`}
                    className="input cw-in"
                    value={branchName}
                    placeholder={t("create.branchNamePh")}
                    autoComplete="off"
                    spellCheck={false}
                    onChange={e => setBranchName(e.target.value)}
                  />
                </div>
              ) : null}
              <div className="cw-field">
                <div className="cw-lab">
                  <label htmlFor={`${uid}-parent`}>{t("create.parent")}</label>
                </div>
                <span className="select-wrap"><select id={`${uid}-parent`} className="select" value={parentId} onChange={e => setParentPick(e.target.value)}>
                  <option value="">{t("create.noParent")}</option>
                  {siblings.map(s => (
                    <option key={s.id} value={s.id}>
                      {s.worktree ? `${s.title} · ${s.worktree.branch}` : s.title}
                    </option>
                  ))}
                </select></span>
                <div className="cw-help">{t("create.parentHelp")}</div>
              </div>
              <div className="cw-field">
                <div className="cw-lab">
                  <label htmlFor={`${uid}-note`}>{t("create.note")}</label>
                </div>
                <textarea
                  id={`${uid}-note`}
                  className="textarea cw-ta"
                  rows={2}
                  value={note}
                  placeholder={t("create.notePh")}
                  onChange={e => setNote(e.target.value)}
                />
              </div>
            </div>
          ) : null}
        </div>
      </Modal>
    </div>
  );
}
