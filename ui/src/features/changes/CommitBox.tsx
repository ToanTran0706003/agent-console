import { useState, type KeyboardEvent } from "react";
import { useT } from "../../i18n";
import { errorText } from "../../ipc/errorText";
import { flash } from "../../ui/flash";
import { commitCommandText } from "./commitCommand";

/**
 * The commit box, pinned under the file list: a message, Commit (needs something staged and a message that is not blank)
 * and "Copy git command" (the same commit as a PowerShell line, for whoever prefers to run it). A failed commit says why
 * under the box and keeps the text. Nothing here pushes (ARCHITECTURE §8.1).
 */
export function CommitBox(props: { hasStaged: boolean; busy: boolean; onCommit(message: string): Promise<void> }) {
  const t = useT();
  const [message, setMessage] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [committing, setCommitting] = useState(false);
  const written = message.trim() !== "";
  const ready = props.hasStaged && written && !props.busy && !committing;

  async function commit() {
    if (!ready) return;
    setCommitting(true);
    setError(null);
    try {
      await props.onCommit(message);
      setMessage("");
      flash(t("changes.committed"));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setCommitting(false);
    }
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(commitCommandText(message));
      flash(t("changes.copied"));
    } catch (e) {
      flash(errorText(e));
    }
  }

  function onKeyDown(e: KeyboardEvent<HTMLTextAreaElement>) {
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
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
      <textarea
        className="textarea"
        rows={3}
        value={message}
        placeholder={t("changes.commitPlaceholder")}
        aria-label={t("changes.commitPlaceholder")}
        onChange={e => setMessage(e.target.value)}
        onKeyDown={onKeyDown}
      />
      {error !== null ? (
        <p className="chg-commit-err" role="alert">
          {error}
        </p>
      ) : null}
      <div className="chg-commit-acts">
        <button type="button" className="btn btn-ghost btn-sm" disabled={!written} onClick={() => void copy()}>
          {t("changes.copyCommand")}
        </button>
        <button type="submit" className="btn btn-default btn-sm" disabled={!ready} aria-busy={committing}>
          {t("changes.commit")}
        </button>
      </div>
    </form>
  );
}
