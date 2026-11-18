import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { Icon } from "../ui/Icon";
import { Tooltip } from "../ui/Tooltip";
import "./titlebar.css";

/**
 * Minimize, maximize and close. The window has no native frame (`decorations: false`), so the bar on top is the frame and
 * carries these (S-SH-1): the title bar, and the Settings header while the title bar is not mounted. The group is as tall
 * as that bar. Put it in a `data-tauri-drag-region="deep"` bar: Tauri's drag script skips buttons, so they keep their clicks.
 */
export function WindowControls() {
  const api = useApi();
  const t = useT();

  return (
    <div className="winctl">
      <Tooltip content={t("titlebar.minimize")} side="bottom"><button type="button" className="winbtn" aria-label={t("titlebar.minimize")} onClick={() => void api.windowMinimize()}>
        <Icon name="min" size={14} />
      </button></Tooltip>
      <Tooltip content={t("titlebar.maximize")} side="bottom"><button type="button" className="winbtn" aria-label={t("titlebar.maximize")} onClick={() => void api.windowToggleMaximize()}>
        <Icon name="max" size={14} />
      </button></Tooltip>
      <Tooltip content={t("titlebar.close")} side="bottom"><button type="button" className="winbtn close" aria-label={t("titlebar.close")} onClick={() => void api.windowClose()}>
        <Icon name="x" size={14} />
      </button></Tooltip>
    </div>
  );
}
