import { useRef, useState } from "react";
import type { SidebarPrefs } from "../../bindings/SidebarPrefs";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { DEFAULT_SIDEBAR, saveSidebarPrefs, useSettings } from "../../state/settings";
import { sidebarIsCollapsed, useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { HostsSection } from "./HostsSection";
import { Menu, type MenuItem } from "../../ui/Menu";

/**
 * The "Workspaces" header (S-SB-3): the options menu (S-SB-4: group by, sort by, card layout, show finished; every
 * choice is saved), add project, and new workspace (the same dialog as Ctrl N). `hostName` is the host picked in
 * the sidebar, shown as "on <host>".
 */
export function WorkspacesHeader(props: { hostName?: string }) {
  const t = useT();
  const api = useApi();
  const prefs = useSettings(s => s.settings?.sidebar) ?? DEFAULT_SIDEBAR;
  const [menuOpen, setMenuOpen] = useState(false);
  const optionsButton = useRef<HTMLButtonElement>(null);
  const collapsed = useUi(sidebarIsCollapsed);
  const actionClass = `wsb btn btn-ghost ${collapsed ? "btn-icon" : "btn-icon-xs"}`;

  const save = (patch: Partial<SidebarPrefs>) => void saveSidebarPrefs(api, patch).catch(e => flash(errorText(e)));
  // a radio that keeps the menu open, so several options can be changed in one go
  const choice = (label: string, checked: boolean, patch: Partial<SidebarPrefs>): MenuItem => ({
    kind: "item",
    label,
    checked,
    keepOpen: true,
    onSelect: () => save(patch),
  });
  const items: MenuItem[] = [
    { kind: "head", label: t("sidebar.groupBy") },
    choice(t("sidebar.groupProject"), prefs.group_by === "project", { group_by: "project" }),
    choice(t("sidebar.groupStatus"), prefs.group_by === "status", { group_by: "status" }),
    choice(t("sidebar.groupNone"), prefs.group_by === "none", { group_by: "none" }),
    { kind: "sep" },
    { kind: "head", label: t("sidebar.sortBy") },
    choice(t("sidebar.sortActivity"), prefs.sort_by === "activity", { sort_by: "activity" }),
    choice(t("sidebar.sortRecent"), prefs.sort_by === "recent", { sort_by: "recent" }),
    choice(t("sidebar.sortName"), prefs.sort_by === "name", { sort_by: "name" }),
    { kind: "sep" },
    { kind: "head", label: t("sidebar.cardLayout") },
    choice(t("sidebar.layoutDetailed"), prefs.layout === "detailed", { layout: "detailed" }),
    choice(t("sidebar.layoutCompact"), prefs.layout === "compact", { layout: "compact" }),
    { kind: "sep" },
    choice(t("sidebar.showFinished"), prefs.show_done, { show_done: !prefs.show_done }),
    { kind: "sep" },
    { kind: "item", label: t("sidebar.addHost"), icon: "plus", onSelect: () => useUi.getState().openSettings("hosts") },
  ];

  return (
    <div className="wsh">
      <span className="nl">
        {t("sidebar.workspaces")}
        {props.hostName ? <span className="hf">{t("sidebar.onHost", { name: props.hostName })}</span> : null}
      </span>
      <HostsSection compact />
      <Tooltip content={t("sidebar.options")} side="right">
      <button
        ref={optionsButton}
        type="button"
        className={actionClass}
        aria-haspopup="menu"
        aria-expanded={menuOpen}
        aria-label={t("sidebar.options")}
        onClick={() => setMenuOpen(o => !o)}
      >
        <Icon name="sliders" size={collapsed ? 16 : 12} />
      </button>
      </Tooltip>
      <Tooltip content={t("sidebar.addProject")} side="right">
      <button
        type="button"
        className={actionClass}
        aria-label={t("sidebar.addProject")}
        onClick={() => useUi.getState().openDialog({ kind: "addProject" })}
      >
        <Icon name="folder" size={collapsed ? 16 : 12} />
      </button>
      </Tooltip>
      <Tooltip content={t("sidebar.newWorkspaceTip")} side="right">
      <button type="button" className={`${actionClass} wsn`} aria-label={t("sidebar.newWorkspace")} onClick={() => useUi.getState().openCreate()}>
        <Icon name="plus" size={collapsed ? 16 : 12} />
      </button>
      </Tooltip>
      {menuOpen ? <Menu label={t("sidebar.options")} items={items} anchor={optionsButton.current ?? undefined} onClose={() => setMenuOpen(false)} /> : null}
    </div>
  );
}
