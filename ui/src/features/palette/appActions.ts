import { currentApi } from "../../ipc/context";
import { openNewTab } from "../../app/newSession";
import { reloadWindow, switchInternalUi } from "../../app/reload";
import { useAccounts } from "../../state/accounts";
import { useSessions } from "../../state/sessions";
import { useTabs } from "../../state/tabs";
import { sidebarIsCollapsed, useUi } from "../../state/ui";
import { resolveCombo } from "../../ui/hotkeys";
import { displayCombo } from "../settings/panes/shortcuts/actions";
import { requestCloseTab } from "../tabs/closing";
import type { PaletteItem } from "./search";

export type AppAction = PaletteItem & { menuGroup?: number };
export function appActions(t: typeof import("../../i18n").t, options: { onLost?: () => void; onGoToFile?: () => void; onNewTab?: () => void } = {}): AppAction[] {
  const hint = (combo: string, id: string) => resolveCombo(combo, id)?.map(displayCombo).join(" / ");
  const action = (id: string, title: string, icon: AppAction["icon"], run: () => void, menuGroup?: number, kbd?: string): AppAction =>
    ({ id, title, icon, run, menuGroup, kbd, badge: t("palette.action") });
  const currentProject = () => {
    const sid = useUi.getState().currentSessionId;
    return sid ? useSessions.getState().byId[sid]?.project_id : undefined;
  };
  const ui = useUi.getState();
  // a file or diff tab on screen is not its session's tab: "Đóng tab" must not put that session to sleep (M28-T08)
  const selectedTab = ui.view === "chat" && ui.viewer === null ? ui.currentSessionId : null;
  const { tabs, pinned } = useTabs.getState();
  return [
    action("split", t("sidebar.splitView"), "grid", () => useUi.getState().setView("grid"), 1),
    action("open-database", t("db.open"), "database", () => useUi.getState().setView("db"), 1, hint("Ctrl+Shift+D", "open-database")),
    action("new", t("create.title"), "plus", () => useUi.getState().openCreate({ projectId: currentProject() }), 0, hint("Ctrl+N", "create")),
    ...(selectedTab !== null && tabs.includes(selectedTab) && !pinned.has(selectedTab)
      ? [action("close-tab", t("palette.closeTab"), "x", () => requestCloseTab(selectedTab), undefined, hint("", "close-tab"))] : []),
    action("addProject", t("sidebar.addProject"), "folder", () => useUi.getState().openDialog({ kind: "addProject" }), 0),
    action("theme", t("palette.toggleTheme"), "moon", () => {
      const ui = useUi.getState(); ui.setTheme(ui.theme === "dark" ? "light" : "dark");
    }),
    action("language", t("palette.switchLanguage"), "chat", () => {
      const ui = useUi.getState(); ui.setLanguage(ui.language === "vi" ? "en" : "vi");
    }),
    ...(options.onLost ? [action("lost-sessions", t("ub21.title"), "terminal", options.onLost)] : []),
    action("go-to-file", t("palette.goToFile"), "file", options.onGoToFile ?? (() => useUi.getState().setPaletteOpen(true, "files")), undefined, hint("Ctrl+P", "go-to-file")),
    action("new-tab", t("settings.shortcut.new-tab"), "plus", options.onNewTab ?? openNewTab, undefined, hint("", "new-tab")),
    action("sidebar", t("palette.toggleSidebar"), "sidebar", () => {
      const ui = useUi.getState(); ui.setSidebarCollapsed(!sidebarIsCollapsed(ui));
    }, undefined, hint("Ctrl+B", "sidebar")),
    action("setupAccounts", t("palette.setupAccounts"), "users", () => useAccounts.getState().openSetup()),
    action("settings", t("sidebar.settings"), "gear", () => useUi.getState().openSettings(), 2),
    ...(import.meta.env.VITE_INTERNAL_BUILD === "1"
      ? [action("internal-next", t("internal.next"), "refresh", () => switchInternalUi("next"))] : []),
    { ...action("reload-window", t("rs.reload"), "refresh", () => reloadWindow(), 2), sub: t("rs.reload.hint") },
    action("quit", t("bar.menu.quit"), "x", () => { void currentApi().windowClose(); }, 3),
  ];
}
