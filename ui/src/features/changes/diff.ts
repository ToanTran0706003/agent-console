import type { GitFileStatus } from "../../bindings/GitFileStatus";
import type { GitStatus } from "../../bindings/GitStatus";
import type { Session } from "../../bindings/Session";

/** Remote storage exposes an absolute POSIX path. Older remote sessions can own a Windows worktree. */
export function isRemoteWorktree(session: Session | undefined): boolean {
  return Boolean(session && session.host_id !== "local" && /^\/(?!\/)/.test(session.worktree?.path ?? ""));
}

/** One line of a unified diff as the viewer draws it. `text` has no `+` / `-` / space sign and no trailing `\r`. */
export type DiffLine = { kind: "meta" | "hunk" | "add" | "del" | "ctx" | "note"; text: string; oldNo?: number; newNo?: number };

/** How many lines the viewer draws before it offers "Show all": a huge diff must not freeze the window. */
export const DIFF_RENDER_LIMIT = 3000;

const HUNK = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/;

/**
 * Splits a unified diff into lines and numbers them. Everything before the first hunk header (`diff --git`, `index`,
 * `---`, `+++`) is `meta`; inside a hunk the first character is the sign, so a deleted line that reads `-- x` is a `del`,
 * not a file header. `\ No newline at end of file` and `Binary files … differ` are `note`s. CRLF output is cleaned and the
 * empty element after a final newline is dropped.
 */
export function parseUnifiedDiff(text: string): DiffLine[] {
  const raw = text.split("\n");
  if (raw.at(-1) === "") raw.pop();
  const lines: DiffLine[] = [];
  let inHunk = false;
  let oldNo = 0;
  let newNo = 0;
  for (const rawLine of raw) {
    const line = rawLine.endsWith("\r") ? rawLine.slice(0, -1) : rawLine;
    const hunk = HUNK.exec(line);
    if (hunk) {
      inHunk = true;
      oldNo = Number(hunk[1]);
      newNo = Number(hunk[2]);
      lines.push({ kind: "hunk", text: line });
    } else if (line.startsWith("\\") || line.startsWith("Binary files ")) {
      lines.push({ kind: "note", text: line });
    } else if (!inHunk || line.startsWith("diff --git ")) {
      inHunk = false; // a second file's header
      lines.push({ kind: "meta", text: line });
    } else if (line.startsWith("+")) {
      lines.push({ kind: "add", text: line.slice(1), newNo: newNo++ });
    } else if (line.startsWith("-")) {
      lines.push({ kind: "del", text: line.slice(1), oldNo: oldNo++ });
    } else {
      // a space; or a blank line that a tool trimmed
      lines.push({ kind: "ctx", text: line.slice(1), oldNo: oldNo++, newNo: newNo++ });
    }
  }
  return lines;
}

/**
 * The three lists of the Changes tab. A file with a staged and an unstaged half (`MM`) is in both Staged and Changes;
 * an unmerged file (`UU`) too. Untracked files (`??`) are only in Untracked. Order is the status order.
 */
export function groupFiles(s: GitStatus): { staged: GitFileStatus[]; changes: GitFileStatus[]; untracked: GitFileStatus[] } {
  return {
    staged: s.files.filter(f => f.index !== "." && f.index !== "?"),
    changes: s.files.filter(f => f.worktree !== "." && f.worktree !== "?"),
    untracked: s.files.filter(f => f.index === "?"),
  };
}

export type Group = "staged" | "changes" | "untracked";
/** The file whose diff is open: a partly staged file is in two lists, so the list is part of the identity. */
export type Selection = { group: Group; path: string };

const GROUP_IDS: Group[] = ["staged", "changes", "untracked"];

/**
 * After a new status: keep the picked file, follow it to the list it moved to (staging a file moves it from Changes to
 * Staged), or let go of it (`null`) when it is no longer changed (committed, discarded, reverted by the agent). Returns the
 * same object when nothing moved, so a caller can tell.
 */
export function reconcile(selected: Selection | null, status: GitStatus): Selection | null {
  if (selected === null) return null;
  const groups = groupFiles(status);
  if (groups[selected.group].some(f => f.path === selected.path)) return selected;
  const moved = GROUP_IDS.find(id => groups[id].some(f => f.path === selected.path));
  return moved ? { group: moved, path: selected.path } : null;
}

/**
 * The status letter of a file whose diff is open (S-DT-3, M28-T10): its letter in the list it is in now (`M`, `A`, `D`, `?`…), null before
 * the status is known or once the file is no longer changed.
 */
export function statusLetter(open: Selection, status: GitStatus | null): string | null {
  if (!status) return null;
  const now = reconcile(open, status);
  const file = now && status.files.find(f => f.path === now.path);
  return now && file ? (now.group === "staged" ? file.index : file.worktree) : null;
}
