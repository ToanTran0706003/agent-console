import type { JSX, ReactNode } from "react";
import { useT } from "../i18n";
import { useHosts } from "../state/hosts";
import { useSessions } from "../state/sessions";
import { Icon } from "./Icon";
import "./PromptLine.css";

export function usePromptLocation(sessionId: string): { host: string; dir: string; branch: string | null; remote: boolean } {
  const t = useT();
  const session = useSessions(s => s.byId[sessionId]);
  const host = useHosts(s => s.hosts.find(h => h.id === session?.host_id));
  return {
    host: host?.kind === "local" || session?.host_id === "local" ? t("host.local") : host?.name ?? session?.host_id ?? "",
    dir: session?.worktree?.path ?? session?.cwd ?? "",
    branch: session?.worktree?.branch ?? null,
    remote: !!host && host.kind !== "local",
  };
}

function shortFolder(dir: string): string {
  const trimmed = dir.replace(/[\\/]+$/, "");
  if (!trimmed || /^[a-z]:$/i.test(trimmed)) return dir;
  const parts = trimmed.split(/[\\/]/);
  return parts.length > 2 ? parts.slice(-2).join(dir.includes("\\") ? "\\" : "/") : trimmed;
}

export function PromptLine({ host, dir, branch, remote = false, right }: { host: string; dir?: string; branch: string | null; remote?: boolean; right?: ReactNode }): JSX.Element {
  const folder = dir === undefined ? "" : shortFolder(dir);
  return <div className="prompt-line">
    <span className="prompt-location" role="group" aria-label={[host, folder, branch].filter(Boolean).join(" · ")}>
      <span className="prompt-host" title={host}><Icon name={remote ? "server" : "monitor"} size={12} /><span>{host}</span></span>
      {dir !== undefined ? <span className="prompt-dir" title={dir}><Icon name="folder" size={12} /><span>{folder}</span></span> : null}
      {branch ? <span className="prompt-branch" title={branch}><Icon name="branch" size={12} /><span>{branch}</span></span> : null}
    </span>
    {right ? <div className="prompt-right">{right}</div> : null}
  </div>;
}
