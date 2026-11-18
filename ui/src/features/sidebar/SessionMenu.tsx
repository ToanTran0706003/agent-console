import { useMemo, useRef, useState } from "react";
import type { Session } from "../../bindings/Session";
import type { SessionState } from "../../bindings/SessionState";
import type { WorkStatus } from "../../bindings/WorkStatus";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useUi } from "../../state/ui";
import { useLedger } from "../../state/ledger";
import { useSettings } from "../../state/settings";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { Modal } from "../../ui/Modal";
import { flash } from "../../ui/flash";
import { Menu, type MenuItem } from "../../ui/Menu";
import { DeleteSessionDialog } from "./DeleteSessionDialog";
import { EditDetails } from "./EditDetails";
import { workStatusKey } from "./status";

const WORK_STATUSES: WorkStatus[] = ["todo", "in_progress", "in_review", "done"];
/** A session can be put to sleep while it has a process, and woken once that has ended on purpose or by itself. Error and Done have neither. */
export const CAN_SLEEP: SessionState[] = ["starting", "working", "needs_permission", "waiting_input"];
const CAN_WAKE: SessionState[] = ["sleeping", "exited"];
/** A turn is in flight: sleeping now stops it. */
const BUSY: SessionState[] = ["starting", "working", "needs_permission"];

/**
 * The right-click menu of a session card (S-SB-7), opened at (x, y) and closed with `onClose`. Edit details… and
 * Delete… leave the menu and open their own dialog, which takes over until it closes; only then is `onClose` called.
 */
export function SessionMenu(props: { session: Session; x: number; y: number; onClose(): void }) {
  const { session, x, y, onClose } = props;
  const t = useT();
  const api = useApi();
  const [menuOpen, setMenuOpen] = useState(true);
  const [dialog, setDialog] = useState<"edit" | "delete" | "sleep" | null>(null);
  const general = useSettings(s => s.settings?.general) ?? SETTINGS_BLOCK_DEFAULTS.general;
  // an item that opens a dialog closes the menu, but the menu's owner must not be told yet
  const opening = useRef(false);
  // the card the menu belongs to: Esc gives the focus back to it
  const card = useMemo(() => [...document.querySelectorAll<HTMLElement>("[data-session-id]")].find(el => el.dataset.sessionId === session.id), [session.id]);

  const fail = (e: unknown) => flash(errorText(e));
  const copy = (text: string) => {
    if (!navigator.clipboard) return flash(text);
    navigator.clipboard.writeText(text).then(
      () => flash(t("session.copied", { text })),
      () => flash(text),
    );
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
    { kind: "item", label: t("session.copyPath"), icon: "copy", onSelect: () => copy(session.cwd) },
    ...(branch ? [{ kind: "item", label: t("session.copyBranch"), icon: "branch", onSelect: () => copy(branch) } satisfies MenuItem] : []),
    {
      kind: "item",
      label: t("session.newChild"),
      icon: "plus",
      onSelect: () => useUi.getState().openCreate({ projectId: session.project_id, parentId: session.id }),
    },
    { kind: "sep" },
    ...(CAN_SLEEP.includes(session.state)
      ? [{ kind: "item", label: t("menu.sleep"), icon: "moon", onSelect: () => {
          // S-SE-10: stopping a turn in flight asks first (Settings › General), an idle agent sleeps at once
          if (general.confirm_close_running && BUSY.includes(session.state)) { opening.current = true; setDialog("sleep"); }
          else void api.sessionSleep(session.id).catch(fail);
        } } satisfies MenuItem]
      : CAN_WAKE.includes(session.state)
        ? [{ kind: "item", label: t("menu.wake"), icon: "play", onSelect: () => void api.sessionWake(session.id).catch(fail) } satisfies MenuItem]
        : []),
    {
      kind: "item",
      label: t("session.delete"),
      icon: "trash",
      danger: true,
      onSelect: () => {
        if (!general.confirm_delete_worktree) {
          // S-SE-10: no dialog, so no "delete the branch too" either: the branch is kept
          void api.sessionDelete(session.id, false).then(() => flash(t("session.deleted")), fail);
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
      {dialog === "sleep" ? (
        <Modal title={t("session.sleepRunningTitle")} description={t("session.sleepRunningText")} onClose={onClose} size="confirm" closeLabel={t("common.close")} footer={<>
          <button type="button" className="btn btn-outline" autoFocus onClick={onClose}>{t("common.cancel")}</button>
          <button type="button" className="btn btn-destructive" onClick={() => { void api.sessionSleep(session.id).catch(fail); onClose(); }}>{t("session.sleepRunningConfirm")}</button>
        </>}>{null}</Modal>
      ) : null}
    </>
  );
}
