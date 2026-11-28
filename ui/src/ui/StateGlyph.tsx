import type { JSX } from "react";
import type { StatusVisual } from "../features/sidebar/status";
import "./StateGlyph.css";

const PATHS = {
  work: "M6 1.5a4.5 4.5 0 1 1-4.5 4.5",
  attention: "M6 1 11 6 6 11 1 6Z",
  fail: "m2 2 8 8m0-8-8 8",
  done: "m1.5 6 3 3 6-6",
};

/** Omit label beside existing text/tooltip; supply its translated label when the glyph stands alone. */
export function StateGlyph({ visual, size = 10, label }: { visual: StatusVisual; size?: 10 | 12; label?: string }): JSX.Element {
  return <svg className="state-glyph" data-visual={visual} width={size} height={size} viewBox="0 0 12 12"
    fill={visual === "attention" ? "currentColor" : "none"} stroke="currentColor" strokeWidth={1.5} strokeLinecap="round" strokeLinejoin="round"
    aria-hidden={label ? undefined : true} role={label ? "img" : undefined} aria-label={label || undefined} focusable="false">
    {visual === "idle" ? <circle cx={6} cy={6} r={4.5} vectorEffect="non-scaling-stroke" />
      : <path d={PATHS[visual]} vectorEffect="non-scaling-stroke" />}
  </svg>;
}
