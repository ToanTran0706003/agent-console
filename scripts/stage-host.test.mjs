import assert from "node:assert/strict";
import path from "node:path";
import test from "node:test";
import { stageHost } from "./stage-host.mjs";

const root = path.resolve("fixture-repo");
const targetDir = path.resolve("other-target");
const destination = path.join(root, "src-tauri", "host", "termplex-host.exe");

function fixture(binaryExists = true) {
  const calls = [];
  const deps = {
    cargo(args, cwd) {
      calls.push(["cargo", args, cwd]);
      if (args[0] === "metadata") return JSON.stringify({ target_directory: targetDir });
    },
    isBinary(file) {
      calls.push(["isBinary", file]);
      return binaryExists;
    },
    mkdir(dir) {
      calls.push(["mkdir", dir]);
    },
    copy(from, to) {
      calls.push(["copy", from, to]);
    },
  };
  return { calls, deps };
}

test("stages the Cargo debug binary for the Tauri target", () => {
  const { calls, deps } = fixture();
  const triple = "aarch64-pc-windows-msvc";
  const binary = path.join(targetDir, triple, "debug", "termplex-host.exe");
  stageHost(root, { TAURI_ENV_DEBUG: "true", TAURI_ENV_TARGET_TRIPLE: triple }, deps);
  assert.deepEqual(calls, [
    ["cargo", ["metadata", "--no-deps", "--format-version", "1"], root],
    ["cargo", ["build", "--locked", "-p", "termplex-host", "--bin", "termplex-host", "--target", triple], root],
    ["isBinary", binary],
    ["mkdir", path.dirname(destination)],
    ["copy", binary, destination],
  ]);
});

test("stages release and uses Cargo's default target directory for the native layout", () => {
  const { calls, deps } = fixture();
  stageHost(root, { TAURI_ENV_DEBUG: "false" }, deps);
  assert.deepEqual(calls[1], ["cargo",
    ["build", "--locked", "-p", "termplex-host", "--bin", "termplex-host", "--release"], root]);
  assert.deepEqual(calls.at(-1), ["copy", path.join(targetDir, "release", "termplex-host.exe"), destination]);
});

test("refuses a successful Cargo invocation with a missing binary", () => {
  const { calls, deps } = fixture(false);
  assert.throws(() => stageHost(root, {}, deps), /host binary is missing/);
  assert.equal(calls.some(([operation]) => operation === "copy"), false);
});
