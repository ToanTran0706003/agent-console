import { useRef, useState } from "react";
import type { PermissionDecision } from "../../bindings/PermissionDecision";
import type { Session } from "../../bindings/Session";
import type { SessionPeek } from "../../bindings/SessionPeek";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { flash } from "../../ui/flash";
import type { Member } from "./members";

export type ActionKind = "failed" | "resume" | "permission" | "codex" | "trust";

/** The line a terminal worker's row shows instead of buttons: it is answered in its terminal, which opening the worker shows. */
export const notes: Partial<Record<ActionKind, string>> = { codex: "team.codexOpen", trust: "team.trustOpen" };

/**
 * What a worker offers besides being opened: a failed worker is retried, switched or skipped, one the app closed
 * resumes, and a permission it asks is answered. Everything else (running, done, stopped by you) has no buttons.
 * A terminal worker that needs you is answered in its terminal, so its row says to open it (`notes`) instead: `trust` for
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
 * The buttons of a worker that needs a decision: the row's in the worker list or, for the worker whose chat is open, the
 * card above its chat (`stage`, failed and resumable only: a permission is answered in the chat there, a terminal ask in
 * the terminal). One call at a time; a failure is flashed and leaves the buttons usable. They are `aria-disabled`, not
 * `disabled`, so the focus stays where it is. A terminal worker's row has no buttons, only the line that says to open it
 * (`noteId` names that line for the row's open button). A risky permission is never allowed here (S-TEAM-4): its button
 * opens the worker instead (`onOpen`).
 */
export function WorkerActions({ member, session, peek, stage, noteId, onOpen, onDone }: {
  member: Member; session: Session | undefined; peek: SessionPeek | undefined; stage?: boolean; noteId?: string; onOpen?(): void; onDone?(): void;
}) {
  const t = useT();
  const api = useApi();
  const [busy, setBusy] = useState(false);
  const [sent, setSent] = useState<string | null>(null); // the permission request that was answered, until the peek moves on
  const calling = useRef(false);
  const box = useRef<HTMLDivElement>(null); // the buttons in the row, or the card above the chat
  const kind = actionKind(session, peek);
  if (!session || !kind || (stage && kind !== "failed" && kind !== "resume")) return null;
  const note = notes[kind];
  if (note) return <div className="worker-actions"><p id={noteId} className="worker-ask">{t(note)}</p></div>;
  const pending = kind === "permission" ? peek?.pending_permission ?? null : null;
  const locked = busy || (pending !== null && pending.request_id === sent);
  const call = (run: () => Promise<unknown>, failed?: () => void) => {
    if (calling.current) return;
    calling.current = true;
    setBusy(true);
    const home = stage ? box.current : box.current?.parentElement; // the card, or the row; read now, the buttons may be gone by then
    run().then(() => {
      // The focus goes home only while it is still where the press left it (lost with the button, or in this row or card):
      // never taken from the message box, or from another row, the user has moved to meanwhile.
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
  if (!stage) return <div ref={box} className={`worker-actions${kind === "permission" ? "" : " team-decision"}`}>{buttons}</div>;
  return <div ref={box} className="team-decision team-decision-stage" role="group" aria-label={member.label} data-kind={kind}>
    <span className="team-decision-text">{`${member.label} · ${kind === "failed" ? t("team.status.failed") : t("notice.team_app_closed")}`}</span>
    {buttons}
  </div>;
}
