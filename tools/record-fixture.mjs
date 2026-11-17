#!/usr/bin/env node
// Record real Claude Code / Codex traffic as a sanitised replay fixture (task M4-T01).
//
//   node tools/record-fixture.mjs --agent claude|codex --scenario permission|deny|interrupt|steer|image|partial|commands|question|plan|mode \
//        --out fixtures/protocol/<name>.jsonl [--model <m>] [--forbid word,word] [--drop-env PREFIX,PREFIX]
//        [--raw <file>] [--from-raw <file>]
//
// Scenario `commands` (claude only) is the slash-command traffic: the `commands` of the initialize reply, then one turn
// each for a plain message, `/model haiku`, a project command (`/greet world`), `/compact` and `/clear`. It is the one
// scenario that keeps the initialize reply (reduced to `commands`) and that runs without `--safe-mode`, because safe mode
// switches custom commands and skills off.
//
// Scenario `question` is the agent putting a question to the user: Claude's AskUserQuestion tool, answered with the
// first option of each question; for Codex it is item/tool/requestUserInput, which Codex only sends under
// `experimentalApi` in a `plan` collaboration mode (the app's own spawn line has neither, see PROTOCOLS.md).
// Scenario `plan` (claude only) switches to plan mode first, so the run ends with ExitPlanMode, which is approved.
//
// Scenario `mode` is the permission mode changed from outside (S-PM-1). Claude: spawned with
// --allow-dangerously-skip-permissions (which the app always passes), then set_permission_mode acceptEdits, default and
// bypassPermissions, each acknowledged, then one Write turn that no permission request interrupts; the initialize reply
// is reduced to the model list and the current mode. Codex: one turn with approvalPolicy never + dangerFullAccess (no
// approval), then one with untrusted + workspaceWrite (asks again).
//
// Needs Node >= 22, git and the real CLI, logged in. A run costs a few cents (Claude defaults to `--model haiku`).
// Output: one `{"_dir": "host->cli" | "cli->host", "msg": {...}}` per line, the layout of the first two fixtures.
//
// Privacy. The fixtures are committed to a public repo, so before anything is written every string is rewritten
// (repo, home and config folders -> C:\work, user and machine name, emails, thinking signatures, base64 data) and
// the finished text is scanned again. When a private word is still in it the file is NOT written and the run fails.
// This file must never contain a real user, machine or project name: pass extra words to keep out with
// --forbid a,b. --raw keeps the UNSANITISED log (it holds private data: never commit it) and --from-raw
// sanitises such a log again without calling the CLI, which is how a sanitiser fix is applied without a new run.
//
// Deliberate differences from the app's spawn line (none of them changes the protocol):
//   claude --safe-mode --setting-sources project  keeps the developer's own hooks, MCP servers, plugins and
//                                                  permission rules out of the traffic;
//   CLAUDE_CODE_* / CLAUDE_EFFORT env, + --drop-env prefixes
//                                                  are removed so the run cannot talk to the terminal that started it
//                                                  (this machine needed --drop-env for its terminal's own variables);
//   codex --disable hooks                         same reason (user hooks).
//
// Codex runs shell commands inside a Windows sandbox. With CODEX_HOME pointing at a separately created account
// home every command hung for ever on the machine this was written on (2026-11-16: even `cmd /c echo hello`), so
// the steer scenario, which runs ping, timed out there. Record Codex scenarios that run commands with CODEX_HOME
// unset (the default ~/.codex).

