import { expect, test } from "vitest";
import main from "../main.tsx?raw";
import base from "./base.css?raw";

const uncommented = (source: string) => source.replace(/\/\*[\s\S]*?\*\//g, "");
const sheets = import.meta.glob<string>("../**/*.css", { query: "?raw", import: "default", eager: true });

test("global styles load once, in order, before application modules", () => {
  const imports = [...uncommented(main).matchAll(/^import\s+(?:[^;]*?\s+from\s+)?["']([^"']+)["'];/gm)]
    .map(match => match[1]!);
  const local = imports.filter(path => path.startsWith("."));
  expect(local.slice(0, 3)).toEqual([
    "./styles/tokens.css",
    "./styles/base.css",
    "./ui/primitives.css",
  ]);
  for (const path of local.slice(0, 3)) expect(local.filter(value => value === path)).toHaveLength(1);
  expect(local).toContain("./app/App");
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
