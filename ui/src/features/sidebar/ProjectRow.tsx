import { useRef, useState, type CSSProperties, type ReactNode } from "react";
import type { Project } from "../../bindings/Project";
import { useT } from "../../i18n";
import { useUi } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { ProjectMenu } from "./ProjectMenu";

/** The project's first letter or digit, upper case (`P` when the name has none). */
function monogram(name: string): string {
  const first = [...name].find(c => /[\p{L}\p{N}]/u.test(c));
  return first ? first.toUpperCase() : "P";
}

/**
 * One project in the sidebar: the row (click expands it), the ⋯ menu and the + that opens "Create
 * worktree" for it. `needsYou` is how many of its sessions wait for the user; it shows nothing at 0.
 * `children` are its session cards, shown while the row is expanded ("No sessions" when there are none).
 */
export function ProjectRow(props: { project: Project; needsYou?: number; children?: ReactNode }) {
  const { project, needsYou = 0, children } = props;
  const t = useT();
  const open = useUi(s => s.openProjects.has(project.id));
  const [menuOpen, setMenuOpen] = useState(false);
  const more = useRef<HTMLButtonElement>(null);
  const options = t("sidebar.projectOptions", { name: project.name });
  const create = t("sidebar.newWorktreeFor", { name: project.name });

  return (
    <>
      <div className="nprow">
        <button
          type="button"
          className={`nv np${open ? " open" : ""}`}
          aria-expanded={open}
          title={`${project.name} · ${project.root_path}`}
          onClick={() => useUi.getState().toggleProject(project.id)}
        >
          <span className="mono" aria-hidden="true" style={{ "--pc": project.color } as CSSProperties}>
            {monogram(project.name)}
          </span>
          <span className="nl">{project.name}</span>
          {needsYou > 0 ? (
            <span className="nn" title={t("sidebar.needsYou", { n: needsYou })}>
              {needsYou}
            </span>
          ) : null}
          <span className="car">
            <Icon name="chevr" size={14} />
          </span>
        </button>
        <button
          ref={more}
          type="button"
          className="npmore"
          aria-haspopup="menu"
          aria-expanded={menuOpen}
          aria-label={options}
          title={options}
          onClick={() => setMenuOpen(o => !o)}
        >
          <Icon name="dots" />
        </button>
        <button
          type="button"
          className="npadd"
          aria-label={create}
          title={create}
          onClick={() => useUi.getState().openCreate({ projectId: project.id })}
        >
          <Icon name="plus" />
        </button>
      </div>
      {open ? (
        <div className="nss">
          {children ?? <div className="nsempty">{t("sidebar.noSessions")}</div>}
        </div>
      ) : null}
      {menuOpen ? <ProjectMenu project={project} anchor={more.current ?? undefined} onClose={() => setMenuOpen(false)} /> : null}
    </>
  );
}
