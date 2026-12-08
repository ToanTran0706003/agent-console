import { useT } from "../i18n";
import { AppChrome } from "../features/bar/AppChrome";
import { CommandsMenu } from "../features/bar/CommandsMenu";
import { DetailsToggle } from "../features/bar/DetailsToggle";
import { NavButtons } from "../features/bar/NavButtons";
import { SessionTabs } from "../features/tabs/SessionTabs";
import { displayCombo } from "../features/settings/panes/shortcuts/actions";
import { useSettings } from "../state/settings";
import { sidebarIsCollapsed, useUi } from "../state/ui";
import { Icon } from "../ui/Icon";
import { resolveCombo } from "../ui/hotkeys";
import { Tooltip } from "../ui/Tooltip";
import { openNewTab } from "./newSession";
import { WindowControls } from "./WindowControls";
import "./titlebar.css";

/** S-SH-1: the custom window frame holds navigation buttons, tabs, the omnibox, the commands menu (M22-T01m), Details and window
 * controls; while the sidebar is collapsed it also starts with the app icon, the app menu and the sidebar toggle (M22-T01o).
 * Tauri's deep drag region skips buttons, leaving the gaps as drag handles. */
export function TitleBar() {
  const t = useT();
  const collapsed = useUi(sidebarIsCollapsed);
  useSettings(s => s.settings?.shortcuts.bindings);
  const newTab = t("settings.shortcut.new-tab");
  const newTabKey = resolveCombo("", "new-tab")?.map(displayCombo).join(" / ");

  return (
    <header className="titlebar" data-tauri-drag-region="deep">
      {collapsed && <AppChrome />}
      <NavButtons />
      <SessionTabs />

      <Tooltip content={newTabKey ? `${newTab} (${newTabKey})` : newTab} side="bottom"><button type="button" className="btn btn-ghost btn-icon-sm tb-new" aria-label={newTab} aria-haspopup="dialog" onClick={openNewTab}>
        <Icon name="plus" />
      </button></Tooltip>

      <CommandsMenu />

      <div className="tb-fill" />

      <DetailsToggle />
      <WindowControls />
    </header>
  );
}
