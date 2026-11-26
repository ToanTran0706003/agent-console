import { useEffect, useRef, useState } from "react";
import { useT } from "../../../i18n";
import { composing } from "../../../ui/hotkeys";
import type { RowStore } from "../resultPaging";

export function useGridFind(rows: RowStore, columns: number, query: string, open: boolean) {
  const [matches, setMatches] = useState<number[]>([]);
  const [searching, setSearching] = useState(false);
  const previous = useRef({ length: 0, columns, query, open: false });
  useEffect(() => {
    const last = previous.current;
    const appending = last.open && open && last.query === query && last.columns === columns && rows.length > last.length;
    previous.current = { length: rows.length, columns, query, open };
    if (!appending) setMatches(current => current.length ? [] : current);
    const needle = query.toLocaleLowerCase();
    if (!open || !needle) { setSearching(false); return; }
    let frame = 0; let cancelled = false; let row = 0; let col = 0;
    const found: number[] = [];
    if (!appending) setSearching(true);
    function scan() {
      const start = performance.now();
      let count = 0;
      while (row < rows.length) {
        const values = rows.row(row);
        for (; col < columns; col++) {
          if (values[col]?.toLocaleLowerCase().includes(needle)) found.push(row * columns + col);
          if (++count % 100 === 0 && performance.now() - start >= 8) {
            col++; frame = requestAnimationFrame(scan); return;
          }
        }
        row++; col = 0;
      }
      if (!cancelled) { setMatches(found); setSearching(false); }
    }
    frame = requestAnimationFrame(scan);
    return () => { cancelled = true; cancelAnimationFrame(frame); };
  }, [rows, columns, query, open]);
  return { matches, searching };
}

export function GridFind({ query, onChange, index, count, searching, loaded, hasMore, focusKey, onMove, onClose }: {
  query: string; onChange(value: string): void; index: number; count: number; searching: boolean;
  loaded: number; hasMore: boolean; focusKey: number; onMove(direction: number): void; onClose(): void;
}) {
  const t = useT();
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => { input.current?.focus(); }, [focusKey]);
  return <div className="db-grid-find" role="search" aria-label={t("db.grid.find")} onKeyDown={event => {
    if (event.defaultPrevented || composing(event) || event.ctrlKey || event.metaKey || event.altKey || event.key !== "Escape") return;
    event.preventDefault(); event.stopPropagation(); onClose();
  }}>
    <input ref={input} type="search" className="input input-compact" aria-label={t("db.grid.find")}
      placeholder={t("db.grid.find")} value={query} onChange={event => onChange(event.target.value)}
      onKeyDown={event => {
        if (event.defaultPrevented || composing(event) || event.ctrlKey || event.metaKey || event.altKey) return;
        if (event.key === "Enter") {
          event.preventDefault(); event.stopPropagation();
          onMove(event.shiftKey ? -1 : 1);
        }
      }} />
    <span role="status" aria-live="polite">{searching ? t("db.grid.finding") : `${count ? index + 1 : 0}/${count}`}</span>
    <button type="button" className="btn btn-ghost btn-xs" disabled={!count} onClick={() => onMove(-1)} aria-label={t("db.grid.findPrevious")}>↑</button>
    <button type="button" className="btn btn-ghost btn-xs" disabled={!count} onClick={() => onMove(1)} aria-label={t("db.grid.findNext")}>↓</button>
    <button type="button" className="btn btn-ghost btn-xs" onClick={onClose}>{t("common.close")}</button>
    {hasMore && <span className="db-muted db-grid-find-loaded">{t("db.grid.findLoaded", { n: loaded })}</span>}
  </div>;
}
