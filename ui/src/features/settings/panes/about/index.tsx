import type { SettingsPane } from "../../registry";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { useEffect, useState } from "react";
import type { AppInfo } from "../../../../bindings/AppInfo";
import type { HealthReport } from "../../../../bindings/HealthReport";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { errorText } from "../../../../ipc/errorText";
import { useUi } from "../../../../state/ui";
import { ChipLabel } from "../../../../ui/ChipLabel";
import { Icon } from "../../../../ui/Icon";
import { formatSize } from "../../../files/tree";
import { Field } from "../../Field";
import type { SectionProps } from "../../controls";

const pad = (n: number) => String(n).padStart(2, "0");

/** `agent-console-diagnostics-20260105-0703.zip`: local date and time, so a second export does not suggest the first one's name. */
function diagnosticsName(): string {
  const at = new Date();
  return `agent-console-diagnostics-${at.getFullYear()}${pad(at.getMonth() + 1)}${pad(at.getDate())}-${pad(at.getHours())}${pad(at.getMinutes())}.zip`;
}

/** The folder and the file name of a path, cut at the last `\` or `/`. A drive root keeps its separator: `D:` alone is the current folder of drive D. */
function splitPath(path: string): { dir: string; name: string } {
  const cut = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  const dir = path.slice(0, cut + 1).replace(/[\\/]+$/, "");
  return { dir: dir === "" || dir.endsWith(":") ? path.slice(0, cut + 1) : dir, name: path.slice(cut + 1) };
}

export function AboutSection({ visible }: SectionProps) {
  const api = useApi();
  const t = useT();
  const language = useUi(s => s.language);
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [error, setError] = useState("");
  const [health, setHealth] = useState<HealthReport | null>(null);
  const [logs, setLogs] = useState<string | null>(null);
  // S-SE-15: `busy` covers the save dialog and the export; `saved` and `exportError` are what the last export came to.
  const [busy, setBusy] = useState(false);
  const [saved, setSaved] = useState<{ path: string; size: number } | null>(null);
  const [exportError, setExportError] = useState("");
  useEffect(() => {
    let live = true;
    api.appInfo().then(i => { if (live) setInfo(i); }, e => { if (live) setError(errorText(e)); });
    api.healthCheck().then(h => { if (live) setHealth(h); }, e => { if (live) setError(errorText(e)); });
    api.logsDir().then(path => { if (live) setLogs(path); }, e => { if (live) setError(errorText(e)); });
    return () => { live = false; };
  }, [api]);
  const openFolder = (path: string) => { void api.openFolder(path).catch(e => setError(errorText(e))); };
  // The saved folder's failure is said in the diagnostics row, next to its button, not at the top of the pane.
  const openSavedFolder = (path: string) => {
    setExportError("");
    void api.openFolder(path).catch(e => setExportError(errorText(e)));
  };
  const runExport = async () => {
    setBusy(true);
    try {
      const picked = await api.pickSavePath(diagnosticsName(), [{ name: "Zip", extensions: ["zip"] }]);
      if (picked === null) return; // cancelled: nothing changes and nothing is said
      const path = /\.zip$/i.test(picked) ? picked : `${picked}.zip`;
      setSaved(null);
      setExportError("");
      setSaved({ path, size: await api.exportDiagnostics(path) });
    } catch (e) {
      setSaved(null); // the save dialog can fail too: the earlier result must not stand beside this failure
      setExportError(errorText(e));
    } finally {
      setBusy(false);
    }
  };
  return <>
    {error && <p role="alert">{error}</p>}
    {visible("about.version") && <Field id="about.version" label={t("settings.about.version")} description={t("settings.about.versionDescription")}><output id="about.version">{t("app.name")} {info?.version}</output></Field>}
    {visible("about.data") && <Field id="about.data" label={t("settings.about.data")} description={t("settings.about.dataDescription")}><input id="about.data" readOnly value={info?.data_dir ?? ""} /><button type="button" className="btn btn-outline btn-sm" aria-label={t("settings.about.openData")} disabled={!info} onClick={() => info && openFolder(info.data_dir)}>{t("settings.about.open")}</button></Field>}
    {(["git", "claude", "codex", "webview"] as const).map(tool => visible(`about.${tool}`) && <Field key={tool} id={`about.${tool}`} label={t(`settings.about.${tool}`)} description={t(tool === "claude" || tool === "codex" ? `settings.a.${tool}.installedDescription` : `settings.about.${tool}Description`)}>
      <output id={`about.${tool}`} className={health && !health[tool] ? "settings-error" : undefined}>{health ? health[tool] ?? t("settings.health.notFound") : ""}</output>
      {health && tool === "git" && !health.git && <p className="settings-error">{t("settings.health.gitMissing")}</p>}
      {health && tool === "claude" && !health.claude && !health.codex && <p className="settings-error">{t("settings.health.noAgent")}</p>}
    </Field>)}
    {visible("about.logs") && <Field id="about.logs" label={t("settings.about.logs")} description={t("settings.about.logsDescription")}><input id="about.logs" readOnly value={logs ?? ""} /><button type="button" className="btn btn-outline btn-sm" aria-label={t("settings.about.openLogs")} disabled={!logs} onClick={() => logs && openFolder(logs)}>{t("settings.about.open")}</button></Field>}
    {visible("about.diagnostics") && <Field id="about.diagnostics" label={t("settings.about.diagnostics")} description={t("settings.about.diagnosticsDescription")} error={exportError}>
      <button id="about.diagnostics" type="button" className="btn btn-outline btn-sm" disabled={busy} aria-busy={busy} onClick={() => void runExport()}>
        <Icon name="download" /><ChipLabel value={t(busy ? "settings.about.diagnosticsExporting" : "settings.about.diagnosticsExport")} options={[t("settings.about.diagnosticsExport"), t("settings.about.diagnosticsExporting")]} />
      </button>
      {/* Always on the page, as a live region has to be there before its text changes; empty it is for screen readers only and takes no room. */}
      <p role="status" className={saved ? "settings-description" : "sr-only"}>{saved && t("settings.about.diagnosticsSaved", { size: formatSize(saved.size, language), name: splitPath(saved.path).name })}</p>
      {saved && <button type="button" className="btn btn-outline btn-sm" onClick={() => openSavedFolder(splitPath(saved.path).dir)}><Icon name="folder" />{t("details.openFolder")}</button>}
    </Field>}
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
    { id: "about.logs", titleKey: "settings.about.logs", descKey: "settings.about.logsDescription", keywords: ["logs", "folder", "path"] },
    { id: "about.diagnostics", titleKey: "settings.about.diagnostics", descKey: "settings.about.diagnosticsDescription", keywords: ["diagnostics", "logs", "support", "zip", "export"] },
  ],
  Component: props => <SettingsGroup><AboutSection {...props} /></SettingsGroup>,
} satisfies SettingsPane;
