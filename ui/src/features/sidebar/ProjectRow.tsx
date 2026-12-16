import { useRef, useState, type CSSProperties, type ReactNode } from "react";
import type { Project } from "../../bindings/Project";
import { useT } from "../../i18n";
import { sidebarIsCollapsed, useUi } from "../../state/ui";
import { useSessions } from "../../state/sessions";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { projectDisplayColor, projectInk } from "./colors";
import { ProjectMenu } from "./ProjectMenu";

/** Initials of the first two words (`P` when the name has no letters or digits). */
function monogram(name: string): string {
  const words = name.match(/[\p{L}\p{N}][\p{L}\p{N}\p{M}]*/gu) ?? [];
  return words.slice(0, 2).map(word => [...word][0]!.toLocaleUpperCase("vi")).join("") || "P";
}

/**
 * One project in the sidebar: the row (click expands it), the ⋯ menu and the + that opens "Create
 * worktree" for it. `needsYou` is how many of its sessions wait for the user; it shows nothing at 0.
 * `children` are its session cards, shown while the row is expanded ("No sessions" when there are none).
 */
export function ProjectRow(props: { project: Project; needsYou?: number; sessionCount?: number; sessionsReady?: boolean; children?: ReactNode; expansion?: { open: boolean; toggle(): void } }) {
  const { project, needsYou = 0, sessionsReady = true, children } = props;
  const t = useT();
  const savedOpen = useUi(s => s.openProjects.has(project.id));
  const open = props.expansion?.open ?? savedOpen;
  const collapsed = useUi(sidebarIsCollapsed);
  const selectedProject = useUi(s => s.view === "chat" ? s.currentSessionId : null);
  const selected = useSessions(s => selectedProject ? s.byId[selectedProject]?.project_id === project.id : false);
  const [menuOpen, setMenuOpen] = useState(false);
  const more = useRef<HTMLButtonElement>(null);
  const options = t("sidebar.projectOptions", { name: project.name });
  const create = t("sidebar.newWorktreeFor", { name: project.name });
  /** What is drawn: "" for no colour, else one of the six swatches, whatever is stored (an old colour is never rewritten). */
  const color = projectDisplayColor(project.color);
  const count = props.sessionCount ?? needsYou;
  const countLabel = t("shell.sessionCount", { n: count });
  const label = [project.name, project.root_path || t("next.projects.remoteOnly"), ...(sessionsReady ? [countLabel] : []),
    ...(sessionsReady && needsYou > 0 ? [t("sidebar.needsYou", { n: needsYou })] : [])].join(" · ");

  return (
    <>
      <div className={`nprow${selected ? " selected" : ""}`}>
        <Tooltip content={label} side="right">
        <button
          type="button"
          className={`nv np${open ? " open" : ""}${selected ? " on" : ""}${collapsed ? " btn btn-ghost btn-icon" : ""}`}
          aria-expanded={open}
          aria-label={label}
          onClick={props.expansion?.toggle ?? (() => useUi.getState().toggleProject(project.id))}
        >
          <span className={`mono${color ? " has-project-color" : ""}`} style={color ? { "--project-color": projectInk(color) } as CSSProperties : undefined} aria-hidden="true">
            {monogram(project.name)}
          </span>
          <span className="nl">{project.name}</span>
          {sessionsReady && <span className="nn" aria-label={countLabel}>{count}</span>}
          {sessionsReady && collapsed && needsYou > 0 ? <span className="ncount chip-count" aria-hidden="true">{needsYou}</span> : null}
          {sessionsReady && needsYou > 0 ? <span className="srx" aria-label={t("sidebar.needsYou", { n: needsYou })}>{t("sidebar.needsYou", { n: needsYou })}</span> : null}
          <span className="car">
            <Icon name="chevr" size={14} />
          </span>
        </button>
        </Tooltip>
        <div className="project-actions">
        <Tooltip content={options} side="right">
        <button
          ref={more}
          type="button"
          className="npmore btn btn-ghost btn-icon-xs"
          aria-haspopup="menu"
          aria-expanded={menuOpen}
          aria-label={options}
          onClick={() => setMenuOpen(o => !o)}
        >
          <Icon name="dots" size={12} />
        </button>
        </Tooltip>
        <Tooltip content={create} side="right">
        <button
          type="button"
          className="npadd btn btn-ghost btn-icon-xs"
          aria-label={create}
          onClick={() => useUi.getState().openCreate({ projectId: project.id })}
        >
          <Icon name="plus" size={12} />
        </button>
        </Tooltip>
        </div>
      </div>
      {open && sessionsReady ? (
        <div className="nss">
          {children ?? <div className="nsempty">{t("sidebar.noSessions")}</div>}
        </div>
      ) : null}
      {menuOpen ? <ProjectMenu project={project} anchor={more.current ?? undefined} onClose={() => setMenuOpen(false)} /> : null}
    </>
  );
}
