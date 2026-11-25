import { useCallback, useRef, useState } from "react";
import type { DbHistoryEntry } from "../../bindings/DbHistoryEntry";
import { locales, useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { useUi } from "../../state/ui";
import { CopyErrorDetails, ErrorDetails } from "../../ui/ErrorState";
import { Tooltip } from "../../ui/Tooltip";
import { DbFailure, DbLoading, useDbRequest } from "./requests";

const PAGE_SIZE = 100;

export function DbHistory({ connectionId, onRestore }: { connectionId: string; onRestore(sql: string): void }) {
  const api = useApi();
  const t = useT();
  const locale = useUi(state => locales[state.language]);
  const load = useCallback(() => api.dbHistory(connectionId, PAGE_SIZE, null), [api, connectionId]);
  const { state, retry } = useDbRequest(load);
  const [pages, setPages] = useState<DbHistoryEntry[][]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const pending = useRef(false);

  if (state.status === "loading") return <DbLoading region="tab" />;
  if (state.status === "error") return <DbFailure error={state.error} retry={retry} />;

  const entries = [state.data, ...pages].flat();
  const hasMore = (pages.at(-1) ?? state.data).length === PAGE_SIZE;
  async function more() {
    const last = entries.at(-1);
    if (!last || pending.current) return;
    pending.current = true;
    setLoading(true);
    setError(null);
    try {
      const page = await api.dbHistory(connectionId, PAGE_SIZE, last.id);
      setPages(previous => [...previous, page]);
    } catch (problem) {
      setError(problem);
    } finally {
      pending.current = false;
      setLoading(false);
    }
  }

  if (!entries.length) return <p className="db-query-message db-muted">{t("db.empty")}</p>;
  const date = new Intl.DateTimeFormat(locale, { dateStyle: "short", timeStyle: "medium" });
  return <>
    <ul className="db-query-history">
      {entries.map(entry => {
        const timestamp = new Date(entry.started_at);
        const failure = entry.error ? describeError(entry.error) : null;
        return <li key={entry.id}>
          <button type="button" className="btn btn-ghost" onClick={() => onRestore(entry.sql)}>
            <Tooltip content={entry.sql}><code className="db-ellipsis">{entry.sql}</code></Tooltip>
            <span className="db-query-history-meta">
              <time dateTime={entry.started_at}>{Number.isNaN(timestamp.getTime()) ? entry.started_at : date.format(timestamp)}</time>
              <span>{t(entry.source === "agent" ? "db.query.agent" : "db.query.user")}</span>
              {entry.duration_ms !== null && <span>{t("db.query.duration", { ms: entry.duration_ms })}</span>}
              {failure ? <span className="db-ellipsis db-query-warning">{failure.title}</span>
                : entry.rows !== null && <span>{t("db.query.rowCount", { rows: entry.rows })}</span>}
            </span>
          </button>
          {failure && <><ErrorDetails detail={failure.detail} /><CopyErrorDetails error={failure} /></>}
        </li>;
      })}
    </ul>
    {error !== null && <DbFailure error={error} retry={() => void more()} />}
    {hasMore && <button type="button" className="btn btn-outline btn-sm db-query-more"
      onClick={() => void more()} disabled={loading} aria-busy={loading}>{t("db.query.more")}</button>}
  </>;
}
