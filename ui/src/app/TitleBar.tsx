import { useT } from "../i18n";
import { AppMenu } from "../features/bar/AppMenu";
import { NavButtons } from "../features/bar/NavButtons";
import { SidebarToggle } from "../features/bar/SidebarToggle";
import { SessionTabs } from "../features/tabs/SessionTabs";
import { useUi } from "../state/ui";
import { Icon } from "../ui/Icon";
import { Tooltip } from "../ui/Tooltip";
import { openCreateForOpenSession } from "./newSession";
import { WindowControls } from "./WindowControls";
import "./titlebar.css";

/** S-SH-1: the custom window frame holds the logo, application menu, sidebar/navigation buttons, tabs, Create,
 * Command and window controls. Tauri's deep drag region skips buttons, leaving the gaps as drag handles. */
export function TitleBar() {
  const t = useT();
  const setPaletteOpen = useUi(s => s.setPaletteOpen);

  return (
    <header className="titlebar" data-tauri-drag-region="deep">
      <div className="brand">
        <span className="logo" aria-hidden="true">›</span>
      </div>

      <AppMenu />
      <SidebarToggle />
      <NavButtons />
      <SessionTabs />

      <Tooltip content={t("tabs.new")} side="bottom"><button type="button" className="btn btn-ghost btn-icon-sm tb-new" aria-label={t("tabs.new")} onClick={openCreateForOpenSession}>
        <Icon name="plus" />
      </button></Tooltip>

      {/* the key is a literal, as the search field's was: the palette's own hint lines say the same */}
      <Tooltip content={`${t("titlebar.command")} (Ctrl+K)`} side="bottom"><button type="button" className="btn btn-ghost btn-sm tb-command" onClick={() => setPaletteOpen(true)}>
        <Icon name="terminal" />
        <span>{t("titlebar.command")}</span>
        <kbd className="kbd">Ctrl+K</kbd>
      </button></Tooltip>

      <div className="tb-fill" />

      <WindowControls />
    </header>
  );
}
