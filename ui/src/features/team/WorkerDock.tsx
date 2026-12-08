import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import type { Session } from "../../bindings/Session";
import type { SessionPeek } from "../../bindings/SessionPeek";
import type { TeamView } from "../../bindings/TeamView";
import { locales, useT } from "../../i18n";
import { useUi } from "../../state/ui";
import { composing, useHotkey } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { StateGlyph } from "../../ui/StateGlyph";
import { noticeText } from "../chat/group";
import { teamCounts, teamLine, type StatusVisual } from "../sidebar/status";
import type { Member } from "./members";
import { TeamHeader } from "./TeamHeader";
import { actionKind, notes, WorkerActions } from "./WorkerActions";

/** The reference app's timings: hovering the pill opens the list after 150 ms, leaving it closes it after 240 ms. */
const OPEN_MS = 150;
const CLOSE_MS = 240;

const visuals: Record<Member["status"], StatusVisual> = {
  running: "work", needs: "attention", failed: "fail", done: "done", waiting: "idle", stopped: "idle", queued: "idle",
};

const lastLine = (text: string) => text.split(/\r?\n/).filter(line => line.trim()).at(-1) ?? "";
const firstLine = (text: string) => text.split(/\r?\n/).find(line => line.trim()) ?? "";

/** Esc closes the open list first; mounted with the list, so it is newer than the worker's "back" and the composer's "stop". */
function DockEscape({ onClose }: { onClose(): void }) {
  useHotkey("escape", onClose, { priority: true, allowInInput: true });
  return null;
}

/**
 * One worker in the list: a button that opens it (state, name, status, time and its newest line) and, beside it, the
 * buttons of what it needs from you. A button never holds another button. A queued worker has no session to open, so its
 * button stays in the tab order but does nothing.
 */
function WorkerRow({ member, session, peek, current, onOpen }: {
  member: Member; session?: Session; peek?: SessionPeek; current: boolean; onOpen(): void;
}) {
  const t = useT();
  const language = useUi(s => s.language);
  const open = useRef<HTMLButtonElement>(null);
  const reason = useId();
  const noteId = useId();
  const queued = member.queued;
  const kind = actionKind(session, peek);
  const status = queued ? t("team.queuedAt", { n: queued.position }) : t(`team.status.${member.status}`);
  const pending = peek?.pending_permission;
  const line = queued ? t(`team.queue.${queued.reason}`)
    : kind === "resume" ? t("notice.team_app_closed")
    : member.status === "failed" && peek?.last_error ? firstLine(noticeText(peek.last_error, t))
    : pending ? `${pending.tool} ${pending.input_summary}` : lastLine(peek?.last_agent_text ?? "");
  const updatedAt = session?.updated_at;
  const time = updatedAt && !Number.isNaN(Date.parse(updatedAt))
    ? new Intl.DateTimeFormat(locales[language], { hour: "2-digit", minute: "2-digit", hourCycle: "h23" }).format(new Date(updatedAt)) : null;
  return <li className="worker-row" data-status={member.status} data-needs={member.needsYou || undefined}>
    <button ref={open} type="button" className="worker-row-open" data-member-key={member.key}
      aria-label={`${member.label} ${member.title} ${status}`} aria-current={current || undefined}
      aria-disabled={queued ? "true" : undefined} aria-describedby={queued ? reason : kind && notes[kind] ? noteId : undefined}
      onClick={queued ? undefined : onOpen}>
      <StateGlyph visual={visuals[member.status]} />
      <span className="worker-row-name"><strong>{member.label}</strong><span title={member.title}>{member.title}</span></span>
      <span className="worker-row-status">{status}</span>
      {time ? <time dateTime={updatedAt}>{time}</time> : null}
      <span id={queued ? reason : undefined} className="worker-row-line" title={line || undefined}>{line}</span>
    </button>
    <WorkerActions member={member} session={session} peek={peek} noteId={noteId} onOpen={onOpen} onDone={() => open.current?.focus()} />
  </li>;
}

/**
 * The team at a glance (S-TEAM-3), in the reference app's form: a pill that floats over the end of the transcript, "n worker ·
 * m cần bạn". Hovering it opens the list above it and leaving closes it; pressing it (or Enter, Space) keeps the list open
 * until it is pressed again, Esc is pressed or the user presses outside. The list has one row per worker, then the team's
 * budget, limits and "Dừng cả nhóm" in its footer. A row opens its worker; arrows move between rows, Home and End to the ends.
 */
