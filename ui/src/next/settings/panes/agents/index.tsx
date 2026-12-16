import { ErrorMessage } from "../../../../ui/ErrorState";
import { useEffect, useRef, useState } from "react";
import type { AgentKind } from "../../../../bindings/AgentKind";
import type { HealthReport } from "../../../../bindings/HealthReport";
import type { KeepAwake } from "../../../../bindings/KeepAwake";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { describeError, type DescribedError } from "../../../../ipc/errorText";
import { Icon } from "../../../../ui/Icon";
import { Tooltip } from "../../../../ui/Tooltip";
import { TextControl, type PreferenceProps } from "../../../../features/settings/controls";
import { Segmented } from "../../../../features/settings/primitives/Segmented";
import { SettingsGroup } from "../../../../features/settings/primitives/SettingsGroup";
import { SettingsRow } from "../../../../features/settings/primitives/SettingsRow";
import type { SettingsPane } from "../../../../features/settings/registry";
import { StartModeField } from "./StartModeField";
import { ModelRows, SessionRows, sessionEntries } from "../../../../features/settings/panes/projects/contrib";
import { NamingRow, namingEntries } from "../source-control/contrib";
import { LaunchRows, launchEntries } from "../terminal/contrib";
import "./agents.css";

const AGENTS = ["claude", "codex"] as const;
export const INSTALL_DOCS = {
  claude: "https://docs.anthropic.com/en/docs/claude-code/setup",
  codex: "https://github.com/openai/codex",
};

function ExecutablePath({ agent, settings, save, errors }: Pick<PreferenceProps, "settings" | "save" | "errors"> & { agent: typeof AGENTS[number] }) {
  const t = useT();
  const id = `agents.${agent}`;
  // Blur can save a draft just before Reset is clicked. Keep Reset last even over slow IPC.
  const pending = useRef(Promise.resolve(true));
  const savePath = (value: string | null) => {
    const next = pending.current.then(() => save(id, { [`${agent}_path`]: value }));
    pending.current = next;
    return next;
  };
  return <SettingsRow id={id} label={t("settings.look15.path")} description={t("settings.look15.pathDescription")} error={errors[id]}>
    <TextControl id={id} className="input-mono" label={t("settings.look15.pathName", { agent: t(`agent.${agent}`) })} value={settings[`${agent}_path`] ?? ""} save={text => savePath(text.trim() || null)} />
    {settings[`${agent}_path`] && <button type="button" className="btn btn-outline btn-sm" onClick={() => void savePath(null)}>{t("settings.a.reset")}</button>}
  </SettingsRow>;
}

