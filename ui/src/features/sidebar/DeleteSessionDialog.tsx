import { useEffect, useState } from "react";
import type { LocalOnlyFiles } from "../../bindings/LocalOnlyFiles";
import type { ArchiveError } from "../../bindings/ArchiveError";
import type { Session } from "../../bindings/Session";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { archiveErrorText, describeError } from "../../ipc/errorText";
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

/** How many of Git's ignored entries the core looks at before it says "maybe more" (`LIMITS.entries`, crates/ac-core/src/git/local_files.rs). */
const LOCAL_FILES_CHECKED = 5000;

/** A list the user has to see and tick before the worktree goes (S-SB-7): something found, or a look that stopped early. */
const hasLocalFiles = (files: LocalOnlyFiles | null): files is LocalOnlyFiles => files !== null && (files.total > 0 || !files.complete);

/**
 * The second step of deleting a session: the worktree folder that goes, and a box to delete its branch too (git only
 * does that when the branch is merged). When git refuses (the worktree has changes) the message is flashed and the
 * dialog stays. A session without a worktree (a folder project) is only taken out of the app, and one whose worktree
 * another agent uses keeps it (M27-T06b): the dialog says so and has no branch box.
 *
 * S-SB-7: git deletes the files it ignores with the worktree. The dialog lists the local-only ones (an edited `.env`, a
 * local database) and Delete waits for "Delete these files too"; the core refuses a list that changed since, and the
 * dialog then shows the new one. A worktree Git can no longer read (the repo moved, its Git link gone) is not touched:
 * the dialog says its folder stays, has no branch box, and the session alone goes. A worktree with uncommitted changes
 * lists them (the first 20, with the total); Delete stays enabled, since the agent may commit meanwhile and Git decides,
 * and Git's refusal shows the list as it is then instead of a flash.
 */
