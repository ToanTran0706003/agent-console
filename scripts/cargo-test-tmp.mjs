import { spawnSync } from "node:child_process";
import * as fs from "node:fs";
import * as os from "node:os";
import { basename, dirname, isAbsolute, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

export function leftovers(root, { readdirSync, lstatSync } = fs, profileRoot) {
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
      } else {
        if (profileRoot && name === "AppData" && path !== join(root, name) &&
            stat.isSymbolicLink() && internalOrDangling(path, profileRoot)) {
          (entry.links ??= []).push(path);
        } else {
          entry.hasLink = true;
        }
      }
    }
    return entry;
  });
}

function internalOrDangling(path, runRoot) {
  try {
    const target = relative(runRoot, fs.realpathSync.native(path));
    return !isAbsolute(target) && target !== ".." && !target.startsWith(".." + sep);
  } catch (error) {
    return error.code === "ENOENT";
  }
}

export function runExitCode(cargoStatus, entries) {
  return cargoStatus || Number(entries.length > 0);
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

export function testEnvironment(runRoot, source, originalHome) {
  const home = join(runRoot, "home");
  const env = { ...source };
  const remove = new Set(["HOME", "USERPROFILE", "CLAUDE_CONFIG_DIR", "CODEX_HOME",
    "ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_OAUTH_TOKEN", "AWS_BEARER_TOKEN_BEDROCK"]);
  for (const key of Object.keys(env)) {
    if (remove.has(key.toUpperCase())) delete env[key];
  }
  for (const [name, fallback] of [["CARGO_HOME", ".cargo"], ["RUSTUP_HOME", ".rustup"], ["GIT_CONFIG_GLOBAL", ".gitconfig"]]) {
    if (!Object.keys(env).some(key => key.toUpperCase() === name)) env[name] = join(originalHome, fallback);
  }
  return { ...env, HOME: home, USERPROFILE: home, TMP: runRoot, TEMP: runRoot, TMPDIR: runRoot };
}

export function primaryEntries(names) {
  return names.filter(name => [".claude", ".claude.json", ".codex"].includes(name.toLowerCase()));
}

export function disposableProfileEntry(entry) {
  return entry.name === "AppData" && !entry.hasAppDb && !entry.hasGit && !entry.hasLink;
}


function main(args) {
  const repo = resolve(dirname(fileURLToPath(import.meta.url)), "..");
  const testTmp = testTmpRoot(os.tmpdir());
  fs.mkdirSync(testTmp, { recursive: true });
  if (!fs.lstatSync(testTmp).isDirectory()) throw new Error("test-tmp must be a directory");
  const runRoot = fs.mkdtempSync(join(testTmp, "run-"));
  const created = fs.statSync(runRoot, { bigint: true });
  const env = testEnvironment(runRoot, process.env, os.homedir());
  fs.mkdirSync(env.HOME);
  const createdHome = fs.statSync(env.HOME, { bigint: true });
  const cargo = spawnSync("cargo", ["test", "--workspace", "--all-features", ...args], {
    cwd: repo,
    env,
    stdio: "inherit",
    windowsHide: true,
  });
  const cargoStatus = cargo.status ?? 1;
  if (cargo.error) console.error(`Could not run Cargo: ${cargo.error.code ?? cargo.error.message}`);
  if (cargo.signal) console.error(`Cargo stopped on signal ${cargo.signal}`);
  return cleanupRun(testTmp, runRoot, created, createdHome, cargoStatus);
}

export function cleanupRun(testTmp, runRoot, created, createdHome, cargoStatus) {
  const home = join(runRoot, "home");
  try {
    if (!fs.lstatSync(testTmp).isDirectory() || !fs.lstatSync(runRoot).isDirectory()) {
      throw new Error("the test temp folder was replaced");
    }
    if (!sameFolder(created, fs.lstatSync(runRoot, { bigint: true })) ||
        !sameFolder(createdHome, fs.lstatSync(home, { bigint: true }))) {
      throw new Error("the test root or home was replaced");
    }
    const names = fs.readdirSync(home);
    const forbidden = primaryEntries(names);
    for (const name of forbidden) console.error(`Forbidden test home entry: home/${name}`);
    if (forbidden.length) return runExitCode(cargoStatus, forbidden);
    // Windows PowerShell writes its cache and command history inside the disposable profile.
    for (const entry of leftovers(home, fs, fs.realpathSync.native(runRoot))) {
      if (!disposableProfileEntry(entry)) continue;
      for (const link of entry.links ?? []) fs.unlinkSync(link);
      fs.rmSync(join(home, "AppData"), { recursive: true, maxRetries: 3 });
    }
    if (!fs.readdirSync(home).length) fs.rmdirSync(home);
    const entries = leftovers(runRoot);
    if (entries.length === 0) {
      if (!sameFolder(created, fs.statSync(runRoot, { bigint: true }))) throw new Error("the run folder was replaced");
      if (!removeRunRoot(runRoot, runRoot, testTmp)) throw new Error("invalid run folder");
    } else {
      console.error("Temporary files remain in the test run directory:");
      for (const entry of entries) {
        console.error(`${JSON.stringify(entry.name)} — ${entry.size} bytes, app.db=${entry.hasAppDb}, .git=${entry.hasGit}`);
      }
    }
    return runExitCode(cargoStatus, entries);
  } catch (error) {
    console.error(`Could not inspect or remove the test temp folder: ${error.message}`);
    return cargoStatus || 1;
  }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exitCode = main(process.argv.slice(2));
}
