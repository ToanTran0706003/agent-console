import { useT } from "../i18n";
import { AppMenu } from "../features/bar/AppMenu";
import { CommandsMenu } from "../features/bar/CommandsMenu";
import { DetailsToggle } from "../features/bar/DetailsToggle";
import { NavButtons } from "../features/bar/NavButtons";
import { SidebarToggle } from "../features/bar/SidebarToggle";
import { SessionTabs } from "../features/tabs/SessionTabs";
import { Icon } from "../ui/Icon";
import { Tooltip } from "../ui/Tooltip";
import { openCreateForOpenSession } from "./newSession";
import { WindowControls } from "./WindowControls";
import "./titlebar.css";

/** S-SH-1: the custom window frame holds the application menu, sidebar/navigation buttons, tabs, Create, the commands
 * menu (M22-T01m), Details and window controls. Tauri's deep drag region skips buttons, leaving the gaps as drag handles. */
export function TitleBar() {
  const t = useT();

  return (
    <header className="titlebar" data-tauri-drag-region="deep">
      <AppMenu />
      <SidebarToggle />
      <NavButtons />
      <SessionTabs />

      <Tooltip content={t("tabs.new")} side="bottom"><button type="button" className="btn btn-ghost btn-icon-sm tb-new" aria-label={t("tabs.new")} onClick={openCreateForOpenSession}>
        <Icon name="plus" />
      </button></Tooltip>

      <CommandsMenu />

      <div className="tb-fill" />

      <DetailsToggle />
      <WindowControls />
    </header>
  );
}
