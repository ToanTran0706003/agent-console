import { useCallback, useLayoutEffect, useRef, useState } from "react";
import type { DbPage } from "../../bindings/DbPage";
import type { DbRun } from "../../bindings/DbRun";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { isDbError } from "../../ipc/dbError";
import { DbFailure } from "./requests";

export class RowStore {
  readonly length: number;
  constructor(private readonly page: (string | null)[][] = [], private readonly previous?: RowStore) {
    this.length = (previous?.length ?? 0) + page.length;
  }
  append(page: (string | null)[][]): RowStore { return page.length ? new RowStore(page, this) : this; }
  row(i: number): (string | null)[] {
    if (!Number.isInteger(i) || i < 0 || i >= this.length) throw new RangeError("Row index outside loaded result");
    // shortcut: lookup walks page nodes; add an index if the T12 scroll budget fails.
    let chunk: RowStore = this;
    while (chunk.previous && i < chunk.previous.length) chunk = chunk.previous;
    return chunk.page[i - (chunk.previous?.length ?? 0)]!;
  }
}
export type DbUiRun = Omit<DbRun, "results"> & {
  results: (Omit<DbRun["results"][number], "rows"> & { rows: RowStore | (string | null)[][] })[];
};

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

export function appendDbPage(run: DbUiRun, page: DbPage): DbUiRun {
  const last = run.results.at(-1);
  if (!last) return run;
  const store = last.rows instanceof RowStore ? last.rows : new RowStore(last.rows);
  const results = [...run.results.slice(0, -1), { ...last, rows: store.append(page.rows), has_more: page.has_more }];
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
