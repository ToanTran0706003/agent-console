import { useT } from "../../i18n";
import icon32 from "../../assets/32x32.png";
import icon64 from "../../assets/64x64.png";
import { AppMenu } from "./AppMenu";
import { SidebarToggle } from "./SidebarToggle";
import "../../app/titlebar.css";

/**
 * M22-T01o: the app icon, the app menu and the sidebar toggle, always together: at the top of the sidebar while it is
 * open, at the left end of the title bar while it is collapsed (never both). The icon is the bundled one at 1x and 2x;
 * it is part of the window's drag region, so the browser must not drag it as a picture.
 */
export function AppChrome() {
  const t = useT();
  return <div className="app-chrome">
    <img className="app-icon" src={icon32} srcSet={`${icon32} 32w, ${icon64} 64w`} sizes="20px" width={20} height={20}
      alt={t("app.name")} draggable={false} />
    <AppMenu />
    <SidebarToggle />
  </div>;
}