import { execFileSync, spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import readline from 'node:readline';
import zlib from 'node:zlib';

const SCENARIOS = ['permission', 'deny', 'interrupt', 'steer', 'image', 'partial', 'commands', 'question', 'plan', 'mode'];
// One turn per entry of the `commands` scenario; each must end in its own `result` before the next line goes out.
const COMMAND_STEPS = ['Reply with the single word hi.', '/model haiku', '/greet world', '/compact', '/clear'];
const PROMPT = {
  permission: 'Create a file named hello.txt containing the word hi. Use the Write tool. Do nothing else.',
  interrupt: 'Run the shell command `ping -n 30 127.0.0.1` and report the result.',
  steer: 'Run `ping -n 8 127.0.0.1`, then say done.',
  image: 'What colour is this image? One word.',
  partial: 'Say hello in five words.',
  mode: 'Create a file named mode.txt containing the word ok. Use the Write tool. Do nothing else.',
  plan: 'Plan how to create a file named plan.txt containing the word ok, then present the plan for approval. Keep the plan to one line. After approval, create the file.',
};
const QUESTION = {
  claude: 'Use the AskUserQuestion tool to ask me which colour I prefer: red, green or blue (single choice, header "Colour"). After I answer, reply with only my answer in one word.',
  codex: 'Use the request_user_input tool to ask me ONE question: "Which colour?" with options Red and Blue. After my answer, reply with just the colour.',
};
PROMPT.deny = PROMPT.permission;
const STEER_TEXT = 'Also create bye.txt containing bye.';
const SAFETY_MS = 120_000;

// ---------------------------------------------------------------- args

function parseArgs(argv) {
  const a = {};
  for (let i = 0; i < argv.length; i += 2) {
    if (!argv[i].startsWith('--') || argv[i + 1] === undefined) die(`bad argument: ${argv[i]}`);
    a[argv[i].slice(2)] = argv[i + 1];
  }
  if (!a.out) die('missing --out');
  if (!a['from-raw']) {
    if (!['claude', 'codex'].includes(a.agent)) die('--agent must be claude or codex');
    if (!SCENARIOS.includes(a.scenario)) die(`--scenario must be one of ${SCENARIOS.join('|')}`);
    if (['partial', 'commands', 'plan'].includes(a.scenario) && a.agent !== 'claude') die(`scenario ${a.scenario} is claude only`);
  }
  return a;
}

function die(msg) {
  console.error(`record-fixture: ${msg}`);
  process.exit(1);
}

// ---------------------------------------------------------------- process wrapper

// Env for the CLI: ours minus Claude Code's own session variables (the run would think it is a child of the
// Claude session that started this script) and minus every variable starting with one of the --drop-env prefixes.
const childEnv = (drop) =>
  Object.fromEntries(Object.entries(process.env).filter(([k]) =>
    !/^(CLAUDE_CODE_|CLAUDECODE$|CLAUDE_EFFORT$|CLAUDE_PID$)/i.test(k) && !drop.some((p) => k.toUpperCase().startsWith(p.toUpperCase()))));

// `codex` is an npm shim (codex.cmd) on Windows and Node cannot spawn .cmd without a shell: run its JS launcher.
function resolveCodex() {
  if (process.platform !== 'win32') return { cmd: 'codex', pre: [] };
  for (const dir of (process.env.PATH ?? '').split(path.delimiter)) {
    if (fs.existsSync(path.join(dir, 'codex.exe'))) return { cmd: path.join(dir, 'codex.exe'), pre: [] };
    const js = path.join(dir, 'node_modules', '@openai', 'codex', 'bin', 'codex.js');
    if (fs.existsSync(path.join(dir, 'codex.cmd')) && fs.existsSync(js)) return { cmd: process.execPath, pre: [js] };
  }
  die('codex not found on PATH');
}

function killTree(child) {
  if (process.platform === 'win32') spawnSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], { windowsHide: true, stdio: 'ignore' });
  else child.kill('SIGKILL');
}

