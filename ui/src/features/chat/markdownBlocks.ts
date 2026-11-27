export function splitMarkdownBlocks(text: string): { done: string[]; tail: string } {
  // A later definition can change an earlier block (CEO's explicit stability exception).
  if (/^[ \t]{0,3}\[[^\]\n]+\]:/m.test(text)) return { done: [], tail: text };
  const done: string[] = [];
  let start = 0, offset = 0, blank = false;
  let fence: { marker: string; length: number } | undefined;
  for (const raw of text.match(/[^\n]*\n|[^\n]+$/g) ?? []) {
    const line = raw.replace(/\r?\n$|\r$/, "");
    const empty = /^[ \t]*$/.test(line);
    // A partial list marker must not finish the previous block before its next character arrives.
    const continuation = /^[ \t>]/.test(line) || /^(?:[-+*](?:\s|$)|\d+(?:[.)](?:\s|$)|$))/.test(line);
    if (!fence && blank && !empty && !continuation) {
      done.push(text.slice(start, offset));
      start = offset;
    }
    const marker = /^ {0,3}(`{3,}|~{3,})(.*)$/.exec(line);
    if (marker) {
      if (!fence) fence = { marker: marker[1]![0]!, length: marker[1]!.length };
      else if (marker[1]![0] === fence.marker && marker[1]!.length >= fence.length && marker[2]!.trim() === "") fence = undefined;
    }
    blank = !fence && empty;
    offset += raw.length;
  }
  return { done, tail: text.slice(start) };
}
