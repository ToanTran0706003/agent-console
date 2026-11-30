import type { JSX, ReactNode } from "react";
import { useT } from "../i18n";
import { useHosts } from "../state/hosts";
import { useSessions } from "../state/sessions";
import "./PromptLine.css";

export function usePromptLocation(sessionId: string): { host: string; dir: string; branch: string | null } {
  const t = useT();
  const session = useSessions(s => s.byId[sessionId]);
  const host = useHosts(s => s.hosts.find(h => h.id === session?.host_id));
  return {
    host: host?.kind === "local" || session?.host_id === "local" ? t("host.local") : host?.name ?? session?.host_id ?? "",
    dir: session?.worktree?.path ?? session?.cwd ?? "",
    branch: session?.worktree?.branch ?? null,
  };
}

function shortFolder(dir: string): string {
  const trimmed = dir.replace(/[\\/]+$/, "");
  if (!trimmed || /^[a-z]:$/i.test(trimmed)) return dir;
  const parts = trimmed.split(/[\\/]/);
  return parts.length > 2 ? parts.slice(-2).join(dir.includes("\\") ? "\\" : "/") : trimmed;
}

export function PromptLine({ host, dir, branch, right }: { host: string; dir: string; branch: string | null; right?: ReactNode }): JSX.Element {
  return <div className="prompt-line">
    <span className="prompt-location">
      <span className="prompt-host" title={host}>{host}</span>{" "}
      <span className="prompt-separator">·</span>{" "}
      <span className="prompt-dir" title={dir}>{shortFolder(dir)}</span>
      {branch ? <> <span className="prompt-separator">·</span> <span className="prompt-branch" title={branch}>{branch}</span></> : null}
    </span>
    {right ? <div className="prompt-right">{right}</div> : null}
  </div>;
}