export function WorkerDock({ leadId, members, sessions, peeks, view, currentId }: {
  leadId: string; members: Member[]; sessions: Record<string, Session>; peeks: Record<string, SessionPeek | undefined>;
  view: TeamView | null; currentId: string | null;
}) {
  const t = useT();
  const [open, setOpen] = useState<false | "hover" | "pinned">(false);
  const root = useRef<HTMLDivElement>(null);
  const pill = useRef<HTMLButtonElement>(null);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const listId = useId();
  const counts = teamCounts(Object.values(sessions), leadId, view?.spawn_requests);
  const text = teamLine(t, counts) ?? t("team.countsQuiet", { n: 0 });
  const worst: StatusVisual = counts.m ? "attention" : members.some(m => m.status === "running") ? "work" : "idle";

  const later = (then: () => void, ms: number) => {
    clearTimeout(timer.current);
    timer.current = setTimeout(then, ms);
  };
  const close = (focusPill: boolean) => {
    clearTimeout(timer.current);
    setOpen(false);
    if (focusPill) pill.current?.focus();
  };
  useEffect(() => () => clearTimeout(timer.current), []);
  // A press anywhere outside the pill and the list closes it; a press inside a dialog or menu it opened does not.
  useEffect(() => {
    if (!open) return;
    const press = (e: PointerEvent) => {
      const target = e.target;
      if (!(target instanceof Element) || root.current?.contains(target) || target.closest('[role="dialog"], [role="alertdialog"], [role="menu"]')) return;
      clearTimeout(timer.current);
      setOpen(false);
    };
    document.addEventListener("pointerdown", press, true);
    return () => document.removeEventListener("pointerdown", press, true);
  }, [open]);

  const rowButtons = () => [...(root.current?.querySelectorAll<HTMLButtonElement>(".worker-row-open") ?? [])];
  const onListKey = (e: KeyboardEvent<HTMLDivElement>) => {
    if (composing(e)) return;
    const buttons = rowButtons();
    const at = buttons.findIndex(button => button.closest("li")?.contains(document.activeElement));
    if (at < 0) return;
    const next = e.key === "ArrowDown" ? at + 1 : e.key === "ArrowUp" ? at - 1 : e.key === "Home" ? 0 : e.key === "End" ? buttons.length - 1 : null;
    if (next === null) return;
    e.preventDefault();
    buttons[Math.max(0, Math.min(buttons.length - 1, next))]?.focus();
  };
  const openWorker = (member: Member) => {
    if (!member.sessionId) return;
    close(true);
    useUi.getState().openSession(member.sessionId);
  };

  return <div ref={root} className="worker-dock"
    onPointerEnter={() => { if (open) clearTimeout(timer.current); else later(() => setOpen(o => o || "hover"), OPEN_MS); }}
    onPointerLeave={() => {
      clearTimeout(timer.current);
      // A list opened by the pointer goes when the pointer does, unless the keyboard has gone into it meanwhile.
      if (open !== "pinned") later(() => setOpen(o => o === "hover" && !root.current?.contains(document.activeElement) ? false : o), CLOSE_MS);
    }}>
    {open ? <DockEscape onClose={() => close(true)} /> : null}
    {open ? <div id={listId} className="worker-dock-panel" role="group" aria-label={t("team.members")} onKeyDown={onListKey}>
      {members.length ? <ul className="worker-dock-list">
        {members.map(member => <WorkerRow key={member.key} member={member} current={member.sessionId === currentId}
          session={member.sessionId ? sessions[member.sessionId] : undefined} peek={member.sessionId ? peeks[member.sessionId] : undefined}
          onOpen={() => openWorker(member)} />)}
      </ul> : <p className="worker-dock-empty">{t("team.empty")}</p>}
      {view ? <TeamHeader view={view} /> : null}
    </div> : null}
    <button ref={pill} type="button" className="worker-dock-pill" aria-expanded={open !== false} aria-controls={open ? listId : undefined}
      aria-label={t("team.dock", { counts: text })}
      onClick={() => { clearTimeout(timer.current); setOpen(o => o === "pinned" ? false : "pinned"); }}
      onKeyDown={e => {
        if (!open || (e.key !== "ArrowDown" && e.key !== "ArrowUp")) return;
        e.preventDefault();
        rowButtons()[0]?.focus();
      }}>
      <StateGlyph visual={worst} />
      <span className="worker-dock-pill-text">{text}</span>
      <Icon name="chevron-up" size={12} />
    </button>
  </div>;
}
