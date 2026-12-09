import { useState } from "react";
import type { Session } from "../../bindings/Session";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { useSessions } from "../../state/sessions";
import { flash } from "../../ui/flash";
import { Modal } from "../../ui/Modal";
import { Icon } from "../../ui/Icon";

/**
 * Whether the core keeps a session's worktree, as far as this window knows (M27-T06b): another loaded session uses it, and
 * is not being deleted too. The core keeps a worktree any other session uses (crates/ac-core/src/db/sessions.rs:224-235),
 * so a wrong guess only says less than happens.
 */
function useWorktreeStays(deleting: Session[]): (session: Session) => boolean {
  const byId = useSessions(s => s.byId);
  const ids = new Set(deleting.map(s => s.id));
  const others = Object.values(byId).filter(s => !ids.has(s.id));
  return session => session.worktree !== null && others.some(s => s.worktree?.id === session.worktree!.id);
}

/**
 * The second step of deleting a session: the worktree folder that goes, and a box to delete its branch too (git only
 * does that when the branch is merged). When git refuses (the worktree has changes) the message is flashed and the
 * dialog stays, so nothing is lost. A session without a worktree (a folder project) is only taken out of the app, and one
 * whose worktree another agent uses keeps it (M27-T06b): the dialog says so and has no branch box.
 */
export function DeleteSessionDialog(props: { session: Session; onClose(): void; onDeleted?(): void }) {
  const { session, onClose, onDeleted } = props;
  const t = useT();
  const api = useApi();
  const [alsoBranch, setAlsoBranch] = useState(false);
  const [busy, setBusy] = useState(false);
  const worktree = session.worktree;
  const stays = useWorktreeStays([session])(session);

  async function remove() {
    if (busy) return;
    setBusy(true);
    try {
      const wantBranch = worktree !== null && alsoBranch;
      const branchDeleted = await api.sessionDelete(session.id, wantBranch);
      flash(wantBranch && !branchDeleted ? `${t("session.deleted")}. ${t("session.branchKept")}` : t("session.deleted"));
      onDeleted?.();
      onClose();
    } catch (e) {
      flash(describeError(e), { kind: "error", persistent: true });
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal
      title={worktree ? t("look13.deleteSession") : t("session.removeTitle")}
      onClose={onClose}
      closeDisabled={busy}
      size="confirm"
      closeLabel={t("common.close")}
      description={stays ? t("wtcard27.deleteText", { title: session.title })
        : worktree ? t("look13.deleteText", { title: session.title, path: session.cwd }) : t("session.removeText", { title: session.title, path: session.cwd })}
      footer={
        <>
          <button type="button" className="btn btn-outline" autoFocus disabled={busy} onClick={onClose}>
            {t("common.cancel")}
          </button>
          <button type="button" className="btn btn-destructive" disabled={busy} aria-busy={busy} onClick={() => void remove()}>
            <Icon name="trash" />
            {t(worktree ? "look13.deleteSession" : "look13.removeSession")}
          </button>
        </>
      }
    >
      {worktree && !stays ? (
        <label className="modal-check">
          <input type="checkbox" className="checkbox" checked={alsoBranch} disabled={busy} onChange={e => setAlsoBranch(e.target.checked)} />
          {t("session.deleteBranch", { branch: worktree.branch })}
        </label>
      ) : null}
    </Modal>
  );
}

export function BulkDeleteSessionDialog({ sessions, onClose, onDone }: {
  sessions: Session[];
  onClose(): void;
  onDone(deletedIds: string[]): void;
}) {
  const t = useT();
  const api = useApi();
  const [alsoBranch, setAlsoBranch] = useState(false);
  const [busy, setBusy] = useState(false);
  const title = t("sidebar.selection.deleteConfirm", { n: sessions.length });
  const shown = sessions.slice(0, 8);
  const extra = sessions.length - shown.length;
  const stays = useWorktreeStays(sessions);
  const kept = sessions.filter(stays).length;

  async function remove() {
    if (busy) return;
    setBusy(true);
    const results = await Promise.allSettled(sessions.map(async session => {
      const wantBranch = session.worktree !== null && alsoBranch;
      const branchDeleted = await api.sessionDelete(session.id, wantBranch);
      return wantBranch && !branchDeleted;
    }));
    const failures = results.filter(result => result.status === "rejected");
    if (failures.length) {
      const error = describeError(failures[0]!.reason);
      flash({ ...error, title: t("sidebar.selection.failed", { n: failures.length, error: error.title }) }, { kind: "error", persistent: true });
    } else {
      const branchKept = results.some(result => result.status === "fulfilled" && result.value);
      flash(t("sidebar.selection.deleted", { n: results.length }), { kind: "success", body: branchKept ? t("sidebar.selection.branchKept") : undefined });
    }
    onDone(sessions.filter((_, i) => results[i]?.status === "fulfilled").map(session => session.id));
    onClose();
  }

  return (
    <Modal title={title} size="confirm" closeLabel={t("common.close")}
      onClose={() => { if (!busy) onClose(); }}
      description={t("sidebar.selection.deleteDescription")}
      footer={<>
        <button type="button" className="btn btn-outline" autoFocus disabled={busy} onClick={onClose}>{t("common.cancel")}</button>
        <button type="button" className="btn btn-destructive" disabled={busy} aria-busy={busy} onClick={() => void remove()}>
          <Icon name="trash" />{title}
        </button>
      </>}
    >
      <ul className="session-delete-list">
        {shown.map(session => <li key={session.id}>{session.title}</li>)}
      </ul>
      {extra > 0 && <p>{t("sidebar.selection.deleteMore", { n: extra })}</p>}
      {kept > 0 && <p>{t("wtcard27.bulkStays", { count: kept })}</p>}
      {sessions.some(session => session.worktree !== null && !stays(session)) && <label className="modal-check">
        <input type="checkbox" className="checkbox" checked={alsoBranch} disabled={busy} onChange={e => setAlsoBranch(e.target.checked)} />
        {t("sidebar.selection.deleteBranch")}
      </label>}
    </Modal>
  );
}