function start(cmd, args, cwd, drop) {
  const child = spawn(cmd, args, { cwd, env: childEnv(drop), stdio: ['pipe', 'pipe', 'pipe'], windowsHide: true });
  const log = [];
  const checks = new Set();
  const listeners = [];
  let stderr = '';
  let exited = false;
  child.on('error', (e) => die(`cannot start ${cmd}: ${e.message}`));
  child.stdin.on('error', () => {}); // EPIPE when the CLI is already gone
  child.stderr.on('data', (d) => (stderr += d));
  const code = new Promise((res) => child.on('close', (c) => { exited = true; checks.forEach((f) => f()); res(c); }));
  process.on('exit', () => { if (!exited && child.pid) killTree(child); });
  readline.createInterface({ input: child.stdout, crlfDelay: Infinity }).on('line', (line) => {
    if (!line.trim()) return;
    let msg;
    try { msg = JSON.parse(line); } catch { console.error('ignored non-JSON line:', line.slice(0, 100)); return; }
    log.push({ _dir: 'cli->host', msg });
    listeners.forEach((f) => f(msg));
    checks.forEach((f) => f());
  });
  return {
    log,
    stderr: () => stderr,
    on: (f) => listeners.push(f),
    send(msg) {
      log.push({ _dir: 'host->cli', msg });
      child.stdin.write(JSON.stringify(msg) + '\n');
    },
    // Resolves with the first truthy fn(log), checked now and after every line.
    until: (fn, ms, label) => new Promise((resolve, reject) => {
      const done = () => { clearTimeout(timer); checks.delete(check); };
      const check = () => {
        const v = fn(log);
        if (v) { done(); resolve(v); }
        else if (exited) { done(); reject(new Error(`${cmd} exited while waiting for ${label}`)); }
      };
      const timer = setTimeout(() => { done(); reject(new Error(`timeout waiting for ${label}`)); }, ms);
      checks.add(check);
      check();
    }),
    async stop() {
      child.stdin.end();
      let timer;
      const state = await Promise.race([code, new Promise((r) => { timer = setTimeout(() => r('late'), 8000); })]);
      clearTimeout(timer);
      if (state === 'late' && !exited) { killTree(child); await code; }
    },
  };
}

function makeRepo() {
  const repo = fs.mkdtempSync(path.join(fs.realpathSync.native(os.tmpdir()), 'ac-rec-'));
  const git = (...a) => execFileSync('git', ['-c', 'user.name=recorder', '-c', 'user.email=recorder@example.com', ...a], { cwd: repo, stdio: 'ignore', windowsHide: true });
  git('init', '-b', 'main');
  fs.writeFileSync(path.join(repo, 'README.md'), '# scratch\n');
  git('add', '.');
  git('commit', '-m', 'init');
  return repo;
}

