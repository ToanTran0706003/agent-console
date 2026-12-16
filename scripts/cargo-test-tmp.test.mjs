import assert from 'node:assert/strict';
import * as fs from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import test from 'node:test';
import { cleanupRun, disposableProfileEntry, primaryEntries, testEnvironment, leftovers, removeRunRoot, runExitCode, sameFolder, testTmpRoot } from './cargo-test-tmp.mjs';

test('leftover_entries_fail_the_run', () => {
  const root = resolve('test-tmp', 'run-fake');
  const listing = new Map([
    [root, ['left']],
    [join(root, 'left'), ['agent-console.db', 'repo']],
    [join(root, 'left', 'repo'), ['.git']],
    [join(root, 'left', 'repo', '.git'), ['HEAD']],
  ]);
  const reads = {
    readdirSync: (path) => {
      assert.ok(listing.has(path), path);
      return listing.get(path);
    },
    lstatSync: (path) => ({
      isDirectory: () => listing.has(path),
      isFile: () => !listing.has(path),
      size: listing.has(path) ? 0 : 3,
    }),
  };
  const entries = leftovers(root, reads);
  assert.deepEqual(entries, [{ name: 'left', size: 6, hasAppDb: true, hasGit: true }]);
  assert.equal(runExitCode(0, entries), 1);
  assert.equal(runExitCode(37, entries), 37);
});

test('empty_root_passes', () => {
  const entries = leftovers(resolve('test-tmp', 'run-fake'), {
    readdirSync: () => [],
    lstatSync: assert.fail,
  });
  assert.deepEqual(entries, []);
  assert.equal(runExitCode(0, entries), 0);
  assert.equal(runExitCode(37, entries), 37);
});

test('only_own_root_is_deleted', () => {
  const testTmp = resolve('target', 'test-tmp');
  const runRoot = join(testTmp, 'run-owned');
  const outside = resolve('target', 'other', 'run-owned');
  const removed = [];
  const remove = (path) => removed.push(path);
  for (const wrong of [testTmp, join(testTmp, 'run-other'), join(runRoot, 'child'), outside]) {
    assert.equal(removeRunRoot(wrong, runRoot, testTmp, remove), false);
  }
  assert.equal(removeRunRoot(outside, outside, testTmp, remove), false);
  assert.equal(removeRunRoot(outside, outside, resolve('target', 'other'), remove), false);
  const invalidName = join(testTmp, 'other');
  assert.equal(removeRunRoot(invalidName, invalidName, testTmp, remove), false);
  assert.deepEqual(removed, []);
  assert.equal(removeRunRoot(runRoot, runRoot, testTmp, remove), true);
  assert.deepEqual(removed, [runRoot]);
});

test('replaced_run_folder_is_not_removed', () => {
  const created = { dev: 7n, ino: 42n };
  assert.equal(sameFolder(created, { dev: 7n, ino: 42n }), true);
  assert.equal(sameFolder(created, { dev: 7n, ino: 43n }), false);
  assert.equal(sameFolder(created, { dev: 8n, ino: 42n }), false);
});

test('test_temp_root_is_outside_the_checkout', () => {
  // Under target/ it would sit inside the repo, and "not a checkout" tests would see the repo above them.
  const root = testTmpRoot(resolve('sys-tmp'));
  assert.equal(root, join(resolve('sys-tmp'), 'agent-console-tests', 'test-tmp'));
});

test('cargo_tests_run_with_a_home_of_their_own', () => {
  const root = resolve('test-tmp', 'run-test');
  const vars = ['CLAUDE_CONFIG_DIR', 'CODEX_HOME', 'ANTHROPIC_API_KEY', 'ANTHROPIC_AUTH_TOKEN',
    'CLAUDE_CODE_OAUTH_TOKEN', 'AWS_BEARER_TOKEN_BEDROCK'];
  const source = Object.fromEntries(vars.map(key => [key.toLowerCase(), 'fake']));
  const original = resolve('original');
  const env = testEnvironment(root, source, original);
  assert.ok(env.HOME === join(root, 'home') && env.USERPROFILE === env.HOME);
  assert.ok(vars.every(key => !Object.keys(env).some(name => name.toUpperCase() === key)));
  assert.ok(env.CARGO_HOME === join(original, '.cargo'));
  assert.ok(env.RUSTUP_HOME === join(original, '.rustup'));
  assert.ok(env.GIT_CONFIG_GLOBAL === join(original, '.gitconfig'));
  const pinned = { CARGO_HOME: 'cache', RUSTUP_HOME: 'tools', GIT_CONFIG_GLOBAL: 'config' };
  const kept = testEnvironment(root, pinned, original);
  for (const key of Object.keys(pinned)) assert.ok(kept[key] === pinned[key]);
});

test('a_primary_folder_in_the_test_home_fails_the_run', () => {
  for (const name of ['.claude', '.claude.json', '.codex', '.CODEX']) {
    assert.equal(runExitCode(0, primaryEntries(['other', name])), 1);
  }
  assert.deepEqual(primaryEntries(['.cargo', '.gitconfig']), []);
});

test('only_disposable_profile_data_is_cleaned', () => {
  const profile = { name: 'AppData', hasGit: false, hasAppDb: false };
  assert.equal(disposableProfileEntry(profile), true);
  for (const patch of [{ name: '.codex' }, { name: 'other' }, { hasGit: true }, { hasAppDb: true }, { hasLink: true }]) {
    assert.equal(disposableProfileEntry({ ...profile, ...patch }), false);
  }
});

function cacheFixture(t) {
  const base = fs.mkdtempSync(join(tmpdir(), 'cache-test-'));
  t.after(() => fs.rmSync(base, { recursive: true, force: true }));
  const run = join(base, 'test-tmp', 'run-owned');
  const home = join(run, 'home');
  const cache = join(home, 'AppData', 'Local', 'Microsoft', 'Windows', 'INetCache');
  fs.mkdirSync(cache, { recursive: true });
  const created = fs.statSync(run, { bigint: true });
  const createdHome = fs.statSync(home, { bigint: true });
  return { run, home, link: join(cache, 'Content.IE5'),
    cleanup: () => cleanupRun(join(base, 'test-tmp'), run, created, createdHome, 0) };
}

test('cleanup removes an internal INetCache junction without following it', t => {
  const { run, home, link, cleanup } = cacheFixture(t);
  fs.symlinkSync(home, link, 'junction');
  assert.equal(cleanup(), 0);
  assert.equal(fs.existsSync(run), false);
});

test('cleanup refuses an AppData junction outside the run folder', t => {
  const { run, link, cleanup } = cacheFixture(t);
  const target = run + '-outside';
  fs.mkdirSync(target);
  fs.symlinkSync(target, link, 'junction');
  assert.equal(cleanup(), 1);
  assert.ok(fs.lstatSync(link).isSymbolicLink());
  assert.ok(fs.statSync(target).isDirectory());
});

test('cleanup removes a dangling AppData junction', t => {
  const { run, link, cleanup } = cacheFixture(t);
  fs.symlinkSync(join(run, 'missing'), link, 'junction');
  assert.equal(cleanup(), 0);
  assert.equal(fs.existsSync(run), false);
});
