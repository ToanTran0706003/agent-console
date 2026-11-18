import type { GitStatus } from "../../bindings/GitStatus";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useChanges } from "../../state/changes";
import { useSettingsBlock } from "../settings/useSettingsBlock";
import { useUi } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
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
  const [sourceControl] = useSettingsBlock("source_control");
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
            <Tooltip content={status.upstream ? `${status.branch} → ${status.upstream}` : status.branch}>
            <span className="chg-branch" tabIndex={0} aria-label={status.branch}>
              <Icon name="branch" size={12} />
              <span className="bn">{status.branch}</span>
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
          disabled={loading}
          onClick={() => void useChanges.getState().load(api, sessionId)}
        >
          <Icon name="refresh" size={14} />
        </button>
        </Tooltip>
      </header>
      <div className="chg-list">
        {error !== null ? <div className="chg-clean chg-error" role="alert">
          <Icon name="alert" size={32} strokeWidth={1.5} />
          <h3>{t("a2a.gitStatusError")}</h3>
          <div className="raw-detail" translate="no">{error}</div>
          <button type="button" className="btn btn-outline btn-sm" disabled={loading} aria-busy={loading} onClick={() => void useChanges.getState().load(api, sessionId)}>{t("a2a.retry")}</button>
        </div> : clean ? <div className="chg-clean">
          <Icon name="check" size={32} strokeWidth={1.5} />
          <h3>{t("changes.clean")}</h3>
          <p>{t("changes.cleanDescription")}</p>
        </div> : null}
        <FileList
          groups={groups}
          groupOrder={sourceControl.group_order}
          selected={selected}
          busy={busy}
          onSelect={selection => useUi.getState().openViewer({ kind: "diff", sessionId, ...selection })}
          onStage={path => void change(() => api.gitStage(sessionId, [path]))}
          onUnstage={path => void change(() => api.gitUnstage(sessionId, [path]))}
          onDiscard={path => void change(() => api.gitDiscard(sessionId, [path]))}
        />
      </div>
      {status && status.files.length > 0 ? <CommitBox key={sessionId} hasStaged={groups.staged.length > 0} busy={busy} onCommit={message => mutate(() => api.gitCommit(sessionId, message))}
        onSuggest={sourceControl.ai_enabled && sourceControl.recipes.commit_message.agent !== "none" ? () => api.commitMessageSuggest(sessionId) : undefined} /> : null}
    </section>
  );
}
