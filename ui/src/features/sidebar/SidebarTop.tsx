import { APP_NAME } from "../../app/constants";

/** S-VI-19: the sidebar owns the logo and its part of the window's drag region. */
export function SidebarTop() {
  return <div className="sidebar-top" data-tauri-drag-region="deep">
    <span className="logo" aria-hidden="true">›</span>
    <span className="sidebar-top-name">{APP_NAME}</span>
  </div>;
}
