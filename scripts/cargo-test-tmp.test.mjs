import assert from 'node:assert/strict';
import { join, resolve } from 'node:path';
import test from 'node:test';
import { cargoEnv, homeProblems, leftovers, removeRunRoot, runExitCode, sameFolder, testTmpRoot } from './cargo-test-tmp.mjs';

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

// S-AC-14: cargo runs the tests with a home folder of their own, under the run folder, and without the variables that
// name a login folder or override a Claude login. Cargo, rustup and git keep the folders of the real home, pinned first.
test('cargo_tests_run_with_a_home_of_their_own', () => {
  const runRoot = resolve('sys-tmp', 'run-fake');
  const realHome = resolve('real-home');
  const env = cargoEnv({
    USERPROFILE: realHome,
    HOME: realHome,
    Path: 'kept',
    CARGO_TARGET_DIR: 'kept',
    RUSTUP_HOME: resolve('toolchains'),
    CLAUDE_CONFIG_DIR: resolve('real-home', 'claude-folder'),
    codex_home: resolve('real-home', 'codex-folder'),
    ANTHROPIC_API_KEY: 'x',
    ANTHROPIC_AUTH_TOKEN: 'x',
    CLAUDE_CODE_OAUTH_TOKEN: 'x',
    AWS_BEARER_TOKEN_BEDROCK: 'x',
  }, runRoot, realHome);
  const home = join(runRoot, 'home');
  assert.equal(env.USERPROFILE, home);
  assert.equal(env.HOME, home);
  for (const temp of ['TMP', 'TEMP', 'TMPDIR']) assert.equal(env[temp], runRoot);
  // pinned first: set ones stay, unset ones are where the real home has them
  assert.equal(env.RUSTUP_HOME, resolve('toolchains'));
  assert.equal(env.CARGO_HOME, join(realHome, '.cargo'));
  assert.equal(env.GIT_CONFIG_GLOBAL, join(realHome, '.gitconfig'));
  assert.equal(env.Path, 'kept');
  assert.equal(env.CARGO_TARGET_DIR, 'kept');
  // Windows names are case-insensitive: no spelling of these is passed on
  const names = Object.keys(env).map((name) => name.toUpperCase());
  for (const gone of ['CLAUDE_CONFIG_DIR', 'CODEX_HOME', 'ANTHROPIC_API_KEY', 'ANTHROPIC_AUTH_TOKEN',
    'CLAUDE_CODE_OAUTH_TOKEN', 'AWS_BEARER_TOKEN_BEDROCK']) {
    assert.ok(!names.includes(gone), gone);
  }
  assert.equal(names.filter((name) => name === 'USERPROFILE').length, 1);
});

// S-AC-14: a System default login folder that a test left in the run's own home fails the run, and is named.
test('a_primary_folder_in_the_test_home_fails_the_run', () => {
  const home = join(resolve('test-tmp', 'run-fake'), 'home');
  const present = [join(home, '.claude'), join(home, '.claude.json'), join(home, '.codex')];
  const looked = [];
  const found = homeProblems(home, {
    lstatSync: (path) => {
      looked.push(path);
      if (present.includes(path)) return {};
      throw Object.assign(new Error('absent'), { code: 'ENOENT' });
    },
  });
  assert.deepEqual(found, present);
  assert.ok(looked.every((path) => path.startsWith(home)), 'it looks only inside the home of the run');
  assert.equal(runExitCode(0, [], found), 1);
  assert.equal(runExitCode(37, [], found), 37);
  assert.deepEqual(homeProblems(home, { lstatSync: () => { throw Object.assign(new Error('absent'), { code: 'ENOENT' }); } }), []);
  const denied = Object.assign(new Error('access denied'), { code: 'EACCES' });
  assert.throws(() => homeProblems(home, { lstatSync: () => { throw denied; } }), { code: 'EACCES' });
  assert.equal(runExitCode(0, [], []), 0);
});
