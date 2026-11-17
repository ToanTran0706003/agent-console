import type { SettingsPane } from "../../registry";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { useEffect, useState } from "react";
import type { KeepAwake } from "../../../../bindings/KeepAwake";
import type { AgentKind } from "../../../../bindings/AgentKind";
import type { SessionMode } from "../../../../bindings/SessionMode";
import type { AppInfo } from "../../../../bindings/AppInfo";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { errorText } from "../../../../ipc/errorText";
import { Field } from "../../Field";
import { TextControl, type PreferenceProps } from "../../controls";
import { StartModeField } from "./StartModeField";

export function AgentsSection({ settings: s, save, errors, visible }: PreferenceProps) {
  const t = useT();
  const api = useApi();
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [detectErrors, setDetectErrors] = useState<Record<string, string>>({});
  useEffect(() => {
    let live = true;
    api.appInfo().then(i => { if (live) setInfo(i); }, e => { if (live) setDetectErrors({ claude: errorText(e), codex: errorText(e) }); });
    return () => { live = false; };
  }, [api]);
  return <>
    {visible("general.awake") && <Field id="general.awake" label={t("settings.awake")} error={errors["general.awake"]}>
      <select id="general.awake" value={s.keep_awake} onChange={e => void save("general.awake", { keep_awake: e.target.value as KeepAwake })}>{(["auto", "on", "off"] as const).map(v => <option key={v} value={v}>{t(`settings.awake.${v}`)}</option>)}</select>
    </Field>}

    {visible("agents.default") && <Field id="agents.default" label={t("settings.agent")} error={errors["agents.default"]}>
      <select id="agents.default" value={s.default_agent} onChange={e => void save("agents.default", { default_agent: e.target.value as AgentKind })}>{(["claude", "codex", "blank"] as const).map(v => <option key={v} value={v}>{t(`agent.${v}`)}</option>)}</select>
    </Field>}
    {visible("agents.mode") && <Field id="agents.mode" label={t("settings.mode")} error={errors["agents.mode"]}>
      <select id="agents.mode" value={s.default_mode} onChange={e => void save("agents.mode", { default_mode: e.target.value as SessionMode })}><option value="chat">{t("create.modeMessages")}</option><option value="terminal">{t("create.modeTerminal")}</option></select>
    </Field>}
    {(["claude", "codex"] as const).map(agent => visible(`agents.${agent}.mode`) && <StartModeField key={`${agent}-mode`} agent={agent} settings={s} save={save} errors={errors} />)}
    {(["claude", "codex"] as const).map(agent => visible(`agents.${agent}`) && <Field key={agent} id={`agents.${agent}`} label={t(`settings.${agent}`)} error={errors[`agents.${agent}`] || detectErrors[agent]} description={info?.[`${agent}_version`] ?? t("settings.notDetected")}>
      <TextControl id={`agents.${agent}`} value={s[`${agent}_path`] ?? ""} save={text => save(`agents.${agent}`, { [`${agent}_path`]: text.trim() || null })} />
      <button type="button" className="btn btn-outline" onClick={async () => {
        try { setInfo(await api.appInfo()); setDetectErrors(e => ({ ...e, [agent]: "" })); }
        catch (e) { setDetectErrors(old => ({ ...old, [agent]: errorText(e) })); }
      }}>{t("settings.detect")}</button>
    </Field>)}
  </>;
}

export const pane = {
  id: "agents", group: "capabilities", icon: "terminal", order: 0,
  titleKey: "settings.section.agents", descKey: "settings.pane.agents.description",
  entries: [
    { id: "agents.default", titleKey: "settings.agent" },
    { id: "agents.mode", titleKey: "settings.mode" },
    { id: "agents.claude", titleKey: "settings.claude", keywords: ["path", "version", "detect"] },
    { id: "agents.codex", titleKey: "settings.codex", keywords: ["path", "version", "detect"] },
    { id: "agents.claude.mode", titleKey: "settings.startMode.claude", keywords: ["permission", "bypass", "plan", "default"] },
    { id: "agents.codex.mode", titleKey: "settings.startMode.codex", keywords: ["permission", "bypass", "default"] },
    { id: "general.awake", titleKey: "settings.awake" },
  ],
  Component: props => <SettingsGroup><AgentsSection {...props} /></SettingsGroup>,
} satisfies SettingsPane;