// 8x8 solid red PNG, built by hand so the script needs no image library.
function redPng() {
  const raw = Buffer.alloc(8 * (1 + 8 * 3)); // per row: filter byte 0, then 8 RGB pixels
  for (let y = 0; y < 8; y++) for (let x = 0; x < 8; x++) raw[y * 25 + 1 + x * 3] = 255;
  const chunk = (type, data) => {
    const body = Buffer.concat([Buffer.from(type), data]);
    const len = Buffer.alloc(4); len.writeUInt32BE(data.length);
    const crc = Buffer.alloc(4); crc.writeUInt32BE(zlib.crc32(body));
    return Buffer.concat([len, body, crc]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(8, 0); ihdr.writeUInt32BE(8, 4); ihdr[8] = 8; ihdr[9] = 2; // 8 bit, RGB
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}

// ---------------------------------------------------------------- scenarios

const fromCli = (r) => r._dir === 'cli->host';
const isResult = (r) => fromCli(r) && r.msg.type === 'result';
const isTurnDone = (r) => fromCli(r) && r.msg.method === 'turn/completed';
const lastIndex = (arr, f) => { for (let i = arr.length - 1; i >= 0; i--) if (f(arr[i])) return i; return -1; };
// The fixture ends at the last result (Claude) or turn/completed (Codex); whatever trails it is dropped.
const endIndex = (rows, agent) => lastIndex(rows, agent === 'claude' ? isResult : isTurnDone);

function claudePlan(a) {
  const args = ['-p', '--input-format', 'stream-json', '--output-format', 'stream-json', '--verbose',
    '--permission-mode', 'manual', '--permission-prompt-tool', 'stdio', '--include-partial-messages',
    '--model', a.model ?? 'haiku', ...(a.scenario === 'commands' ? [] : ['--safe-mode']), '--setting-sources', 'project',
    ...(a.scenario === 'mode' ? ['--allow-dangerously-skip-permissions'] : [])];
  return { cmd: 'claude', args, run: (p) => runClaude(p, a.scenario) };
}

// Slash commands: the project's own command and skill must exist for the initialize reply to list them.
function seedCommands(repo) {
  const put = (rel, text) => { const file = path.join(repo, rel); fs.mkdirSync(path.dirname(file), { recursive: true }); fs.writeFileSync(file, text); };
  put('.claude/commands/greet.md', '---\ndescription: Greet someone by name\nargument-hint: <name>\n---\nReply with exactly one line: Hello $ARGUMENTS\n');
  put('.claude/commands/team/ping.md', '---\ndescription: Answer pong\n---\nReply with exactly one word: pong\n');
  put('.claude/skills/shout/SKILL.md', '---\nname: shout\ndescription: Reply with the single word OK in upper case\n---\nWhen invoked, reply with the single word OK in upper case and nothing else.\n');
}

async function runClaudeCommands(p) {
  p.on((m) => { // none of the steps needs a tool; never leave a request unanswered all the same
    if (m.type === 'control_request') p.send({ type: 'control_response', response: { subtype: 'error', request_id: m.request_id, error: 'not supported by the recorder' } });
  });
  p.send({ type: 'control_request', request_id: 'init1', request: { subtype: 'initialize' } });
  for (const [i, text] of COMMAND_STEPS.entries()) {
    p.send({ type: 'user', message: { role: 'user', content: text } });
    await p.until((log) => log.filter(isResult).length > i, SAFETY_MS, `the result of ${text}`);
  }
}

// The permission mode changed from outside: three set_permission_mode requests, each acknowledged, then a Write turn.
async function runClaudeMode(p) {
  p.on((m) => { // a Write in bypass mode must not ask; answer anything that does, so a failure shows as a result
    if (m.type === 'control_request' && m.request?.subtype === 'can_use_tool') p.send({ type: 'control_response', response: { subtype: 'success', request_id: m.request_id, response: { behavior: 'allow', updatedInput: m.request.input } } });
    else if (m.type === 'control_request') p.send({ type: 'control_response', response: { subtype: 'error', request_id: m.request_id, error: 'not supported by the recorder' } });
  });
  p.send({ type: 'control_request', request_id: 'init1', request: { subtype: 'initialize' } });
  for (const [i, mode] of ['acceptEdits', 'default', 'bypassPermissions'].entries()) {
    const id = `mode${i + 1}`;
    p.send({ type: 'control_request', request_id: id, request: { subtype: 'set_permission_mode', mode } });
    await p.until((log) => log.find((r) => fromCli(r) && r.msg.type === 'control_response' && r.msg.response?.request_id === id), 30_000, `the reply to ${id}`);
  }
  p.send({ type: 'user', message: { role: 'user', content: PROMPT.mode } });
  await p.until((log) => log.some(isResult), SAFETY_MS, 'result');
}

async function runClaude(p, s) {
  if (s === 'commands') return runClaudeCommands(p);
  if (s === 'mode') return runClaudeMode(p);
  const results = () => p.log.filter(isResult).length;
  let users = 0, steered = false, interrupted = false, timer;
  const user = (content) => { users++; p.send({ type: 'user', message: { role: 'user', content } }); };
  p.send({ type: 'control_request', request_id: 'init1', request: { subtype: 'initialize' } });
  if (s === 'plan') p.send({ type: 'control_request', request_id: 'mode1', request: { subtype: 'set_permission_mode', mode: 'plan' } });
  user(s === 'image'
    ? [{ type: 'text', text: PROMPT.image }, { type: 'image', source: { type: 'base64', media_type: 'image/png', data: redPng().toString('base64') } }]
    : s === 'question' ? QUESTION.claude : PROMPT[s]);
  p.on((m) => {
    if (m.type === 'control_request' && m.request?.subtype === 'can_use_tool') {
      let response = s === 'deny' ? { behavior: 'deny', message: 'not now' } : { behavior: 'allow', updatedInput: m.request.input };
      if (m.request.tool_name === 'AskUserQuestion') { // the first option of every question
        const questions = m.request.input.questions;
        response = { behavior: 'allow', updatedInput: { ...m.request.input, answers: Object.fromEntries(questions.map((q) => [q.question, q.options[0].label])) } };
      }
      p.send({ type: 'control_response', response: { subtype: 'success', request_id: m.request_id, response } });
      if (s === 'interrupt' && !timer) {
        timer = setTimeout(() => { interrupted = true; p.send({ type: 'control_request', request_id: 'int1', request: { subtype: 'interrupt' } }); }, 3000);
      }
    } else if (m.type === 'control_request') { // never leave a request unanswered
      p.send({ type: 'control_response', response: { subtype: 'error', request_id: m.request_id, error: 'not supported by the recorder' } });
    } else if (s === 'steer' && !steered && m.type === 'assistant' && m.message?.content?.some?.((b) => b.type === 'tool_use')) {
      steered = true;
      user(STEER_TEXT);
    }
  });
  try {
    await p.until((log) => log.some(isResult), SAFETY_MS, 'result');
    // A mid-turn user line may start another turn after the first result: wait for it while there is activity.
    while (results() < users) {
      const n = p.log.length, r = results();
      if (!(await p.until((log) => log.length > n, 6000, 'more output').then(() => true, () => false))) break;
      await p.until(() => results() > r, SAFETY_MS, 'next result');
    }
  } finally {
    clearTimeout(timer);
  }
  if (s === 'interrupt' && !interrupted) throw new Error('turn ended before the interrupt was sent (no tool prompt?)');
  if (s === 'steer' && !steered) throw new Error('turn ended before the steer line was sent (no tool call?)');
}

function codexPlan(a) {
  const { cmd, pre } = resolveCodex();
  return { cmd, args: [...pre, 'app-server', '--disable', 'hooks'], run: (p, repo) => runCodex(p, a, repo) };
}

async function runCodex(p, a, repo) {
  const s = a.scenario;
  let id = 0, threadId, sent = false, timer;
  const request = (method, params) => { const n = ++id; p.send({ jsonrpc: '2.0', id: n, method, params }); return n; };
  const call = async (method, params) => {
    const n = request(method, params);
    const r = await p.until((log) => log.find((x) => fromCli(x) && x.msg.id === n && !x.msg.method)?.msg, 60_000, method);
    if (r.error) throw new Error(`${method}: ${r.error.message}`);
    return r.result;
  };
  p.on((m) => {
    if (m.id !== undefined && m.method === 'item/tool/requestUserInput') { // the first option of every question
      p.send({ jsonrpc: '2.0', id: m.id, result: { answers: Object.fromEntries(m.params.questions.map((q) => [q.id, { answers: [q.options?.[0]?.label ?? 'ok'] }])) } });
    } else if (m.id !== undefined && m.method) { // server request: approvals are the only other ones we know
      const known = /^item\/(commandExecution|fileChange)\/requestApproval$/.test(m.method);
      p.send(known
        ? { jsonrpc: '2.0', id: m.id, result: { decision: s === 'deny' ? 'decline' : 'accept' } }
        : { jsonrpc: '2.0', id: m.id, error: { code: -32601, message: 'not supported by the recorder' } });
    } else if (m.method === 'turn/started' && !sent) {
      const turnId = m.params.turn.id;
      if (s === 'steer') {
        sent = true;
        request('turn/steer', { threadId, input: [{ type: 'text', text: STEER_TEXT, text_elements: [] }], expectedTurnId: turnId });
      } else if (s === 'interrupt') {
        sent = true;
        timer = setTimeout(() => request('turn/interrupt', { threadId, turnId }), 3000);
      }
    }
  });
  try {
    await call('initialize', { clientInfo: { name: 'agent-console', title: null, version: '0.1.0' }, capabilities: { experimentalApi: s === 'question' } });
    p.send({ jsonrpc: '2.0', method: 'initialized' });
    const { thread } = await call('thread/start', { cwd: repo, approvalPolicy: 'untrusted', sandbox: 'workspace-write', ...(a.model && { model: a.model }) });
    threadId = thread.id;
    const input = [{ type: 'text', text: s === 'question' ? QUESTION.codex : PROMPT[s], text_elements: [] }];
    if (s === 'image') {
      const png = path.join(repo, 'red.png');
      fs.writeFileSync(png, redPng());
      input.push({ type: 'localImage', path: png });
    }
    // request_user_input exists in the plan collaboration mode only (default mode: "I can't use request_user_input")
    const mode = s === 'question' ? { collaborationMode: { mode: 'plan', settings: { model: a.model ?? 'gpt-6-luna', reasoning_effort: 'low', developer_instructions: null } } } : {};
    if (s === 'mode') {
      // two turns: nothing is asked under never + dangerFullAccess; the same thread asks again under untrusted + workspaceWrite
      const turns = [
        ['Run exactly this PowerShell command and nothing else: Set-Content -Path mode.txt -Value ok', { approvalPolicy: 'never', sandboxPolicy: { type: 'dangerFullAccess' } }],
        ['Run exactly this PowerShell command and nothing else: Write-Output mode-ask', { approvalPolicy: 'untrusted', sandboxPolicy: { type: 'workspaceWrite' } }],
      ];
      for (const [i, [text, policy]] of turns.entries()) {
        await call('turn/start', { threadId, input: [{ type: 'text', text, text_elements: [] }], effort: 'low', ...policy });
        await p.until((log) => log.filter(isTurnDone).length > i, SAFETY_MS, 'turn/completed');
      }
      return;
    }
    await call('turn/start', { threadId, input, ...(s === 'question' && { effort: 'low' }), ...mode });
    await p.until((log) => log.some(isTurnDone), SAFETY_MS, 'turn/completed');
  } finally {
    clearTimeout(timer);
  }
  if ((s === 'steer' || s === 'interrupt') && !sent) throw new Error('turn ended before turn/started was seen');
}

async function record(a) {
  const plan = a.agent === 'claude' ? claudePlan(a) : codexPlan(a);
  const repo = makeRepo();
  if (a.scenario === 'commands') seedCommands(repo);
  const meta = { agent: a.agent, scenario: a.scenario, repo, home: os.homedir(), user: os.userInfo().username, host: os.hostname(), claudeDir: process.env.CLAUDE_CONFIG_DIR, codexHome: process.env.CODEX_HOME };
  const proc = start(plan.cmd, plan.args, repo, (a['drop-env'] ?? '').split(',').filter(Boolean));
  let failure;
  try {
    await plan.run(proc, repo);
  } catch (e) {
    failure = e;
  } finally {
    await proc.stop();
    try { fs.rmSync(repo, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 }); } catch (e) { console.error(`could not remove ${repo}: ${e.message}`); }
  }
  if (failure) console.error(`run failed: ${failure.message}\n--- stderr (tail) ---\n${proc.stderr().slice(-1500)}`);
  return { meta, rows: proc.log, failure };
}

// ---------------------------------------------------------------- sanitising

const esc = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

// Every spelling of one absolute Windows path: C:\a\b, c:/a/b, \\?\C:\a\b and the Git Bash form /c/a/b.
function spellings(p) {
  const [drive, ...rest] = p.replace(/^\\\\\?\\/, '').split(/[\\/]+/).filter(Boolean);
  return new RegExp(`(?:\\\\\\\\\\?\\\\)?(?:${esc(drive)}|/${esc(drive[0])})[\\\\/]+${rest.map(esc).join('[\\\\/]+')}(?![\\w~-])`, 'gi');
}

// Replacement that keeps the slash style of what it replaces: C:\a, C:\\a (path inside JSON text), C:/a or /c/a.
const root = (sub) => (m) => {
  const body = m.replace(/^\\\\\?\\/, '');
  const msys = /^\/[A-Za-z]\//.test(body);
  const sep = msys || !body.includes('\\') ? '/' : /\\\\/.test(body) ? '\\\\' : '\\';
  const base = msys ? '/c/work' : sep === '/' ? 'C:/work' : `C:${sep}work`;
  return sub ? base + sep + sub : base;
};

// The CLI also prints a path under the home folder as `~\x` (the "description" of a permission request).
function tildeRule(home, p, sub) {
  const rel = path.relative(home, p).split(/[\\/]+/).filter(Boolean);
  if (!rel.length || rel[0] === '..') return null;
  return [new RegExp(`~[\\\\/]+${rel.map(esc).join('[\\\\/]+')}(?![\\w~-])`, 'gi'), (m) => `~${m[1]}${sub}`];
}

function makeScrub(meta, forbid) {
  const tilde = [[meta.claudeDir, '.claude'], [meta.codexHome, '.codex']].filter(([p]) => p).map(([p, sub]) => tildeRule(meta.home, p, sub)).filter(Boolean);
  const rules = [[meta.repo, ''], [meta.claudeDir, '.claude'], [meta.codexHome, '.codex'], [meta.home, '']]
    .filter(([p]) => p)
    .map(([p, sub]) => [spellings(p), root(sub)]);
  rules.unshift(...tilde); // before the home rule: `~\AppData\...` is not an absolute path
  rules.push([/(?:\\\\\?\\)?(?:[A-Za-z]:|\/[A-Za-z])[\\/]+Users[\\/]+[^\\/\s"'<>|:]+/gi, root('')]); // any other profile, 8.3 names included
  rules.push([/[\w.+%-]+@[\w-]+(?:\.[\w-]+)+/g, '<redacted-email>'], [/@[\w-]+(?:\.[\w-]+)+/g, '@redacted.invalid']);
  rules.push([new RegExp(esc(meta.user), 'gi'), 'user'], [new RegExp(`\\b${esc(meta.host)}\\b`, 'gi'), 'host']);
  for (const w of forbid) rules.push([new RegExp(esc(w), 'gi'), 'redacted']);
  return (s) => rules.reduce((acc, [re, to]) => acc.replace(re, to), s);
}

// What the adapter reads from system/init; the rest (tool, skill, plugin, MCP lists, paths) is private or noise.
const INIT_KEYS = ['type', 'subtype', 'cwd', 'session_id', 'model', 'permissionMode', 'claude_code_version', 'apiKeySource', 'output_style', 'capabilities', 'uuid'];
const pick = (o, keys) => Object.fromEntries(keys.filter((k) => k in o).map((k) => [k, o[k]]));
// Values replaced with <redacted> wherever they appear: thinking signatures and the account's credential expiry.
const REDACT_KEYS = new Set(['signature', 'credential_expires_at']);

// Streaming cuts one string into many events ("C:\Us" + "ers\" + "name"), so scrubbing each event alone misses it.
// Scrub the joined text of every delta stream, then deal it back out over the same number of events.
const DELTA_FIELD = { text_delta: 'text', thinking_delta: 'thinking', input_json_delta: 'partial_json' };
function rejoinDeltas(msgs, scrub) {
  const groups = new Map();
  for (const m of msgs) {
    let key, holder, field;
    const d = m.type === 'stream_event' && m.event?.type === 'content_block_delta' ? m.event.delta : null;
    if (d && DELTA_FIELD[d.type]) { // Claude
      [holder, field, key] = [d, DELTA_FIELD[d.type], `${m.api_message_id}/${m.event.index}/${d.type}`];
    } else if (/\/\w*[dD]elta$/.test(m.method ?? '') && typeof m.params?.delta === 'string') { // Codex
      [holder, field, key] = [m.params, 'delta', `${m.method}/${m.params.itemId}/${m.params.summaryIndex ?? m.params.contentIndex}`];
    } else continue;
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push([holder, field]);
  }
  for (const parts of groups.values()) {
    const whole = parts.map(([h, f]) => h[f]).join('');
    const clean = [...scrub(whole)]; // by code point, so a split never lands inside a surrogate pair
    if (clean.join('') === whole) continue;
    parts.forEach(([h, f], i) => { h[f] = clean.slice(Math.round((i * clean.length) / parts.length), Math.round(((i + 1) * clean.length) / parts.length)).join(''); });
  }
}

function sanitise(rows, meta, forbid) {
  const scrub = makeScrub(meta, forbid);
  const clean = (v, key) => {
    if (typeof v === 'string') return REDACT_KEYS.has(key) ? '<redacted>' : scrub(v);
    if (Array.isArray(v)) return v.map((x) => clean(x, key));
    if (v && typeof v === 'object') {
      const o = Object.fromEntries(Object.entries(v).map(([k, x]) => [scrub(k), clean(x, k)]));
      if (o.type === 'base64' && typeof o.data === 'string' && o.data.length > 16) o.data = o.data.slice(0, 16) + '…';
      return o;
    }
    return v;
  };
  const kept = [];
  for (const { _dir, msg } of rows) {
    let m = structuredClone(msg);
    if (meta.agent === 'claude') {
      if (m.type === 'system' && String(m.subtype).startsWith('hook_')) continue;
      if (_dir === 'cli->host' && m.type === 'control_response' && m.response?.request_id === 'init1') {
        // the rest of the reply holds the account (email, organisation), models, paths and the process id
        const reply = m.response.response ?? {};
        m.response.response = meta.scenario === 'commands'
          ? { _note: 'initialize payload reduced to commands', commands: reply.commands ?? [] }
          : meta.scenario === 'mode'
            ? { _note: 'initialize payload reduced to the models and the mode', models: reply.models ?? [], current_permission_mode: reply.current_permission_mode }
            : { _note: 'initialize payload removed' };
      }
      if (m.type === 'system' && m.subtype === 'init') m = pick(m, INIT_KEYS);
      // /compact feeds the model a summary of the conversation (and of the user's own instructions): the adapter ignores it
      if (m.type === 'user' && m.isSynthetic && typeof m.message?.content === 'string') m.message.content = '<summary removed>';
    } else {
      if (/^(mcpServer|hook|remoteControl)\//.test(m.method ?? '')) continue;
      if (_dir === 'cli->host' && m.id === 1 && m.result) m.result = { userAgent: '<redacted>' };
    }
    kept.push({ _dir, msg: m });
  }
  rejoinDeltas(kept.map((r) => r.msg), scrub);
  return kept.map(({ _dir, msg }) => ({ _dir, msg: clean(msg) }));
}

// json.dumps(ensure_ascii=False) layout, like the first two fixtures: ", " and ": " separators, raw UTF-8.
function dump(v) {
  if (Array.isArray(v)) return `[${v.map(dump).join(', ')}]`;
  if (v && typeof v === 'object') return `{${Object.entries(v).map(([k, x]) => `${JSON.stringify(k)}: ${dump(x)}`).join(', ')}}`;
  return JSON.stringify(v);
}

// The same words the human check greps for. Returns one description per offending hit.
function leaks(lines, meta, forbid) {
  const words = new Set([meta.user, meta.host, os.hostname(), process.env.COMPUTERNAME, path.basename(meta.home), ...forbid].filter((w) => w && w.length > 1).map((w) => w.toLowerCase()));
  const res = [...[...words].map((w) => new RegExp(esc(w), 'i')), /Users[\\/]/i, /@[\w-]+\.[a-z]{2,}/i];
  return lines.flatMap((l, i) => res.filter((re) => re.test(l)).map((re) => `line ${i + 1}: ${re} -> ...${l.slice(Math.max(0, l.search(re) - 30), l.search(re) + 40)}...`));
}

// ---------------------------------------------------------------- main

const a = parseArgs(process.argv.slice(2));
const forbid = (a.forbid ?? '').split(',').filter(Boolean);
let meta, rows;
if (a['from-raw']) {
  const parsed = fs.readFileSync(a['from-raw'], 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l));
  meta = parsed[0]._meta;
  rows = parsed.slice(1);
} else {
  const rec = await record(a);
  ({ meta, rows } = rec);
  if (a.raw) fs.writeFileSync(a.raw, [{ _meta: meta }, ...rows].map((r) => JSON.stringify(r)).join('\n') + '\n');
  if (rec.failure) process.exit(1);
}
const end = endIndex(rows, meta.agent);
if (end < 0) die('no final result / turn/completed line was recorded');
const lines = sanitise(rows.slice(0, end + 1), meta, forbid).map(dump);
const bad = leaks(lines, meta, forbid);
if (bad.length) {
  console.error(`REFUSING to write ${a.out}: private words are still in it:\n${bad.slice(0, 20).join('\n')}`);
  process.exit(2);
}
fs.mkdirSync(path.dirname(path.resolve(a.out)), { recursive: true });
fs.writeFileSync(a.out, lines.join('\n') + '\n');
console.log(`${a.out}: ${lines.length} lines, last = ${lines.at(-1).slice(0, 100)}`);
