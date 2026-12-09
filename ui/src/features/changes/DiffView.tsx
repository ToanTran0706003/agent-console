import type { DescribedError } from "../../ipc/errorText";
import type { Ref } from "react";
import { useT } from "../../i18n";
import { ErrorState } from "../../ui/ErrorState";
import type { DiffLine } from "./diff";

const SIGN: Record<DiffLine["kind"], string> = { add: "+", del: "-", ctx: "", hunk: "", meta: "", note: "" };

/** One line: the two line-number gutters, the sign, then the text. The three kinds of change get their own background. */
function Line({ line, active, t }: { line: DiffLine; active: boolean; t: ReturnType<typeof useT> }) {
  const note = line.fileNote;
  const text = note ? [
    note.rename && t("diff.note.rename", { change: note.rename }),
    note.mode && t("diff.note.mode", { change: note.mode }),
    note.binary && t("diff.note.binary"),
  ].filter(Boolean).join(" · ") : line.text;
  return (
    <div className={`dl ${line.kind}`} data-current-hunk={active || undefined}>
      <span className="no" aria-hidden="true">
        {line.oldNo ?? ""}
      </span>
      <span className="no" aria-hidden="true">
        {line.newNo ?? ""}
      </span>
      <span className="sg" aria-hidden="true">
        {SIGN[line.kind]}
      </span>
      <span className="tx">{text}</span>
    </div>
  );
}

function Lines({ lines, limit, activeLine, onShowAll }: {
  lines: DiffLine[]; limit: number; activeLine?: number; onShowAll?: () => void;
}) {
  const t = useT();
  if (lines.length === 0) return <p className="chg-note">{t("changes.noDiff")}</p>;
  const shown = lines.slice(0, limit);
  return (
    <>
      <div className="dlines">
        {shown.map((line, i) => (
          <Line key={i} line={line} active={i === activeLine} t={t} />
        ))}
      </div>
      {shown.length < lines.length ? (
        <div className="chg-more">
          <span>{t("changes.diffTruncated", { n: lines.length - shown.length })}</span>
          <button type="button" className="btn btn-ghost btn-sm" onClick={onShowAll}>
            {t("changes.showAll")}
          </button>
        </div>
      ) : null}
    </>
  );
}

/**
 * The picked file's unified diff, or its loading, error or empty state.
 */
export function DiffView(props: {
  path: string; lines: DiffLine[] | null; error: DescribedError | null; onRetry?: () => void;
  scrollRef?: Ref<HTMLDivElement>; onScroll?: () => void; limit: number; activeLine?: number; onShowAll?: () => void;
}) {
  const { path, lines, error, onRetry, scrollRef, onScroll, limit, activeLine, onShowAll } = props;
  const t = useT();
  return (
    <div className="chg-diff" ref={scrollRef} onScroll={onScroll} tabIndex={0} role="region" aria-label={t("changes.diffOf", { path })}>
      {error !== null ? (
        <ErrorState size="page" title={t("error.diffLoad")} error={error} onRetry={onRetry} />
      ) : lines === null ? (
        <p className="chg-note">{t("changes.diffLoading")}</p>
      ) : (
        <Lines lines={lines} limit={limit} activeLine={activeLine} onShowAll={onShowAll} />
      )}
    </div>
  );
}
