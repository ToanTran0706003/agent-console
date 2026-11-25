import { expect, test } from "vitest";

/** Every interface source that ships (no test files, no generated bindings), as text. */
const sources = import.meta.glob(["./**/*.ts", "./**/*.tsx", "!./**/*.test.ts", "!./**/*.test.tsx", "!./bindings/**", "!./test/**"], {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

/** Network APIs a page could use to send something out. A method named `fetch` (`.fetch(`, or a typed `fetch(api: Api)` signature) is not one. */
const NETWORK = [/(?<![.\w])fetch\s*\((?!\s*\w+\s*:)/, /\b(?:window|globalThis|self)\.fetch\s*\(/, /\bXMLHttpRequest\b/, /\bWebSocket\b/, /\bEventSource\b/, /\bsendBeacon\b/];

/** Where the interface may use one, and why (S-HD-2). */
const ALLOWED: Record<string, string> = {
  "./features/background/firstFrame.ts": "reads the background picture from the app's own acbg scheme",
};

// S-HD-2
test("the interface uses no network API outside its allow-list", () => {
  const found = Object.entries(sources)
    .filter(([, text]) => NETWORK.some(pattern => pattern.test(text)))
    .map(([path]) => path)
    .sort();
  expect(found).toEqual(Object.keys(ALLOWED).sort());
});

// S-HD-2
test("the allowed fetch only reads the acbg scheme", () => {
  const text = sources["./features/background/firstFrame.ts"]!;
  expect(text).toMatch(/fetch\(url\)/);
  expect(Object.keys(sources).some(path => path.endsWith("ipc/tauri.ts") && /convertFileSrc\([^)]*"acbg"\)/.test(sources[path]!))).toBe(true);
});
