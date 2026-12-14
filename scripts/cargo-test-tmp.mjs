import { spawnSync } from "node:child_process";
import * as fs from "node:fs";
import * as os from "node:os";
import { basename, dirname, isAbsolute, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export function leftovers(root, { readdirSync, lstatSync } = fs) {
  return [...readdirSync(root)].sort().map((name) => {
    const entry = { name, size: 0, hasAppDb: false, hasGit: false };
    const pending = [join(root, name)];
    while (pending.length) {
      const path = pending.pop();
      const stat = lstatSync(path);
      // The Core's database is agent-console.db; app.db is the name the plan's report uses.
      entry.hasAppDb ||= ["app.db", "agent-console.db"].includes(basename(path)) && stat.isFile();
      // Git worktrees use a .git file; ordinary repositories use a directory.
      entry.hasGit ||= basename(path) === ".git" && (stat.isFile() || stat.isDirectory());
      if (stat.isDirectory()) {
        for (const child of readdirSync(path)) pending.push(join(path, child));
      } else if (stat.isFile()) {
        entry.size += stat.size;
      }
    }
    return entry;
  });
}

export function runExitCode(cargoStatus, entries, homeIssues = []) {
  return cargoStatus || Number(entries.length > 0 || homeIssues.length > 0);
}

export function removeRunRoot(candidate, runRoot, testTmp, remove = fs.rmdirSync) {
  if (candidate !== runRoot || !isAbsolute(candidate) || resolve(candidate) !== candidate ||
      dirname(candidate) !== testTmp || basename(testTmp) !== "test-tmp" ||
      !/^run-[a-zA-Z0-9]+$/.test(basename(candidate))) {
    return false;
  }
  // Nonrecursive removal also refuses a directory that stopped being empty.
  // ponytail: the caller checks the folder's file id just before this call; a junction swapped in the microseconds
  // between that check and rmdir could still remove one EMPTY run-* folder elsewhere (Node has no rmdir-by-handle).
  remove(candidate);
  return true;
}

/** The run folder is still the very folder this run created (same volume and file id), not one a moved junction points at. */
export function sameFolder(created, now) {
  return created.dev === now.dev && created.ino === now.ino;
}

/** Where run folders go: the system temp folder, outside any checkout (a target/ inside the repo is not). */
export function testTmpRoot(systemTmp) {
  return join(systemTmp, "agent-console-tests", "test-tmp");
}

export function cargoEnv(env, runRoot, realHome) {
  const home = join(runRoot, "home");
  const redirected = { USERPROFILE: home, HOME: home, TMP: runRoot, TEMP: runRoot, TMPDIR: runRoot };
  const toolPaths = {
    CARGO_HOME: join(realHome, ".cargo"),
    RUSTUP_HOME: join(realHome, ".rustup"),
    GIT_CONFIG_GLOBAL: join(realHome, ".gitconfig"),
  };
  const removed = new Set([
    "CLAUDE_CONFIG_DIR", "CODEX_HOME", "ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN",
    "CLAUDE_CODE_OAUTH_TOKEN", "AWS_BEARER_TOKEN_BEDROCK",
  ]);
  const child = Object.create(null);
  for (const [name, value] of Object.entries(env)) {
    const key = name.toUpperCase();
    if (Object.hasOwn(toolPaths, key)) toolPaths[key] = value ?? toolPaths[key];
    else if (!Object.hasOwn(redirected, key) && !removed.has(key)) {
      child[name] = value;
    }
  }
  return { ...child, ...toolPaths, ...redirected };
}

export function homeProblems(home, { lstatSync } = fs) {
  return [".claude", ".claude.json", ".codex"].map((name) => join(home, name)).filter((path) => {
    try {
      lstatSync(path);
      return true;
    } catch (error) {
      if (error.code === "ENOENT") return false;
      throw error;
    }
  });
}

function main(args) {
  const repo = resolve(dirname(fileURLToPath(import.meta.url)), "..");
  const testTmp = testTmpRoot(os.tmpdir());
  fs.mkdirSync(testTmp, { recursive: true });
  if (!fs.lstatSync(testTmp).isDirectory()) throw new Error("test-tmp must be a directory");
  const runRoot = fs.mkdtempSync(join(testTmp, "run-"));
  const created = fs.statSync(runRoot, { bigint: true });
  const home = join(runRoot, "home");
  fs.mkdirSync(home);
  const homeCreated = fs.lstatSync(home, { bigint: true });
  const cargo = spawnSync("cargo", ["test", "--workspace", "--all-features", ...args], {
    cwd: repo,
    env: cargoEnv(process.env, runRoot, os.homedir()),
    stdio: "inherit",
    windowsHide: true,
  });
  const cargoStatus = cargo.status ?? 1;
  if (cargo.error) console.error(`Could not run Cargo: ${cargo.error.code ?? cargo.error.message}`);
  if (cargo.signal) console.error(`Cargo stopped on signal ${cargo.signal}`);
  try {
    const current = fs.lstatSync(runRoot, { bigint: true });
    if (!fs.lstatSync(testTmp).isDirectory() || !current.isDirectory() || !sameFolder(created, current)) {
      throw new Error("the test temp folder was replaced");
    }
    const homeNow = fs.lstatSync(home, { bigint: true });
    if (!homeNow.isDirectory() || !sameFolder(homeCreated, homeNow)) {
      throw new Error("the test home folder was replaced");
    }
    const homeIssues = homeProblems(home);
    for (const path of homeIssues) console.error(`System default login path in test home: ${JSON.stringify(path)}`);
    if (fs.readdirSync(home).length === 0) fs.rmdirSync(home);
    const entries = leftovers(runRoot);
    if (entries.length === 0) {
      if (!sameFolder(created, fs.statSync(runRoot, { bigint: true }))) throw new Error("the run folder was replaced");
      if (!removeRunRoot(runRoot, runRoot, testTmp)) throw new Error("invalid run folder");
    } else {
      console.error(`Temporary files remain in ${JSON.stringify(runRoot)}:`);
      for (const entry of entries) {
        console.error(`${JSON.stringify(entry.name)} — ${entry.size} bytes, app.db=${entry.hasAppDb}, .git=${entry.hasGit}`);
      }
    }
    return runExitCode(cargoStatus, entries, homeIssues);
  } catch (error) {
    console.error(`Could not inspect or remove the test temp folder: ${error.message}`);
    return cargoStatus || 1;
  }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exitCode = main(process.argv.slice(2));
}
