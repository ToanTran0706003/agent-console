import { useEffect, useRef, useState } from "react";
import type { ArchiveFailure } from "../bindings/ArchiveFailure";
import type { DeletePreview } from "../bindings/DeletePreview";
import type { Session } from "../bindings/Session";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { archiveErrorText, describeError, type DescribedError } from "../ipc/errorText";
import { flash } from "../ui/flash";
import { Icon } from "../ui/Icon";
import { Modal } from "../ui/Modal";

const samePaths = (a: string[], b: string[]) => a.length === b.length && a.every((path, i) => path === b[i]);

function localFilesChanged(before: DeletePreview, after: DeletePreview) {
  const a = before.local_files;
  const b = after.local_files;
  return a.total !== b.total || a.complete !== b.complete || !samePaths(a.paths, b.paths);
}

function FileList({ paths, total }: { paths: string[]; total: number }) {
  const t = useT();
  return <>
    {paths.length > 0 && <ul className="delete-session-files" tabIndex={0}>
      {paths.map(path => <li key={path}><bdi title={path}>{path}</bdi></li>)}
    </ul>}
    {total > paths.length && <p>{t("m32t03.more", { count: total - paths.length })}</p>}
  </>;
}

type Review = { preview?: DeletePreview; checking: boolean; error?: DescribedError };

