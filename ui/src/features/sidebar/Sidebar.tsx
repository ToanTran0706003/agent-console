import { useT } from "../../i18n";
import { useUi } from "../../state/ui";
import { Icon, type IconName } from "../../ui/Icon";
import "./sidebar.css";

function NavButton(props: { icon: IconName; label: string; active?: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      className={props.active ? "nv on" : "nv"}
      title={props.label}
      aria-label={props.label}
      aria-current={props.active ? "page" : undefined}
      onClick={props.onClick}
    >
      <Icon name={props.icon} size={20} />
      <span className="nl">{props.label}</span>
    </button>
  );
}

/**
 * The sidebar skeleton. M1 fills `data-slot="hosts"` and the projects, M2 the Workspaces header
 * buttons and the session cards; the middle scrolls, Settings and Collapse stay at the bottom.
 */
export function Sidebar() {
  const t = useT();
  const view = useUi(s => s.view);
  const collapsed = useUi(s => s.sidebarCollapsed);
  const setView = useUi(s => s.setView);
  const openSettings = useUi(s => s.openSettings);
  const setCollapsed = useUi(s => s.setSidebarCollapsed);

  return (
    <nav className="sidebar" aria-label={t("sidebar.label")}>
      <div className="side-scroll">
        <NavButton icon="grid" label={t("sidebar.splitView")} active={view === "grid"} onClick={() => setView("grid")} />
        <div className="nsec">{t("sidebar.hosts")}</div>
        <div data-slot="hosts" />
        <div className="wsh">
          <span className="nl">{t("sidebar.workspaces")}</span>
        </div>
        <div data-slot="workspaces" />
      </div>
      <div className="side-bottom">
        <NavButton icon="gear" label={t("sidebar.settings")} active={view === "settings"} onClick={() => openSettings()} />
        <NavButton
          icon={collapsed ? "chevr" : "chevl"}
          label={collapsed ? t("sidebar.expand") : t("sidebar.collapse")}
          onClick={() => setCollapsed(!collapsed)}
        />
      </div>
    </nav>
  );
}
