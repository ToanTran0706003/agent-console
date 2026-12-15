import { expect, test } from "vitest";
import main from "../main.tsx?raw";
import base from "./base.css?raw";

const uncommented = (source: string) => source.replace(/\/\*[\s\S]*?\*\//g, "");
const sheets = import.meta.glob<string>("../**/*.css", { query: "?raw", import: "default", eager: true });

test("currentApp loads global styles once, in order, before the current application", () => {
  const source = uncommented(main);
  const body = source.match(/async function currentApp\(\)\s*\{([^}]+)\}/)?.[1] ?? "";
  const imports = [...body.matchAll(/(await|return)\s+import\(["']([^"']+)["']\)/g)];
  const expected = ["./styles/tokens.css", "./styles/base.css", "./ui/primitives.css", "./app/App"];
  expect(imports.map(match => match[2])).toEqual(expected);
  expect(imports.map(match => match[1])).toEqual(["await", "await", "await", "return"]);
  for (const path of expected) expect(source.split(path), path).toHaveLength(2);
});

test("base keeps fonts but does not inline another copy of primitives", () => {
  expect(uncommented(base)).toMatch(/@import\s+["']\.\/fonts\.css["']/);
  expect(uncommented(base)).not.toMatch(/@import\s+[^;]*primitives\.css/);
});

test("no stylesheet imports primitives through CSS", () => {
  for (const [path, css] of Object.entries(sheets)) {
    expect(uncommented(css), path).not.toMatch(/@import\s+[^;]*primitives\.css/);
  }
});
