import type { DescribedError } from "../../ipc/errorText";
import { useMemo, useState } from "react";
import { useT } from "../../i18n";
import { ErrorState } from "../../ui/ErrorState";
import { DIFF_RENDER_LIMIT, parseUnifiedDiff, type DiffLine } from "./diff";

const SIGN: Record<DiffLine["kind"], string> = { add: "+", del: "-", ctx: "", hunk: "", meta: "", note: "" };

/** One line: the two line-number gutters, the sign, then the text. The three kinds of change get their own background. */
function Line({ line }: { line: DiffLine }) {
  return (
    <div className={`dl ${line.kind}`}>
      <span className="no" aria-hidden="true">
        {line.oldNo ?? ""}
      </span>
      <span className="no" aria-hidden="true">
        {line.newNo ?? ""}
      </span>
      <span className="sg" aria-hidden="true">
        {SIGN[line.kind]}
      </span>
      <span className="tx">{line.text}</span>
    </div>
  );
}

/** The lines of one diff. Past `DIFF_RENDER_LIMIT` it stops and offers the rest. The choice ends with the view: picking another file shows "loading" in between, which unmounts this. */
function Lines({ text }: { text: string }) {
  const t = useT();
  const [all, setAll] = useState(false);
  const lines = useMemo(() => parseUnifiedDiff(text).filter(line => line.kind !== "meta"), [text]);
  if (lines.some(line => line.kind === "note" && line.text.startsWith("Binary files "))) return <p className="chg-note">{t("next.changes.binary")}</p>;
  if (lines.length === 0) return <p className="chg-note">{t("changes.noDiff")}</p>;
  const shown = all ? lines : lines.slice(0, DIFF_RENDER_LIMIT);
  return (
    <>
      <div className="dlines">
        {shown.map((line, i) => (
          <Line key={i} line={line} />
        ))}
      </div>
      {shown.length < lines.length ? (
        <div className="chg-more">
          <span>{t("changes.diffTruncated", { n: lines.length - shown.length })}</span>
          <button type="button" className="btn btn-ghost btn-sm" onClick={() => setAll(true)}>
            {t("changes.showAll")}
          </button>
        </div>
      ) : null}
    </>
  );
}

/**
 * The right half of the tab: the unified diff of the picked file, or what to do (pick one), or why there is none
 * (loading, a git error, nothing to show).
 */
export function DiffView(props: { path: string | null; text: string | null; error: DescribedError | null; onRetry?: () => void }) {
  const { path, text, error, onRetry } = props;
  const t = useT();
  return (
    <div className="chg-diff" tabIndex={0} role="region" aria-label={path ? t("changes.diffOf", { path }) : t("changes.diff")}>
      {path === null ? (
        <p className="chg-note">{t("changes.selectFile")}</p>
      ) : error !== null ? (
        <ErrorState size="page" title={t("error.diffLoad")} error={error} onRetry={onRetry} />
      ) : text === null ? (
        <p className="chg-note">{t("changes.diffLoading")}</p>
      ) : (
        <Lines text={text} />
      )}
    </div>
  );
}
