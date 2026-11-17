import type { GitStatus } from "../../bindings/GitStatus";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useChanges } from "../../state/changes";
import { useUi } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { CommitBox } from "./CommitBox";
import { FileList } from "./FileList";
import { groupFiles, reconcile } from "./diff";
import { useSessionChanges } from "./useSessionChanges";
import "./changes.css";

/**
 * The Details pane's Changes tab (S-CG-1..4): the worktree's `git status` as Staged / Changes / Untracked, and a commit box
 * under the list. A row opens that file's diff in the main area (S-DT-3); the row of the open diff is marked. The status is
 * the session's shared one (state/changes.ts): it loads when the pane opens, on Refresh, and one second after the last
 * `file_changed` event of this session. Every git failure is shown in the view (never a dialog) and leaves the list as it was.
 */
export function ChangesView(props: { sessionId: string }) {
  const { sessionId } = props;
  const t = useT();
  const api = useApi();
  const { status, error, loading, busy } = useSessionChanges(sessionId);
  const viewer = useUi(s => s.viewer);
  // the file whose diff is open, followed to the list it moved to when it was staged
  const open = viewer?.kind === "diff" && viewer.sessionId === sessionId ? { group: viewer.group, path: viewer.path } : null;
  const selected = open && status ? reconcile(open, status) : open;

  /** Runs one git command and shows the status it answers with. Rejects with git's message; callers decide where it is shown. */
  const mutate = (command: () => Promise<GitStatus>) => useChanges.getState().run(sessionId, command);
  const change = (command: () => Promise<GitStatus>) => mutate(command).catch(e => useChanges.getState().fail(sessionId, errorText(e)));

  const groups = status ? groupFiles(status) : { staged: [], changes: [], untracked: [] };
  const clean = status !== null && status.files.length === 0;

  return (
    <section className="changes" aria-label={t("details.tab.changes")}>
      <header className="chg-head">
        {status ? (
          <>
            <span className="chg-branch" title={status.upstream ?? undefined}>
              <Icon name="branch" size={12} />
              <span className="bn">{status.branch}</span>
            </span>
            {status.ahead > 0 || status.behind > 0 ? (
              <span className="chg-ab">
                <span title={t("changes.ahead", { n: status.ahead })}>↑{status.ahead}</span>
                <span title={t("changes.behind", { n: status.behind })}>↓{status.behind}</span>
              </span>
            ) : null}
          </>
        ) : null}
        <span className="sp" />
        <button
          type="button"
          className={`chg-refresh${loading ? " spin" : ""}`}
          aria-label={t("changes.refresh")}
          title={t("changes.refresh")}
          onClick={() => void useChanges.getState().load(api, sessionId)}
        >
          <Icon name="refresh" size={14} />
        </button>
      </header>
      {error !== null ? (
        <p className="chg-error" role="alert">
          {error}
        </p>
      ) : null}
      <div className="chg-list">
        {clean ? <p className="chg-clean">{t("changes.clean")}</p> : null}
        <FileList
          groups={groups}
          selected={selected}
          busy={busy}
          onSelect={selection => useUi.getState().openViewer({ kind: "diff", sessionId, ...selection })}
          onStage={path => void change(() => api.gitStage(sessionId, [path]))}
          onUnstage={path => void change(() => api.gitUnstage(sessionId, [path]))}
          onDiscard={path => void change(() => api.gitDiscard(sessionId, [path]))}
        />
      </div>
      <CommitBox hasStaged={groups.staged.length > 0} busy={busy} onCommit={message => mutate(() => api.gitCommit(sessionId, message))} />
    </section>
  );
}
