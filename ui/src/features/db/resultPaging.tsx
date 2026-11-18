import { useCallback, useLayoutEffect, useRef, useState } from "react";
import type { DbPage } from "../../bindings/DbPage";
import type { DbRun } from "../../bindings/DbRun";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { isDbError } from "../../ipc/dbError";
import { DbFailure } from "./requests";

export function useDbPaging(tabId: string) {
  const api = useApi();
  const live = useRef(false);
  const pending = useRef(false);
  const [fetching, setFetching] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const reset = useCallback(() => setError(null), []);
  useLayoutEffect(() => {
    live.current = true;
    return () => { live.current = false; };
  }, []);

  async function fetchPage(append: (page: DbPage) => void) {
    if (pending.current) return;
    pending.current = true;
    setFetching(true);
    setError(null);
    try {
      const page = await api.dbFetch(tabId);
      if (live.current) append(page);
    } catch (problem) {
      if (live.current) setError(problem ?? new Error());
    } finally {
      pending.current = false;
      if (live.current) setFetching(false);
    }
  }

  return {
    pending, fetching, error, fetchPage,
    reset,
    expired: isDbError(error) && error.kind === "expired",
  };
}

export function appendDbPage(run: DbRun, page: DbPage): DbRun {
  const last = run.results.at(-1);
  if (!last) return run;
  const results = [...run.results.slice(0, -1), { ...last, rows: [...last.rows, ...page.rows], has_more: page.has_more }];
  return { ...run, results, notices: [...run.notices, ...page.notices] };
}

export function DbPageFailure({ error, expired, disabled, retry, rerun }: {
  error: unknown; expired: boolean; disabled: boolean; retry(): void; rerun(): void;
}) {
  const t = useT();
  return expired
    ? <div className="db-query-toolbar" role="status">{t("db.error.expired")}
        <button type="button" className="btn btn-outline btn-sm" disabled={disabled} onClick={rerun}>{t("db.query.rerun")}</button>
      </div>
    : <DbFailure error={error} retry={retry} />;
}
