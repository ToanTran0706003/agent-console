import { useState } from "react";
import type { Session } from "../../bindings/Session";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { flash } from "../../ui/flash";
import { Modal } from "../../ui/Modal";
import { Icon } from "../../ui/Icon";

/**
 * The second step of deleting a session: the worktree folder that goes, and a box to delete its branch too (git only
 * does that when the branch is merged). When git refuses (the worktree has changes) the message is flashed and the
 * dialog stays, so nothing is lost. A session without a worktree (a folder project) is only taken out of the app.
 */
export function DeleteSessionDialog(props: { session: Session; onClose(): void }) {
  const { session, onClose } = props;
  const t = useT();
  const api = useApi();
  const [alsoBranch, setAlsoBranch] = useState(false);
  const [busy, setBusy] = useState(false);
  const worktree = session.worktree;

  async function remove() {
    if (busy) return;
    setBusy(true);
    try {
      const wantBranch = worktree !== null && alsoBranch;
      const branchDeleted = await api.sessionDelete(session.id, wantBranch);
      flash(wantBranch && !branchDeleted ? `${t("session.deleted")}. ${t("session.branchKept")}` : t("session.deleted"));
      onClose();
    } catch (e) {
      flash(errorText(e), { kind: "error", persistent: true });
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal
      title={worktree ? t("session.deleteTitle") : t("session.removeTitle")}
      onClose={onClose}
      size="confirm"
      closeLabel={t("common.close")}
      description={worktree ? t("session.deleteText", { path: session.cwd }) : t("session.removeText", { title: session.title, path: session.cwd })}
      footer={
        <>
          <button type="button" className="btn btn-outline" autoFocus onClick={onClose}>
            {t("common.cancel")}
          </button>
          <button type="button" className="btn btn-destructive" disabled={busy} aria-busy={busy} onClick={() => void remove()}>
            <Icon name="trash" />
            {t("session.deleteConfirm")}
          </button>
        </>
      }
    >
      {worktree ? (
        <label className="modal-check">
          <input type="checkbox" className="checkbox" checked={alsoBranch} onChange={e => setAlsoBranch(e.target.checked)} />
          {t("session.deleteBranch", { branch: worktree.branch })}
        </label>
      ) : null}
    </Modal>
  );
}
