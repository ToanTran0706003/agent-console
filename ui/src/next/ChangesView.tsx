import { useLayoutEffect, useRef, useState } from "react";
import type { CommitResult } from "../bindings/CommitResult";
import type { CommitReview } from "../bindings/CommitReview";
import type { GitFileStatus } from "../bindings/GitFileStatus";
import type { GitStatus } from "../bindings/GitStatus";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError, type DescribedError } from "../ipc/errorText";
import { useChanges } from "../state/changes";
import { useSessions } from "../state/sessions";
import { useSettingsBlock } from "./settings/useSettingsBlock";
import { flash } from "../ui/flash";
import { useUi } from "../state/ui";
import { Icon } from "../ui/Icon";
import { ErrorMessage, ErrorState } from "../ui/ErrorState";
import { Modal } from "../ui/Modal";
import { Menu } from "../ui/Menu";
import { Tooltip } from "../ui/Tooltip";
import { composing } from "../ui/hotkeys";
import { CommitBox } from "./CommitBox";
import { ChangesTree } from "./ChangesTree";
import { FileList } from "../features/changes/FileList";
import { groupFiles, isRemoteWorktree, reconcile, type Group } from "../features/changes/diff";
import { useSessionChanges } from "../features/changes/useSessionChanges";
import "../features/changes/changes.css";

function sameFiles(reviewed: GitFileStatus[], fresh: GitFileStatus[]) {
  if (reviewed.length !== fresh.length) return false;
  const byPath = new Map(fresh.map(file => [file.path, file]));
  return reviewed.every(file => {
    const current = byPath.get(file.path);
    return current?.index === file.index && current.worktree === file.worktree && current.renamed_from === file.renamed_from;
  });
}

type DiscardTarget = { group: Exclude<Group, "staged">; path?: string };
type DiscardReview = {
  owner: object;
  sessionId: string;
  branch: string;
  target: DiscardTarget;
  files: GitFileStatus[];
  stale?: boolean;
};
type CommitNotice =
  | { owner: object; kind: "changed" }
  | { owner: object; kind: "different"; review: CommitReview; result: CommitResult; undoOpen: boolean; undoError?: DescribedError };

function discardFiles(status: GitStatus, { group, path }: DiscardTarget) {
  const files = groupFiles(status)[group];
  return path === undefined ? files : files.filter(file => file.path === path);
}

/**
 * The Details pane's Changes tab (S-CG-1..4): the worktree's `git status` as Staged / Changes / Untracked, and a commit box
 * above the file groups. A row opens that file's diff in the main area (S-DT-3); the row of the open diff is marked. The status is
 * the session's shared one (state/changes.ts): local status loads while visible every two seconds and after file events;
 * remote status needs explicit refresh. Failed reads retain the last snapshot and mark it stale.
 */
