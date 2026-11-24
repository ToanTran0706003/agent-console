import { useId, useRef, useState } from "react";
import type { PermissionDecision } from "../../bindings/PermissionDecision";
import type { Session } from "../../bindings/Session";
import type { SessionPeek } from "../../bindings/SessionPeek";
import { locales, useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import { Icon, type IconName } from "../../ui/Icon";
import { noticeText, type TaskBlock } from "../chat/group";
import type { Member } from "./members";

const icons: Record<Member["status"], IconName> = { running: "activity", waiting: "clock", needs: "hand", done: "check", failed: "alert", stopped: "stop", queued: "clock" };

export type ActionKind = "failed" | "resume" | "permission" | "codex" | "trust";

/** The line a terminal worker's tile shows instead of buttons: it is answered in its terminal, which the tile's own button opens. */
const notes: Partial<Record<ActionKind, string>> = { codex: "team.codexOpenBig", trust: "team.trustOpen" };

/**
 * What a worker's tile offers besides being opened: a failed worker is retried, switched or skipped, one the app closed
 * resumes, and a permission it asks is answered. Everything else (running, done, stopped by you) has no buttons.
 * A terminal worker that needs you is answered in its terminal, so its tile says to open it (`notes`) instead: `trust` for
 * the folder trust notice of either agent, which comes first; `codex` for every ask of a worker that is not Claude, and for
 * any worker whose newest notice says the core could not tell it was ready (`notice.team_open_terminal`: the app sends no
 * key to a terminal). Only a Claude terminal worker's request is still answered inline. A notice stays in the transcript
 * for good: both hold only while the worker needs you.
 */
export function actionKind(session: Session | undefined, peek: SessionPeek | undefined): ActionKind | null {
  if (session?.team?.role !== "worker") return null;
  if (session.state === "error") return "failed";
  if (session.state === "sleeping" && peek?.last_notice === "notice.team_app_closed") return "resume";
  if (session.state !== "needs_permission") return null;
  if (session.mode !== "terminal") return "permission";
  if (peek?.last_notice === "notice.team_trust") return "trust";
  return peek?.last_notice === "notice.team_open_terminal" || session.agent !== "claude" ? "codex" : "permission";
}

/**
 * The buttons of a worker that needs a decision: the row under its tile or, for the worker in the big tile, the card above
 * its chat (`stage`, failed and resumable only: a permission is answered in the chat there, a terminal ask in the terminal).
 * One call at a time; a failure is flashed and leaves the buttons usable. They are `aria-disabled`, not `disabled`, so the
 * focus stays where it is. A terminal worker's tile has no buttons, only the line that says to open it (`noteId` names that
 * line for the tile's select button).
 */
export function WorkerActions({ member, session, peek, stage, noteId, onOpen, onDone }: {
  member: Member; session: Session | undefined; peek: SessionPeek | undefined; stage?: boolean; noteId?: string; onOpen?(): void; onDone?(): void;
}) {
  const t = useT();
  const api = useApi();
  const [busy, setBusy] = useState(false);
  const [sent, setSent] = useState<string | null>(null); // the permission request that was answered, until the peek moves on
  const calling = useRef(false);
  const box = useRef<HTMLDivElement>(null); // the row under the tile, or the card above the chat
  const kind = actionKind(session, peek);
  if (!session || !kind || (stage && kind !== "failed" && kind !== "resume")) return null;
  const note = notes[kind];
  if (note) return <div className="team-tile-actions"><p id={noteId} className="team-tile-ask">{t(note)}</p></div>;
  const pending = kind === "permission" ? peek?.pending_permission ?? null : null;
  const locked = busy || (pending !== null && pending.request_id === sent);
  const call = (run: () => Promise<unknown>, failed?: () => void) => {
    if (calling.current) return;
    calling.current = true;
    setBusy(true);
    const home = stage ? box.current : box.current?.parentElement; // the card, or the tile; read now, the row may be gone by then
    run().then(() => {
      // The focus goes home only while it is still where the press left it (lost with the button, or in this tile or card):
      // never taken from the message box, or from another tile, the user has moved to meanwhile.
      const at = document.activeElement;
      if (!at || at === document.body || home?.contains(at)) onDone?.();
    }, e => { failed?.(); flash(describeError(e)); }).finally(() => { calling.current = false; setBusy(false); });
  };
  const button = (action: string, onClick: () => void) => (
    <button type="button" className="btn btn-outline btn-xs" aria-label={t("team.actionFor", { action, worker: member.label })} title={action}
      aria-disabled={locked || undefined} onClick={() => { if (!locked) onClick(); }}><span>{action}</span></button>
  );
  // An answer goes to the request the peek showed: a stale peek can only name a request that is already answered.
  const answer = (decision: PermissionDecision) => {
    if (!pending) return;
    setSent(pending.request_id);
    call(() => api.sessionPermission(session.id, pending.request_id, decision), () => setSent(null));
  };
  const other = session.agent === "claude" ? "codex" : "claude";
  const buttons = kind === "failed" ? <>
    {button(t("team.retry"), () => call(() => api.teamWorkerRetry(session.id, null)))}
    {button(t("team.switchTo", { agent: t(`agent.${other}`) }), () => call(() => api.teamWorkerRetry(session.id, other)))}
    {button(t("team.skip"), () => call(() => api.sessionSleep(session.id)))}
  </> : kind === "resume" ? button(t("team.resume"), () => call(() => api.teamWorkerRetry(session.id, null)))
    // Allow only when the peek says this request is not risky; no peek (yet) is as risky as a risky one. Deny is never dangerous.
    : <>
      {pending && !pending.risky ? button(t("perm.allow"), () => answer({ type: "allow" })) : button(t("team.openToConfirm"), () => onOpen?.())}
      {pending ? button(t("perm.deny"), () => answer({ type: "deny", reason: null })) : null}
    </>;
  if (!stage) return <div ref={box} className={`team-tile-actions${kind === "permission" ? "" : " team-decision"}`}>{buttons}</div>;
  return <div ref={box} className="team-decision team-decision-stage" role="group" aria-label={member.label} data-kind={kind}>
    <span className="team-decision-text">{`${member.label} · ${kind === "failed" ? t("team.status.failed") : t("notice.team_app_closed")}`}</span>
    {buttons}
  </div>;
}

const lines = (text: string) => text.split(/\r?\n/);

/**
 * One member of the meeting. The tile is a group with ONE button that selects it (number, head, feed, time) and, beside it,
 * the row of buttons a worker may need: a button never holds another button. A queued worker has no session to open, so its
 * button stays in the tab order but does nothing.
 */
export function TeamTile({ member, index, peek, task, session, updatedAt, onSelect }: {
  member: Member; index: number; peek?: SessionPeek; task?: TaskBlock; session?: Session; updatedAt?: string; onSelect(): void;
}) {
  const t = useT();
  const language = useUi(s => s.language);
  const select = useRef<HTMLButtonElement>(null);
  const reason = useId();
  const noteId = useId();
  const queued = member.queued;
  const kind = actionKind(session, peek);
  const label = member.kind === "lead" ? t("team.lead") : member.kind === "subagent" && member.label === "team.subagent" ? t("team.subagent") : member.label;
  const status = t(`team.status.${member.status}`);
  const pending = peek?.pending_permission;
  const feed = task ? task.steps.slice(-3).map(step => [step.tool, step.text].filter(Boolean).join(" "))
    : kind === "resume" ? [t("notice.team_app_closed")]
    : member.status === "failed" && peek?.last_error ? lines(noticeText(peek.last_error, t)).slice(0, 3)
    : lines(pending ? `${pending.tool} ${pending.input_summary}` : peek?.last_agent_text ?? "").slice(-3);
  const time = updatedAt && !Number.isNaN(Date.parse(updatedAt))
    ? new Intl.DateTimeFormat(locales[language], { hour: "2-digit", minute: "2-digit", hourCycle: "h23" }).format(new Date(updatedAt)) : null;
  const position = queued ? t("team.queuedAt", { n: queued.position }) : null;
  return <div role="group" aria-label={`${label} ${member.title}`} data-status={member.status}
    className={`team-tile${member.needsYou ? " needs-you" : ""}${kind ? " has-actions" : ""}`}>
    <button ref={select} type="button" className="team-tile-select" data-member-key={member.key}
      aria-label={`${label} ${member.title} ${position ?? status}`} aria-disabled={queued ? "true" : undefined}
      aria-describedby={queued ? reason : kind && notes[kind] ? noteId : undefined} onClick={queued ? undefined : onSelect}>
      <span className="team-chip-number" aria-hidden="true">{index + 1}</span>
      <span className="team-tile-head">
        <span className="team-avatar"><Icon name={member.kind === "subagent" ? "bot" : member.kind === "lead" ? "users" : "terminal"} size={20} /></span>
        <span className="team-tile-name"><strong>{label}</strong><span title={member.title}>{member.title}</span></span>
        <span className="badge badge-secondary team-status"><Icon name={member.needsYou ? "hand" : icons[member.status]} size={12} /><span>{status}</span></span>
      </span>
      <span className="team-tile-feed">
        {queued ? <>
          <span className="team-queue-position" title={position ?? undefined}>{position}</span>
          <span id={reason} className="team-queue-reason" title={t(`team.queue.${queued.reason}`)}>{t(`team.queue.${queued.reason}`)}</span>
        </> : feed.map((line, i) => <span key={i} title={line}>{line}</span>)}
      </span>
      <span className="team-tile-foot">{time ? <time dateTime={updatedAt}>{time}</time> : null}</span>
    </button>
    <WorkerActions member={member} session={session} peek={peek} noteId={noteId} onOpen={onSelect} onDone={() => select.current?.focus()} />
  </div>;
}
