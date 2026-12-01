/** Offsets are UTF-16 offsets in the supplied terminal text. */
export function fileLinks(text: string, posix: boolean): { start: number; end: number; path: string; line: number; column?: number }[] {
  const links: ReturnType<typeof fileLinks> = [];
  for (const token of text.matchAll(/[^\s\u0000-\u001f"'<>|\[\]{}]+/gu)) {
    const value = token[0].replace(/^\(+/, "");
    if (/[a-z][a-z\d+.-]*:\/\//i.test(value)) continue;
    const match = /^([^():]+|[A-Za-z]:[\\/][^():]+)(?::(\d+)(?::(\d+))?|\((\d+),(\d+)\))(?=[.,:)]*$)/u.exec(value);
    if (!match) continue;
    const path = match[1]!;
    const windows = /^(?:[A-Za-z]:[\\/]|\\\\)/.test(path);
    if (!/\D/u.test(path) || (posix ? windows || path.includes("\\") : path.startsWith("/"))) continue;
    const line = Number(match[2] ?? match[4]);
    const rawColumn = match[3] ?? match[5];
    const column = rawColumn === undefined ? undefined : Number(rawColumn);
    if (!Number.isInteger(line) || line < 1 || line > 0xffffffff || (column !== undefined && (column < 1 || column > 0xffffffff))) continue;
    const start = token.index + token[0].length - value.length;
    links.push({ start, end: start + match[0].length, path, line, ...(column === undefined ? {} : { column }) });
  }
  return links;
}
