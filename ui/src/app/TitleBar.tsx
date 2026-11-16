import type { Theme } from "../bindings/Theme";
import { useT, type Key } from "../i18n";
import { useApi } from "../ipc/context";
import { useUi } from "../state/ui";
import { Icon, type IconName } from "../ui/Icon";
import "./titlebar.css";

const NEXT_THEME: Record<Theme, Theme> = { system: "light", light: "dark", dark: "system" };
const THEME_ICON: Record<Theme, IconName> = { system: "monitor", light: "sun", dark: "moon" };
const THEME_NAME: Record<Theme, Key> = { system: "theme.system", light: "theme.light", dark: "theme.dark" };

/**
 * The window has no native frame (`decorations: false`), so this bar is the frame. Dragging it moves
 * the window: `deep` makes everything in it a handle except buttons (Tauri's drag script skips those).
 */
export function TitleBar() {
  const api = useApi();
  const t = useT();
  const language = useUi(s => s.language);
  const theme = useUi(s => s.theme);
  const setLanguage = useUi(s => s.setLanguage);
  const setTheme = useUi(s => s.setTheme);
  const setPaletteOpen = useUi(s => s.setPaletteOpen);
  const themeLabel = `${t("titlebar.theme")}: ${t(THEME_NAME[theme])}`;

  return (
    <header className="titlebar" data-tauri-drag-region="deep">
      <div className="brand">
        <span className="logo">
          <Icon name="layers" />
        </span>
        <span>{t("app.name")}</span>
      </div>

      <button type="button" className="gsearch" onClick={() => setPaletteOpen(true)}>
        <Icon name="search" />
        <span className="gtext">{t("titlebar.search")}</span>
        <kbd className="kbd">Ctrl K</kbd>
      </button>

      <div className="tb-right">
        <div className="langsw" role="group" aria-label={t("titlebar.language")}>
          <button type="button" aria-pressed={language === "vi"} onClick={() => setLanguage("vi")}>
            VI
          </button>
          <button type="button" aria-pressed={language === "en"} onClick={() => setLanguage("en")}>
            EN
          </button>
        </div>

        <button type="button" className="tbtn" title={themeLabel} aria-label={themeLabel} onClick={() => setTheme(NEXT_THEME[theme])}>
          <Icon name={THEME_ICON[theme]} />
        </button>

        <div className="winctl">
          <button type="button" className="winbtn" title={t("titlebar.minimize")} aria-label={t("titlebar.minimize")} onClick={() => void api.windowMinimize()}>
            <Icon name="min" size={14} />
          </button>
          <button type="button" className="winbtn" title={t("titlebar.maximize")} aria-label={t("titlebar.maximize")} onClick={() => void api.windowToggleMaximize()}>
            <Icon name="max" size={14} />
          </button>
          <button type="button" className="winbtn close" title={t("titlebar.close")} aria-label={t("titlebar.close")} onClick={() => void api.windowClose()}>
            <Icon name="x" size={14} />
          </button>
        </div>
      </div>
    </header>
  );
}
