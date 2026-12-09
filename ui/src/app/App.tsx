import { CopyErrorDetails, ErrorDetails } from "../ui/ErrorState";
import { lazy, Suspense, useEffect, useRef, useState } from "react";
import type { Project } from "../bindings/Project";
import { AccountDialogs } from "../features/accounts/AccountDialogs";
import { BackgroundLayer } from "../features/background/BackgroundLayer";
import { toggleSidebar } from "../features/bar/SidebarToggle";
import { ChatView } from "../features/chat/ChatView";
import { TerminalStackScope } from "../features/terminal/TerminalStack";
import { MeetingView } from "../features/team/MeetingView";
import { CreateWorktreeDialog } from "../features/create/CreateWorktreeDialog";
import { DbSkeleton } from "../features/db/DbSkeleton";
import { DetailsPane } from "../features/details/DetailsPane";
import { detailsOverlays } from "../features/details/overlay";
import { LedgerReviewDialog } from "../features/ledger/LedgerReviewDialog";
import { useLedger } from "../state/ledger";
import { SplitView } from "../features/grid/SplitView";
import { AddProjectDialog } from "../features/projects/AddProjectDialog";
import { Palette } from "../features/palette/Palette";
import { Sidebar } from "../features/sidebar/Sidebar";
import { SidebarResizeHandle } from "../features/sidebar/SidebarResizeHandle";
import { StatusBar } from "../features/statusbar/StatusBar";
import { setLanguage, useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { useHosts } from "../state/hosts";
import { useAccounts } from "../state/accounts";
import { useProjects } from "../state/projects";
import { sessionsListReady, useSessions } from "../state/sessions";
import { useTabs } from "../state/tabs";
import { UI_SCALES, useSettings } from "../state/settings";
import { sidebarIsCollapsed, useUi } from "../state/ui";
import { wireStores } from "../state/wire";
import { Announcer } from "../ui/announce";
import { flash, Flash } from "../ui/flash";
import { useHotkey } from "../ui/hotkeys";
import { Icon } from "../ui/Icon";
import { useTabKeys } from "../features/tabs/tabKeys";
import { useNavKeys } from "../features/bar/NavButtons";
import { TitleBar } from "./TitleBar";
import { openCreateForOpenSession } from "./newSession";
import { useSessionKeys } from "./sessionKeys";
import { applyTheme } from "./theme";
import { useWheelZoom } from "./wheelZoom";
import "./layout.css";
import { SettingsPage } from "../features/settings/SettingsPage";
import { SettingsEffects } from "../features/settings/SettingsEffects";
import { ErrorBoundary } from "./ErrorBoundary";
import { QuitConfirm } from "./QuitConfirm";

const DbView = lazy(() => import("../features/db/DbView"));

type Phase = { name: "loading" } | { name: "ready" } | { name: "failed"; error: unknown };

export default function App() {
  return <><ErrorBoundary><AppBody /><QuitConfirm /></ErrorBoundary><Flash /></>;
}

function AppBody() {
  useNavKeys();
  const api = useApi();
  const theme = useUi(s => s.theme);
  const language = useUi(s => s.language);
  const t = useT();
  const collapsed = useUi(sidebarIsCollapsed);
  const sidebarWidth = useUi(s => s.sidebarWidth);
  const [windowWidth, setWindowWidth] = useState(window.innerWidth);
  useEffect(() => {
    const resize = () => setWindowWidth(window.innerWidth);
    window.addEventListener("resize", resize);
    return () => window.removeEventListener("resize", resize);
  }, []);
  const detailsOpen = useUi(s => s.detailsOpen);
  const view = useUi(s => s.view);
  const [dbOpened, setDbOpened] = useState(view === "db");
  if (view === "db" && !dbOpened) setDbOpened(true);
  const dialog = useUi(s => s.dialog);
  const currentSessionId = useUi(s => s.currentSessionId);
  const openSession = useSessions(s => (currentSessionId ? s.byId[currentSessionId] : undefined));
  const leadId = openSession?.team?.role === "lead" ? openSession.id
    : openSession?.team?.role === "worker" ? openSession.team.lead_id : null;
  const teamLead = useSessions(s => leadId ? s.byId[leadId] : undefined);
  const reviewSessionId = useLedger(s => s.reviewSessionId);
  const [phase, setPhase] = useState<Phase>({ name: "loading" });
  const [settingsFailed, setSettingsFailed] = useState(false);
  useEffect(() => { if (view !== "settings") setSettingsFailed(false); }, [view]);
  const scale = useSettings(s => s.settings?.ui_scale);
  const scaleSaves = useRef(Promise.resolve());

  useEffect(() => {
    const media = window.matchMedia("(max-width: 999px)");
    const update = () => useUi.setState({ sidebarNarrow: media.matches });
    update();
    media.addEventListener("change", update);
    return () => media.removeEventListener("change", update);
  }, []);

  useEffect(() => {
    if (scale !== undefined) void api.setZoom(scale / 100).catch(e => flash(describeError(e)));
  }, [api, scale]);

  const changeScale = (direction: -1 | 0 | 1) => {
    // Serialize held/repeated keys so each step starts from the last saved value.
    scaleSaves.current = scaleSaves.current.then(async () => {
      const settings = useSettings.getState().settings;
      if (!settings) return;
      const index = UI_SCALES.indexOf(settings.ui_scale);
      const next = direction === 0 ? 100 : UI_SCALES[Math.max(0, Math.min(UI_SCALES.length - 1, index + direction))]!;
      if (next !== settings.ui_scale) useSettings.getState().set(await api.settingsSet({ ui_scale: next }));
      // M20-T26: keys, wheel and Reset show the level in one toast and the next step replaces it. Only after a save that worked;
      // at an end nothing is saved and the level still shows.
      flash(t("zoom.level", { n: next }), { key: "ui-scale", action: next === 100 ? undefined : { label: t("settings.uiScaleReset"), onClick: () => changeScale(0) } });
    }).catch(e => flash(describeError(e)));
  };
  useHotkey("mod+=", () => changeScale(1), { enabled: phase.name === "ready", allowInInput: true });
  useHotkey("mod+-", () => changeScale(-1), { enabled: phase.name === "ready", allowInInput: true });
  useHotkey("mod+0", () => changeScale(0), { enabled: phase.name === "ready", allowInInput: true });
  useWheelZoom(phase.name === "ready", changeScale);
  useSessionKeys(phase.name === "ready", view === "settings");
  useTabKeys(phase.name === "ready", view === "settings");

  useEffect(() => applyTheme(theme), [theme]);
  useEffect(() => {
    const update = () => {
      if (useUi.getState().languageSetting === "system") setLanguage("system");
    };
    window.addEventListener("languagechange", update);
    return () => window.removeEventListener("languagechange", update);
  }, []);
  // a screen reader speaks the text in the language the page says it is in (index.html starts as `vi`)
  useEffect(() => {
    document.documentElement.lang = language;
  }, [language]);
  useHotkey("mod+k", () => useUi.getState().setPaletteOpen(true), { enabled: phase.name === "ready", allowInInput: true });
  useHotkey("mod+shift+d", () => useUi.getState().setView("db"), {
    actionId: "open-database", enabled: phase.name === "ready", allowInInput: true,
  });

  // Ctrl N: Create worktree for the project of the open session (the title bar's "+" does the same). A chord, so it works while typing too.
  useHotkey("mod+n", openCreateForOpenSession, { enabled: phase.name === "ready", allowInInput: true });

  // Ctrl Shift G (the reference app's Source Control key): the Details pane on its Changes tab, for the open session. A chord, so it works while typing too.
  useHotkey("mod+shift+g", () => useUi.getState().openDetails("changes"), {
    enabled: phase.name === "ready" && view === "chat" && openSession !== undefined,
    allowInInput: true,
  });

  // Ctrl B, same as the Collapse button
  useHotkey("mod+b", toggleSidebar, { enabled: phase.name === "ready" });

  useEffect(() => {
    let live = true;
    const settings = api.settingsGet();
    settings.then(s => {
      if (!live) return;
      useSettings.getState().set(s);
      setLanguage(s.language);
      useUi.setState({ theme: s.theme, sidebarCollapsed: s.sidebar.collapsed });
      setPhase({ name: "ready" });
    }, error => {
      if (!live) return;
      setLanguage("system");
      setPhase({ name: "failed", error });
    });
    // The shell does not wait for this: `app_info` starts three version probes (git, claude, codex).
    const appInfo = api.appInfo();
    void appInfo.then(appInfo => { if (live) useAccounts.setState({ appInfo }); }, () => undefined);
    // S-RS-27: the last run did not close normally. Said once per start, here, in the saved language (after the
    // settings); a later read of appInfo says nothing.
    void Promise.all([appInfo, settings]).then(([appInfo]) => {
      if (live && appInfo.unclean_exit) flash(t("m31t12.unclean"), { kind: "warning" });
    }, () => undefined);
    // Each store keeps its own error for the section that can retry it.
    void useProjects.getState().load(api).catch(() => undefined);
    void useHosts.getState().load(api).catch(() => undefined);
    void useSessions.getState().load(api).catch(() => undefined);
    // S-SH-4 (M28-T07): the workspaces of the last run; the one that was open opens at its active tab (a file or diff tab too,
    // M28-T08), unless the user already opened a session. Nothing is woken: a sleeping session's tab shows it asleep.
    void useTabs.getState().load(api).then(focused => {
      if (live && focused !== null && useUi.getState().currentSessionId === null) useUi.getState().openTab(focused);
    });
    return () => {
      live = false;
    };
  }, [api]);

  // every store's core events, in one place (state/wire.ts)
  useEffect(() => wireStores(api), [api]);

  // The window got the focus soon after a toast: show the session it was about.
  useEffect(() => api.on("open-session", ({ id }) => useUi.getState().openSession(id)), [api]);

  // The core does not toast for the session whose chat is open in the focused window: tell it which that is.
  const shown = view === "chat" ? currentSessionId : null;
  useEffect(() => {
    if (phase.name !== "ready") return;
    api.uiSetOpenSession(shown).catch(e => console.error("could not tell the core which chat is open", e));
  }, [api, phase.name, shown]);

  if (phase.name === "failed") return <StartupFailure error={phase.error} />;
  if (phase.name === "loading") return null;

  // the Details column only exists beside an open chat (S-SH-2); elsewhere there is nothing to describe
  const showDetails = detailsOpen && view === "chat" && openSession !== undefined;
  return (
    <div className={`app${collapsed ? " sidebar-collapsed" : ""}${showDetails ? " details-open" : ""}${showDetails && detailsOverlays(windowWidth, collapsed ? 60 : sidebarWidth) ? " details-overlay" : ""}`}>
      <BackgroundLayer />
      <SettingsEffects />
      {(view !== "settings" || settingsFailed) && <TitleBar />}
      {(view !== "settings" || settingsFailed) && <ErrorBoundary fallback="inline" fallbackClassName="sidebar"><Sidebar /></ErrorBoundary>}
      {(view !== "settings" || settingsFailed) && !collapsed && <SidebarResizeHandle />}
      <main className={view === "settings" && !settingsFailed ? "settings-window" : "main"}>
        <TerminalStackScope>
          <ErrorBoundary key="chat" resetKey={currentSessionId} showFallback={view === "chat"}>
            {view === "chat" && (openSession ? teamLead ? <MeetingView key={teamLead.id} leadId={teamLead.id} /> : <ChatView /> : <ShellEmpty />)}
          </ErrorBoundary>
        </TerminalStackScope>
        {view === "grid" && <ErrorBoundary key="grid"><SplitView /></ErrorBoundary>}
        {dbOpened && <div hidden={view !== "db"} inert={view !== "db"} style={view === "db" ? { display: "contents" } : undefined}>
          <ErrorBoundary key="db" showFallback={view === "db"}><Suspense fallback={<DbSkeleton />}><DbView visible={view === "db"} /></Suspense></ErrorBoundary>
        </div>}
        {view === "settings" && <ErrorBoundary key="settings" onError={() => setSettingsFailed(true)}><SettingsPage /></ErrorBoundary>}
      </main>
      {showDetails && <ErrorBoundary fallback="inline" fallbackClassName="details" resetKey={openSession.id}><DetailsPane sessionId={openSession.id} /></ErrorBoundary>}
      {(view !== "settings" || settingsFailed) && <ErrorBoundary fallback="inline" fallbackClassName="statusbar"><StatusBar /></ErrorBoundary>}
      <Announcer />
      <Palette />
      <CreateWorktreeDialog />
      <AccountDialogs />
      {reviewSessionId ? <LedgerReviewDialog sessionId={reviewSessionId} onClose={() => useLedger.getState().closeReview()} /> : null}
      {dialog?.kind === "addProject" ? (
        <AddProjectDialog onDone={projects => projectsAdded(projects, dialog.returnTo)} onClose={() => useUi.getState().closeDialog()} />
      ) : null}
    </div>
  );
}

/** "Add a project" finished: close it, expand the first new project, and go back to Create worktree if that is where it came from. */
function projectsAdded(projects: Project[], returnTo?: "createWorktree") {
  const ui = useUi.getState();
  ui.closeDialog();
  const first = projects[0];
  if (!first) return;
  const store = useProjects.getState();
  const missing = projects.filter(p => !store.projects.some(current => current.id === p.id));
  if (missing.length > 0) store.setAll([...store.projects, ...missing]);
  useUi.setState(s => ({ openProjects: new Set(s.openProjects).add(first.id) }));
  // Resume the suspended draft with the new project, keeping its agent shortcut prefill.
  if (returnTo === "createWorktree") ui.openCreate({ projectId: first.id, agent: ui.createDialog.agent });
}

/** The core could not open (corrupt or locked database, unwritable data folder): say why, nothing else. */
function StartupFailure({ error: cause }: { error: unknown }) {
  const api = useApi();
  const t = useT();
  const error = describeError(cause);
  return (
    <section className="error-state error-state-page startup-failure" role="alert" data-tauri-drag-region>
      <h1 className="error-state-title"><Icon name="alert" /><span>{t("app.startupError")}</span></h1>
      <p className="startup-failure-description">{error.title}</p>
      {error.explanation && <p className="startup-failure-description">{error.explanation}</p>}
      <ErrorDetails detail={error.detail} />
      <div className="error-state-actions">
        <button type="button" className="btn btn-default btn-sm" onClick={() => void api.appRestart().catch(e => flash(describeError(e)))}>
          {t("app.restart")}
        </button>
        <button type="button" className="btn btn-outline btn-sm" onClick={() => void api.windowClose()}>
          {t("common.close")}
        </button>
        <CopyErrorDetails error={error} outlined />
      </div>
    </section>
  );
}

function ShellEmpty() {
  const t = useT();
  const projectsReady = useProjects(s => s.loaded && !s.loading && s.error === null);
  const hasProjects = useProjects(s => s.projects.some(p => !p.hidden));
  const noProjects = projectsReady && !hasProjects;
  const sessionsReady = useSessions(sessionsListReady);
  const missingGit = useAccounts(s => s.appInfo?.git_version === null);
  const [checking, setChecking] = useState(false);
  const recheck = async () => {
    setChecking(true);
    try { await useAccounts.getState().refreshHealth(); }
    catch (e) { flash(describeError(e)); }
    finally { setChecking(false); }
  };
  return <div className="main-empty" data-testid="shell-empty">
    {missingGit ? <div className="main-git-warning" role="status">
      <p><Icon name="alert" size={14} />{t("a2a.gitMissing")}</p>
      <button type="button" className="btn btn-outline btn-sm" disabled={checking} aria-busy={checking} onClick={() => void recheck()}>{t("settings.accounts.refresh")}</button>
    </div> : null}
    <Icon name={noProjects ? "folder" : "chat"} size={32} strokeWidth={1.5} />
    <h1>{t(noProjects ? "a2a.firstProject" : "shell.emptyTitle")}</h1>
    <p>{t(noProjects ? "a2a.firstProjectDescription" : projectsReady && sessionsReady ? "main.empty" : "shell.createSessionHint")}</p>
    <button type="button" className="btn btn-default btn-sm" onClick={() => noProjects ? useUi.getState().openDialog({ kind: "addProject" }) : useUi.getState().openCreate()}>{t(noProjects ? "sidebar.addProject" : "shell.newSession")}</button>
    {noProjects ? null : <kbd className="kbd">Ctrl+N</kbd>}
  </div>;
}