export function DeleteSession({ session, shared, close }: { session: Session; shared: boolean; close: () => void }) {
  const api = useApi();
  const t = useT();
  const tree = session.worktree;
  const hasTree = tree !== null;
  const goes = hasTree && !shared;
  const [review, setReview] = useState<Review>({ checking: hasTree });
  const [round, setRound] = useState(0);
  const [branch, setBranch] = useState(false);
  const [acknowledged, acknowledge] = useState(false);
  const [changed, setChanged] = useState<"local" | "worktree">();
  const [error, setError] = useState<DescribedError>();
  const [busy, setBusy] = useState(false);
  const [waiver, setWaiver] = useState<ArchiveFailure>();
  const submitting = useRef(false);
  const live = useRef(false);
  const pendingKey = `ac.deletePending.${session.id}`;
  const [incomplete, setIncomplete] = useState(() => {
    try { return localStorage.getItem(pendingKey) === "1"; } catch { return false; }
  });
  const preview = review.preview;
  const archiveFailure = preview?.archive_failure;
  const archiveBlocked = !!archiveFailure || error?.code === "archive_failed";
  const cleanupPreview = review.error?.code === "worktree_cleanup_pending";
  const cleanupPending = cleanupPreview || error?.code === "worktree_cleanup_pending";
  const keptFolder = preview?.broken ? tree?.path : undefined;
  const local = preview && !preview.broken && (preview.local_files.total > 0 || !preview.local_files.complete)
    ? preview.local_files : undefined;
  const ready = !busy && !archiveBlocked && (!tree || (!review.checking &&
    (cleanupPreview || (!!preview && !review.error && (!local || acknowledged)))));
  const label = t(tree ? "look13.deleteSession" : "look13.removeSession");

  useEffect(() => {
    live.current = true;
    return () => { live.current = false; };
  }, []);

  useEffect(() => {
    if (!hasTree) return;
    let active = true;
    void api.sessionDeletePreview(session.id).then(
      result => { if (active) setReview({ preview: result, checking: false }); },
      cause => { if (active) setReview({ checking: false, error: describeError(cause) }); },
    );
    return () => { active = false; };
  }, [api, hasTree, round, session.id]);

  function reload() {
    acknowledge(false);
    setReview(previous => ({ preview: previous.preview, checking: true }));
    setRound(n => n + 1);
  }

  // Keep the legacy retry message across reloads. The core owns the actual deletion state.
  function rememberPending(pending: boolean) {
    try {
      if (pending) localStorage.setItem(pendingKey, "1");
      else localStorage.removeItem(pendingKey);
    } catch { /* Storage may be unavailable. */ }
  }

  async function remove(confirmedWaiver?: ArchiveFailure) {
    if (busy || submitting.current || (!confirmedWaiver && !ready)) return;
    submitting.current = true;
    setBusy(true);
    setError(undefined);
    try {
      if (!confirmedWaiver && tree) {
        let current: DeletePreview | undefined;
        try { current = await api.sessionDeletePreview(session.id); }
        catch (cause) {
          const failure = describeError(cause);
          if (!cleanupPreview || failure.code !== "worktree_cleanup_pending") {
            if (live.current) {
              acknowledge(false);
              setReview({ checking: false, error: failure });
            }
            return;
          }
        }
        if (!live.current) return;
        if (current) {
          if (!preview || current.archive_failure) {
            setReview({ preview: current, checking: false });
            return;
          }
          const changedFiles = localFilesChanged(preview, current);
          const changedWorktree = preview.broken !== current.broken || (current.uncommitted_total > 0 &&
            (preview.uncommitted_total !== current.uncommitted_total || !samePaths(preview.uncommitted, current.uncommitted)));
          if (changedFiles || changedWorktree) {
            acknowledge(false);
            if (preview.broken !== current.broken) setBranch(false);
            setChanged(changedWorktree ? "worktree" : "local");
            setReview({ preview: current, checking: false });
            return;
          }
        }
      }
      const wantBranch = !confirmedWaiver && goes && !cleanupPreview && !keptFolder && branch;
      rememberPending(true);
      const result = confirmedWaiver
        ? await api.deletionWaiveArchive(confirmedWaiver.job_id, confirmedWaiver.attempt)
        : await api.sessionDeleteReviewed(session.id, wantBranch, local, wantBranch ? preview?.branch_proof : undefined);
      rememberPending(false);
      const reason = result.branch_kept;
      if (keptFolder) {
        flash(t("m32t04.folderKept", { path: keptFolder }));
      } else if (reason) {
        flash(t("m33.branchKept", { reason: t(reason === "BranchChanged" ? "m33.branchChanged" : "m33.mergeUnproved") }));
      } else if (wantBranch && !result.branch_deleted) {
        flash(`${t("session.deleted")}. ${t("session.branchKept")}`);
      } else {
        flash(t("session.deleted"));
      }
      close();
    } catch (cause) {
      const failure = describeError(cause);
      const localRefusal = failure.code === "worktree_has_local_files";
      const unsafeWorktree = localRefusal || failure.code === "worktree_dirty";
      if (!incomplete && unsafeWorktree) rememberPending(false);
      if (!live.current) return;
      setWaiver(undefined);
      setError(failure);
      if (!unsafeWorktree) setIncomplete(true);
      if (localRefusal) setChanged("local");
      if (tree) reload();
    } finally {
      submitting.current = false;
      if (live.current) setBusy(false);
    }
  }

  if (waiver) return <Modal key="archive-waiver" title={t("m33.archiveWaive")} size="confirm" closeDisabled={busy}
    onClose={() => { if (!submitting.current) setWaiver(undefined); }}
    description={t("m33.archiveWaiveDetail")}
    footer={<>
      <button type="button" className="btn btn-outline" autoFocus disabled={busy}
        onClick={() => setWaiver(undefined)}>{t("common.cancel")}</button>
      <button type="button" className="btn btn-destructive" disabled={busy} aria-busy={busy} onClick={() => void remove(waiver)}>
        <Icon name="trash" size={16} />{busy ? t("next.delete.pending") : label}
      </button>
    </>}>
    <p className="modal-error">{archiveErrorText(waiver.error)}</p>
    {waiver.delete_branch && tree && <p className="modal-description">{t("session.deleteBranch", { branch: tree.branch })}</p>}
  </Modal>;
  return <Modal key="delete-session" title={tree ? label : t("session.removeTitle")} size="list" closeDisabled={busy}
    onClose={() => { if (!submitting.current) close(); }}
    description={shared ? t("wtcard27.deleteText", { title: session.title })
      : keptFolder ? t("m32t04.brokenText", { path: keptFolder })
      : t(tree ? "look13.deleteText" : "session.removeText", { title: session.title, path: session.cwd })}
    footer={<>
      <button type="button" className="btn btn-outline" autoFocus disabled={busy}
        onClick={() => { if (!submitting.current) close(); }}>{t("common.cancel")}</button>
      <button type="button" className="btn btn-destructive" disabled={!ready} aria-busy={busy} onClick={() => void remove()}>
        <Icon name="trash" size={16} />{busy ? t("next.delete.pending") : label}
      </button>
    </>}>
    <div className="delete-session" aria-busy={review.checking}>
      {review.checking && !preview && <p role="status">{t("m32t03.checking")}</p>}
      {goes && preview && !preview.broken && !cleanupPending && <label className="delete-session-option">
        <input type="checkbox" className="checkbox" checked={archiveFailure?.delete_branch ?? branch} disabled={busy || review.checking || archiveBlocked} onChange={e => setBranch(e.target.checked)} />
        <span title={tree.branch}>{t("session.deleteBranch", { branch: tree.branch })}</span>
      </label>}
      {preview && !preview.broken && preview.uncommitted_total > 0 && <section className="delete-session-loss">
        <p>{t("m32t05.uncommitted", { count: preview.uncommitted_total })}</p>
        <FileList paths={preview.uncommitted} total={preview.uncommitted_total} />
      </section>}
      {local && <section className="delete-session-loss">
        <p>{t("m32t03.title", { count: local.total })}</p>
        <FileList paths={local.paths} total={local.total} />
        {!local.complete && <p>{t("m32t03.moreUnknown", { count: 5000 })}</p>}
        <label className="delete-session-option">
          <input type="checkbox" className="checkbox" checked={acknowledged} disabled={busy || review.checking} onChange={e => acknowledge(e.target.checked)} />
          {t("m32t03.confirm")}
        </label>
      </section>}
      {changed && <p role="status">{t(changed === "local" ? "m32t03.changed" : "next.delete.changed")}</p>}
      {(review.error || error || incomplete || archiveBlocked) && <div className="delete-session-error" role="alert">
        {cleanupPending && tree && <>
          <p>{t("m33.leftoverPending")}</p>
          <p className="modal-description"><bdi>{tree.path}</bdi></p>
        </>}
        {archiveBlocked && <>
          <p>{t("m33.archiveFailed")}</p>
          {archiveFailure && <>
            <p>{archiveErrorText(archiveFailure.error)}</p>
            <button type="button" className="btn btn-outline" disabled={busy || review.checking || !!review.error}
              onClick={() => setWaiver(archiveFailure)}>{t("m33.archiveWaive")}</button>
          </>}
        </>}
        {review.error && !cleanupPreview && <>
          <p>{t("m32t03.checkFailed", { error: review.error.title })}</p>
          {review.error.detail !== review.error.title && <p>{review.error.detail}</p>}
          <button type="button" className="btn btn-outline" onClick={reload}>{t("next.frame.retry")}</button>
        </>}
        {error && error.code !== "archive_failed" && error.code !== "worktree_cleanup_pending" && <>
          <p>{error.title}</p>
          {error.detail !== error.title && <p>{error.detail}</p>}
        </>}
        {incomplete && !archiveBlocked && !cleanupPending && <p>{t("m33.deleteIncomplete")}</p>}
      </div>}
    </div>
  </Modal>;
}
