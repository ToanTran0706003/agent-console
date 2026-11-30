import type { JSX, ReactNode } from "react";
import "./PromptLine.css";

export function PromptLine({ host, dir, branch, right }: { host: string; dir: string; branch: string | null; right?: ReactNode }): JSX.Element {
  return <div className="prompt-line">
    <span className="prompt-location">
      <span className="prompt-host" title={host}>{host}</span>{" "}
      <span className="prompt-separator">·</span>{" "}
      <span className="prompt-dir" title={dir}>{dir}</span>
      {branch ? <> <span className="prompt-separator">·</span> <span className="prompt-branch" title={branch}>{branch}</span></> : null}
    </span>
    {right ? <div className="prompt-right">{right}</div> : null}
  </div>;
}
