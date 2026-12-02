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

/**
 * The window has no native frame (`decorations: false`), so this bar is the frame (S-SH-1): the logo, the session tabs
 * (S-SH-4), "+" for a new session, the Command button, empty space, and the window controls. Dragging the bar moves the
 * window: `deep` makes everything in it a handle except buttons (Tauri's drag script skips those), so the tabs and the two
 * buttons keep their clicks and the gaps drag.
 */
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