export function DeleteSessionDialog(props: { session: Session; onClose(): void; onDeleted?(): void }) {
  const { session, onClose, onDeleted } = props;
  const t = useT();
  const api = useApi();
  const [alsoBranch, setAlsoBranch] = useState(false);
  const [busy, setBusy] = useState(false);
  const worktree = session.worktree;
  const hasWorktree = worktree !== null;
  const stays = useWorktreeStays([session])(session);
  const goes = hasWorktree && !stays;
  // the core's last answer; it stays on screen while the list is asked again
  const [files, setFiles] = useState<LocalOnlyFiles | null>(null);
  const [broken, setBroken] = useState(false);
  const [uncommitted, setUncommitted] = useState<{ paths: string[]; total: number }>({ paths: [], total: 0 });
  const [checking, setChecking] = useState(hasWorktree);
  const [checkError, setCheckError] = useState<string | null>(null);
  const [archive, setArchive] = useState<{ error?: ArchiveError }>();
  const [cleanupPending, setCleanupPending] = useState(false);
  const [round, setRound] = useState(0);
  const [tick, setTick] = useState(false);
  const [changed, setChanged] = useState(false);
  const pendingKey = `ac.deletePending.${session.id}`;
  const [incomplete, setIncomplete] = useState(() => {
    try { return localStorage.getItem(pendingKey) === "1"; } catch { return false; }
  });

  // Remember an interrupted dialog across reloads. Core alone decides whether a deletion may resume.
  function rememberPending(pending: boolean) {
    try {
      if (pending) localStorage.setItem(pendingKey, "1");
      else localStorage.removeItem(pendingKey);
    } catch { /* Storage may be unavailable. Keep the in-window error and retry. */ }
  }

  useEffect(() => {
    if (!hasWorktree) return;
    let live = true;
    setChecking(true);
    api.sessionDeletePreview(session.id).then(
      preview => {
        if (!live) return;
        setFiles(preview.local_files);
        setBroken(preview.broken);
        setUncommitted({ paths: preview.uncommitted, total: preview.uncommitted_total });
        setCheckError(null);
        setArchive(preview.archive_failure);
        setCleanupPending(false);
        setChecking(false);
      },
      e => {
        if (!live) return;
        const error = describeError(e);
        const leftover = error.code === "worktree_cleanup_pending";
        setFiles(null);
        setBroken(false);
        setUncommitted({ paths: [], total: 0 });
        setCleanupPending(leftover);
        setCheckError(leftover ? null : error.title);
        setChecking(false);
      },
    );
    return () => { live = false; };
  }, [api, session.id, hasWorktree, round]);

  const listed = goes && !broken && hasLocalFiles(files) ? files : null;
  const changes = goes && !broken && uncommitted.total > 0 ? uncommitted : null;
  // the folder that stays when Git can no longer read the worktree
  const keptFolder = goes && broken ? worktree.path : null;

  async function remove() {
    if (busy || archive) return;
    setBusy(true);
    try {
      const wantBranch = worktree !== null && alsoBranch && keptFolder === null;
      rememberPending(true);
      const branchDeleted = await (listed ? api.sessionDelete(session.id, wantBranch, listed) : api.sessionDelete(session.id, wantBranch));
      rememberPending(false);
      flash(keptFolder !== null ? t("m32t04.folderKept", { path: keptFolder })
        : wantBranch && !branchDeleted ? `${t("session.deleted")}. ${t("session.branchKept")}` : t("session.deleted"));
      onDeleted?.();
      onClose();
    } catch (e) {
      setTick(false);
      const error = describeError(e);
      const code = error.code;
      if (!incomplete && (code === "worktree_has_local_files" || code === "worktree_dirty")) {
        rememberPending(false);
      } else {
        setIncomplete(true);
      }
      if (code === "archive_failed") {
        setArchive({});
        setRound(n => n + 1);
      } else if (code === "worktree_cleanup_pending") {
        setCleanupPending(true);
      } else if (code === "worktree_has_local_files") {
        // the files changed after the dialog asked (an agent wrote one): ask again and wait for a new tick
        setChanged(true);
        setRound(n => n + 1);
      } else if (code === "worktree_dirty" && goes) {
        // Git refused for uncommitted changes: show them as they are now instead of a flash
        setRound(n => n + 1);
      } else {
        flash(error, { kind: "error", persistent: true });
      }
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
        : keptFolder !== null ? t("m32t04.brokenText", { path: keptFolder })
        : worktree ? t("look13.deleteText", { title: session.title, path: session.cwd }) : t("session.removeText", { title: session.title, path: session.cwd })}
      footer={
        <>
          <button type="button" className="btn btn-outline" autoFocus disabled={busy} onClick={onClose}>
            {t("common.cancel")}
          </button>
          <button type="button" className="btn btn-destructive" disabled={busy || checking || !!archive || (listed !== null && !tick)} aria-busy={busy} onClick={() => void remove()}>
            <Icon name="trash" />
            {t(worktree ? "look13.deleteSession" : "look13.removeSession")}
          </button>
        </>
      }
    >
      {archive ? <div className="modal-error" role="alert">
        <p>{t("m33.archiveFailed")}</p>
        {archive.error && <p>{archiveErrorText(archive.error)}</p>}
      </div> : cleanupPending && worktree ? <div className="modal-error" role="alert">
        <p>{t("m33.leftoverPending")}<br /><bdi>{worktree.path}</bdi></p>
      </div> : incomplete ? <p className="modal-error">{t("m33.deleteIncomplete")}</p> : null}
      {goes && checking && files === null ? <p className="modal-description">{t("m32t03.checking")}</p> : null}
      {goes && !checking && checkError !== null ? <p className="modal-error">{t("m32t03.checkFailed", { error: checkError })}</p> : null}
      {changes ? (
        <>
          <p className="modal-description">{t("m32t05.uncommitted", { count: changes.total })}</p>
          <ul className="session-delete-files">
            {changes.paths.map(path => <li key={path}>{path}</li>)}
          </ul>
          {changes.total > changes.paths.length ? <p className="modal-description">{t("m32t03.more", { count: changes.total - changes.paths.length })}</p> : null}
        </>
      ) : null}
      {listed ? (
        <>
          {changed ? <p className="modal-error" role="status">{t("m32t03.changed")}</p> : null}
          <p className="modal-description">{t("m32t03.title", { count: listed.total })}</p>
          <ul className="session-delete-files">
            {listed.paths.map(path => <li key={path}>{path}</li>)}
          </ul>
          {listed.total > listed.paths.length ? <p className="modal-description">{t("m32t03.more", { count: listed.total - listed.paths.length })}</p> : null}
          {!listed.complete ? <p className="modal-description">{t("m32t03.moreUnknown", { count: LOCAL_FILES_CHECKED })}</p> : null}
          <label className="modal-check">
            <input type="checkbox" className="checkbox" checked={tick} disabled={busy || checking} onChange={e => setTick(e.target.checked)} />
            {t("m32t03.confirm")}
          </label>
        </>
      ) : null}
      {worktree && !stays && keptFolder === null ? (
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
