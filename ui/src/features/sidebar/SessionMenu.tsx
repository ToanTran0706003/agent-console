import { useEffect, useMemo, useRef, useState } from "react";
import type { Session } from "../../bindings/Session";
import type { SessionState } from "../../bindings/SessionState";
import type { WorkStatus } from "../../bindings/WorkStatus";
import { t, useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { useUi } from "../../state/ui";
import { useLedger } from "../../state/ledger";
import { signInAgainFor } from "../../state/accounts";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { BUSY, SleepConfirm } from "./SleepConfirm";
import { flash } from "../../ui/flash";
import { Menu, type MenuItem } from "../../ui/Menu";
import { StopLeadDialog, sleepLead } from "../team/StopLeadDialog";
import { DeleteSessionDialog } from "./DeleteSessionDialog";
import { EditDetails } from "./EditDetails";
import { workStatusKey } from "./status";
import { invalidate, outcomeText } from "../hosts/LostSessions";
import { isTmuxTerminal, requestClearHistory } from "../terminal/tmux";

const WORK_STATUSES: WorkStatus[] = ["todo", "in_progress", "in_review", "done"];
/** A session can be put to sleep while it has a process, and woken once that has ended on purpose or by itself. Error and Done have neither. */
export const CAN_SLEEP: SessionState[] = ["starting", "working", "needs_permission", "waiting_input"];
const CAN_WAKE: SessionState[] = ["sleeping", "exited"];
/** A turn is in flight: sleeping now stops it. */

/** The workers that stopping the team ends (S-TEAM-9): the lead's own worker sessions that can be put to sleep. A queued worker is no session yet. */
export function runningWorkers(byId: Record<string, Session>, leadId: string): Session[] {
  return Object.values(byId).filter(s => s.team?.role === "worker" && s.team.lead_id === leadId && CAN_SLEEP.includes(s.state));
}

export function copySessionText(text: string): void {
  if (!navigator.clipboard) {
    flash(text);
    return;
  }
  void navigator.clipboard.writeText(text).then(
    () => flash(t("session.copied", { text })),
    () => flash(text),
  );
}

/**
 * The right-click menu of a session card (S-SB-7), opened at (x, y) and closed with `onClose`. Edit details… and
 * Delete… leave the menu and open their own dialog, which takes over until it closes; only then is `onClose` called.
 */
export function SessionMenu(props: { session: Session; x: number; y: number; onClose(): void }) {
  const { session, x, y, onClose } = props;
  const t = useT();
  const api = useApi();
  const [menuOpen, setMenuOpen] = useState(true);
  const [dialog, setDialog] = useState<"edit" | "delete" | "sleep" | "stop" | null>(null);
  const general = useSettings(s => s.settings?.general) ?? SETTINGS_BLOCK_DEFAULTS.general;
  const workers = useSessions(s => runningWorkers(s.byId, session.id).length);
  // the question about the workers goes with the Sleep item: once the lead can no longer sleep, it is gone
  const state = useSessions(s => s.byId[session.id]?.state ?? session.state);
  useEffect(() => { if (dialog === "stop" && !CAN_SLEEP.includes(state)) onClose(); }, [dialog, state]);
  // an item that opens a dialog closes the menu, but the menu's owner must not be told yet
  const opening = useRef(false);
  // the card the menu belongs to: Esc gives the focus back to it
  const card = useMemo(() => [...document.querySelectorAll<HTMLElement>("[data-session-id]")].find(el => el.dataset.sessionId === session.id), [session.id]);

  // S-UB-2: Bỏ qua hides a lost session from the list, but its card keeps Khôi phục. A team's entry restores as a team.
  const [lost, setLost] = useState(false);
  useEffect(() => {
    let live = true;
    void api.lostList(true).then(rows => { if (live) setLost(rows.some(e => e.sessionId === session.id && !e.teamLeadId)); }, () => {});
    return () => { live = false; };
  }, [api, session.id]);
  // S-AC-17: a wake refused for a signed-out account offers its Sign in again
  const fail = (e: unknown) => {
    const said = describeError(e);
    flash(said, signInAgainFor(said, session.agent));
  };
  const branch = session.worktree?.branch;

  const items: MenuItem[] = [
    { kind: "head", label: session.title },
    {
      kind: "item",
      label: session.unread ? t("session.markRead") : t("session.markUnread"),
      icon: "eye",
      onSelect: () => void (session.unread ? api.sessionMarkRead(session.id) : api.sessionMarkUnread(session.id)).catch(fail),
    },
    {
      kind: "item",
      label: t("session.editDetails"),
      icon: "sliders",
      onSelect: () => {
        opening.current = true;
        setDialog("edit");
      },
    },
    {
      kind: "item",
      label: session.pinned ? t("session.unpin") : t("session.pin"),
      icon: "pin",
      onSelect: () => void api.sessionUpdate(session.id, { pinned: !session.pinned }).catch(fail),
    },
    { kind: "sep" },
    { kind: "head", label: t("session.moveToStatus") },
    ...WORK_STATUSES.map(
      (status): MenuItem => ({
        kind: "item",
        label: t(workStatusKey(status)),
        checked: session.work_status === status,
        onSelect: () => void api.sessionUpdate(session.id, { work_status: status }).then(async updated => {
          if (status !== "done" || !updated.ticket) return;
          await useLedger.getState().load(api);
          if (useLedger.getState().badges[session.id]?.not_logged) useLedger.getState().openReview(session.id);
        }).catch(fail),
      }),
    ),
    { kind: "sep" },
    ...(general.open_in.length
      ? general.open_in.map((app): MenuItem => ({ kind: "item", label: t("session.openInApp", { app: app.label }), icon: "external-link", onSelect: () => void api.openIn(app.id, session.cwd).catch(fail) }))
      : [{ kind: "item", label: t("session.openInCode"), icon: "external-link", onSelect: () => void api.openInEditor(session.cwd).catch(fail) } satisfies MenuItem]),
    { kind: "item", label: t("session.copyPath"), icon: "copy", onSelect: () => copySessionText(session.cwd) },
    ...(branch ? [{ kind: "item", label: t("session.copyBranch"), icon: "branch", onSelect: () => copySessionText(branch) } satisfies MenuItem] : []),
    // S-UB-12: the first of two presses; the terminal shows the second (its bar, or Ctrl K).
    ...(isTmuxTerminal(session) ? [{ kind: "item", label: t("ub24.clearMenu"), icon: "x", onSelect: () => {
      useUi.getState().openSession(session.id);
      requestAnimationFrame(() => requestClearHistory(session.id));
    } } satisfies MenuItem] : []),
    {
      kind: "item",
      label: t("session.newChild"),
      icon: "plus",
      onSelect: () => useUi.getState().openCreate({ projectId: session.project_id, parentId: session.id }),
    },
    { kind: "sep" },
    ...(CAN_SLEEP.includes(session.state)
      ? [{ kind: "item", label: t("menu.sleep"), icon: "moon", onSelect: () => {
          // S-TEAM-9: a lead with running workers asks about them, and that one question replaces the next
          if (workers > 0) { opening.current = true; setDialog("stop"); }
          // S-SE-10: stopping a turn in flight asks first (Settings › General), an idle agent sleeps at once
          else if (general.confirm_close_running && BUSY.includes(session.state)) { opening.current = true; setDialog("sleep"); }
          else void api.sessionSleep(session.id).catch(fail);
        } } satisfies MenuItem]
      : CAN_WAKE.includes(session.state)
        ? [{ kind: "item", label: t("menu.wake"), icon: "play", onSelect: () => void api.sessionWake(session.id).catch(fail) } satisfies MenuItem]
        : []),
    ...(lost
      ? [{ kind: "item", label: t("ub21.restore"), icon: "play", onSelect: () => void api.lostRestore([session.id], false).then(([r]) => { if (r) flash(outcomeText(t, r.outcome)); invalidate(); }, fail) } satisfies MenuItem]
      : []),
    {
      kind: "item",
      label: t("session.delete"),
      icon: "trash",
      danger: true,
      onSelect: () => {
        if (!general.confirm_delete_worktree) {
          // S-SE-10: no dialog, so no "delete the branch too" either: the branch is kept. S-SB-7: a worktree with
          // local-only files is refused, and then the dialog opens to list them; so the menu waits for the answer.
          opening.current = true;
          void api.sessionDelete(session.id, false).then(
            () => { flash(t("session.deleted")); onClose(); },
            e => {
              if (describeError(e).code === "worktree_has_local_files") setDialog("delete");
              else { fail(e); onClose(); }
            },
          );
          return;
        }
        opening.current = true;
        setDialog("delete");
      },
    },
  ];

  return (
    <>
      {menuOpen ? (
        <Menu
          label={session.title}
          items={items}
          point={{ x, y }}
          anchor={card}
          onClose={() => {
            setMenuOpen(false);
            if (!opening.current) onClose();
          }}
        />
      ) : null}
      {dialog === "edit" ? <EditDetails session={session} onClose={onClose} /> : null}
      {dialog === "delete" ? <DeleteSessionDialog session={session} onClose={onClose} /> : null}
      {dialog === "sleep" ? <SleepConfirm onClose={onClose} onConfirm={() => { void api.sessionSleep(session.id).catch(fail); }} /> : null}
      {dialog === "stop" ? <StopLeadDialog n={workers} onClose={onClose} onChoose={stopWorkers => { void sleepLead(api, session.id, stopWorkers).catch(fail); }} /> : null}
    </>
  );
}
