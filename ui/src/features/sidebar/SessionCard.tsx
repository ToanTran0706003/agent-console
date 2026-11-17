import type { CSSProperties, KeyboardEvent, MouseEvent } from "react";
import type { Session } from "../../bindings/Session";
import { useT } from "../../i18n";
import { useProjects } from "../../state/projects";
import { useUi } from "../../state/ui";
import { useLedger } from "../../state/ledger";
import { Icon } from "../../ui/Icon";
import { stateKey, statusVisual } from "./status";
import "./cards.css";
import "../ledger/ledger.css";

/**
 * A session in the sidebar (S-SB-6): the status icon, the title (semibold while unread, with "Unread:" for screen
 * readers, accent while open, a pin when pinned) and, in the detailed layout, a second line with the branch and chips
 * (ticket, note, children). The tooltip names the state, because the colour never stands alone (S-GL-7). Right click,
 * the Menu key and Shift+F10 ask for the context menu at a point (S-SB-7).
 */
export function SessionCard(props: {
  session: Session;
  child?: boolean;
  showProject?: boolean;
  /** How many sessions are nested under this one in the list it is drawn in. */
  childCount?: number;
  layout: "detailed" | "compact";
  onOpen(id: string): void;
  onContextMenu(id: string, x: number, y: number): void;
}) {
  const { session: s, child, showProject, childCount = 0, layout, onOpen, onContextMenu } = props;
  const t = useT();
  const badge = useLedger(l => l.badges[s.id]);
  const open = useUi(u => u.view === "chat" && u.currentSessionId === s.id);
  const project = useProjects(p => (showProject ? p.projects.find(x => x.id === s.project_id) : undefined));
  const classes = ["ns", "wc", layout, s.unread ? "unread" : "", child ? "child" : "", open ? "on" : ""].filter(Boolean).join(" ");

  function menuFromKeyboard(e: KeyboardEvent<HTMLButtonElement>) {
    if (e.key !== "ContextMenu" && !(e.shiftKey && e.key === "F10")) return;
    e.preventDefault();
    const box = e.currentTarget.getBoundingClientRect();
    onContextMenu(s.id, box.left + 24, box.bottom);
  }

  return (
    <button
      type="button"
      className={classes}
      data-session-id={s.id}
      title={`${s.title} · ${t(stateKey(s.state))}`}
      onClick={() => onOpen(s.id)}
      onContextMenu={(e: MouseEvent) => {
        e.preventDefault();
        onContextMenu(s.id, e.clientX, e.clientY);
      }}
      onKeyDown={menuFromKeyboard}
    >
      <span className={`wst ${statusVisual(s)}`} aria-hidden="true" />
      <span className="wtx">
        <span className="w1">
          {s.unread ? <span className="srx">{t("sidebar.unread")}</span> : null}
          <span className="wt">{s.title}</span>
          {s.pinned ? <Icon name="pin" size={12} /> : null}
          {s.permission_mode === "bypass" ? (
            <span className="wbp" title={t("mode.bypass.badgeTitle")}>
              {t("mode.bypass.badge")}
            </span>
          ) : null}
        </span>
        {layout === "detailed" ? (
          <span className="w2">
            {project ? (
              <span className="wpj" style={{ "--pc": project.color } as CSSProperties}>
                {project.name}
              </span>
            ) : null}
            <span className="wbr">{s.worktree?.branch ?? ""}</span>
            {s.ticket ? <span className="wck">{s.ticket}</span> : null}
            {badge?.logged ? <span className="wck ledger-logged">{t("ledger.chip.logged")}</span> : null}
            {badge?.not_logged ? <span className="wck ledger-not-logged">{t("ledger.chip.notLogged")}</span> : null}
            {badge && badge.tried > 0 ? <span className="wck">{t("ledger.chip.tried", { n: badge.tried })}</span> : null}
            {s.note ? (
              <span className="wck" title={s.note}>
                <Icon name="file" size={12} />
              </span>
            ) : null}
            {childCount > 0 ? <span className="wck">{t("sidebar.children", { n: childCount })}</span> : null}
          </span>
        ) : null}
      </span>
    </button>
  );
}

/**
 * The list as the sidebar draws it: each session followed by its children (and theirs) that are in the list, the
 * children flagged to be indented. A session whose parent is not in the list (deleted, hidden, finished) is top level.
 */
export function cardTree(list: Session[]): { session: Session; child: boolean }[] {
  const listed = new Set(list.map(s => s.id));
  const out: { session: Session; child: boolean }[] = [];
  const seen = new Set<string>();
  const walk = (s: Session, child: boolean) => {
    if (seen.has(s.id)) return;
    seen.add(s.id);
    out.push({ session: s, child });
    for (const c of list) if (c.parent_id === s.id) walk(c, true);
  };
  for (const s of list) if (!s.parent_id || !listed.has(s.parent_id)) walk(s, false);
  for (const s of list) walk(s, false); // only a parent cycle leaves anything here: show it rather than lose it
  return out;
}
