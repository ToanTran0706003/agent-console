import { ErrorMessage } from "../ui/ErrorState";
import { useRef, useState, type KeyboardEvent } from "react";
import { useT } from "../i18n";
import { describeError, type DescribedError } from "../ipc/errorText";
import { flash } from "../ui/flash";
import { Icon } from "../ui/Icon";
import { Tooltip } from "../ui/Tooltip";
import { commitCommandText } from "../features/changes/commitCommand";
import { composing } from "../ui/hotkeys";
import type { CommitResult } from "../bindings/CommitResult";

/**
 * The commit box, above the file groups: a message, Commit (needs something staged and a message that is not blank)
 * and "Copy git command" (the same commit as a PowerShell line, for whoever prefers to run it). A failed commit says why
 * under the box and keeps the text. Nothing here pushes (ARCHITECTURE §8.1).
 */
export function CommitBox(props: { clean: boolean; hasStaged: boolean; busy: boolean; hasReview: boolean; refreshRequired: boolean; commitIssue: DescribedError | null; onCommit(message: string): Promise<CommitResult>; onSuggest?: () => Promise<string> }) {
  const t = useT();
  const [message, setMessage] = useState("");
  const [error, setError] = useState<DescribedError | null>(null);
  const [committing, setCommitting] = useState(false);
  const [suggesting, setSuggesting] = useState(false);
  const edits = useRef(0);
  const written = message.trim() !== "";
  const reason = props.refreshRequired ? t("next.projects.refreshBeforeRetry") : !props.hasStaged ? t("next.changes.needStaged") : !props.hasReview ? t("m33.reviewChanged") : !written ? t("next.changes.needMessage") : "";
  const ready = props.hasStaged && props.hasReview && written && !props.busy && !props.refreshRequired && !committing && !suggesting;
  const shownError = props.commitIssue ?? error;

  async function suggest() {
    if (!props.onSuggest || suggesting || committing || props.busy || props.refreshRequired || !props.hasStaged) return;
    setSuggesting(true); setError(null);
    const revision = edits.current;
    try {
      const suggestion = await props.onSuggest();
      if (edits.current === revision) setMessage(suggestion);
    } catch (e) { setError(describeError(e)); }
    finally { setSuggesting(false); }
  }

  async function commit() {
    if (!ready) return;
    setCommitting(true);
    setError(null);
    let matchesReview = true;
    try {
      matchesReview = (await props.onCommit(message)).matches_review;
    } catch (e) {
      const failure = describeError(e);
      if (failure.code !== "git_changes_refresh_failed") {
        if (failure.code !== "remote_commit_uncertain" && failure.code !== "commit_review_changed") setError(failure);
        return;
      }
    } finally {
      setCommitting(false);
    }
    setMessage("");
    if (matchesReview) flash(t("changes.committed"));
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(commitCommandText(message));
      flash(t("changes.copied"));
    } catch (e) {
      flash(describeError(e));
    }
  }

  function onKeyDown(e: KeyboardEvent<HTMLTextAreaElement>) {
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && !composing(e)) {
      e.preventDefault();
      void commit();
    }
  }

  return (
    <form
      className="chg-commit"
      onSubmit={e => {
        e.preventDefault();
        void commit();
      }}
    >
      {!props.clean || message !== "" ? (
        <textarea
          className="textarea"
          rows={3}
          value={message}
          placeholder={t("changes.commitPlaceholder")}
          aria-label={t("changes.commitPlaceholder")}
          onChange={e => { edits.current++; setMessage(e.target.value); }}
          onKeyDown={onKeyDown}
          readOnly={committing}
        />
      ) : null}
      <div className="chg-commit-acts">
        {props.onSuggest && <Tooltip content={t("changes.aiSuggest")}><button type="button" className="btn btn-ghost btn-icon-sm" aria-label={t("changes.aiSuggest")} aria-busy={suggesting} disabled={suggesting || committing || props.busy || props.refreshRequired || !props.hasStaged} onClick={() => void suggest()}><Icon name="sparkles" size={14} /></button></Tooltip>}
        <button type="button" className="btn btn-ghost btn-sm" disabled={!written || props.refreshRequired} onClick={() => void copy()}>
          {t("changes.copyCommand")}
        </button>
        <Tooltip content={reason}>
          <button type="submit" className="btn btn-default btn-sm" disabled={!ready} aria-busy={committing}>
            {committing && <Icon name="refresh" size={12} />}
            {t("changes.commit")}
          </button>
        </Tooltip>
      </div>
      {shownError !== null ? (
        <div className="chg-commit-err" role="alert">
          <ErrorMessage error={shownError} />
        </div>
      ) : null}
    </form>
  );
}
