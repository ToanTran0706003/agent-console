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
import { TextControl, type PreferenceProps } from "../../controls";
import { Segmented } from "../../primitives/Segmented";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { SettingsRow } from "../../primitives/SettingsRow";
import type { SettingsPane } from "../../registry";
import { StartModeField } from "./StartModeField";
import "./agents.css";

const AGENTS = ["claude", "codex"] as const;
export const INSTALL_DOCS = {
  claude: "https://docs.anthropic.com/en/docs/claude-code/setup",
  codex: "https://github.com/openai/codex",
};

function ExecutablePath({ agent, settings, save, errors }: PreferenceProps & { agent: typeof AGENTS[number] }) {
  const t = useT();
  const id = `agents.${agent}`;
  // Blur can save a draft just before Reset is clicked. Keep Reset last even over slow IPC.
  const pending = useRef(Promise.resolve(true));
  const savePath = (value: string | null) => {
    const next = pending.current.then(() => save(id, { [`${agent}_path`]: value }));
    pending.current = next;
    return next;
  };
  return <SettingsRow id={id} label={t(`settings.${agent}`)} description={t(`settings.a.${agent}.pathDescription`)} error={errors[id]}>
    <TextControl id={id} value={settings[`${agent}_path`] ?? ""} save={text => savePath(text.trim() || null)} />
    <button type="button" className="btn btn-outline btn-sm" onClick={() => void savePath(null)}>{t("settings.a.reset")}</button>
  </SettingsRow>;
}

export function AgentsSection(props: PreferenceProps) {
  const { settings: s, save, errors, visible } = props;
  const t = useT();
  const api = useApi();
  const [health, setHealth] = useState<HealthReport | null>(null);
  const [busy, setBusy] = useState(true);
  const [detectError, setDetectError] = useState<string | DescribedError>("");
  const mounted = useRef(false);
  const detecting = useRef(false);
  const detect = async () => {
    if (detecting.current) return;
    detecting.current = true;
    setBusy(true);
    try {
      const report = await api.healthCheck();
      if (mounted.current) { setHealth(report); setDetectError(""); }
    } catch (error) {
      if (mounted.current) setDetectError(describeError(error));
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

  return <>
    {/* single-row settings share one untitled group: a title would only repeat the row label */}
    <SettingsGroup>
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
    </SettingsGroup>
    <SettingsGroup title={t("settings.a.permissions")}>
      {AGENTS.map(agent => visible(`agents.${agent}.mode`) && <StartModeField key={agent} agent={agent} settings={s} save={save} errors={errors} />)}
    </SettingsGroup>
    <SettingsGroup title={t("settings.a.installed")} action={<button type="button" className="btn btn-outline btn-sm agents-detect" disabled={busy} aria-busy={busy} onClick={() => void detect()}><Icon name="refresh" />{t("settings.a.detect")}</button>}>
      {AGENTS.map(agent => {
        const version = health?.[agent] ?? t(health ? "settings.a.notFound" : busy ? "settings.a.detecting" : "settings.a.installed");
        return visible(`agents.${agent}.installed`) && <SettingsRow key={agent} id={`agents.${agent}.installed`} label={t(`agent.${agent}`)} description={t(`settings.a.${agent}.installedDescription`)}>
        <div className="agents-installation">
          <Tooltip content={version}>
            <span className="agents-version" aria-label={version}>{version}</span>
          </Tooltip>
          {health && health[agent] === null && <button type="button" className="btn btn-link btn-sm" onClick={() => void api.openDocsUrl(INSTALL_DOCS[agent]).catch(e => setDetectError(describeError(e)))}><Icon name="external-link" />{t("settings.a.install", { agent: t(`agent.${agent}`) })}</button>}
        </div>
      </SettingsRow>;
      })}
      {detectError && <div className="settings-error" role="alert"><Icon name="alert" size={12} /><ErrorMessage error={detectError} /></div>}
    </SettingsGroup>
    <SettingsGroup title={t("settings.a.paths")}>
      {AGENTS.map(agent => visible(`agents.${agent}`) && <ExecutablePath key={agent} agent={agent} {...props} />)}
    </SettingsGroup>
    <SettingsGroup title={t("settings.a.awake")}>
      {visible("general.awake") && <SettingsRow id="general.awake" label={t("settings.a.awake")} description={t("settings.a.awakeDescription")} error={errors["general.awake"]}>
        <select id="general.awake" className="select" value={s.keep_awake} onChange={e => void save("general.awake", { keep_awake: e.target.value as KeepAwake })}>
          {(["auto", "on", "off"] as const).map(value => <option key={value} value={value}>{t(value === "auto" ? "settings.a.awakeAuto" : `settings.awake.${value}`)}</option>)}
        </select>
      </SettingsRow>}
    </SettingsGroup>
  </>;
}

export const pane = {
  id: "agents", group: "capabilities", icon: "bot", order: 0,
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
  ],
  Component: AgentsSection,
} satisfies SettingsPane;
