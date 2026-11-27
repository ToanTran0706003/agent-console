import { expect, test } from "vitest";
import { splitMarkdownBlocks } from "./markdownBlocks";

// S-RS-14: boundaries preserve lists, quotes, indentation and fences instead of changing their markdown.
test("split_table", () => {
  const cases: [string, string[], string][] = [
    ["First.\n\nSecond.", ["First.\n\n"], "Second."],
    ["```ts\na\n\nb\n```\n\nNext.", ["```ts\na\n\nb\n```\n\n"], "Next."],
    ["~~~\na\n\nb\n~~~\n\nNext.", ["~~~\na\n\nb\n~~~\n\n"], "Next."],
    ["```ts\na\n\nb", [], "```ts\na\n\nb"],
    ["- one\n\n- two\n\nNext.", ["- one\n\n- two\n\n"], "Next."],
    ["> one\n\n> two\n\nNext.", ["> one\n\n> two\n\n"], "Next."],
    ["One.\n\n  continued\n\nNext.", ["One.\n\n  continued\n\n"], "Next."],
    ["# Heading\n\nParagraph.", ["# Heading\n\n"], "Paragraph."],
    ["One.\n\n", [], "One.\n\n"],
    ["", [], ""],
  ];
  for (const [text, done, tail] of cases) {
    const result = splitMarkdownBlocks(text);
    expect(result, text).toEqual({ done, tail });
    expect(result.done.join("") + result.tail).toBe(text);
  }
});

// S-RS-14: a definition can change an earlier block, so the whole document must stay together.
test("definitions_turn_the_split_off", () => {
  const before = "A\n\nB";
  expect(splitMarkdownBlocks(before).done).toEqual(["A\n\n"]);
  const later = before + "\n\n[ref]: https://example.com";
  expect(splitMarkdownBlocks(later)).toEqual({ done: [], tail: later });
  for (const text of ["[link][ref]\n\nNext.\n\n[ref]: https://example.com", "A note[^1].\n\nNext.\n\n[^1]: Footnote."]) {
    expect(splitMarkdownBlocks(text)).toEqual({ done: [], tail: text });
  }
});

// S-RS-14: finishing a block cannot invalidate already memoised prefixes.
test("done_blocks_are_stable_as_the_text_grows", () => {
  const text = ("A **paragraph**.\n\n- one\n\n- two\n\n1. numbered\n\n2. next\n\n> quote\n\n> continuation\n\n```ts\na\n\nb\n```\n\nNext.\n\n").repeat(26);
  for (const sample of [text, text.replaceAll("\n", "\r\n")]) {
    let previous: string[] = [];
    for (let end = 0; end <= sample.length; end++) {
      const prefix = sample.slice(0, end), result = splitMarkdownBlocks(prefix);
      expect(result.done.slice(0, previous.length)).toEqual(previous);
      expect(result.done.join("") + result.tail).toBe(prefix);
      previous = result.done;
    }
  }
});
