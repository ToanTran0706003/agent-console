import { spawnSync } from "node:child_process";
import { parseArgs } from "node:util";

function git(args, allowStatusOne = false) {
  // Decode one byte per character so different Git paths cannot decode to the same string.
  const result = spawnSync("git", args, { encoding: "latin1", windowsHide: true });
  if (result.error) throw result.error;
  if (result.status === 0) return result.stdout;
  if (allowStatusOne && result.status === 1) return null;
  throw new Error(`git ${args[0]} failed (${result.status ?? result.signal}): ${result.stderr.trim()}`);
}

function resolveCommit(sha) {
  if (!/^[0-9a-f]{4,64}$/i.test(sha ?? "")) return null;
  const commit = git(["rev-parse", "--verify", "--quiet", "--end-of-options", `${sha}^{commit}`], true)?.trim();
  return commit?.startsWith(sha.toLowerCase()) ? commit : null;
}

function changesBetween(base, head) {
  const fields = git(["diff", "--name-status", "-z", "-M", "-C", "--find-copies-harder", "-l0",
    "--no-ext-diff", "--no-textconv", "--ignore-submodules=none", base, head, "--"]).split("\0");
  if (fields.pop() !== "") throw new Error("Git diff is missing a terminating NUL");
  const changes = [];
  for (let index = 0; index < fields.length;) {
    const status = fields[index++];
    const path = fields[index++];
    const [kind] = status;
    const destination = kind === "R" || kind === "C" ? fields[index++] : path;
    if (!kind || !path || !destination) throw new Error("Git diff returned an incomplete change");
    changes.push({ status, before: kind === "A" ? null : path, after: kind === "D" ? null : destination });
  }
  return changes;
}

function ordinaryUiFiles(commit) {
  const entries = git(["ls-tree", "-rz", commit, "--", "ui/src/"]).split("\0");
  return new Set(entries.flatMap((entry) => {
    if (!/^100(?:644|755) blob /.test(entry)) return [];
    const path = entry.slice(entry.indexOf("\t") + 1);
    const lower = path.toLowerCase();
    if (lower === "ui/src/bindings" || lower.startsWith("ui/src/bindings/")) return [];
    return [path];
  }));
}

function classify(options) {
  const full = (reason, files = 0) => ({ route: "full", reason, files });
  const head = resolveCommit(options.head);
  if (!head) throw new Error("--head must resolve to a commit SHA");
  if (options["force-full"]) return full("Full checks requested");

  const base = resolveCommit(options.base);
  if (!base) return full("Base commit is missing or unresolved");
  if (git(["merge-base", "--is-ancestor", base, head], true) === null) {
    return full("Base commit is not an ancestor of head");
  }

  const changes = changesBetween(base, head);
  if (!changes.length) return full("No changed files");
  if (changes.some(({ status }) => !/^(?:[AD]|M\d{0,3}|[RC]\d{1,3})$/.test(status))) {
    return full("Diff includes a status outside A/M/D/R/C", changes.length);
  }

  const beforeFiles = ordinaryUiFiles(base);
  const afterFiles = ordinaryUiFiles(head);
  if (changes.some(({ before, after }) => (before && !beforeFiles.has(before)) || (after && !afterFiles.has(after)))) {
    return full("Diff includes a path outside ordinary UI source files", changes.length);
  }
  return { route: "ui", reason: "Only ordinary UI source files changed", files: changes.length };
}

try {
  const { values } = parseArgs({ options: {
    base: { type: "string" }, head: { type: "string" }, "force-full": { type: "boolean" },
  } });
  console.log(JSON.stringify(classify(values)));
} catch (error) {
  console.error(`CI route: ${error.message}`);
  process.exitCode = 1;
}
