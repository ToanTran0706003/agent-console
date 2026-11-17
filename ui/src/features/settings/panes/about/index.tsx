import type { SettingsPane } from "../../registry";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { useEffect, useState } from "react";
import type { AppInfo } from "../../../../bindings/AppInfo";
import type { HealthReport } from "../../../../bindings/HealthReport";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { errorText } from "../../../../ipc/errorText";
import { Field } from "../../Field";
import type { SectionProps } from "../../controls";

export function AboutSection({ visible }: SectionProps) {
  const api = useApi();
  const t = useT();
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [error, setError] = useState("");
  const [health, setHealth] = useState<HealthReport | null>(null);
  const [logs, setLogs] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    api.appInfo().then(i => { if (live) setInfo(i); }, e => { if (live) setError(errorText(e)); });
    api.healthCheck().then(h => { if (live) setHealth(h); }, e => { if (live) setError(errorText(e)); });
    api.logsDir().then(path => { if (live) setLogs(path); }, e => { if (live) setError(errorText(e)); });
    return () => { live = false; };
  }, [api]);
  const openFolder = (path: string) => { void api.openFolder(path).catch(e => setError(errorText(e))); };
  return <>
    {error && <p role="alert">{error}</p>}
    {visible("about.version") && <Field id="about.version" label={t("settings.about.version")}><output id="about.version">{t("app.name")} {info?.version}</output></Field>}
    {visible("about.data") && <Field id="about.data" label={t("settings.about.data")}><input id="about.data" readOnly value={info?.data_dir ?? ""} /><button type="button" className="btn btn-outline" disabled={!info} onClick={() => info && openFolder(info.data_dir)}>{t("settings.openFolder")}</button></Field>}
    {(["git", "claude", "codex", "webview"] as const).map(tool => visible(`about.${tool}`) && <Field key={tool} id={`about.${tool}`} label={t(`settings.about.${tool}`)}>
      <output id={`about.${tool}`} className={health && !health[tool] ? "settings-error" : undefined}>{health ? health[tool] ?? t("settings.health.notFound") : ""}</output>
      {health && tool === "git" && !health.git && <p className="settings-error">{t("settings.health.gitMissing")}</p>}
      {health && tool === "claude" && !health.claude && !health.codex && <p className="settings-error">{t("settings.health.noAgent")}</p>}
    </Field>)}
    {visible("about.logs") && <Field id="about.logs" label={t("settings.about.logs")}><input id="about.logs" readOnly value={logs ?? ""} /><button type="button" className="btn btn-outline" disabled={!logs} onClick={() => logs && openFolder(logs)}>{t("settings.about.openLogs")}</button></Field>}
  </>;
}

export const pane = {
  id: "about", group: "advanced", icon: "info", order: 1,
  titleKey: "settings.section.about", descKey: "settings.pane.about.description",
  entries: [
    { id: "about.version", titleKey: "settings.about.version" },
    { id: "about.data", titleKey: "settings.about.data", keywords: ["folder", "path"] },
    { id: "about.git", titleKey: "settings.about.git", keywords: ["health", "version"] },
    { id: "about.claude", titleKey: "settings.about.claude", keywords: ["health", "version"] },
    { id: "about.codex", titleKey: "settings.about.codex", keywords: ["health", "version"] },
    { id: "about.webview", titleKey: "settings.about.webview", keywords: ["health", "version"] },
    { id: "about.logs", titleKey: "settings.about.logs", keywords: ["logs", "folder", "path"] },
  ],
  Component: props => <SettingsGroup><AboutSection {...props} /></SettingsGroup>,
} satisfies SettingsPane;
