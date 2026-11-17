import { after, test } from "node:test";
import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { acceptedGaps, collectCoverage, collectSpecIds, missingIds, renderTable, run } from "./traceability.mjs";

test("collects ids and coverage", () => {
  const ids = collectSpecIds("- **S-GL-1** Lang\n- **S-CH-7** Perm\n");
  assert.deepEqual(ids, ["S-GL-1", "S-CH-7"]);
  const cov = collectCoverage([
    { path: "a.test.tsx", text: 'describe("S-CH-7 permission card", () => { it("x", () => {}) })' },
    { path: "b.rs", text: "// S-GL-1\n#[test] fn lang_default_vi() {}" },
  ]);
  assert.deepEqual(cov.get("S-CH-7"), ["a.test.tsx::S-CH-7 permission card"]);
  assert.deepEqual(cov.get("S-GL-1"), ["b.rs::lang_default_vi"]);
  assert.match(renderTable(["S-GL-1", "S-XX-9"], cov), /\| S-XX-9 \| \*\*MISSING\*\* \|/);
});

test("ids are taken only from bold markers, once each, in order", () => {
  assert.deepEqual(collectSpecIds("S-GL-1 plain\n- **S-SB-10** a\n- **S-SB-2** b\n- **S-SB-10** again\n"), ["S-SB-10", "S-SB-2"]);
  assert.deepEqual(collectSpecIds(""), []);
});

test("a test is covered by its title, a describe title, or a comment on the line above", () => {
  const cov = collectCoverage([
    {
      path: "x.test.tsx",
      text: [
        '// S-CG-1',
        'test("lists the groups", () => {});',
        'it("S-CG-2 shows the diff", () => {});',
        'test(`S-CG-3 and S-CG-4 together`, async () => {});',
        'describe.each(["a"])("S-SB-1 badge %s", () => {});',
        "test.skip('S-SB-2 skipped but named', () => {});",
        '',
        '// S-SB-3',
        '',
        'test("a blank line breaks the link", () => {});',
        'test(',
        '  "S-SB-4 title on its own line",',
        '  () => {},',
        ');',
      ].join("\n"),
    },
  ]);
  assert.deepEqual(cov.get("S-CG-1"), ["x.test.tsx::lists the groups"]);
  assert.deepEqual(cov.get("S-CG-2"), ["x.test.tsx::S-CG-2 shows the diff"]);
  assert.deepEqual(cov.get("S-CG-3"), ["x.test.tsx::S-CG-3 and S-CG-4 together"]);
  assert.deepEqual(cov.get("S-CG-4"), ["x.test.tsx::S-CG-3 and S-CG-4 together"]);
  assert.deepEqual(cov.get("S-SB-1"), ["x.test.tsx::S-SB-1 badge %s"]);
  assert.deepEqual(cov.get("S-SB-2"), ["x.test.tsx::S-SB-2 skipped but named"]);
  assert.equal(cov.get("S-SB-3"), undefined);
  assert.deepEqual(cov.get("S-SB-4"), ["x.test.tsx::S-SB-4 title on its own line"]);
});

test("one comment can name several ids, and a comment block is read as a whole", () => {
  const cov = collectCoverage([
    { path: "y.test.ts", text: "// S-AP-1, S-AP-2\n// and S-AP-3\ntest(\"browse\", () => {});" },
  ]);
  for (const id of ["S-AP-1", "S-AP-2", "S-AP-3"]) assert.deepEqual(cov.get(id), ["y.test.ts::browse"], id);
});

test("Rust: a comment above #[test], with other attributes between, names the test; so does tokio::test", () => {
  const cov = collectCoverage([
    {
      path: "crates/a.rs",
      text: [
        "// S-GL-2",
        "#[cfg(windows)]",
        "#[test]",
        "fn theme_system() {}",
        "",
        "// S-GL-3",
        "#[tokio::test]",
        "async fn app_name() {}",
        "",
        "// S-GL-4",
        "fn not_a_test() {}",
        "",
        "/// S-GL-5",
        "#[test]",
        "fn doc_comment() {}",
      ].join("\n"),
    },
  ]);
  assert.deepEqual(cov.get("S-GL-2"), ["crates/a.rs::theme_system"]);
  assert.deepEqual(cov.get("S-GL-3"), ["crates/a.rs::app_name"]);
  assert.equal(cov.get("S-GL-4"), undefined);
  assert.deepEqual(cov.get("S-GL-5"), ["crates/a.rs::doc_comment"]);
});

test("the table lists every test of a requirement, keeps the spec order, and escapes pipes", () => {
  const cov = collectCoverage([
    { path: "a.test.ts", text: 'test("S-GL-1 one | pipe", () => {});\ntest("S-GL-1 two", () => {});' },
  ]);
  const table = renderTable(["S-GL-2", "S-GL-1"], cov);
  assert.equal(
    table,
    ["| Requirement | Tests |", "|---|---|", "| S-GL-2 | **MISSING** |", "| S-GL-1 | a.test.ts::S-GL-1 one \\| pipe<br>a.test.ts::S-GL-1 two |", ""].join("\n"),
  );
});

