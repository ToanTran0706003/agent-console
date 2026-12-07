import { sidebarIsCollapsed, useUi } from "../../state/ui";
import { AppChrome } from "../bar/AppChrome";

/**
 * S-VI-19: the top of the open sidebar, its part of the window's drag region. It holds the app icon, the app menu and the
 * sidebar toggle (M22-T01o); a collapsed sidebar leaves them to the title bar and has no top of its own.
 */
export function SidebarTop() {
  const collapsed = useUi(sidebarIsCollapsed);
  if (collapsed) return null;
  return <div className="sidebar-top" data-tauri-drag-region="deep">
    <AppChrome />
  </div>;
}
