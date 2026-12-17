import { useEffect, useLayoutEffect, useMemo, useState } from "react";
import { applyTheme } from "../app/theme";
import { BackgroundLayer } from "../features/background/BackgroundLayer";
import useAppearanceEffects from "./settings/panes/appearance/effects";
import "../styles/tokens.css";
import { ErrorBoundary } from "../app/ErrorBoundary";
import { QuitConfirm } from "../app/QuitConfirm";
import { setLanguage, t as translate, useT } from "../i18n";
import { ApiProvider, useApi } from "../ipc/context";
import { describeError, isTerminalHostForeignLogon } from "../ipc/errorText";
import { useAccounts } from "../state/accounts";
import { useHosts } from "../state/hosts";
import { useProjects } from "../state/projects";
import { useSessions } from "../state/sessions";
import { useSettings, withSettingsLoadGate } from "../state/settings";
import { useTabs } from "../state/tabs";
import { applyLoadedSettings, useLoadBeforeSaveNotice, useUi } from "../state/ui";
import { hydrateDraft } from "../state/unsent";
import { wireStores } from "../state/wire";
import { flash, Flash } from "../ui/flash";
import { Modal } from "../ui/Modal";
import { Frame } from "./Frame";
import "./tokens.css";
import "./frame.css";

export default function App() {
  const api = useApi();
  const guarded = useMemo(() => withSettingsLoadGate(api), [api]);
  // Shared dialogs and flash notices portal to the body.
  useLayoutEffect(() => {
    document.body.dataset.ui = "next";
    return () => { delete document.body.dataset.ui; };
  }, []);
  return <ApiProvider api={guarded}><ErrorBoundary><Startup /></ErrorBoundary><QuitConfirm /><Flash /></ApiProvider>;
}

function Startup() {
  const api = useApi();
  const t = useT();
  const [phase, setPhase] = useState<"loading" | "ready" | "foreignLogon">("loading");
  useLoadBeforeSaveNotice(api);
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
    const settings = useSettings.getState().load(api);
    void settings.then(value => {
      if (!live) return;
      applyLoadedSettings(value);
      setPhase("ready");
    }, error => {
      if (!live) return;
      setLanguage("system");
      setPhase(isTerminalHostForeignLogon(error) ? "foreignLogon" : "ready");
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
      if (live && tab && useUi.getState().currentSessionId === null) useUi.getState().restoreTab(tab);
    });
    return () => { live = false; };
  }, [api]);

  useEffect(() => wireStores(api), [api]);
  useEffect(() => api.on("open-session", ({ id }) => useUi.getState().openSession(id)), [api]);
  useEffect(() => {
    if (session !== null) void hydrateDraft(api, session);
  }, [api, session]);
  useEffect(() => {
    if (phase === "ready") void api.uiSetOpenSession(session).catch(error => flash(describeError(error)));
  }, [api, session, phase]);

  if (phase === "loading") return <div className="startup" role="status" aria-busy="true">{t("next.frame.loading")}</div>;
  if (phase === "foreignLogon") {
    const quit = () => void api.appQuit(true).catch(error => flash(describeError(error)));
    return <Modal title={t("m34.foreignLogon")} role="alertdialog" size="confirm" onClose={quit}
      footer={<button className="btn btn-primary" type="button" onClick={quit}>{t("quit.quit")}</button>}>{null}</Modal>;
  }
  return <><BackgroundLayer /><Frame /></>;
}
