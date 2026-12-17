import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const classifier = fileURLToPath(new URL("./ci-route.mjs", import.meta.url));

function fixture(t) {
  const repo = mkdtempSync(join(tmpdir(), "ci-route-"));
  t.after(() => rmSync(repo, { recursive: true }));
  const git = (...args) => execFileSync("git", ["-c", "core.autocrlf=false", "-c", "user.name=CI Route Test", "-c",
    "user.email=ci-route@example.invalid", "-c", "commit.gpgsign=false", ...args], {
    cwd: repo, encoding: "utf8", windowsHide: true, stdio: ["ignore", "pipe", "pipe"],
  }).trim();
  const write = (path, content) => {
    const file = join(repo, path);
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, content);
  };
  const commitIndex = () => {
    git("commit", "--quiet", "--allow-empty", "-m", "Fixture");
    return git("rev-parse", "HEAD");
  };
  const commit = () => {
    git("add", "--all");
    return commitIndex();
  };
  const run = (...args) => spawnSync(process.execPath, [classifier, ...args], {
    cwd: repo, encoding: "utf8", windowsHide: true,
  });
  const expectRoute = (args, route, files) => {
    const result = run(...args);
    assert.equal(result.status, 0, result.stderr);
    const actual = JSON.parse(result.stdout);
    assert.match(actual.reason, /\S/);
    assert.deepEqual({ route: actual.route, files: actual.files }, { route, files });
  };
  git("init", "--quiet", "--initial-branch=main");
  write("ui/src/component.ts", "UI before the change\n");
  write("crates/lib.rs", "Rust before the change\n");
  return { git, write, commit, commitIndex, run, expectRoute, base: commit() };
}

test("routes an ordinary UI edit to UI checks", (t) => {
  const repo = fixture(t);
  repo.write("ui/src/component.ts", "UI after the change\n");
  repo.expectRoute(["--base", repo.base, "--head", repo.commit()], "ui", 1);
});

for (const [name, change, route, files] of [
  ["an added UI file", ({ write }) => write("ui/src/tiếng Việt.ts", "New UI file\n"), "ui", 1],
  ["a deleted UI file", ({ git }) => git("rm", "--quiet", "ui/src/component.ts"), "ui", 1],
  ["a rename within UI", ({ git }) => git("mv", "ui/src/component.ts", "ui/src/renamed.ts"), "ui", 1],
  ["a rename out of UI", ({ git }) => git("mv", "ui/src/component.ts", "crates/from-ui.ts"), "full", 1],
  ["a rename into UI", ({ git }) => git("mv", "crates/lib.rs", "ui/src/from-rust.rs"), "full", 1],
  ["a copy within UI", ({ write }) => write("ui/src/copy.ts", "UI before the change\n"), "ui", 1],
  ["a copy into UI", ({ write }) => write("ui/src/copied.rs", "Rust before the change\n"), "full", 1],
  ["generated bindings", ({ write }) => write("ui/src/bindings/Model.ts", "Generated\n"), "full", 1],
  ["a Windows case variant of bindings", ({ write }) => write("ui/src/BINDINGS/Model.ts", "Generated\n"), "full", 1],
  ["a deleted Rust file", ({ git }) => git("rm", "--quiet", "crates/lib.rs"), "full", 1],
  ["a UI edit and a lockfile", ({ write }) => {
    write("ui/src/component.ts", "Changed UI\n");
    write("ui/package-lock.json", "{}\n");
  }, "full", 2],
  ["an empty diff", () => {}, "full", 0],
]) {
  test(`routes ${name} to ${route} checks`, (t) => {
    const repo = fixture(t);
    change(repo);
    repo.expectRoute(["--base", repo.base, "--head", repo.commit()], route, files);
  });
}

for (const [status, path] of [["addition", "ui/src/link.ts"], ["type change", "ui/src/component.ts"]]) {
  test(`routes a symlink ${status} to full checks`, (t) => {
    const { base, git, commitIndex, expectRoute } = fixture(t);
    const blob = git("rev-parse", ":ui/src/component.ts");
    git("update-index", "--add", "--cacheinfo", `120000,${blob},${path}`);
    expectRoute(["--base", base, "--head", commitIndex()], "full", 1);
  });
}

test("routes a missing base, an unresolved base, and a forced full check to full", (t) => {
  const repo = fixture(t);
  repo.write("ui/src/component.ts", "UI after the change\n");
  const head = repo.commit();
  repo.expectRoute(["--head", head], "full", 0);
  repo.expectRoute(["--base", "0".repeat(40), "--head", head], "full", 0);
  repo.expectRoute(["--base", repo.base, "--head", head, "--force-full"], "full", 0);
});

test("routes a base from a different branch to full checks", (t) => {
  const repo = fixture(t);
  repo.write("ui/src/component.ts", "UI on main\n");
  const other = repo.commit();
  repo.git("switch", "--quiet", "-c", "candidate", repo.base);
  repo.write("ui/src/component.ts", "UI on the candidate\n");
  repo.expectRoute(["--base", other, "--head", repo.commit()], "full", 0);
});

test("rejects invalid arguments and a missing head without printing a route", (t) => {
  const repo = fixture(t);
  for (const args of [["--unexpected"], ["--base", repo.base], ["--head", "0".repeat(40)]]) {
    const result = repo.run(...args);
    assert.equal(result.status, 1);
    assert.equal(result.stdout, "");
    assert.match(result.stderr, /\S/);
  }
});
