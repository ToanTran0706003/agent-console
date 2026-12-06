// The pure parts of tools/e2e-settings.mjs (page match, scripted-agent environment, cleanup expectations, scrollback
// arithmetic). The real check needs the app; see docs/reviews/E2E_SETTINGS.md.
import { test } from "node:test";
import assert from "node:assert/strict";
import { CLEANUP_EXPECTED, cleanupMatches, fakeClaudeEnv, isAppPageUrl, scrollbackVerdict, whereInPreview } from "../tools/e2e-settings-lib.mjs";

test("the page match finds the release page and the isolated dev page, and nothing else", () => {
  for (const url of ["http://tauri.localhost/", "http://tauri.localhost/index.html", "https://tauri.localhost/", "tauri://localhost/", "http://localhost:5320/", "http://127.0.0.1:5320/#/x"]) {
    assert.equal(isAppPageUrl(url), true, url);
  }
  // the user's own dev app (1420), tools pages and look-alikes are never driven
  for (const url of ["http://localhost:1420/", "http://127.0.0.1:1420/", "about:blank", "devtools://devtools/bundled/inspector.html", "http://localhost:53200/", "http://tauri.localhost.evil.test/", "http://example.com/tauri.localhost/", ""]) {
    assert.equal(isAppPageUrl(url), false, url);
  }
});

test("the scripted Claude is launched with a fixture and with the loop on", () => {
  assert.deepEqual(fakeClaudeEnv("C:\\fx\\claude-turn.jsonl"), [["AC_FAKE_FIXTURE", "C:\\fx\\claude-turn.jsonl"], ["AC_FAKE_LOOP", "1"]]);
});

test("the cleanup table: a never-run session is merged at once, unchanged only after a day", () => {
  assert.deepEqual(CLEANUP_EXPECTED.stopped, { rules_off: "no_rule_matched", merged_on: "merged", unchanged_on: "no_rule_matched" });
  assert.equal(cleanupMatches(CLEANUP_EXPECTED.stopped, CLEANUP_EXPECTED.running), true);
  // the old expectation (unchanged lists a fresh session) must now fail, as must a running session that gets listed
  assert.equal(cleanupMatches({ ...CLEANUP_EXPECTED.stopped, unchanged_on: "unchanged" }, CLEANUP_EXPECTED.running), false);
  assert.equal(cleanupMatches(CLEANUP_EXPECTED.stopped, { ...CLEANUP_EXPECTED.running, merged_on: "merged" }), false);
  assert.equal(cleanupMatches(undefined, undefined), false);
});

test("whereInPreview reads removal reasons, keep causes and absence", () => {
  const preview = { remove: [{ session_id: "a", reasons: ["merged", "inactive"] }], kept: [{ session_id: "b", cause: "running" }] };
  assert.equal(whereInPreview(preview, "a"), "merged+inactive");
  assert.equal(whereInPreview(preview, "b"), "running");
  assert.equal(whereInPreview(preview, "c"), "absent");
});

test("the scrollback verdict: the 1234 rows above a 41-row viewport keep line1728 and later (3000 lines)", () => {
  // 1234 + 41 = 1275 rows in the buffer; the last two are the blank line and the prompt: 1273 output lines are kept
  assert.deepEqual(scrollbackVerdict("line1728", 41, 1234, 3000), { ok: true, oldest: 1728, kept: 1273 });
  assert.equal(scrollbackVerdict("line1", 41, 1234, 3000).ok, false); // the 10 000 default keeps everything
  assert.equal(scrollbackVerdict("line1740", 41, 1234, 3000).ok, false); // 1261 kept, fewer than the 1271 a 41-row viewport allows
  assert.equal(scrollbackVerdict(null, 41, 1234, 3000).ok, false);
  assert.equal(scrollbackVerdict("prompt>", 41, 1234, 3000).ok, false);
});