test("accepted gaps come from the Accepted gaps section, need a reason, and keep an id out of the missing list", () => {
  const md = [
    "# Traceability",
    "## Requirements",
    "| S-GL-1 | **MISSING** |",
    "## Accepted gaps",
    "- S-SH-3: window size is checked by hand (the OS window cannot be driven here)",
    "- S-NT-1 — the OS toast is seen by hand",
    "- S-ST-2",
    "- not an id: reason",
    "## Visual deltas",
    "- S-GL-1: this one is not in the gaps section",
  ].join("\n");
  const accepted = acceptedGaps(md);
  assert.deepEqual([...accepted.keys()], ["S-SH-3", "S-NT-1"]);
  assert.equal(accepted.get("S-SH-3"), "window size is checked by hand (the OS window cannot be driven here)");
  assert.equal(accepted.get("S-NT-1"), "the OS toast is seen by hand");
  const cov = collectCoverage([{ path: "a.test.ts", text: 'test("S-GL-2 x", () => {});' }]);
  assert.deepEqual(missingIds(["S-GL-1", "S-GL-2", "S-SH-3", "S-ST-2"], cov, accepted), ["S-GL-1", "S-ST-2"]);
  const rows = renderTable(["S-SH-3", "S-GL-1"], cov, accepted);
  assert.match(rows, /\| S-SH-3 \| \*\*ACCEPTED GAP\*\*: window size is checked by hand/);
  assert.match(rows, /\| S-GL-1 \| \*\*MISSING\*\* \|/);
});

const made = [];
after(() => made.forEach(dir => rmSync(dir, { recursive: true, force: true })));

function fixture({ spec, tests, doc }) {
  const root = mkdtempSync(join(tmpdir(), "ac-trace-"));
  made.push(root);
  mkdirSync(join(root, "docs/product"), { recursive: true });
  mkdirSync(join(root, "ui/src"), { recursive: true });
  mkdirSync(join(root, "ui/node_modules/dep"), { recursive: true });
  mkdirSync(join(root, "crates/x/src"), { recursive: true });
  writeFileSync(join(root, "docs/product/SPEC.md"), spec);
  for (const [path, text] of Object.entries(tests)) writeFileSync(join(root, path), text);
  if (doc) writeFileSync(join(root, "docs/product/TRACEABILITY.md"), doc);
  return root;
}

test("run writes the table, keeps the sections a person wrote, and skips node_modules", () => {
  const root = fixture({
    spec: "- **S-GL-1** a\n- **S-GL-2** b\n",
    tests: {
      "ui/src/a.test.tsx": 'test("S-GL-1 works", () => {});',
      "ui/node_modules/dep/b.test.js": 'test("S-GL-2 from a dependency", () => {});',
      "crates/x/src/lib.rs": "// S-GL-2\n#[test]\nfn two() {}\n",
    },
    doc: "# T\n\n## Requirements\n\nold table\n\n## Accepted gaps\n\n- S-SH-3: by hand\n\n## Visual deltas\n\n- header is 2px taller\n",
  });
  const result = run(root, []);
  assert.equal(result.code, 0);
  const doc = readFileSync(join(root, "docs/product/TRACEABILITY.md"), "utf8");
  assert.match(doc, /\| S-GL-1 \| ui\/src\/a\.test\.tsx::S-GL-1 works \|/);
  assert.match(doc, /\| S-GL-2 \| crates\/x\/src\/lib\.rs::two \|/);
  assert.doesNotMatch(doc, /dependency/);
  assert.doesNotMatch(doc, /old table/);
  assert.match(doc, /## Accepted gaps\n\n- S-SH-3: by hand/);
  assert.match(doc, /## Visual deltas\n\n- header is 2px taller/);
});

test("run --check fails and lists the missing ids; an accepted gap passes; a cited id that is not in the spec fails", () => {
  const spec = "- **S-GL-1** a\n- **S-GL-2** b\n- **S-SH-3** c\n";
  const root = fixture({
    spec,
    tests: { "ui/src/a.test.tsx": 'test("S-GL-1 works", () => {});' },
    doc: "## Accepted gaps\n\n- S-SH-3: by hand\n",
  });
  const failed = run(root, ["--check"]);
  assert.equal(failed.code, 1);
  assert.match(failed.out, /S-GL-2/);
  assert.doesNotMatch(failed.out, /S-SH-3/);
  writeFileSync(join(root, "ui/src/b.test.tsx"), 'test("S-GL-2 works", () => {});\ntest("S-GL-77 typo", () => {});');
  const typo = run(root, ["--check"]);
  assert.equal(typo.code, 1);
  assert.match(typo.out, /S-GL-77/);
  writeFileSync(join(root, "ui/src/b.test.tsx"), 'test("S-GL-2 works", () => {});');
  const ok = run(root, ["--check"]);
  assert.equal(ok.code, 0, ok.out);
  // --check changes nothing on disk
  assert.equal(readFileSync(join(root, "docs/product/TRACEABILITY.md"), "utf8"), "## Accepted gaps\n\n- S-SH-3: by hand\n");
});
