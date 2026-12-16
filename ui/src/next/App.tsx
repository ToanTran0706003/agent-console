import { useEffect, useLayoutEffect, useState } from "react";
import { applyTheme } from "../app/theme";
import { BackgroundLayer } from "../features/background/BackgroundLayer";
import useAppearanceEffects from "./settings/panes/appearance/effects";
import "../styles/tokens.css";
import { ErrorBoundary } from "../app/ErrorBoundary";
import { QuitConfirm } from "../app/QuitConfirm";
import { setLanguage, t as translate, useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { useAccounts } from "../state/accounts";
import { useHosts } from "../state/hosts";
import { useProjects } from "../state/projects";
import { useSessions } from "../state/sessions";
import { useSettings } from "../state/settings";
import { useTabs } from "../state/tabs";
import { useUi } from "../state/ui";
import { wireStores } from "../state/wire";
import { ErrorMessage } from "../ui/ErrorState";
import { flash, Flash } from "../ui/flash";
import { Frame } from "./Frame";
import "./tokens.css";
import "./frame.css";

export default function App() {
  // Shared dialogs and flash notices portal to the body.
  useLayoutEffect(() => {
    document.body.dataset.ui = "next";
    return () => { delete document.body.dataset.ui; };
  }, []);
  return <><ErrorBoundary><Startup /></ErrorBoundary><QuitConfirm /><Flash /></>;
}

function Startup() {
  const api = useApi();
  const t = useT();
  const [attempt, retry] = useState(0);
  const [phase, setPhase] = useState<"loading" | "ready" | { error: unknown }>("loading");
  const [pending, setPending] = useState<"appRestart" | "windowClose">();
  async function recover(action: "appRestart" | "windowClose") {
    if (pending) return;
    setPending(action);
    try { await api[action](); }
    catch (error) { flash(describeError(error)); }
    finally { setPending(undefined); }
  }
  const language = useUi(s => s.language);
  const session = useUi(s => s.currentSessionId);
  const theme = useSettings(s => s.settings?.theme);
  const languageSetting = useSettings(s => s.settings?.language);
  useAppearanceEffects();
  useEffect(() => { if (theme) return applyTheme(theme); }, [theme]);
  useEffect(() => { if (languageSetting) setLanguage(languageSetting); }, [languageSetting]);
  const scale = useSettings(s => s.settings?.ui_scale);

  useEffect(() => { document.documentElement.lang = language; }, [language]);
  useEffect(() => {
    const changed = () => { if (useUi.getState().languageSetting === "system") setLanguage("system"); };
    window.addEventListener("languagechange", changed);
    return () => window.removeEventListener("languagechange", changed);
  }, []);
  useEffect(() => {
    if (scale !== undefined) void api.setZoom(scale / 100).catch(error => flash(describeError(error)));
  }, [api, scale]);
  useEffect(() => {
    let live = true;
    const settings = api.settingsGet();
    void settings.then(value => {
      if (!live) return;
      useSettings.getState().set(value);
      setLanguage(value.language);
      useUi.setState({ theme: value.theme, sidebarCollapsed: value.sidebar.collapsed });
      setPhase("ready");
    }, error => {
      if (!live) return;
      setLanguage("system");
      setPhase({ error });
    });
    const info = api.appInfo();
    void info.then(appInfo => { if (live) useAccounts.setState({ appInfo }); }, () => undefined);
    void Promise.all([info, settings]).then(([appInfo]) => {
      if (live && appInfo.unclean_exit) flash(translate("m31t12.unclean"), { kind: "warning" });
    }, () => undefined);
    // Each list retains its own error for retry.
    for (const store of [useProjects, useHosts, useSessions])
      void store.getState().load(api).catch(() => undefined);
    void useTabs.getState().load(api).then(tab => {
      if (live && tab && useUi.getState().currentSessionId === null) useUi.getState().openTab(tab);
    });
    return () => { live = false; };
  }, [api, attempt]);

  useEffect(() => wireStores(api), [api]);
  useEffect(() => api.on("open-session", ({ id }) => useUi.getState().openSession(id)), [api]);
  useEffect(() => {
    if (phase === "ready") void api.uiSetOpenSession(session).catch(error => flash(describeError(error)));
  }, [api, session, phase]);

  if (phase === "loading") return <div className="startup" role="status" aria-busy="true">{t("next.frame.loading")}</div>;
  if (phase !== "ready") return <div className="startup" role="alert" data-tauri-drag-region>
    <section className="startup-error">
      <h1>{t("next.frame.failed")}</h1>
      <ErrorMessage error={describeError(phase.error)} />
      <div className="modal-footer">
        <button disabled={!!pending} aria-busy={pending === "appRestart"} onClick={() => void recover("appRestart")}>{t("app.restart")}</button>
        <button disabled={!!pending} aria-busy={pending === "windowClose"} onClick={() => void recover("windowClose")}>{t("common.close")}</button>
        <button className="btn-default" disabled={!!pending} onClick={() => { setPhase("loading"); retry(attempt + 1); }}>{t("next.frame.retry")}</button>
      </div>
    </section>
  </div>;
  return <><BackgroundLayer /><Frame /></>;
}
