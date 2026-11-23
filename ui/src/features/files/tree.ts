import type { FileEntry } from "../../bindings/FileEntry";
import type { FileKind } from "../../bindings/FileKind";
import type { GitStatus } from "../../bindings/GitStatus";
import type { UiLanguage } from "../../i18n";

/**
 * One visible row of the Files tab's tree. `open` is for a folder: its entries are (or are being) shown below it. A row of
 * folders merged into one (S-DT-10) has the names of all of them in `name` ("web/app/ui"), the path of the last in `path`
 * (it is that folder that opens, shuts and is copied) and, in `top`, the path of the first.
 */
export type EntryRow = { path: string; name: string; kind: FileKind; ignored: boolean; depth: number; open: boolean; top?: string };
export type Row = EntryRow | { kind: "more"; path: string; dir: string; depth: number; rest: number };
/** What a row is while the tree changes around it: a merged row is the folder it starts at, whatever its chain is now, so the row that has the focus stays the same row. */
export const rowKey = (row: Row): string => (row.kind === "more" ? row.path : (row.top ?? row.path));
export const FOLDER_PAGE = 500;

/** What the status of the worktree says about the tree: the letter of each changed file, and every folder that holds one. */
export type Marks = { files: ReadonlyMap<string, string>; dirs: ReadonlySet<string> };

const lower = (text: string) => text.toLowerCase();
/** Name order of the core's listing: ignoring case, then as written. */
const compare = (a: string, b: string) => (lower(a) < lower(b) ? -1 : lower(a) > lower(b) ? 1 : a < b ? -1 : a > b ? 1 : 0);

/**
 * The rows of the lazily loaded tree: the entries of `dir` (the root by default), and right under each open folder the
 * entries of that folder. A folder that is open but whose entries have not arrived yet has none below it. A folder whose
 * only shown entry is a folder is merged with it into one row, and so on down (S-DT-10), as far as the folders have been
 * read: what is inside a folder that was never opened is not known.
 */
export function rowsOf(dirs: Record<string, FileEntry[] | undefined>, open: ReadonlySet<string>, showGitIgnored = true, limits: ReadonlyMap<string, number> = new Map(), dir = "", depth = 0): Row[] {
  const shown = (path: string) => (dirs[path] ?? []).filter(entry => showGitIgnored || !entry.ignored);
  const onlyFolder = (entry: FileEntry): FileEntry | undefined => {
    const only = entry.kind === "dir" ? shown(entry.path) : [];
    return only.length === 1 && only[0]!.kind === "dir" ? only[0] : undefined;
  };
  const entries = shown(dir);
  const limit = limits.get(dir) ?? FOLDER_PAGE;
  const rows = entries.slice(0, limit).flatMap((entry): Row[] => {
    let last = entry;
    let name = entry.name;
    let ignored = entry.ignored;
    for (let next = onlyFolder(last); next; next = onlyFolder(last)) {
      last = next;
      name += `/${last.name}`;
      ignored ||= last.ignored;
    }
    const isOpen = last.kind === "dir" && open.has(last.path);
    const row: Row = { ...last, name, ignored, depth, open: isOpen, ...(last === entry ? {} : { top: entry.path }) };
    return isOpen ? [row, ...rowsOf(dirs, open, showGitIgnored, limits, last.path, depth + 1)] : [row];
  });
  if (entries.length > limit) rows.push({ kind: "more", path: "\u0000more:" + dir, dir, depth, rest: entries.length - limit });
  return rows;
}

type Node = { dirs: Map<string, Node>; files: string[] };

/** The rows for the filter box: the matched files with the folders above them, in the tree's order, every folder open. */
export function rowsOfPaths(paths: readonly string[]): EntryRow[] {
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
  const walk = (node: Node, prefix: string, depth: number): EntryRow[] => [
    ...[...node.dirs.keys()].sort(compare).flatMap((name): EntryRow[] => [
      { path: prefix + name, name, kind: "dir", ignored: false, depth, open: true },
      ...walk(node.dirs.get(name)!, `${prefix}${name}/`, depth + 1),
    ]),
    ...node.files.sort(compare).map((name): EntryRow => ({ path: prefix + name, name, kind: "file", ignored: false, depth, open: false })),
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

/**
 * Whether the path an agent named in a `file_changed` event (relative to the folder, or full, with either slash) is `rel` of
 * the session's folder `root`. Names on Windows do not differ by case.
 */
export function isSameFile(eventPath: string, rel: string, root: string): boolean {
  const norm = (path: string) => path.replace(/\\/g, "/").replace(/^\.\//, "").toLowerCase();
  const base = `${norm(root).replace(/\/+$/, "")}/`;
  const named = norm(eventPath);
  return (named.startsWith(base) ? named.slice(base.length) : named) === norm(rel);
}

/** A name that says it is a picture the viewer draws (S-DT-9). Only a hint for the words of a refusal: the core decides by the bytes. */
export function isImage(path: string): boolean {
  return /\.(png|jpe?g|gif|webp|bmp|ico|svg)$/i.test(path);
}

/** `1023 B`, `4.0 KB`, `5.0 MB`: one decimal, the decimal sign of the language. */
export function formatSize(bytes: number, language: UiLanguage): string {
  if (bytes < 1024) return `${bytes} B`;
  const [value, unit] = bytes < 1048576 ? [bytes / 1024, "KB"] : bytes < 1073741824 ? [bytes / 1048576, "MB"] : [bytes / 1073741824, "GB"];
  const text = value.toLocaleString(language === "vi" ? "vi-VN" : "en-US", { minimumFractionDigits: 1, maximumFractionDigits: 1 });
  return `${text} ${unit}`;
}
