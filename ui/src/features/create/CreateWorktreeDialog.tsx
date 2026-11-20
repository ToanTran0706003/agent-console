import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import type { AgentKind } from "../../bindings/AgentKind";
import type { BranchPlan } from "../../bindings/BranchPlan";
import type { CreateSessionInput } from "../../bindings/CreateSessionInput";
import type { SessionMode } from "../../bindings/SessionMode";
import type { SettingsPatch } from "../../bindings/SettingsPatch";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useHosts } from "../../state/hosts";
import { useAccounts } from "../../state/accounts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useMonitor, useMonitorPolling } from "../../state/monitor";
import { useUi, type CreateDialog } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { Modal } from "../../ui/Modal";
import { Tabs } from "../../ui/Tabs";
import { Tooltip } from "../../ui/Tooltip";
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
  const agentSelect = useRef<HTMLSelectElement>(null);
  const inFlight = useRef(false);
  useMonitorPolling();
  const alerts = useMonitor(s => s.local?.alerts.join(",") ?? "");
  const resourceWarning = alerts !== "";
  const [resourceArmed, setResourceArmed] = useState(false);
  useEffect(() => {
    if (!resourceWarning) setResourceArmed(false);
  }, [resourceWarning]);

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
  const [error, setError] = useState("");
  const [planned, setPlanned] = useState<{ key: string; plan: BranchPlan | null } | null>(null);
  const [choicePick, setChoicePick] = useState<{ branch: string; choice: BranchChoice } | null>(null);
  const [newName, setNewName] = useState("");

  // "Add a project" brings the user back here with the new project picked
  useEffect(() => {
    if (prefill.projectId) setProjectId(prefill.projectId);
  }, [prefill.projectId]);

  const picked = projects.find(p => p.id === projectId);
  const project = picked ?? projects.find(p => !p.hidden);
  const askSetup = !!project?.config.workflow.setup_script.trim() && project.config.workflow.setup_policy === "ask";
  const runSetup = setupChoice && setupChoice.projectId === project?.id ? setupChoice.run : true;
  const choices = projects.filter(p => !p.hidden || p === picked);
  const repos = project?.repos ?? [];
  const repo = repos.find(r => r.id === repoPick) ?? repos[0];
  const enabledHosts = hosts.filter(h => h.enabled);
  const hostId =
    hostPick ??
    (enabledHosts.some(h => h.id === filtered) ? filtered : (enabledHosts.find(h => h.kind === "local") ?? enabledHosts[0])?.id) ??
    "";
  const defaultAgent = settings?.default_agent ?? "claude";
  const agent = agentPick ?? prefill.agent ?? defaultAgent;
  const blank = agent === "blank";
  useEffect(() => {
    if (blank) setTeam(false);
  }, [blank]);
  const mode = modePick ?? settings?.default_mode ?? "chat";
  const missingCli = !blank && appInfo !== null && appInfo[agent === "claude" ? "claude_version" : "codex_version"] === null;
  const cliBlocked = missingCli && mode === "chat";
  const siblings = Object.values(sessions).filter(s => s.project_id === project?.id);
  const parentId = siblings.some(s => s.id === parentPick) ? parentPick : "";
  // S-TEAM-14: a team runs while its lead can sleep and either works or has a worker that can sleep. Read from the sessions: no team call
  const otherTeams = !blank && team ? siblings.filter(s => s.team?.role === "lead" && CAN_SLEEP.includes(s.state) && (BUSY.includes(s.state) || runningWorkers(sessions, s.id).length > 0)).length : 0;

  // the branches of the repo, for the Branch from chip and the suggestions
  const [loaded, setLoaded] = useState<{ repoId: string; list: string[] } | null>(null);
  const repoId = repo?.id;
  useEffect(() => {
    if (!repoId) return;
    let live = true;
    api.repoBranches(repoId).then(
      list => live && setLoaded({ repoId, list }),
      () => undefined, // no suggestions; the session can still be made from the default branch
    );
    return () => {
      live = false;
    };
  }, [api, repoId]);
  const branches = loaded && loaded.repoId === repoId ? loaded.list : [];
  const from = fromPick && branches.includes(fromPick) ? fromPick : project?.config.workflow.base_ref ?? (branches.length > 0 && repo ? defaultBase(branches, repo.default_branch) : "");

  function changeProject(id: string) {
    if (id === ADD_PROJECT) {
      // this dialog stays underneath; App reopens it with the new project (`projectsAdded`)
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
  const planKey = project && repo && (named || asked) ? JSON.stringify([project.id, repo.id, named ?? "", asked ?? ""]) : null;
  const planFor = () =>
    api.sessionBranchPlan({
      project_id: project!.id,
      ...(repo ? { repo_id: repo.id } : {}),
      ...(named ? { name: named } : {}),
      ...(asked ? { branch: asked } : {}),
      agent,
      mode,
    } as CreateSessionInput);
  useEffect(() => {
    if (planKey === null) return;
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
  }, [api, planKey]);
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
      ...(!blank && team ? { team: true } : {}),
    } as CreateSessionInput; // the optional keys are left out, not sent as null
  }

  async function submit() {
    if (inFlight.current || !project || blocked || cliBlocked) return;
    if (resourceWarning && !resourceArmed) {
      setResourceArmed(true);
      return;
    }
    inFlight.current = true;
    setBusy(true);
    setError("");
    try {
      // The plan may still be on its way (the user was quick): ask now. A taken branch lets them choose first, unless it is
      // the branch they named and it is free to use: that is what Create did before there was a choice.
      if (planKey !== null && planned?.key !== planKey) {
        const fresh = await planFor().catch(() => null);
        setPlanned({ key: planKey, plan: fresh });
        if (fresh?.exists && (asked === undefined || fresh.checked_out_at !== null)) return;
      }
      const session = await api.sessionCreate(input());
      useSessions.getState().upsert(session);
      // remember the form, and the agent when asked to; a failure here must not undo the session
      const patch: SettingsPatch = {};
      if (!blank && mode !== (settings?.default_mode ?? "chat")) patch.default_mode = mode;
      if (setDefault && agent !== defaultAgent) patch.default_agent = agent;
      if (Object.keys(patch).length > 0) api.settingsSet(patch).catch(e => console.error("could not save the defaults", patch, e));
      const ui = useUi.getState();
      ui.closeCreate();
      ui.openSession(session.id);
    } catch (e) {
      setError(errorText(e));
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

  const footer = (
    <div className="cw-foot">
      <div className="cw-warn" role="status">{resourceWarning ? <>
        <Icon name="alert" size={14} />
        <div>
          <div>{t("vm11.warning")}</div>
          {alerts.split(",").map(alert => <div key={alert}>{t(`monitor.reason.${alert}`)}</div>)}
        </div>
      </> : null}</div>
      {error ? (
        <div className="modal-error" role="alert">
          <Icon name="alert" size={16} />{error}
        </div>
      ) : null}
      <button type="button" className="btn btn-default cw-submit" aria-busy={busy} disabled={busy || !project || blocked || cliBlocked} onClick={() => void submit()}>
        <Icon name="plus" size={16} />
        {busy ? t("create.creating") : resourceWarning && resourceArmed ? t("vm11.createAnyway") : t("create.submit")}
        <kbd className="kbd" aria-hidden="true">Ctrl Enter</kbd>
      </button>
    </div>
  );

  const teamControl = (
    <label className="cw-def cw-setdef">
      <input type="checkbox" className="checkbox" checked={team} onChange={e => setTeam(e.target.checked)} aria-describedby={`${uid}-team-hint`} />
      {t("create.team")}
    </label>
  );

  return (
    <div className="cw-root" onKeyDown={onKeyDown}>
      <Modal size="form" title={t("create.title")} onClose={() => useUi.getState().closeCreate()} closeLabel={t("common.close")} footer={footer}>
        <div className="cw-body">
          <div className="cw-top">
            <div className="cw-field">
              <div className="cw-lab">
                <label htmlFor={`${uid}-project`}>{t("create.project")}</label>
                <Tooltip content={t("create.addProject")}><button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("create.addProject")} onClick={() => changeProject(ADD_PROJECT)}>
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
                <option value={ADD_PROJECT}>{t("create.addProjectOption")}</option>
              </select></span>
              {choices.length === 0 ? <div className="cw-help">{t("create.noProjects")}</div> : null}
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
            </div>
            <div className="cw-field">
              <div className="cw-lab">
                <label htmlFor={`${uid}-host`}>{t("create.runOn")}</label>
              </div>
              <span className="select-wrap"><select id={`${uid}-host`} className="select" value={hostId} onChange={e => setHostPick(e.target.value)}>
                {enabledHosts.map(h => (
                  <option key={h.id} value={h.id}>
                    {h.kind === "local" ? t("host.local") : h.name}
                  </option>
                ))}
              </select></span>
            </div>
          </div>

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
                // Enter goes on to the Agent picker (Orca), it does not submit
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
                    {t("create.branchExistingHelp")}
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

          <div className="cw-field">
            <div className="cw-lab">
              <span>
                {t("create.agent")} <i>{t("p7.optional")}</i>
              </span>
              <span className="cw-lr">
                {blank ? null : (
                  <Tabs<SessionMode> className="cw-seg" label={t("create.mode")} value={mode} onChange={setModePick}
                    items={[
                      { value: "chat", label: <><Icon name="chat" size={14} />{t("create.modeMessages")}</> },
                      { value: "terminal", label: <><Icon name="terminal" size={14} />{t("create.modeTerminal")}</> },
                    ]} />
                )}
                <Tooltip content={t("create.agentSettingsTip")}><button
                  type="button"
                  className="btn btn-ghost btn-icon-sm"
                  aria-label={t("create.agentSettings")}
                  onClick={() => {
                    useUi.getState().closeCreate();
                    useUi.getState().openSettings("agents");
                  }}
                >
                  <Icon name="gear" size={16} />
                </button></Tooltip>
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
                  // Enter on the Agent picker creates (Orca)
                  if (e.key === "Enter" && !e.repeat && !e.ctrlKey && !e.metaKey && !composing(e)) {
                    e.preventDefault();
                    void submit();
                  }
                }}
              >
                {agents.map(a => (
                  <option key={a.key} value={a.key}>
                    {a.label}
                    {a.key === defaultAgent ? t("create.agentDefault") : ""}
                  </option>
                ))}
              </select></span>
              {agent !== defaultAgent ? (
                <label className="cw-def cw-setdef">
                  <input type="checkbox" className="checkbox" checked={setDefault} onChange={e => setSetDefault(e.target.checked)} />
                  {t("create.setDefault")}
                </label>
              ) : null}
            </div>
            {missingCli ? <p className="settings-description settings-error" role="status"><Icon name="alert" size={12} /> {t(agent === "claude" ? "a2a.claudeMissing" : "a2a.codexMissing")}</p> : null}
            {!blank ? (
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
              {branchesFrom && branches.length > 0 ? (
                <div className="cw-field">
                  <div className="cw-lab">
                    <label htmlFor={`${uid}-from`}>{t("create.branchFrom")}</label>
                  </div>
                  <span className="select-wrap"><select id={`${uid}-from`} className="select" value={from} onChange={e => setFromPick(e.target.value)}>
                    {(branches.includes(from) ? branches : [from, ...branches]).map(branch => <option key={branch} value={branch}>{branch}{branch === repo?.default_branch ? t("create.defaultSuffix") : ""}</option>)}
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