export function AgentsSection(props: PreferenceProps) {
  const { settings: s, save, errors, visible } = props;
  const t = useT();
  const api = useApi();
  const [health, setHealth] = useState<HealthReport | null>(null);
  const [busy, setBusy] = useState(true);
  const [detectError, setDetectError] = useState<{ agent: typeof AGENTS[number] | null; error: string | DescribedError } | null>(null);
  const mounted = useRef(false);
  const detecting = useRef(false);
  const detect = async (agent: typeof AGENTS[number] | null = null) => {
    if (detecting.current) return;
    detecting.current = true;
    setBusy(true);
    try {
      const report = await api.healthCheck();
      if (mounted.current) { setHealth(report); setDetectError(null); }
    } catch (error) {
      if (mounted.current) setDetectError({ agent, error: describeError(error) });
    } finally {
      detecting.current = false;
      if (mounted.current) setBusy(false);
    }
  };
  useEffect(() => {
    mounted.current = true;
    void detect();
    return () => { mounted.current = false; };
  }, [api]);

  const detectAlert = detectError && <div className="settings-error agents-detect-error" role="alert"><Icon name="alert" size={12} /><ErrorMessage error={detectError.error} /></div>;
  return <LaunchRows>{(launchRows, trustRow) => <div className="agents-pane">
    {detectError?.agent === null && detectAlert}
    {AGENTS.map(agent => {
      const version = health?.[agent];
      const status = health ? t(version === null ? "settings.look15.notInstalled" : "settings.a.installed") : t(busy ? "settings.a.detecting" : "settings.look15.unknown");
      return <section key={agent} className="settings-group agents-card" data-settings-group data-agent-card={agent} aria-labelledby={`agents-${agent}-heading`}>
        <div className="settings-group-card">
          <header className="agents-card-header" data-row={`agents.${agent}.installed`} data-settings-section={`agents.${agent}.installed`} aria-describedby={`agents-${agent}-description`}>
            <div className="agents-installation">
              <Icon name={agent} />
              <h3 id={`agents-${agent}-heading`}>{t(`agent.${agent}`)}</h3>
              {version && <Tooltip content={version}><span className="agents-version">{version.match(/\d+(?:\.\d+)*(?:-[\w.-]+)?(?:\+[\w.-]+)?/)?.[0] ?? version}</span></Tooltip>}
              <span className="agents-install-status">{version && <Icon name="check" size={12} />}{status}</span>
            </div>
            <button type="button" className="btn btn-outline btn-sm agents-detect" disabled={busy} aria-busy={busy} onClick={() => void detect(agent)}><Icon name="refresh" />{t("settings.a.detect")}</button>
            <span id={`agents-${agent}-description`} className="sr-only settings-description">{t(`settings.a.${agent}.installedDescription`)}</span>
          </header>
          {detectError?.agent === agent && detectAlert}
          {health && version === null && <button type="button" className="btn btn-link btn-sm agents-install" onClick={() => void api.openDocsUrl(INSTALL_DOCS[agent]).catch(e => setDetectError({ agent, error: describeError(e) }))}><Icon name="external-link" />{t("settings.a.install", { agent: t(`agent.${agent}`) })}</button>}
          {visible(`agents.${agent}.mode`) && <StartModeField agent={agent} settings={s} save={save} errors={errors} />}
          <ModelRows agent={agent} />
          {visible(`agents.${agent}`) && <ExecutablePath agent={agent} settings={s} save={save} errors={errors} />}
          {launchRows(agent)}
        </div>
      </section>;
    })}
    <SettingsGroup title={t("settings.look15.all")}>
      {visible("agents.mode") && <SettingsRow id="agents.mode" label={t("settings.a.openAs")} description={t("settings.a.openAsDescription")} error={errors["agents.mode"]}>
        <Segmented label={t("settings.a.openAs")} value={s.default_mode} options={[
          { value: "chat", label: t("settings.a.chat") },
          { value: "terminal", label: t("create.modeTerminal") },
        ]} onChange={default_mode => void save("agents.mode", { default_mode })} />
      </SettingsRow>}
      {visible("agents.default") && <SettingsRow id="agents.default" label={t("settings.agent")} description={t("settings.a.defaultDescription")} error={errors["agents.default"]}>
        <select id="agents.default" className="select" value={s.default_agent} onChange={e => void save("agents.default", { default_agent: e.target.value as AgentKind })}>
          {AGENTS.map(agent => <option key={agent} value={agent}>{t(`agent.${agent}`)}</option>)}
          <option value="blank">{t("agent.blank")}</option>
        </select>
      </SettingsRow>}
      {visible("general.awake") && <SettingsRow id="general.awake" label={t("settings.a.awake")} description={t("settings.a.awakeDescription")} error={errors["general.awake"]}>
        <select id="general.awake" className="select" value={s.keep_awake} onChange={e => void save("general.awake", { keep_awake: e.target.value as KeepAwake })}>
          {(["auto", "on", "off"] as const).map(value => <option key={value} value={value}>{t(value === "auto" ? "settings.a.awakeAuto" : `settings.awake.${value}`)}</option>)}
        </select>
      </SettingsRow>}
      <NamingRow />
      {trustRow}
      <SessionRows />
    </SettingsGroup>
  </div>}</LaunchRows>;
}

export const pane = {
  id: "agents", group: "agents", icon: "bot", order: 0,
  titleKey: "settings.section.agents", descKey: "settings.pane.agents.description",
  entries: [
    { id: "agents.mode", titleKey: "settings.a.openAs", descKey: "settings.a.openAsDescription", keywords: ["chat", "terminal", "open agents as", "trò chuyện", "mở agent"] },
    { id: "agents.default", titleKey: "settings.agent", descKey: "settings.a.defaultDescription", keywords: ["default agent", "agent mặc định", "Claude", "Codex"] },
    { id: "agents.claude.mode", titleKey: "settings.startMode.claude", descKey: "settings.a.claude.permissionDescription", keywords: ["permissions", "bypass", "plan", "quyền", "xác nhận"] },
    { id: "agents.codex.mode", titleKey: "settings.startMode.codex", descKey: "settings.a.codex.permissionDescription", keywords: ["permissions", "bypass", "quyền", "xác nhận"] },
    { id: "agents.claude.installed", titleKey: "settings.a.claude.installed", descKey: "settings.a.claude.installedDescription", keywords: ["installed", "version", "detect", "install", "cài đặt", "phiên bản", "dò lại"] },
    { id: "agents.codex.installed", titleKey: "settings.a.codex.installed", descKey: "settings.a.codex.installedDescription", keywords: ["installed", "version", "detect", "install", "cài đặt", "phiên bản", "dò lại"] },
    { id: "agents.claude", titleKey: "settings.claude", descKey: "settings.a.claude.pathDescription", keywords: ["executable path", "reset", "đường dẫn", "đặt lại"] },
    { id: "agents.codex", titleKey: "settings.codex", descKey: "settings.a.codex.pathDescription", keywords: ["executable path", "reset", "đường dẫn", "đặt lại"] },
    { id: "general.awake", titleKey: "settings.a.awake", descKey: "settings.a.awakeDescription", keywords: ["awake", "sleep", "power", "thức", "ngủ", "nguồn"] },
    ...namingEntries, ...launchEntries, ...sessionEntries,
  ],
  Component: AgentsSection,
} satisfies SettingsPane;
