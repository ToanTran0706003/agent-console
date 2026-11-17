import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import { Icon, type IconName } from "../../ui/Icon";
import { HostsSection } from "./HostsSection";
import { ProjectRow } from "./ProjectRow";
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
 * The sidebar: Split view, the hosts, then the projects (M2 adds the Workspaces header buttons and the
 * session cards under each project). The middle scrolls; Settings and Collapse stay at the bottom.
 */
export function Sidebar() {
  const t = useT();
  const api = useApi();
  const view = useUi(s => s.view);
  const collapsed = useUi(s => s.sidebarCollapsed);
  const hostFilter = useUi(s => s.hostFilter);
  const setView = useUi(s => s.setView);
  const openSettings = useUi(s => s.openSettings);
  const setCollapsed = useUi(s => s.setSidebarCollapsed);
  const projects = useProjects(s => s.projects);
  const host = useHosts(s => s.hosts).find(h => h.id === hostFilter);
  const hidden = projects.filter(p => p.hidden);

  return (
    <nav className="sidebar" aria-label={t("sidebar.label")}>
      <div className="side-scroll">
        <NavButton icon="grid" label={t("sidebar.splitView")} active={view === "grid"} onClick={() => setView("grid")} />
        <HostsSection />
        <div className="wsh">
          <span className="nl">
            {t("sidebar.workspaces")}
            {host ? <span className="hf">{t("sidebar.onHost", { name: host.name })}</span> : null}
          </span>
          <button
            type="button"
            className="wsb"
            title={t("sidebar.addProject")}
            aria-label={t("sidebar.addProject")}
            onClick={() => useUi.getState().openDialog({ kind: "addProject" })}
          >
            <Icon name="folder" size={14} />
          </button>
        </div>
        <div className="ngrp">
          {projects
            .filter(p => !p.hidden)
            .map(p => (
              <ProjectRow key={p.id} project={p} />
            ))}
          {hidden.length > 0 ? (
            <button
              type="button"
              className="nhid"
              onClick={() => {
                for (const p of hidden) api.projectUpdate(p.id, { hidden: false }).catch(e => flash(errorText(e)));
              }}
            >
              {hidden.length === 1 ? t("sidebar.hiddenProject") : t("sidebar.hiddenProjects", { n: hidden.length })}
            </button>
          ) : null}
        </div>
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
