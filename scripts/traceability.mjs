// SPEC traceability (M9-T06): which test covers which requirement of docs/product/SPEC.md.
//
// A test covers a requirement when its name, the title of a `describe` around it, or a comment on the line above it
// contains the id (`S-CH-7`). In Rust the comment sits above `#[test]`. `node scripts/traceability.mjs` writes
// docs/product/TRACEABILITY.md; `--check` (part of `npm run check`) fails for a requirement with no test that is not
// listed, with a reason, under "Accepted gaps" in that file, and for an id in a test that the SPEC does not have.
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ID = /(?<![A-Za-z0-9-])S-[A-Z]+-\d+(?![A-Za-z0-9])/g;
const idsIn = text => [...text.matchAll(ID)].map(m => m[0]);

/** Every `**S-XX-n**` of the SPEC, once, in the order it has them. */
export function collectSpecIds(specMd) {
  return [...new Set([...specMd.matchAll(/\*\*(S-[A-Z]+-\d+)\*\*/g)].map(m => m[1]))];
}

// The ids in the run of comment lines (`//` or block comments) that ends right above `lineNo`; a blank line ends the run.
function commentIdsAbove(lines, lineNo) {
  const ids = [];
  for (let k = lineNo - 1; k >= 0; k--) {
    const line = lines[k].trim();
    if (!/^(\/\/|\/\*|\*)/.test(line)) break;
    ids.push(...idsIn(line));
  }
  return ids;
}

