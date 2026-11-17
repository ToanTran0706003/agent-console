import { useEffect, useState } from "react";
import { Sidebar } from "../features/sidebar/Sidebar";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { useProjects } from "../state/projects";
import { useUi } from "../state/ui";
import { Flash } from "../ui/flash";
import { useHotkey } from "../ui/hotkeys";
import { StatusBar } from "./StatusBar";
import { TitleBar } from "./TitleBar";
import { applyTheme } from "./theme";
import "./layout.css";

type Phase = { name: "loading" } | { name: "ready" } | { name: "failed"; message: string };

/** Tauri rejects with the command's `String` error, not an `Error`. */
function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

export default function App() {
  const api = useApi();
  const t = useT();
  const theme = useUi(s => s.theme);
  const collapsed = useUi(s => s.sidebarCollapsed);
  const detailsOpen = useUi(s => s.detailsOpen);
  const view = useUi(s => s.view);
  const [phase, setPhase] = useState<Phase>({ name: "loading" });

  useEffect(() => applyTheme(theme), [theme]);

  // Ctrl B, same as the Collapse button
  useHotkey(
    "mod+b",
    () => {
      const ui = useUi.getState();
      ui.setSidebarCollapsed(!ui.sidebarCollapsed);
    },
    { enabled: phase.name === "ready" },
  );

  useEffect(() => {
    let live = true;
    const fail = (e: unknown) => {
      if (live) setPhase({ name: "failed", message: errorText(e) });
    };
    api.settingsGet().then(s => {
      if (!live) return;
      useUi.setState({ theme: s.theme, language: s.language, sidebarCollapsed: s.sidebar.collapsed });
      setPhase({ name: "ready" });
    }, fail);
    // The shell does not wait for this: `app_info` starts three version probes (git, claude, codex).
    api.appInfo().catch(fail);
    useProjects.getState().load(api).catch(fail);
    return () => {
      live = false;
    };
  }, [api]);

  // M2-T05 moves this into `wireStores`.
  useEffect(() => api.on("projects-changed", useProjects.getState().setAll), [api]);

  if (phase.name === "failed") return <StartupFailure message={phase.message} />;
  if (phase.name === "loading") return null;

  return (
    <div className={`app${collapsed ? " sidebar-collapsed" : ""}${detailsOpen ? " details-open" : ""}`}>
      <TitleBar />
      <Sidebar />
      <main className="main">{view === "chat" && <div className="main-empty">{t("main.empty")}</div>}</main>
      {detailsOpen && <aside className="details" />}
      <StatusBar />
      <Flash />
    </div>
  );
}

/** The core could not open (corrupt or locked database, unwritable data folder): say why, nothing else. */
function StartupFailure({ message }: { message: string }) {
  const api = useApi();
  const t = useT();
  return (
    <div className="startup-failure" role="alert" data-tauri-drag-region>
      <h1>{t("app.startupError")}</h1>
      <p>{message}</p>
      {/* the window has no frame: without this the only way out would be Alt+F4 */}
      <button type="button" onClick={() => void api.windowClose()}>
        {t("common.close")}
      </button>
    </div>
  );
}
