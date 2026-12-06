// The parts of tools/e2e-settings.mjs that need no browser, so scripts/e2e-settings.test.mjs can run them without
// playwright-core or a running app. docs/reviews/E2E_SETTINGS.md describes how the whole check is run.

/**
 * Whether a page URL is the Termplex window of the app under test, in either build:
 *  - the release build serves its UI from the custom protocol: `http://tauri.localhost/` on Windows (`https://` when the
 *    window is configured for it, `tauri://localhost` on other systems);
 *  - the isolated dev build (identifier com.agentconsole.e2e) uses the Vite server on port 5320.
 * Port 1420 (the user's own dev app), DevTools, `about:blank` and every other page are not the app: the check never
 * drives them.
 */
export function isAppPageUrl(url) {
  return /^https?:\/\/tauri\.localhost(?:[/?#]|$)/.test(url)
    || /^tauri:\/\/localhost(?:[/?#]|$)/.test(url)
    || /^https?:\/\/(?:localhost|127\.0\.0\.1):5320(?:[/?#]|$)/.test(url);
}

/**
 * The environment the scripted Claude (the test build of fake-agent) is launched with, through Settings › Agents
 * (`agents_launch.claude.env`). AC_FAKE_LOOP makes it play the turn again for every message and stay alive until its
 * stdin closes; without it the fake agent exits after its first turn and the session ends in `error`.
 */
export function fakeClaudeEnv(fixturePath) {
  return [['AC_FAKE_FIXTURE', fixturePath], ['AC_FAKE_LOOP', '1']];
}

/**
 * What the cleanup preview must say about a session that has never run (a stopped terminal) and about one whose terminal
 * is running, with the three rules off, with only "merged" on, and with only "unchanged" on.
 *  - A branch with no commits of its own is merged into the default branch (`git branch --merged`), so "merged" lists it
 *    for removal at once, with the reason `merged`.
 *  - "unchanged" waits 86 400 s (one day) after the session's last activity (cleanup.rs UNCHANGED_AFTER_SECS, since
 *    2c28557b), so a session created minutes ago is kept with `no_rule_matched`: that is the designed answer.
 *  - A running session is kept with `running` whatever the rules say.
 * `where` values are what `where()` in the script returns: the removal reasons joined by "+", or the keep cause.
 */
export const CLEANUP_EXPECTED = Object.freeze({
  stopped: Object.freeze({ rules_off: 'no_rule_matched', merged_on: 'merged', unchanged_on: 'no_rule_matched' }),
  running: Object.freeze({ rules_off: 'running', merged_on: 'running', unchanged_on: 'running' }),
});

export function cleanupMatches(stopped, running) {
  const same = (got, want) => Object.keys(want).every(k => got?.[k] === want[k]);
  return same(stopped, CLEANUP_EXPECTED.stopped) && same(running, CLEANUP_EXPECTED.running);
}

/** Where a preview put one session: the removal reasons joined by "+", else the cause it is kept for, else 'absent'. */
export function whereInPreview(preview, id) {
  return preview.remove.find(r => r.session_id === id)?.reasons.join('+')
    ?? (preview.kept.find(k => k.session_id === id)?.cause ?? 'absent');
}

/**
 * The scrollback check. The terminal printed lines `line1` to `line<last>`; after scrolling to the top of the buffer the
 * oldest row on screen is `top`. The buffer keeps `scrollback` rows above the viewport (`viewportRows` rows), and the
 * output ends with a blank line and the prompt, which take one or two of those rows, so the output lines kept are
 * `scrollback + viewportRows - 2` or up to 4 fewer (the prompt wrapping, a partial last row).
 */
export function scrollbackVerdict(top, viewportRows, scrollback, last) {
  const oldest = Number(/^line(\d+)$/.exec(top ?? '')?.[1] ?? NaN);
  const kept = last - oldest + 1;
  const ok = Number.isFinite(kept) && kept <= scrollback + viewportRows && kept >= scrollback + viewportRows - 4;
  return { ok, oldest, kept };
}