export function ChangesView(props: { sessionId: string; stagedFirst?: boolean; legacy?: boolean }) {
  const { sessionId } = props;
  const t = useT();
  const api = useApi();
  const [sourceControl] = useSettingsBlock("source_control");
  const { status, error, loading, busy, commandFailed, writeIssue, stale } = useSessionChanges(sessionId);
  const remoteStatus = useSessions(s => Boolean(s.byId[sessionId] && s.byId[sessionId].host_id !== "local"));
  const remoteWorktree = useSessions(s => isRemoteWorktree(s.byId[sessionId]));
  const view = useRef<object | null>(null);
  useLayoutEffect(() => {
    view.current = {};
    return () => { view.current = null; };
  }, [api, sessionId]);
  const [commitNotice, setCommitNotice] = useState<CommitNotice | null>(null);
  const activeCommit = commitNotice?.owner === view.current ? commitNotice : null;
  const differentCommit = activeCommit?.kind === "different" ? activeCommit : null;
  const reviewedRef = differentCommit?.review.branch_ref;
  const undoBranch = differentCommit?.review.head && reviewedRef?.startsWith("refs/heads/") ? reviewedRef.slice("refs/heads/".length) : null;
  const [discardReview, setDiscardReview] = useState<DiscardReview | null>(null);
  const discardWork = useRef<object | null>(null);
  const discardCancel = useRef<HTMLButtonElement>(null);
  const activeDiscard = discardReview?.owner === view.current && discardReview.sessionId === sessionId ? discardReview : null;
  useLayoutEffect(() => {
    if (activeDiscard?.stale && !busy) discardCancel.current?.focus();
  }, [activeDiscard, busy]);
  const [filterExpanded, setFilterExpanded] = useState(false);
  const [treeView, setTreeView] = useState(false);
  const [overflow, setOverflow] = useState<HTMLElement>();
  const [filter, setFilter] = useState("");
  const filterValue = useRef("");
  const filterToggle = useRef<HTMLButtonElement>(null);
  const returnFilterFocus = useRef(false);
  useLayoutEffect(() => {
    if (!filterExpanded && returnFilterFocus.current) {
      filterToggle.current?.focus();
      returnFilterFocus.current = false;
    }
  }, [filterExpanded]);
  function editFilter(value: string) {
    filterValue.current = value;
    setFilter(value);
  }
  function closeFilter() {
    returnFilterFocus.current = true;
    editFilter("");
    setFilterExpanded(false);
  }
  const commitIssue = writeIssue?.code === "remote_commit_uncertain"
    ? { ...writeIssue, title: t("next.projects.commitOutcomeUnknown"), explanation: t("next.projects.refreshBeforeRetry") }
    : null;
  const listError = error ?? (commitIssue ? null : writeIssue);
  const refresh = () => void useChanges.getState().load(api, sessionId, { manual: true });
  const viewer = useUi(s => s.viewer);
  // the file whose diff is open, followed to the list it moved to when it was staged
  const open = viewer?.kind === "diff" && viewer.sessionId === sessionId ? { group: viewer.group, path: viewer.path } : null;
  const selected = open && status ? reconcile(open, status) : open;

  /** Runs one git command and shows the status it answers with. Rejects with git's message; callers decide where it is shown. */
  const mutate = (command: () => Promise<GitStatus>) => {
    const pending = useChanges.getState().run(sessionId, command);
    return remoteWorktree ? pending : pending.finally(() => useChanges.getState().load(api, sessionId));
  };
  async function commitReviewed(message: string) {
    const owner = view.current;
    const review = status?.review;
    if (!owner || !review) throw new Error("[commit_review_changed] Git review unavailable");
    const changes = useChanges.getState();
    setCommitNotice(null);
    try {
      const result = await changes.run(sessionId, () => api.gitCommit(sessionId, message, review));
      if (owner === view.current && !result.matches_review) {
        setCommitNotice({ owner, kind: "different", review, result, undoOpen: false });
      }
      await changes.load(api, sessionId);
      return result;
    } catch (error) {
      if (describeError(error).code === "commit_review_changed") {
        if (owner === view.current) setCommitNotice({ owner, kind: "changed" });
        await changes.load(api, sessionId);
      } else if (!remoteWorktree) {
        await changes.load(api, sessionId);
      }
      throw error;
    }
  }
  async function undoReviewed() {
    const notice = differentCommit;
    const changes = useChanges.getState();
    const entry = changes.bySession[sessionId];
    if (!notice?.undoOpen || !undoBranch || notice.undoError || entry?.busy || entry?.writeIssue) return;
    try {
      await changes.run(sessionId, () => api.gitCommitUndo(sessionId, notice.result.commit, notice.review));
      if (notice.owner === view.current) setCommitNotice(null);
      await changes.load(api, sessionId);
    } catch (error) {
      if (notice.owner === view.current) {
        setCommitNotice({ ...notice, undoOpen: false, undoError: describeError(error) });
      }
    }
  }
  const change = (command: () => Promise<GitStatus>) => mutate(command).catch(e => {
    const state = useChanges.getState();
    if (!state.bySession[sessionId]?.writeIssue) state.fail(sessionId, describeError(e));
  });
  async function reviewLegacyDiscard(path: string) {
    await useChanges.getState().load(api, sessionId);
    const fresh = useChanges.getState().bySession[sessionId];
    if (!fresh?.status || fresh.error || fresh.loading || fresh.busy || !status) return null;
    const file = (s: GitStatus) => s.files.find(f => f.path === path);
    if (fresh.status.branch !== status.branch || JSON.stringify(file(fresh.status)) !== JSON.stringify(file(status))) {
      flash(t("next.changes.changed"), { kind: "warning" });
      return null;
    }
    return fresh.status;
  }


  const branch = status?.branch === "(detached)" ? t("next.changes.detached") : status?.branch;
  const groups = status ? groupFiles(status) : { staged: [], changes: [], untracked: [] };
  const query = filter.trim().toLowerCase();
  const matches = (file: GitFileStatus) => file.path.toLowerCase().includes(query);
  const visible = query ? {
    staged: groups.staged.filter(matches),
    changes: groups.changes.filter(matches),
    untracked: groups.untracked.filter(matches),
  } : groups;
  const clean = status !== null && status.files.length === 0;
  const groupBusy = busy || writeIssue !== null;
  const nowRemote = () => isRemoteWorktree(useSessions.getState().byId[sessionId]);
  async function requestDiscard(target: DiscardTarget) {
    const owner = view.current;
    const entry = useChanges.getState().bySession[sessionId];
    if (!owner || !status || entry?.status !== status || entry.busy || entry.loading || entry.writeIssue ||
      activeDiscard || discardWork.current === owner || nowRemote() ||
      (target.path === undefined && filterValue.current.trim())) return;
    const files = discardFiles(status, target).map(file => ({ ...file }));
    if (!files.length) return;
    discardWork.current = owner;
    try {
      await useChanges.getState().load(api, sessionId);
      const fresh = useChanges.getState().bySession[sessionId];
      if (owner !== view.current || !fresh?.status || fresh.error || fresh.loading || fresh.busy || fresh.writeIssue ||
        nowRemote() || (target.path === undefined && filterValue.current.trim())) return;
      if (fresh.status.branch !== status.branch || !sameFiles(files, discardFiles(fresh.status, target))) {
        flash(t(target.path === undefined ? "next.changes.groupChanged" : "next.changes.changed"), { kind: "warning" });
        return;
      }
      setDiscardReview({ owner, sessionId, branch: status.branch, target, files });
    } finally {
      if (discardWork.current === owner) discardWork.current = null;
    }
  }
  async function submitDiscard() {
    const reviewed = activeDiscard;
    const entry = useChanges.getState().bySession[sessionId];
    if (!reviewed || reviewed.stale || reviewed.owner !== view.current || !entry ||
      entry.busy || entry.loading || entry.writeIssue || discardWork.current === reviewed.owner) return;
    discardWork.current = reviewed.owner;
    try {
      await change(async () => {
        const fresh = await api.gitStatus(sessionId);
        if (reviewed.owner !== view.current) return fresh;
        if (fresh.branch !== reviewed.branch || !sameFiles(reviewed.files, discardFiles(fresh, reviewed.target)) ||
          nowRemote() || (reviewed.target.path === undefined && filterValue.current.trim())) {
          setDiscardReview({ ...reviewed, stale: true });
          return fresh;
        }
        return api.gitDiscard(sessionId, reviewed.files.map(file => file.path));
      });
      if (reviewed.owner === view.current) setDiscardReview(current => current?.stale ? current : null);
    } finally {
      if (discardWork.current === reviewed.owner) discardWork.current = null;
    }
  }
  function changeGroup(group: "staged" | "changes") {
    const owner = view.current;
    const entry = useChanges.getState().bySession[sessionId];
    const files = groups[group];
    if (!owner || !status || entry?.status !== status || entry.busy || entry.loading || entry.writeIssue ||
      filterValue.current.trim() || files.length === 0) return;
    void change(async () => {
      const fresh = await api.gitStatus(sessionId);
      if (owner !== view.current || filterValue.current.trim()) return fresh;
      if (fresh.branch !== status.branch || !sameFiles(files, groupFiles(fresh)[group])) {
        flash(t("next.changes.groupChanged"), { kind: "warning" });
        return fresh;
      }
      const paths = files.map(file => file.path);
      return group === "staged" ? api.gitUnstage(sessionId, paths) : api.gitStage(sessionId, paths);
    });
  }
  function headerActions(group: Group) {
    if (query) return null;
    const indexLabel = t(group === "staged" ? "next.changes.unstageGroup" : "next.changes.stageGroup");
    const discardLabel = t(group === "untracked" ? "next.changes.deleteGroup" : "next.changes.discardGroup");
    if (group === "untracked" && remoteWorktree) return null;
    return <span className="chg-group-acts">
      {group !== "staged" && !remoteWorktree && <Tooltip content={discardLabel}>
        <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={discardLabel} disabled={groupBusy}
          onClick={() => void requestDiscard({ group })}>
          <Icon name={group === "untracked" ? "trash" : "undo"} size={14} />
        </button>
      </Tooltip>}
      {group !== "untracked" && <Tooltip content={indexLabel}>
        <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={indexLabel} disabled={groupBusy} onClick={() => changeGroup(group)}>
          <Icon name={group === "staged" ? "min" : "plus"} size={14} />
        </button>
      </Tooltip>}
    </span>;
  }
  const deletingUntracked = activeDiscard?.target.group === "untracked";
  const submittingDiscard = busy && activeDiscard?.owner === discardWork.current;

  return (
    <section className="changes" aria-label={t("details.tab.changes")}>
      <header className="chg-head">
        {status ? (
          <>
            <Tooltip content={status.upstream ? `${branch} → ${status.upstream}` : branch}>
            <span className="chg-branch" tabIndex={0} aria-label={branch}>
              <Icon name="branch" size={12} />
              <span className="bn">{branch}</span>
            </span>
            </Tooltip>
            {status.ahead > 0 || status.behind > 0 ? (
              <span className="chg-ab">
                <Tooltip content={t("changes.ahead", { n: status.ahead })}><span aria-label={t("changes.ahead", { n: status.ahead })}>↑{status.ahead}</span></Tooltip>
                <Tooltip content={t("changes.behind", { n: status.behind })}><span aria-label={t("changes.behind", { n: status.behind })}>↓{status.behind}</span></Tooltip>
              </span>
            ) : null}
          </>
        ) : null}
        {status ? null : <span className="sp" />}
        {props.legacy ? <Tooltip content={t("changes.refresh")}>
        <button
          type="button"
          className="btn btn-ghost btn-icon-xs"
          aria-label={t("changes.refresh")}
          aria-busy={loading}
          disabled={loading || busy}
          onClick={refresh}
        >
          <Icon name="refresh" size={14} />
        </button>
        </Tooltip> : <div className="chg-tools">
          <Tooltip content={t("next.changes.filter")}>
            <button type="button" ref={filterToggle} className="btn btn-ghost btn-icon-xs" aria-label={t("next.changes.filter")}
              aria-expanded={filterExpanded} onClick={() => filterExpanded ? closeFilter() : setFilterExpanded(true)}>
              <Icon name="search" size={14} />
            </button>
          </Tooltip>
          <Tooltip content={t(treeView ? "next.changes.viewList" : "next.changes.viewTree")}>
            <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t(treeView ? "next.changes.viewList" : "next.changes.viewTree")}
              onClick={() => setTreeView(!treeView)}>
              <Icon name={treeView ? "file" : "folders"} size={14} />
            </button>
          </Tooltip>
          <Tooltip content={t("next.changes.more")}>
            <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("next.changes.more")}
              aria-haspopup="menu" aria-expanded={Boolean(overflow)} aria-busy={loading}
              onClick={event => setOverflow(overflow ? undefined : event.currentTarget)}>
              <Icon name="dots" size={14} />
            </button>
          </Tooltip>
        </div>}
      </header>
      {!props.legacy && filterExpanded && <div className="chg-filter">
        <Icon name="search" size={14} />
        <input type="text" role="searchbox" className="input input-compact" autoFocus value={filter}
          aria-label={t("next.changes.filter")} placeholder={t("next.changes.filter")}
          onChange={e => editFilter(e.target.value)}
          onKeyDown={e => {
            if (e.key === "Escape" && !composing(e)) {
              e.preventDefault();
              e.stopPropagation();
              closeFilter();
            }
          }} />
        <Tooltip content={t("next.changes.closeFilter")}>
          <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("next.changes.closeFilter")} onClick={closeFilter}>
            <Icon name="x" size={14} />
          </button>
        </Tooltip>
      </div>}
      {overflow && <Menu anchor={overflow} align="end" label={t("next.changes.more")} className="workspace-session-menu"
        returnFocusOnTab showClippedLabels onClose={() => setOverflow(undefined)}
        items={[{ kind: "item", label: t("changes.refresh"), icon: "refresh", disabled: loading || busy, onSelect: refresh }]} />}
      {status && <CommitBox key={sessionId + ":" + status.branch} clean={clean} hasStaged={groups.staged.length > 0} busy={busy || loading} hasReview={Boolean(status.review) && !error} refreshRequired={writeIssue !== null} commitIssue={commitIssue} onCommit={commitReviewed}
        onSuggest={sourceControl.ai_enabled && sourceControl.recipes.commit_message.agent !== "none" ? () => api.commitMessageSuggest(sessionId) : undefined} />}
      {activeCommit?.kind === "changed" && <div className="chg-commit">
        <p className="chg-commit-err" role="alert">{t("m33.reviewChanged")}</p>
      </div>}
      {differentCommit && <div className="chg-commit">
        <div className="chg-commit-err" role="alert">
          <strong>{t("m33.commitDifferent")}</strong>
          {differentCommit.result.differing_paths.length > 0 && <ul>
            {differentCommit.result.differing_paths.map(path => <li key={path}>{path}</li>)}
          </ul>}
          {differentCommit.undoError ? (differentCommit.undoError.code === "commit_undo_branch_moved"
            ? <div>{differentCommit.undoError.title}</div>
            : <ErrorMessage error={differentCommit.undoError} />)
            : !undoBranch && <div>{t(reviewedRef === null ? "m33.undoDetached" : "m33.undoUnavailable")}</div>}
        </div>
        {undoBranch && !differentCommit.undoError && <div className="chg-commit-acts">
          <button type="button" className="btn btn-outline btn-sm" disabled={busy || writeIssue !== null}
            onClick={() => setCommitNotice({ ...differentCommit, undoOpen: true })}>{t("m33.undoCommit")}</button>
        </div>}
      </div>}
      {status && !props.legacy && <div className="chg-scope">
        <span className="chg-scope-label">{t("next.changes.uncommitted")}</span>
        <span className="chg-scope-count">{status.files.length}</span>
      </div>}
      <div className="chg-list">
        {(stale || remoteStatus) && <p className="chg-reading" role="status">
          {t("m39b.changes.stale")}
          {listError === null && <button type="button" className="btn btn-ghost btn-sm" disabled={loading || busy} onClick={refresh}>
            {t("error.retry")}
          </button>}
        </p>}
        {!props.legacy && loading && listError === null &&
          <p className={status ? "chg-reading" : "chg-no-match"} role="status">{t("next.changes.loading")}</p>}
        {listError !== null ? <ErrorState
          title={listError === writeIssue ? undefined : t(commandFailed ? "error.changesCommand" : "error.changesLoad")}
          error={listError}
          retrying={loading}
          retryLabel={commandFailed || writeIssue ? t("changes.refresh") : undefined}
          onRetry={refresh}
        /> : clean ? <div className="chg-clean">
          <Icon name="check" size={32} strokeWidth={1.5} />
          <h3>{t("changes.clean")}</h3>
          <p>{t("changes.cleanDescription")}</p>
        </div> : null}
        {!listError && !clean && query && !Object.values(visible).some(files => files.length > 0) &&
          <p className="chg-no-match" role="status">{t("next.changes.noMatch")}</p>}
        {!treeView ? <FileList
          groups={visible}
          groupOrder={props.stagedFirst ? "staged_first" : sourceControl.group_order}
          status={status}
          selected={selected}
          busy={busy || writeIssue !== null}
          discardReason={remoteWorktree ? t("next.projects.discardLocalOnly") : undefined}
          headerActions={props.legacy ? undefined : headerActions}
          onSelect={selection => useUi.getState().openViewer({ kind: "diff", sessionId, ...selection })}
          onStage={path => void change(() => api.gitStage(sessionId, [path]))}
          onUnstage={path => void change(() => api.gitUnstage(sessionId, [path]))}
          discard={props.legacy ? {
            review: reviewLegacyDiscard,
            write: path => void change(() => api.gitDiscard(sessionId, [path])),
          } : {
            request: (group, path) => {
              if (group !== "staged") void requestDiscard({ group, path });
            },
          }}
        /> : <ChangesTree groups={visible} groupOrder={props.stagedFirst ? "staged_first" : sourceControl.group_order}
          selected={selected} busy={groupBusy} filtering={Boolean(query)} headerActions={headerActions}
          discardReason={remoteWorktree ? t("next.projects.discardLocalOnly") : undefined}
          onSelect={selection => useUi.getState().openViewer({ kind: "diff", sessionId, ...selection })}
          onStage={path => void change(() => api.gitStage(sessionId, [path]))}
          onUnstage={path => void change(() => api.gitUnstage(sessionId, [path]))}
          onDiscard={(group, path) => void requestDiscard({ group, path })} />}
      </div>
      {activeDiscard && <Modal role="alertdialog" size="confirm"
        title={t(deletingUntracked ? "next.changes.deleteTitle" : "next.changes.discardTitle")}
        description={t(deletingUntracked ? "next.changes.deleteDescription" : "next.changes.discardDescription")}
        onClose={() => setDiscardReview(null)} closeDisabled={submittingDiscard} fallbackFocus={filterToggle}
        footer={<>
          <button type="button" className="btn btn-outline" ref={discardCancel} autoFocus disabled={submittingDiscard}
            onClick={() => setDiscardReview(null)}>{t("common.cancel")}</button>
          <button type="button" className="btn btn-destructive" disabled={groupBusy || loading || activeDiscard.stale}
            aria-busy={submittingDiscard} onClick={() => void submitDiscard()}>
            {t(deletingUntracked ? "next.changes.deleteAction" : "next.changes.discardAction")}
          </button>
        </>}>
        <ul className="chg-discard-paths" tabIndex={0}>
          {activeDiscard.files.map(file => <li key={file.path}>{file.path}</li>)}
        </ul>
        {activeDiscard.stale && <p role="alert">{t("next.changes.discardStale")}</p>}
      </Modal>}
      {differentCommit?.undoOpen && undoBranch && <Modal role="alertdialog" size="confirm"
        title={t("m33.undoCommit")}
        description={t("m33.undoCommitDetail", { branch: undoBranch })}
        onClose={() => setCommitNotice({ ...differentCommit, undoOpen: false })} closeDisabled={busy}
        footer={<>
          <button type="button" className="btn btn-outline" autoFocus disabled={busy}
            onClick={() => setCommitNotice({ ...differentCommit, undoOpen: false })}>{t("common.cancel")}</button>
          <button type="button" className="btn btn-destructive" disabled={busy || writeIssue !== null}
            aria-busy={busy} onClick={() => void undoReviewed()}>{t("m33.undoCommit")}</button>
        </>}>
        {null}
      </Modal>}
    </section>
  );
}
