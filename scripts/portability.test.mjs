// The source also runs on other machines (VMs). No tracked file may carry the running machine's home path or git
// email: they are private, and code or tests that rely on them break on the next machine.
import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { homedir } from "node:os";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(fileURLToPath(new URL("..", import.meta.url)));

// Fixtures use these as demo user names (C:\Users\demo …); a machine whose user has one of them is not checked by path.
const DEMO_USERS = new Set(["demo", "me", "you", "user", "test"]);

export function needles(home, email) {
  const out = [];
  const user = home.split(/[\\/]/).filter(Boolean).pop() ?? "";
  if (user && !DEMO_USERS.has(user.toLowerCase())) {
    const forward = home.replace(/\\/g, "/");
    out.push(home, home.replace(/\\/g, "\\\\"), forward);
    const drive = forward.match(/^([a-z]):(\/.*)$/i);
    if (drive) out.push(`/${drive[1]}${drive[2]}`); // Git Bash form: /c/Users/name
  }
  if (email) out.push(email);
  return [...new Set(out)].map(s => s.toLowerCase());
}

test("needles cover the Windows, escaped, forward-slash and Git Bash forms of the home path, and the email", () => {
  assert.deepEqual(needles("C:\\Users\\Ada", "ada@example.com"), [
    "c:\\users\\ada", "c:\\\\users\\\\ada", "c:/users/ada", "/c/users/ada", "ada@example.com",
  ]);
  assert.deepEqual(needles("/home/ada", ""), ["/home/ada"]);
  assert.deepEqual(needles("C:\\Users\\demo", ""), []);
});

test("no tracked file names this machine's home path or git email", () => {
  let email = "";
  try { email = execFileSync("git", ["config", "user.email"], { cwd: root, encoding: "utf8" }).trim(); } catch { /* none set */ }
  const found = needles(homedir(), email);
  if (found.length === 0) return;
  // -I skips binary files, -F fixed strings, -l file names only (the log must not repeat the private value)
  const grep = spawnSync("git", ["grep", "-I", "-i", "-F", "-l", ...found.flatMap(n => ["-e", n])], { cwd: root, encoding: "utf8" });
  assert.ok(grep.status === 0 || grep.status === 1, `git grep failed: ${grep.stderr}`);
  assert.deepEqual(grep.stdout.split("\n").filter(Boolean), [], "these tracked files name this machine's home path or git email");
});