const JS_TEST =
  /(?<![\w.$])(?:describe|test|it)(?:\.\w+)*(?:\([^()]*(?:\([^()]*\)[^()]*)*\))?\(\s*(["'`])((?:\\.|(?!\1)[^\\])*)\1/g;

/** `{ title, ids }` for every test and `describe` of a JS/TS file. */
function jsTests(text) {
  const lines = text.split("\n");
  const found = [];
  for (const m of text.matchAll(JS_TEST)) {
    const lineNo = text.slice(0, m.index).split("\n").length - 1;
    found.push({ title: m[2], ids: [...idsIn(m[2]), ...commentIdsAbove(lines, lineNo)] });
  }
  return found;
}

/** `{ title, ids }` for every `#[test]` / `#[tokio::test]` function; the ids come from the comment above its attributes. */
function rustTests(text) {
  const found = [];
  let ids = [];
  let isTest = false;
  let comment = [];
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    if (/^\/\//.test(line)) {
      comment = isTest || ids.length ? [] : comment;
      comment.push(...idsIn(line));
      continue;
    }
    if (/^#\[/.test(line)) {
      if (!isTest && !ids.length) ids = comment;
      isTest ||= /#\[(?:\w+::)*test\b/.test(line);
      const fn = line.match(/\bfn\s+(\w+)/);
      if (fn && isTest) {
        found.push({ title: fn[1], ids });
        ids = [];
        isTest = false;
      }
      comment = [];
      continue;
    }
    const fn = line.match(/\bfn\s+(\w+)/);
    if (fn && isTest) found.push({ title: fn[1], ids });
    ids = [];
    isTest = false;
    comment = [];
  }
  return found;
}

/** id → the tests (`path::name`) that cover it. */
export function collectCoverage(files) {
  const coverage = new Map();
  for (const { path, text } of files) {
    for (const { title, ids } of path.endsWith(".rs") ? rustTests(text) : jsTests(text)) {
      for (const id of new Set(ids)) {
        const list = coverage.get(id) ?? [];
        const entry = `${path}::${title}`;
        if (!list.includes(entry)) list.push(entry);
        coverage.set(id, list);
      }
    }
  }
  return coverage;
}

/** id → reason, from the "Accepted gaps" section: lines `- S-XX-n: reason` (or `—`, `–`, `-` for the colon). */
export function acceptedGaps(md) {
  const accepted = new Map();
  const section = md.match(/^## Accepted gaps[^\n]*\n([\s\S]*?)(?=^## |(?![\s\S]))/m)?.[1] ?? "";
  for (const line of section.split("\n")) {
    const m = line.match(/^[-*]\s+(S-[A-Z]+-\d+)\s*(?::|—|–|-)\s*(\S.*)$/);
    if (m) accepted.set(m[1], m[2].trim());
  }
  return accepted;
}

export function missingIds(ids, coverage, accepted = new Map()) {
  return ids.filter(id => !coverage.get(id)?.length && !accepted.has(id));
}

export function renderTable(ids, coverage, accepted = new Map()) {
  const rows = ids.map(id => {
    const tests = coverage.get(id);
    const cell = tests?.length
      ? tests.map(t => t.replaceAll("|", "\\|")).join("<br>")
      : accepted.has(id)
        ? `**ACCEPTED GAP**: ${accepted.get(id)}`
        : "**MISSING**";
    return `| ${id} | ${cell} |`;
  });
  return ["| Requirement | Tests |", "|---|---|", ...rows, ""].join("\n");
}

const HEADER =
  "# SPEC traceability\n\n" +
  "Written by `node scripts/traceability.mjs` from `docs/product/SPEC.md` and the tests; the table is not edited by hand. " +
  "A test covers a requirement when its name, a `describe` title or the comment right above it (above `#[test]` in Rust) holds the id. " +
  "`npm run check` runs `node scripts/traceability.mjs --check`: it fails for a requirement with no test that is not under \"Accepted gaps\" with a reason.\n";
const DEFAULT_SECTIONS = "\n## Accepted gaps\n\nNone.\n\n## Visual deltas\n\nNone recorded.\n";

/** The file with its Requirements table replaced and every other section left as a person wrote it. */
export function buildDocument(existing, table) {
  const body = `## Requirements\n\n${table}`;
  if (!existing) return `${HEADER}\n${body}${DEFAULT_SECTIONS}`;
  if (/^## Requirements\s*$/m.test(existing)) {
    return existing.replace(/^## Requirements\s*\n[\s\S]*?(?=^## |(?![\s\S]))/m, `${body}\n`);
  }
  return `${existing.replace(/\s*$/, "\n")}\n${body}`;
}

const SKIP_DIRS = new Set(["node_modules", "target", "dist", ".git", "bindings", "fixtures"]);

function walk(dir, visit) {
  if (!existsSync(dir)) return;
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.isDirectory()) {
      if (!SKIP_DIRS.has(entry.name)) walk(join(dir, entry.name), visit);
    } else visit(join(dir, entry.name));
  }
}

/** Every file that can hold a test: UI tests, script tests, Rust sources and integration tests. */
export function testFiles(root) {
  const files = [];
  const add = path => {
    const rel = relative(root, path).replaceAll("\\", "/");
    // this file's own tests hold sample test code in strings; they are not tests of the SPEC
    if (rel === "scripts/traceability.test.mjs") return;
    files.push({ path: rel, text: readFileSync(path, "utf8") });
  };
  walk(join(root, "ui/src"), p => /\.test\.(tsx?|mjs|js)$/.test(p) && add(p));
  walk(join(root, "scripts"), p => /\.test\.mjs$/.test(p) && add(p));
  walk(join(root, "crates"), p => p.endsWith(".rs") && add(p));
  walk(join(root, "src-tauri/src"), p => p.endsWith(".rs") && add(p));
  return files;
}

/** `{ code, out }`: what the command line does. Nothing here exits the process. */
export function run(root, argv) {
  const specPath = join(root, "docs/product/SPEC.md");
  if (!existsSync(specPath)) return { code: 1, out: `Missing ${specPath}` };
  const ids = collectSpecIds(readFileSync(specPath, "utf8"));
  const coverage = collectCoverage(testFiles(root));
  const docPath = join(root, "docs/product/TRACEABILITY.md");
  const existing = existsSync(docPath) ? readFileSync(docPath, "utf8") : "";
  const accepted = acceptedGaps(existing);
  const missing = missingIds(ids, coverage, accepted);

  if (argv.includes("--check")) {
    const unknown = [...coverage.keys()].filter(id => !ids.includes(id));
    const problems = [];
    if (missing.length) {
      problems.push(
        `Requirements without a test: ${missing.join(", ")}.\n` +
          "Put the id in a test name, a describe title or a comment right above the test, or list it under \"Accepted gaps\" in docs/product/TRACEABILITY.md with a reason.",
      );
    }
    if (unknown.length) {
      problems.push(`Ids cited by tests that docs/product/SPEC.md does not have: ${unknown.map(id => `${id} (${coverage.get(id)[0]})`).join(", ")}.`);
    }
    return problems.length ? { code: 1, out: problems.join("\n") } : { code: 0, out: `All ${ids.length} requirements are covered or accepted.` };
  }

  mkdirSync(dirname(docPath), { recursive: true });
  writeFileSync(docPath, buildDocument(existing, renderTable(ids, coverage, accepted)));
  return { code: 0, out: `Wrote docs/product/TRACEABILITY.md: ${ids.length} requirements, ${missing.length} missing, ${accepted.size} accepted gaps.` };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const result = run(resolve(dirname(fileURLToPath(import.meta.url)), ".."), process.argv.slice(2));
  (result.code ? console.error : console.log)(result.out);
  process.exitCode = result.code;
}
