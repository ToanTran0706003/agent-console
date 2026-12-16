import { ErrorMessage } from "../../../../ui/ErrorState";
import { useContext, useEffect, useRef, useState } from "react";
import type { SettingsPatch } from "../../../../bindings/SettingsPatch";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { describeError, type DescribedError } from "../../../../ipc/errorText";
import { useAccounts } from "../../../../state/accounts";
import { useSettings } from "../../../../state/settings";
import { useProjects } from "../../../../state/projects";
import { useSessions } from "../../../../state/sessions";
import { useUi } from "../../../../state/ui";
import { Icon } from "../../../../ui/Icon";
import { checkEverything, ProviderLogin, ToolRows } from "../../../../features/onboarding/OnboardingDialog";
import { SETUP_STEPS, useSetupProgress, type SetupStep } from "../../../../features/onboarding/setupGuide";
import type { SettingsPane } from "../../../../features/settings/registry";
import { Segmented } from "../../../../features/settings/primitives/Segmented";
import { INSTALL_DOCS } from "../agents";
import { SettingsWriteMode, saveSettings, useSettingsWriteError } from "../../saveSettings";
import "./setup-guide.css";

export function SetupGuidePane() {
  const t = useT(), api = useApi();
  const nextUi = useContext(SettingsWriteMode);
  const writeError = useSettingsWriteError();
  const { complete, done, total } = useSetupProgress();
  const projects = useProjects(s => s.projects);
  const settings = useSettings(s => s.settings);
  const appInfo = useAccounts(s => s.appInfo);
  const agentButtons = useRef<(HTMLButtonElement | null)[]>([]);
  const [focusedAgent, focusAgent] = useState<"claude" | "codex" | null>(null);
  const [selected, select] = useState<SetupStep | null>(null);
  const active = selected ?? SETUP_STEPS.find(id => !complete[id]) ?? SETUP_STEPS[0];
  const [error, setError] = useState<string | DescribedError>("");
  const [checking, setChecking] = useState(false);
  const buttons = useRef<Partial<Record<SetupStep, HTMLButtonElement | null>>>({});
  useEffect(() => {
    let live = true;
    setChecking(true);
    void checkEverything().catch(e => { if (live) setError(describeError(e)); }).finally(() => { if (live) setChecking(false); });
    return () => { live = false; };
  }, [api]);
  const recheck = async () => {
    setChecking(true); setError("");
    try { await checkEverything(); } catch (e) { setError(describeError(e)); } finally { setChecking(false); }
  };
  const save = async (patch: SettingsPatch) => {
    setError("");
    try {
      if (nextUi) await saveSettings(api, patch);
      else useSettings.getState().set(await api.settingsSet(patch));
    } catch (e) { setError(writeError(e)); }
  };
  // Prefer the current session's project, then a visible project; hidden projects still count for existing scripts.
  const sid = useUi(s => s.currentSessionId);
  const currentProject = useSessions(s => sid ? s.byId[sid]?.project_id : undefined);
  const project = projects.find(p => p.id === currentProject) ?? projects.find(p => !p.hidden) ?? projects[0];
  return <div className="setup-guide" data-settings-section="setup-guide" data-row="setup-guide">
    {done === total && <p className="setup-guide-ready" role="status">{t("sg.ready")}</p>}
    <div className="setup-guide-layout">
      <nav className="setup-guide-rail" aria-label={t("sg.steps")}>
        {(["setup", "milestones"] as const).map(section => {
          const ids = section === "setup" ? SETUP_STEPS.slice(0, 6) : SETUP_STEPS.slice(6);
          return <section key={section} aria-label={t(`sg.${section}`)}>
            <div className="setup-guide-section"><h3>{t(`sg.${section}`)}</h3><span className="setup-guide-count">{ids.filter(id => complete[id]).length}/{ids.length}</span></div>
            <ol className="setup-guide-list">
              {ids.map(id => <li key={id}><button type="button" className="btn btn-ghost setup-guide-step" aria-current={active === id ? "step" : undefined} aria-describedby={complete[id] ? `sg-done-${id}` : undefined} data-complete={complete[id]} ref={node => { buttons.current[id] = node; }} onClick={() => select(id)} onKeyDown={e => {
                if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
                e.preventDefault();
                const index = (SETUP_STEPS.indexOf(id) + (e.key === "ArrowDown" ? 1 : -1) + total) % total;
                buttons.current[SETUP_STEPS[index]!]?.focus();
              }}><span className="setup-guide-ordinal" aria-hidden="true">{complete[id] ? <Icon name="check" size={12} /> : SETUP_STEPS.indexOf(id) + 1}</span><span className="setup-guide-step-label">{t(`sg.${id}.title`)}</span>{complete[id] && <span id={`sg-done-${id}`} hidden>{t("sg.done")}</span>}</button></li>)}
            </ol>
          </section>;
        })}
      </nav>
      <section className="setup-guide-detail" aria-labelledby="setup-guide-step-title">
        <header><h3 id="setup-guide-step-title">{t(`sg.${active}.title`)}</h3>{complete[active] && <span className="badge badge-outline">{t("sg.done")}</span>}</header>
        <p className="settings-description">{t(`sg.${active}.description`)}</p>
        <div className="setup-guide-panel ob-compact">
          {active === "tools" && <><ToolRows onError={setError} /><button type="button" className="btn btn-outline btn-sm" disabled={checking} aria-busy={checking} onClick={() => void recheck()}><Icon name="refresh" />{t("settings.accounts.refresh")}</button></>}
          {active === "signin" && <div className="ob-list">{(["claude", "codex"] as const).map(provider => <ProviderLogin key={provider} provider={provider} defaultOnly onError={setError} />)}</div>}
          {active === "agent" && <>
            <div className="setup-guide-agents" role="radiogroup" aria-label={t("sg.agent.title")}>
              {(["claude", "codex"] as const).map((agent, index) => {
                const version = appInfo?.[`${agent}_version`];
                const chosen = settings?.default_agent === agent;
                const tabAgent = focusedAgent ?? (settings?.default_agent === "codex" ? "codex" : "claude");
                return <div key={agent} className="setup-guide-agent-option">
                  <button type="button" role="radio" aria-label={t(`agent.${agent}`)} aria-describedby={`sg-agent-status-${agent}`} aria-checked={chosen} className="btn btn-outline setup-guide-agent-tile" tabIndex={tabAgent === agent ? 0 : -1} ref={node => { agentButtons.current[index] = node; }} onFocus={() => focusAgent(agent)} onClick={() => { select("agent"); void save({ default_agent: agent }); }} onKeyDown={e => {
                    if (!["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(e.key)) return;
                    e.preventDefault();
                    agentButtons.current[1 - index]?.focus();
                  }}>
                    <span className="setup-guide-agent-name">{t(`agent.${agent}`)}</span>
                    <span id={`sg-agent-status-${agent}`} className={version ? "setup-guide-agent-version" : "badge badge-outline ob-missing"}>{!version && <Icon name="alert" size={12} />}{version || t("sg.agent.notFound")}</span>
                    <span className="setup-guide-agent-selection" aria-hidden={!chosen}><Icon name="check" size={12} />{t("sg.agent.selected")}</span>
                  </button>
                  <div className="setup-guide-agent-status">
                    {!version && <button type="button" className="btn btn-link btn-sm" onClick={() => void api.openDocsUrl(INSTALL_DOCS[agent]).catch(e => setError(describeError(e)))}><Icon name="external-link" />{t("a2a.installHelp")}</button>}
                  </div>
                </div>;
              })}
            </div>
            {settings && <div><p className="settings-description" aria-hidden="true">{t("settings.a.openAs")}</p><Segmented label={t("settings.a.openAs")} value={settings.default_mode} options={[
              { value: "chat", label: t("settings.a.chat") },
              { value: "terminal", label: t("create.modeTerminal") },
            ]} onChange={default_mode => { select("agent"); void save({ default_mode }); }} /></div>}
          </>}
          {active === "project" && <button type="button" className="btn btn-outline btn-sm" onClick={() => useUi.getState().openDialog({ kind: "addProject" })}><Icon name="plus" />{t("sidebar.addProject")}</button>}
          {active === "notify" && <button type="button" className="btn btn-outline btn-sm" onClick={() => useUi.getState().openSettings("notifications")}><Icon name="bell" />{t("sg.openNotifications")}</button>}
          {active === "setup-script" && (project ? <button type="button" className="btn btn-outline btn-sm" onClick={() => useUi.getState().openSettingsTarget({ pane: `repo-${project.id}`, sectionId: "projects.setup" })}><Icon name="folder" />{t("sg.openProjectSettings")}</button> : <p className="settings-description">{t("sg.projectFirst")}</p>)}
          {active === "parallel" && <button type="button" className="btn btn-outline btn-sm" onClick={() => useUi.getState().openCreate({ projectId: currentProject })}><Icon name="branch" />{t("create.title")}</button>}
          {error && <div role="alert" className="settings-error"><ErrorMessage error={error} /></div>}
        </div>
      </section>
    </div>
  </div>;
}

export const pane = {
  id: "setup-guide", group: "start", icon: "check", order: 0,
  titleKey: "sg.title", descKey: "sg.description",
  keywords: ["bắt đầu", "hướng dẫn", "get started", "setup guide", "onboarding"],
  entries: [{ id: "setup-guide", titleKey: "sg.title", descKey: "sg.description" }],
  Component: SetupGuidePane,
} satisfies SettingsPane;
