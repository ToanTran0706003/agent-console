import { APP_NAME } from "../../../../app/constants";
import { ErrorMessage } from "../../../../ui/ErrorState";
import type { SettingsPane } from "../../registry";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { useEffect, useState } from "react";
import type { HealthReport } from "../../../../bindings/HealthReport";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { describeError, type DescribedError } from "../../../../ipc/errorText";
import { useAccounts } from "../../../../state/accounts";
import { Field } from "../../Field";
import type { SectionProps } from "../../controls";

export function AboutSection({ visible }: SectionProps) {
  const api = useApi();
  const t = useT();
  const info = useAccounts(s => s.appInfo);
  const [error, setError] = useState<string | DescribedError>("");
  const [health, setHealth] = useState<HealthReport | null>(null);
  const [logs, setLogs] = useState<string | null>(null);
  useEffect(() => {
    if (info) return;
    let live = true;
    void api.appInfo().then(appInfo => {
      if (live && !useAccounts.getState().appInfo) useAccounts.setState({ appInfo });
    }, () => undefined);
    return () => { live = false; };
  }, [api, info]);
  useEffect(() => {
    let live = true;
    api.healthCheck().then(h => { if (live) setHealth(h); }, e => { if (live) setError(describeError(e)); });
    api.logsDir().then(path => { if (live) setLogs(path); }, e => { if (live) setError(describeError(e)); });
    return () => { live = false; };
  }, [api]);
  const openFolder = (path: string) => { void api.openFolder(path).catch(e => setError(describeError(e))); };
  return <>
    {error && <div role="alert"><ErrorMessage error={error} /></div>}
    {info?.version && visible("about.version") && <Field id="about.version" label={t("settings.about.version")} description={t("settings.about.versionDescription")}><output id="about.version">{t("app.name")} {info.version}</output></Field>}
    {visible("about.data") && <Field id="about.data" label={t("settings.about.data")} description={t("settings.about.dataDescription")}><input id="about.data" readOnly value={info?.data_dir ?? ""} /><button type="button" className="btn btn-outline btn-sm" aria-label={t("settings.about.openData")} aria-describedby={info ? undefined : "about.dataUnavailable"} title={info ? undefined : t("settings.about.dataUnavailable")} disabled={!info} onClick={() => info && openFolder(info.data_dir)}>{t("settings.about.open")}</button>
      {/* ponytail: the core returns data_dir only after its health check; a data_dir without health is a follow-up (plan NOTE under M16-T10). */}
      {!info && <p id="about.dataUnavailable" className="settings-description">{t("settings.about.dataUnavailable")}</p>}</Field>}
    {(["git", "claude", "codex", "webview"] as const).map(tool => visible(`about.${tool}`) && <Field key={tool} id={`about.${tool}`} label={t(`settings.about.${tool}`)} description={t(tool === "claude" || tool === "codex" ? `settings.a.${tool}.installedDescription` : `settings.about.${tool}Description`)}>
      <output id={`about.${tool}`} className={health && !health[tool] ? "settings-error" : undefined}>{health ? health[tool] ?? t("settings.health.notFound") : ""}</output>
      {health && tool === "git" && !health.git && <p className="settings-error">{t("settings.health.gitMissing")}</p>}
      {health && tool === "claude" && !health.claude && !health.codex && <p className="settings-error">{t("settings.health.noAgent")}</p>}
    </Field>)}
    {visible("about.privacy") && <Field id="about.privacy" label={t("settings.about.privacy")} description={t("settings.about.privacyDescription")}><output id="about.privacy">{t("settings.about.privacyText", { app: APP_NAME })}</output></Field>}
    {visible("about.logs") && <Field id="about.logs" label={t("settings.about.logs")} description={t("settings.about.logsDescription")}><input id="about.logs" readOnly value={logs ?? ""} /><button type="button" className="btn btn-outline btn-sm" aria-label={t("settings.about.openLogs")} disabled={!logs} onClick={() => logs && openFolder(logs)}>{t("settings.about.open")}</button></Field>}
  </>;
}

export const pane = {
  id: "about", group: "advanced", icon: "info", order: 1,
  titleKey: "settings.section.about", descKey: "settings.pane.about.description",
  entries: [
    { id: "about.version", titleKey: "settings.about.version", descKey: "settings.about.versionDescription" },
    { id: "about.data", titleKey: "settings.about.data", descKey: "settings.about.dataDescription", keywords: ["folder", "path"] },
    { id: "about.git", titleKey: "settings.about.git", descKey: "settings.about.gitDescription", keywords: ["health", "version"] },
    { id: "about.claude", titleKey: "settings.about.claude", descKey: "settings.a.claude.installedDescription", keywords: ["health", "version"] },
    { id: "about.codex", titleKey: "settings.about.codex", descKey: "settings.a.codex.installedDescription", keywords: ["health", "version"] },
    { id: "about.webview", titleKey: "settings.about.webview", descKey: "settings.about.webviewDescription", keywords: ["health", "version"] },
    { id: "about.privacy", titleKey: "settings.about.privacy", descKey: "settings.about.privacyDescription", keywords: ["privacy", "telemetry", "tracking", "data"] },
    { id: "about.logs", titleKey: "settings.about.logs", descKey: "settings.about.logsDescription", keywords: ["logs", "folder", "path"] },
  ],
  Component: props => <SettingsGroup><AboutSection {...props} /></SettingsGroup>,
} satisfies SettingsPane;
