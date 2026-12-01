import { expect, test } from "vitest";
import { fileLinks } from "./links";

// S-VI-7, S-TM-4
test("finds_relative_and_absolute_file_lines", () => {
  for (const [text, path, line, column] of [
    ["src/main.ts:42:7", "src/main.ts", 42, 7],
    ["  at src/main.ts(42,7): error", "src/main.ts", 42, 7],
    ["C:\\work\\src\\main.rs:42", "C:\\work\\src\\main.rs", 42, undefined],
    ["C:\\work folder\\src\\main.rs:42:7", "C:\\work folder\\src\\main.rs", 42, 7],
    ["C:/work/src/main.rs(42,7)", "C:/work/src/main.rs", 42, 7],
    ["./src/café.ts:3", "./src/café.ts", 3, undefined],
    ["[src/main.ts:3:2]", "src/main.ts", 3, 2],
  ] as const) {
    const [link] = fileLinks(text, false);
    expect(link, text).toMatchObject({ path, line });
    expect(link?.column).toBe(column);
    expect(text.slice(link!.start, link!.end)).toBe(
      text.includes("(") ? `${path}(${line},${column})` : `${path}:${line}${column === undefined ? "" : `:${column}`}`,
    );
  }
  expect(fileLinks("a.ts:1 then b.rs:2:4", false).map(link => link.path)).toEqual(["a.ts", "b.rs"]);
});

// S-VI-7, S-TM-4
test("ignores_urls_and_times", () => {
  for (const text of [
    "https://example.com/src/a.ts:3:4", "http://localhost:1420/a.ts:3", "file:///C:/work/a.ts:3",
    "12:30:45", "src/a.ts:0", "src/a.ts:3:0", "src/a.ts:4294967296", "src/a.ts:3:4294967296",
  ]) expect(fileLinks(text, false), text).toEqual([]);
  expect(fileLinks("https://example.com/a.ts:3 src/real.ts:4", false).map(link => link.path)).toEqual(["src/real.ts"]);
});

// S-VI-7, S-TM-4, S-VM-13
test("posix_paths_only_in_remote_sessions", () => {
  const text = "/home/u/w/src/a.ts:3 C:\\work\\a.ts:4 C:/work/b.ts:5 src/relative.ts:6";
  expect(fileLinks(text, true).map(({ path, line }) => ({ path, line }))).toEqual([
    { path: "/home/u/w/src/a.ts", line: 3 }, { path: "src/relative.ts", line: 6 },
  ]);
  expect(fileLinks(text, false).map(link => link.path)).toEqual(["C:\\work\\a.ts", "C:/work/b.ts", "src/relative.ts"]);
});

// S-VI-7, S-TM-4
test("ignores_unc_paths", () => {
  for (const text of [String.raw`\\host\share\a.ts:3`, String.raw`\\?\UNC\host\share\a.ts:3`, String.raw`\\.\pipe\x:3`]) {
    expect(fileLinks(text, false), text).toEqual([]);
    expect(fileLinks(text, true), text).toEqual([]);
  }
});
