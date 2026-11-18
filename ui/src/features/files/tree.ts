import type { FileEntry } from "../../bindings/FileEntry";
import type { FileKind } from "../../bindings/FileKind";
import type { GitStatus } from "../../bindings/GitStatus";
import type { Language } from "../../bindings/Language";

/** One visible row of the Files tab's tree. `open` is for a folder: its entries are (or are being) shown below it. */
export type Row = { path: string; name: string; kind: FileKind; ignored: boolean; depth: number; open: boolean };

/** What the status of the worktree says about the tree: the letter of each changed file, and every folder that holds one. */
export type Marks = { files: ReadonlyMap<string, string>; dirs: ReadonlySet<string> };

const lower = (text: string) => text.toLowerCase();
/** Name order of the core's listing: ignoring case, then as written. */
const compare = (a: string, b: string) => (lower(a) < lower(b) ? -1 : lower(a) > lower(b) ? 1 : a < b ? -1 : a > b ? 1 : 0);

/**
 * The rows of the lazily loaded tree: the entries of `dir` (the root by default), and right under each open folder the
 * entries of that folder. A folder that is open but whose entries have not arrived yet has none below it.
 */
export function rowsOf(dirs: Record<string, FileEntry[] | undefined>, open: ReadonlySet<string>, showGitIgnored = true, dir = "", depth = 0): Row[] {
  return (dirs[dir] ?? []).flatMap(entry => {
    if (entry.ignored && !showGitIgnored) return [];
    const isOpen = entry.kind === "dir" && open.has(entry.path);
    const row: Row = { ...entry, depth, open: isOpen };
    return isOpen ? [row, ...rowsOf(dirs, open, showGitIgnored, entry.path, depth + 1)] : [row];
  });
}

type Node = { dirs: Map<string, Node>; files: string[] };

/** The rows for the filter box: the matched files with the folders above them, in the tree's order, every folder open. */
export function rowsOfPaths(paths: readonly string[]): Row[] {
  const root: Node = { dirs: new Map(), files: [] };
  for (const path of paths) {
    const parts = path.split("/");
    let node = root;
    for (const part of parts.slice(0, -1)) {
      let next = node.dirs.get(part);
      if (!next) node.dirs.set(part, (next = { dirs: new Map(), files: [] }));
      node = next;
    }
    node.files.push(parts.at(-1)!);
  }
  const walk = (node: Node, prefix: string, depth: number): Row[] => [
    ...[...node.dirs.keys()].sort(compare).flatMap((name): Row[] => [
      { path: prefix + name, name, kind: "dir", ignored: false, depth, open: true },
      ...walk(node.dirs.get(name)!, `${prefix}${name}/`, depth + 1),
    ]),
    ...node.files.sort(compare).map((name): Row => ({ path: prefix + name, name, kind: "file", ignored: false, depth, open: false })),
  ];
  return walk(root, "", 0);
}

/** A changed file shows the letter of its worktree side, or of its index side when the worktree has none (the Changes tab's rows). */
export function marksOf(status: GitStatus | null): Marks {
  const files = new Map<string, string>();
  const dirs = new Set<string>();
  for (const file of status?.files ?? []) {
    files.set(file.path, file.worktree !== "." ? file.worktree : file.index);
    const parts = file.path.split("/");
    for (let n = 1; n < parts.length; n++) dirs.add(parts.slice(0, n).join("/"));
  }
  return { files, dirs };
}

/** `rel` (from the root, with `/`) as a path of the machine: the separator the root's own path uses. */
export function absolutePath(root: string, rel: string): string {
  const separator = root.includes("\\") ? "\\" : "/";
  const base = root.replace(/[\\/]+$/, "");
  return rel === "" ? base : base + separator + rel.split("/").join(separator);
}

/** Only these are shown rendered; every other text file is shown as code. */
export function isMarkdown(path: string): boolean {
  return /\.(md|markdown)$/i.test(path);
}

/** `1023 B`, `4.0 KB`, `5.0 MB`: one decimal, the decimal sign of the language. */
export function formatSize(bytes: number, language: Language): string {
  if (bytes < 1024) return `${bytes} B`;
  const [value, unit] = bytes < 1048576 ? [bytes / 1024, "KB"] : [bytes / 1048576, "MB"];
  const text = value.toLocaleString(language === "vi" ? "vi-VN" : "en-US", { minimumFractionDigits: 1, maximumFractionDigits: 1 });
  return `${text} ${unit}`;
}
