import type { GitStatus } from "../bindings/GitStatus";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { useChanges } from "../state/changes";
import { useSessions } from "../state/sessions";
import { useSettingsBlock } from "./settings/useSettingsBlock";
import { flash } from "../ui/flash";
import { useUi } from "../state/ui";
import { Icon } from "../ui/Icon";
import { ErrorState } from "../ui/ErrorState";
import { Tooltip } from "../ui/Tooltip";
import { CommitBox } from "./CommitBox";
import { FileList } from "../features/changes/FileList";
import { groupFiles, isRemoteWorktree, reconcile } from "../features/changes/diff";
import { useSessionChanges } from "../features/changes/useSessionChanges";
import "../features/changes/changes.css";

/**
 * The Details pane's Changes tab (S-CG-1..4): the worktree's `git status` as Staged / Changes / Untracked, and a commit box
 * under the list. A row opens that file's diff in the main area (S-DT-3); the row of the open diff is marked. The status is
 * the session's shared one (state/changes.ts): it loads when the pane opens, on Refresh, and one second after the last
 * `file_changed` event of this session. Every git failure is shown in the view (never a dialog) and leaves the list as it was.
 */
export function ChangesView(props: { sessionId: string; stagedFirst?: boolean }) {
  const { sessionId } = props;
  const t = useT();
  const api = useApi();
  const [sourceControl] = useSettingsBlock("source_control");
  const { status, error, loading, busy, commandFailed, writeIssue } = useSessionChanges(sessionId);
  const remoteWorktree = useSessions(s => isRemoteWorktree(s.byId[sessionId]));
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
  const change = (command: () => Promise<GitStatus>) => mutate(command).catch(e => {
    const state = useChanges.getState();
    if (!state.bySession[sessionId]?.writeIssue) state.fail(sessionId, describeError(e));
  });

  async function review(path: string) {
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
  const clean = status !== null && status.files.length === 0;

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
        <Tooltip content={t("changes.refresh")}>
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
        </Tooltip>
      </header>
      <div className="chg-list">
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
        <FileList
          groups={groups}
          groupOrder={props.stagedFirst ? "staged_first" : sourceControl.group_order}
          status={status}
          review={review}
          selected={selected}
          busy={busy || writeIssue !== null}
          discardReason={remoteWorktree ? t("next.projects.discardLocalOnly") : undefined}
          onSelect={selection => useUi.getState().openViewer({ kind: "diff", sessionId, ...selection })}
          onStage={path => void change(() => api.gitStage(sessionId, [path]))}
          onUnstage={path => void change(() => api.gitUnstage(sessionId, [path]))}
          onDiscard={path => void change(() => api.gitDiscard(sessionId, [path]))}
        />
      </div>
      {status && status.files.length > 0 ? <CommitBox key={sessionId + ":" + status.branch} hasStaged={groups.staged.length > 0} busy={busy} refreshRequired={writeIssue !== null} commitIssue={commitIssue} onCommit={message => mutate(() => api.gitCommit(sessionId, message))}
        onSuggest={sourceControl.ai_enabled && sourceControl.recipes.commit_message.agent !== "none" ? () => api.commitMessageSuggest(sessionId) : undefined} /> : null}
    </section>
  );
}
