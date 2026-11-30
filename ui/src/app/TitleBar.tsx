import { useT } from "../i18n";
import { useUi } from "../state/ui";
import { Icon } from "../ui/Icon";
import { Tooltip } from "../ui/Tooltip";
import { WindowControls } from "./WindowControls";
import { NeedsQueue } from "../features/needs/NeedsQueue";
import "./titlebar.css";

/**
 * The window has no native frame (`decorations: false`), so this bar is the frame. Dragging it moves
 * the window: `deep` makes everything in it a handle except buttons (Tauri's drag script skips those).
 */
export function TitleBar() {
  const t = useT();
  const setPaletteOpen = useUi(s => s.setPaletteOpen);

  return (
    <header className="titlebar" data-tauri-drag-region="deep">
      <div className="brand">
        <span className="logo" aria-hidden="true">›</span>
        <span>{t("app.name")}</span>
      </div>

      <button type="button" className="gsearch" onClick={() => setPaletteOpen(true)}>
        <Icon name="search" />
        <span className="gtext">{t("titlebar.search")}</span>
        <kbd className="kbd">Ctrl+K</kbd>
      </button>

      <div className="tb-right">
        <NeedsQueue />
        <Tooltip content={t("sidebar.settings")} side="bottom"><button type="button" className="btn btn-ghost btn-icon-sm" aria-label={t("sidebar.settings")} onClick={() => useUi.getState().openSettings()}>
          <Icon name="gear" />
        </button></Tooltip>

        <WindowControls />
      </div>
    </header>
  );
}
