// Soak and streaming throughput for docs/reviews/PERF.md. Same isolated launch as tools/e2e-perf.mjs (identifier
// com.agentconsole.e2e, CDP 9333, CLAUDE_CONFIG_DIR / CODEX_HOME on fixtures). Every chat session runs FAKE, the test build
// of fake-agent, never a real agent CLI: it replays fixtures/protocol/claude-partial.jsonl with DELTAS text deltas per turn
// and PACE_MS before each line it writes, and plays the turn again for every message (AC_FAKE_LOOP).
//   MODE=soak: SESSIONS sessions, each sent its next message as soon as its turn ends, for MINUTES. Every 30 s it samples
//     the app process (APP_PID) and every process under it (working set, private bytes, handles, threads). One session is
//     open in the UI, as for a user watching it stream. The loop runs in the page with CDP detached (CDP keeps every IPC
//     answer); the page records turns, JS heap and DOM size every 30 s, read back at the end.
//   MODE=throughput: PACE_MS 0; one long turn in one session, then in SESSIONS sessions at once.
//   MODE=detached: one turn of DELTAS deltas per session (DELTAS x PACE_MS long), then the driver lets go of the page
//     (no CDP while it streams) and samples the processes only: tells the app's own growth from what CDP keeps.
// FOLDER is an empty folder for the project; OUT the JSON results. Needs playwright-core (not a project dependency).
import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync, readdirSync, mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const env = process.env;
// S-RS-11: self-checks run without an app or the optional external browser driver.
function statistics(values) {
  if (!values.length) return null;
  assert(values.every(v => Number.isFinite(v) && v >= 0), 'finite nonnegative timings');
  const a = [...values].sort((a, b) => a - b), n = a.length;
  return { n, median: n % 2 ? a[(n - 1) / 2] : (a[n / 2 - 1] + a[n / 2]) / 2, p95: a[Math.ceil(.95 * n) - 1], p99: a[Math.ceil(.99 * n) - 1], max: a[n - 1] };
}
const FREEZE_LIMITS = { settings_get: ['p95', 100], sessions_list: ['p95', 100], terminal: ['p95', 50], send: ['max', 100], agent: ['p95', 50], frames: ['median', 17], switch: ['max', 300] };
const TERMINAL_MARKERS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ0123';
function hasCommittedOwnMessage(text) {
  return [...document.querySelectorAll('.tr-row.mine')].some(e => !e.closest('[data-pending-send]') && e.textContent.includes(text));
}
function freezeSchedule(minutes) { return { spacing: minutes * 60000 / (minutes < 10 ? 4 : 3), keysPerWindow: minutes < 10 ? 30 : 100 }; }
function validProbeWindows(windows, start, duration) {
  return windows.length === 3 && windows.every((w, i) =>
    Number.isFinite(w.attached) && Number.isFinite(w.detached) && w.attached >= start && w.detached >= w.attached &&
    (!i || w.attached > windows[i - 1].detached) && w.detached <= start + duration * .95);
}
function composerSummary(keyTimes, entries) {
  const keys = keyTimes.length, entriesSeen = entries.length;
  // Palette chords also target the composer; only a typed key's exact start belongs to its latency.
  entries = entries.filter(e => e.name !== 'keydown' || Math.abs(e.start - keyTimes[e.key]) < .1);
  assert(entries.every(e => Number.isInteger(e.key) && e.key >= 0 && e.key < keys && Number.isFinite(e.duration)), 'every Event Timing entry must map to a typed key');
  const durations = new Map();
  for (const e of entries) if (e.key >= 0 && e.duration >= 16) durations.set(e.key, Math.max(durations.get(e.key) ?? 16, e.duration));
  const seen = [...durations.values()].sort((a, b) => a - b), count = seen.length;
  const censored = `< 16 ms (censored, ${count} of ${keys} keys >= 16 ms)`;
  // Rank the whole key population; below-threshold keys have bounds, never fabricated durations.
  const quantile = p => seen[Math.ceil(p * keys) - (keys - count) - 1] ?? censored;
  return { keys, entries: entriesSeen, ignored_entries: entriesSeen - entries.length, keys_at_threshold: count, fraction: count / keys, duration_threshold_ms: 16, granularity_ms: 8, median: quantile(.5), p95: quantile(.95), max: count ? seen.at(-1) : null, observed_entries: statistics(entries.map(e => e.duration)) };
}
function freezeFailures(run, baseline) {
  const failures = [];
  if (!run.complete || run.errors?.length) failures.push('incomplete run / probe errors');
  if (run.failed_emits !== 0) failures.push('failed emits must be measured and zero');
  if (run.ipc_over_2s !== 0) failures.push('IPC over 2 s');
  for (const [key, [stat, budget]] of Object.entries(FREEZE_LIMITS)) {
    const metric = run.metrics?.[key];
    if (!metric || metric.n < 30 || !Number.isFinite(metric[stat])) failures.push(`${key}: fewer than 30 samples`);
    else if (metric[stat] > budget) failures.push(`${key}.${stat}: ${metric[stat]} > budget ${budget}`);
  }
  if (!(run.composer?.keys >= 30) || !(run.composer.fraction < .05)) failures.push('composer: need 30 keys and under 5% at threshold');
  for (const command of ['session_open', 'session_transcript_page', 'session_send']) if (!(run.deadlines?.[command]?.n >= 30)) failures.push(`deadline ${command}: fewer than 30 samples`);
  if (baseline) {
    if (!Array.isArray(baseline.runs) || baseline.runs.length !== 3 || baseline.runs.some(r =>
      !r || r.version !== 1 || r.mode !== 'freeze' || r.minutes !== 10 || !r.complete || r.errors?.length ||
      !['chats', 'terms', 'tools', 'pace_ms'].every(k => r[k] === run[k]) ||
      !['session_open', 'session_transcript_page', 'session_send'].every(k => r.deadlines?.[k]?.n >= 30) ||
      !Object.entries(FREEZE_LIMITS).every(([k, [s]]) => r.metrics?.[k]?.n >= 30 && Number.isFinite(r.metrics[k][s])) ||
      !(r.composer?.keys >= 30) || !Number.isFinite(r.composer.fraction))) {
      failures.push('baseline: exactly three complete runs required');
    } else {
      for (const [key, [stat]] of Object.entries(FREEZE_LIMITS)) {
        const worst = Math.max(...baseline.runs.map(r => r.metrics[key][stat]));
        if (run.metrics?.[key]?.[stat] > worst) failures.push(`${key}.${stat}: regression above baseline ${worst}`);
      }
      if (run.composer?.fraction > Math.max(...baseline.runs.map(r => r.composer.fraction))) failures.push('composer: regression above baseline threshold fraction');
    }
  }
  return failures;
}
if (process.argv.includes('--self-test')) {
  // S-RS-11: pending paint must not let the next IPC probe race core acceptance.
  const mine = (textContent, pending = false) => ({ textContent, closest: selector => {
    assert.equal(selector, '[data-pending-send]'); return pending ? {} : null;
  } });
  let ownRows = [];
  globalThis.document = { querySelectorAll: selector => { assert.equal(selector, '.tr-row.mine'); return ownRows; } };
  assert.equal(hasCommittedOwnMessage('probe-send'), false);
  ownRows = [mine('probe-send', true)];
  assert.equal(hasCommittedOwnMessage('probe-send'), false, 'a pending bubble is not core acceptance');
  ownRows = [mine('probe-send', true), mine('another message')];
  assert.equal(hasCommittedOwnMessage('probe-send'), false);
  ownRows.push(mine('probe-send'));
  assert.equal(hasCommittedOwnMessage('probe-send'), true);
  ownRows = [mine('probe-send')];
  assert.equal(hasCommittedOwnMessage('probe-send'), true, 'main already has a committed bubble');
  delete globalThis.document;
  assert.equal(TERMINAL_MARKERS.length, 30);
  assert.equal(new Set(TERMINAL_MARKERS).size, 30);
  const keyTimes = Array.from({ length: 100 }, (_, i) => i * 50);
  assert.equal(composerSummary(keyTimes, []).p95, '< 16 ms (censored, 0 of 100 keys >= 16 ms)');
  const entries = [16, 24, 32, 40, 48, 80].map((duration, key) => ({ duration, key }));
  assert.equal(composerSummary(keyTimes, entries).p95, 16);
  assert.equal(composerSummary(keyTimes, [...entries, entries[0]]).keys_at_threshold, 6);
  assert.equal(composerSummary(keyTimes, [{ name: 'keydown', start: 6000, key: 99, duration: 80 }]).keys_at_threshold, 0);
  assert.equal(composerSummary(keyTimes, [{ name: 'keydown', start: 6000, key: 99, duration: 80 }]).ignored_entries, 1);
  assert.equal(composerSummary(keyTimes, [{ name: 'keydown', start: 4950, key: 99, duration: 24 }, { name: 'input', start: 4952, key: 99, duration: 16 }]).keys_at_threshold, 1);
  assert.deepEqual(freezeSchedule(10), { spacing: 200000, keysPerWindow: 100 });
  const windows = [{ attached: 0, detached: 30000 }, { attached: 45000, detached: 90000 }, { attached: 90001, detached: 171000 }];
  assert(validProbeWindows(windows, 0, 180000));
  assert.deepEqual({ schedule: freezeSchedule(3), overlap: validProbeWindows([windows[0], windows[1], { attached: 89999, detached: 170000 }], 0, 180000), overrun: validProbeWindows([windows[0], windows[1], { attached: 90001, detached: 171001 }], 0, 180000) }, { schedule: { spacing: 45000, keysPerWindow: 30 }, overlap: false, overrun: false });
  assert.deepEqual(statistics(Array.from({ length: 30 }, (_, i) => i + 1)), { n: 30, median: 15.5, p95: 29, p99: 30, max: 30 });
  assert.equal(statistics([]), null);
  const metrics = Object.fromEntries(['settings_get', 'sessions_list', 'terminal', 'send', 'agent', 'frames', 'switch'].map(k => [k, statistics(Array(30).fill(1))]));
  const good = { version: 1, mode: 'freeze', minutes: 10, chats: 10, terms: 3, tools: 20, pace_ms: 0, complete: true, metrics, deadlines: Object.fromEntries(['session_open', 'session_transcript_page', 'session_send'].map(k => [k, statistics(Array(30).fill(1))])), composer: { keys: 100, keys_at_threshold: 0, fraction: 0 }, failed_emits: 0, ipc_over_2s: 0, errors: [] };
  const baseline = { runs: [good, good, good] };
  assert.deepEqual(freezeFailures(good, baseline), []);
  assert(freezeFailures({ ...good, metrics: { ...metrics, terminal: statistics(Array(30).fill(51)) } }, baseline).some(x => x.includes('terminal')));
  assert(freezeFailures({ ...good, metrics: { ...metrics, terminal: statistics(Array(30).fill(2)) } }, baseline).some(x => x.includes('regression')));
  assert(freezeFailures({ ...good, composer: { keys: 100, keys_at_threshold: 5, fraction: .05 } }, baseline).some(x => x.includes('composer')));
  assert(freezeFailures({ ...good, ipc_over_2s: 1 }, baseline).length);
  assert(freezeFailures({ ...good, metrics: { ...metrics, agent: statistics([1]) } }, baseline).length);
  assert(freezeFailures(good, { runs: [good] }).length);
  assert(freezeFailures({ ...good, failed_emits: 1 }, baseline).length);
  assert(freezeFailures({ ...good, deadlines: {} }, baseline).some(x => x.includes('deadline')));
  assert(freezeFailures(good, { runs: Array(3).fill({ ...good, deadlines: {} }) }).some(x => x.includes('baseline')));
  assert(freezeFailures(good, { runs: Array(3).fill({ ...good, minutes: 3 }) }).some(x => x.includes('baseline')));
  console.log('freeze self-check PASS (send acceptance, statistics, budgets, censoring, regression, completeness)');
  process.exit(0);
}
const MODE = env.MODE ?? 'soak', OUT = env.OUT, FAKE = env.FAKE, FOLDER = env.FOLDER, APP_PID = Number(env.APP_PID);
const SESSIONS = Number(env.SESSIONS ?? 10), MINUTES = Number(env.MINUTES ?? 20);
const DELTAS = Number(env.DELTAS ?? (MODE === 'soak' ? 60 : 20000)), PACE_MS = MODE === 'throughput' ? 0 : Number(env.PACE_MS ?? 30);
const win = p => p.replaceAll('/', '\\');
const sleep = ms => new Promise(r => setTimeout(r, ms));
const out = { mode: MODE, sessions: SESSIONS, deltas_per_turn: DELTAS, pace_ms: PACE_MS, toasts: env.TOASTS === '1' };
const save = () => writeFileSync(OUT, JSON.stringify(out, null, 2));

// Raw page CDP never enables Network, Runtime or Log. Only short trusted-input windows attach it.
async function freezeConnection() {
  const targets = await (await fetch('http://127.0.0.1:9333/json/list')).json();
  const target = targets.find(t => t.type === 'page' && /localhost|tauri/.test(t.url));
  assert(target, 'isolated E2E page on CDP 9333');
  const socket = new WebSocket(target.webSocketDebuggerUrl), pending = new Map();
  let serial = 0;
  await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject; });
  socket.onmessage = ({ data }) => {
    const answer = JSON.parse(data), task = pending.get(answer.id);
    if (!task) return;
    clearTimeout(task.timer); pending.delete(answer.id);
    if (answer.error) task.reject(Error(JSON.stringify(answer.error))); else task.resolve(answer.result);
  };
  socket.onclose = () => { for (const task of pending.values()) { clearTimeout(task.timer); task.reject(Error('CDP connection closed')); } pending.clear(); };
  const call = (method, params = {}) => new Promise((resolve, reject) => {
    const id = ++serial, timer = setTimeout(() => { pending.delete(id); reject(Error(`CDP timed out: ${method}`)); }, 45000);
    pending.set(id, { resolve, reject, timer }); socket.send(JSON.stringify({ id, method, params }));
  });
  return {
    call,
    evaluate: async (fn, ...args) => {
      const result = await call('Runtime.evaluate', { expression: `(${fn})(...${JSON.stringify(args)})`, awaitPromise: true, returnByValue: true });
      if (result.exceptionDetails) throw Error(result.exceptionDetails.exception?.description ?? result.exceptionDetails.text);
      return result.result.value;
    },
    close: async () => { if (socket.readyState === WebSocket.OPEN) { const closed = new Promise(r => socket.addEventListener('close', r, { once: true })); socket.close(); await closed; } },
  };
}

async function freeze() {
  assert(OUT && FAKE && FOLDER && env.LOG_DIR, 'OUT, FAKE, FOLDER and LOG_DIR are required');
  assert(/com\.agentconsole\.e2e[\\/]logs[\\/]?$/.test(env.LOG_DIR), 'only the isolated E2E log directory');
  assert(/fake[-_]?agent\.exe$/i.test(FAKE), 'use the test fake-agent executable');
  const chats = Number(env.CHATS ?? 10), terms = Number(env.TERMS ?? 3), tools = Number(env.TOOLS ?? 20), pace = Number(env.PACE_MS ?? 0);
  assert([chats, terms, tools].every(n => Number.isInteger(n) && n > 0));
  assert(MINUTES > 0 && Number.isFinite(MINUTES) && pace >= 0);
  const schedule = freezeSchedule(MINUTES);
  mkdirSync(dirname(OUT), { recursive: true });
  Object.assign(out, { version: 1, mode: 'freeze', chats, terms, tools, pace_ms: pace, minutes: MINUTES, errors: [], complete: false, windows: [] });
  const logOffsets = new Map(readdirSync(env.LOG_DIR).filter(n => n.startsWith('agent-console.log')).map(n => [n, readFileSync(join(env.LOG_DIR, n)).length]));
  const fixtureRoot = join(dirname(fileURLToPath(import.meta.url)), '../fixtures/protocol');
  const recording = name => readFileSync(join(fixtureRoot, name), 'utf8').trim().split('\n').map(JSON.parse);
  const textRows = recording('claude-partial.jsonl');
  out.deltas_per_turn = textRows.filter(r => r.msg.event?.delta?.type === 'text_delta').length;
  out.sessions = chats; out.toasts = false;
  const permissionRows = recording('claude-stream-json-permission.jsonl');
  const toolRows = permissionRows.filter(r => r._dir === 'cli->host' && r.msg?.message?.content?.some?.(b => b.type === 'tool_use' || b.type === 'tool_result'));
  assert.equal(toolRows.length, 2, 'one recorded Write and its result');
  const init = textRows.find(r => r.msg.request?.subtype === 'initialize'), answer = textRows.find(r => r.msg.type === 'control_response');
  const turn = textRows.filter(r => r !== init && r !== answer);
  // Keep the recorded final text after the tool burst, so unpaced deltas can reach a frame before it replaces them.
  const toolsAt = turn.findIndex(r => r.msg.type === 'assistant' && r.msg.message?.content?.some(b => b.type === 'text'));
  assert(toolsAt > 0);
  const repeated = Array.from({ length: tools }, (_, i) => toolRows.map(r => JSON.parse(JSON.stringify(r).replaceAll('toolu_019aB53i9BacAtZmbRrkhrEh', `freeze-tool-${i}`)))).flat();
  const fixturePath = join(dirname(OUT), 'freeze-turn.jsonl');
  writeFileSync(fixturePath, [init, answer, ...turn.slice(0, toolsAt), ...repeated, ...turn.slice(toolsAt)].map(r => JSON.stringify(r)).join('\n') + '\n');
  let cdp, ids = [], terminals = [];
  const invoke = (command, args = {}) => cdp.evaluate(([c, a]) => { const m = window.__freeze; return (m && !m.stop ? m.invoke : window.__TAURI_INTERNALS__.invoke)(c, a); }, [command, args]);
  const key = async (name, text = '', modifiers = 0) => {
    const code = /^\d$/.test(name) ? `Digit${name}` : name.length === 1 ? `Key${name.toUpperCase()}` : name;
    const keyCode = name === 'Enter' ? 13 : name === 'Escape' ? 27 : name.length === 1 ? name.toUpperCase().charCodeAt(0) : 0;
    const timestamp = Date.now() / 1000;
    await Promise.all([
      cdp.call('Input.dispatchKeyEvent', { type: 'keyDown', key: name, code, text, unmodifiedText: text, modifiers, windowsVirtualKeyCode: keyCode, timestamp }),
      cdp.call('Input.dispatchKeyEvent', { type: 'keyUp', key: name, code, modifiers, windowsVirtualKeyCode: keyCode, timestamp }),
    ]);
  };
  const wait = async (fn, arg, message, timeout = 15000) => {
    const end = Date.now() + timeout;
    while (Date.now() < end) { if (await cdp.evaluate(fn, arg)) return; await sleep(25); }
    throw Error(message);
  };
  const open = async title => {
    await key('k', '', 2);
    await wait(() => !![...document.querySelectorAll('[role=dialog] input')].find(e => !e.closest('[data-closing]')), null, 'palette missing');
    await cdp.evaluate(title => { const el = [...document.querySelectorAll('[role=dialog] input')].find(e => !e.closest('[data-closing]')); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, title); el.dispatchEvent(new Event('input', { bubbles: true })); }, title);
    await wait(title => [...document.querySelectorAll('.palette-row[aria-selected=true] .palette-text b')].find(e => !e.closest('[data-closing]'))?.textContent === title, title, 'palette target not ready');
    await cdp.evaluate(title => {
      const m = window.__freeze;
      if (!m) return;
      const start = performance.now();
      m.pendingSwitch = new Promise((resolve, reject) => {
        const tick = () => {
          const el = document.querySelector('section.chat');
          if (el?.getAttribute('aria-label') === title && (el.querySelector('.composer textarea') || el.querySelector('.xterm-rows'))) requestAnimationFrame(() => resolve(performance.now() - start));
          else if (performance.now() - start > 10000) reject(Error('switch missing')); else requestAnimationFrame(tick);
        }; requestAnimationFrame(tick);
      });
    }, title);
    await key('Enter', '\r');
    await wait(title => document.querySelector('section.chat')?.getAttribute('aria-label') === title, title, 'session did not open');
    await cdp.evaluate(async () => { if (window.__freeze?.pendingSwitch) window.__freeze.switch.push(await window.__freeze.pendingSwitch); });
  };
  try {
    cdp = await freezeConnection();
    await wait(() => !!window.__TAURI_INTERNALS__ && !!document.querySelector('.sidebar'), null, 'app not ready', 60000);
    const logs = await invoke('logs_dir');
    assert(/[\\/]com\.agentconsole\.e2e[\\/]logs$/.test(logs), 'refusing to change a non-E2E app');
    assert.equal(win(env.LOG_DIR).toLowerCase(), win(logs).toLowerCase(), 'logs must belong to this E2E app');
    out.data_dir_identifier = 'com.agentconsole.e2e';
    out.start_session_count = (await invoke('sessions_list')).length;
    const settings = await invoke('settings_get');
    await invoke('settings_set', { patch: { onboarding_done: true, notify_turn_done: false, claude_path: win(FAKE), terminal: { ...settings.terminal, gpu: 'off', shell: { kind: 'cmd' }, max_terminals: Math.max(12, terms + 1) }, agents_launch: { ...settings.agents_launch, claude: { args: '', env: [['AC_FAKE_FIXTURE', win(fixturePath)], ['AC_FAKE_PACE_MS', String(pace)], ['AC_FAKE_LOOP', '1'], ['AC_FAKE_STAMP', '1']] } } } });
    const project = (await invoke('projects_list')).find(p => p.root_path.toLowerCase() === win(FOLDER).toLowerCase()) ?? (await invoke('project_add', { input: { path: win(FOLDER), mode: 'folder' } })).find(p => p.root_path.toLowerCase() === win(FOLDER).toLowerCase());
    assert(project, 'fake folder project');
    const stamp = Date.now().toString(36), sessions = [];
    for (let i = 0; i < chats; i++) {
      const session = await invoke('session_create', { input: { project_id: project.id, mode: 'chat', agent: 'claude', run_setup: null, name: `freeze-${stamp}-chat-${i}` } });
      sessions.push(session); ids.push(session.id);
    }
    for (let i = 0; i <= terms; i++) {
      const session = await invoke('session_create', { input: { project_id: project.id, mode: 'terminal', agent: 'blank', run_setup: null, name: `freeze-${stamp}-term-${i}` } });
      terminals.push(session); await open(session.title);
      await wait(() => !!document.querySelector('[data-testid=terminal-slot] .xterm-helper-textarea'), null, 'terminal not ready');
      if (i < terms) await invoke('pty_write', { sessionId: session.id, data: 'for /L %i in (1,0,2) do @echo freeze-load-%i\r' });
    }
    await open(sessions[0].title);
    out.ids = ids; out.terminals = terminals.map(s => s.id); out.started = Date.now();
    const end = out.started + MINUTES * 60000;
    await cdp.evaluate(([ids, end]) => {
      const original = window.__TAURI_INTERNALS__.invoke;
      const m = window.__freeze = { settings_get: [], sessions_list: [], terminal: [], send: [], agent: [], frames: [], switch: [], deadlines: {}, errors: [], sends: 0, turns: 0, hold: [], keys: [], entries: [], thresholdKeys: [], streamSeen: new Set(), started: Date.now(), end, stop: false, page: [] };
      const commands = ['session_open', 'session_transcript_page', 'session_reconnect', 'session_send', 'session_permission', 'session_answer_question'];
      m.invoke = async (command, args) => {
        const start = performance.now();
        const result = await original(command, args);
        if (commands.includes(command)) (m.deadlines[command] ??= []).push(performance.now() - start);
        return result;
      };
      const inv = m.invoke;
      m.onKey = e => { if (e.isTrusted && e.target.matches?.('.composer textarea') && e.key.length === 1 && !e.ctrlKey && !e.altKey && !e.metaKey) m.keys.push(e.timeStamp); };
      document.addEventListener('keydown', m.onKey, true);
      m.eventObserver = new PerformanceObserver(list => {
        for (const e of list.getEntries()) {
          if (!['keydown', 'input'].includes(e.name) || !e.target?.matches?.('.composer textarea')) continue;
          const index = m.keys.findLastIndex(t => t <= e.startTime + .1);
          m.entries.push({ name: e.name, duration: e.duration, start: e.startTime, key: index, interaction: e.interactionId });
          if (index >= 0 && e.duration >= 16 && !m.thresholdKeys.includes(index)) m.thresholdKeys.push(index);
        }
      });
      m.eventObserver.observe({ type: 'event', durationThreshold: 16 });
      m.mutations = new MutationObserver(records => {
        const rows = new Set();
        for (const r of records) {
          const target = r.target.nodeType === 3 ? r.target.parentElement : r.target;
          const row = target.closest?.('.tr-row.other'); if (row) rows.add(row);
          for (const node of r.addedNodes) if (node.nodeType === 1) {
            if (node.matches('.tr-row.other')) rows.add(node);
            for (const child of node.querySelectorAll('.tr-row.other')) rows.add(child);
          }
        }
        for (const row of rows) for (const match of (row.isConnected ? row.textContent : '').matchAll(/m21t(\d{13})x(\d+)/g)) {
          const token = `${row.closest('section.chat')?.getAttribute('aria-label')}:${match[0]}`;
          if (Number(match[1]) < m.started || m.streamSeen.has(token)) continue;
          m.streamSeen.add(token); m.agent.push({ ms: Date.now() - Number(match[1]), written: Number(match[1]), observed: Date.now() });
        }
      }); m.mutations.observe(document.getElementById('root'), { subtree: true, childList: true, characterData: true });
      let last = null;
      const frame = () => {
        if (m.stop) return;
        const now = performance.now();
        if (document.querySelector('.chat .bub[aria-busy=true]')) { if (last !== null) m.frames.push(now - last); last = now; } else last = null;
        m.raf = requestAnimationFrame(frame);
      }; m.raf = requestAnimationFrame(frame);
      const sentAt = new Map(), active = new Set();
      m.pendingSends = 0;
      const send = id => {
        if (active.has(id) || m.hold.includes(id) || m.stop) return;
        active.add(id); sentAt.set(id, Date.now()); m.sends++; m.pendingSends++;
        inv('session_send', { id, text: 'Go on.', attachments: [], steer: false }).catch(e => m.errors.push(`send: ${e}`)).finally(() => { active.delete(id); m.pendingSends--; });
      };
      ids.forEach(send);
      let serial = 0, applied = 0, nextSample = Date.now();
      m.pendingIPC = {};
      m.poll = setInterval(async () => {
        if (Date.now() >= end || m.stop) { clearInterval(m.poll); m.done = true; return; }
        const ticket = ++serial;
        m.pendingIPC[ticket] = Date.now();
        try {
          const timed = async command => { const t = performance.now(), result = await inv(command); m[command].push(performance.now() - t); return result; };
          const [, all] = await Promise.all([timed('settings_get'), timed('sessions_list')]);
          if (ticket > applied) {
            applied = ticket;
            for (const s of all) if (ids.includes(s.id) && s.state === 'waiting_input' && Date.now() - (sentAt.get(s.id) ?? 0) >= 250 && !m.hold.includes(s.id)) { m.turns++; send(s.id); }
          }
          if (Date.now() >= nextSample) { m.page.push({ t: Date.now(), heap_mb: (performance.memory?.usedJSHeapSize ?? 0) / 1048576, nodes: document.getElementsByTagName('*').length, turns: m.turns }); nextSample += 30000; }
        } catch (e) { m.errors.push(`poll: ${e}`); } finally { delete m.pendingIPC[ticket]; }
      }, 250);
    }, [ids, end]);
    await cdp.close(); cdp = null;
    // Ten-minute captures retain their schedule; shorter checks reserve headroom before load ends.
    for (let round = 0; round < 3; round++) {
      const due = out.started + round * schedule.spacing;
      while (Date.now() < due) await sleep(Math.min(10000, due - Date.now()));
      cdp = await freezeConnection();
      const attached = Date.now();
      await open(sessions[0].title);
      await cdp.evaluate(() => { const el = document.querySelector('.composer textarea'); Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(el, ''); el.dispatchEvent(new Event('input', { bubbles: true })); el.focus(); });
      const typingStart = Date.now(), typed = [];
      for (let i = 0; i < schedule.keysPerWindow; i++) { await sleep(Math.max(0, typingStart + i * 50 - Date.now())); typed.push(key('a', 'a').catch(error => error)); }
      const typingError = (await Promise.all(typed)).find(result => result instanceof Error);
      if (typingError) throw typingError;
      await cdp.evaluate(id => { window.__freeze.hold = [id]; }, ids[0]);
      await wait(async id => (await window.__TAURI_INTERNALS__.invoke('sessions_list')).find(s => s.id === id)?.state === 'waiting_input', ids[0], 'chat did not become idle');
      for (let i = 0; i < 10; i++) {
        const text = `freeze-click-${round}-${i}-${Date.now()}`;
        await cdp.evaluate(text => { const el = document.querySelector('.composer textarea'); Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(el, text); el.dispatchEvent(new Event('input', { bubbles: true })); }, text);
        await cdp.evaluate(async text => {
          const m = window.__freeze;
          await new Promise((resolve, reject) => {
            let start;
            const observer = new MutationObserver(() => { if ([...document.querySelectorAll('.tr-row.mine')].some(e => e.textContent.includes(text))) { clearTimeout(timer); observer.disconnect(); m.send.push(performance.now() - start); resolve(); } });
            observer.observe(document.querySelector('.chat-body'), { subtree: true, childList: true, characterData: true });
            const timer = setTimeout(() => { observer.disconnect(); reject(Error('sent message missing after 5s')); }, 5000);
            start = performance.now(); document.querySelector('.composer button.send').click();
          });
        }, text);
        // Pending paint can precede core acceptance while sessions_list still says waiting_input.
        await wait(hasCommittedOwnMessage, text, 'sent message not committed after 5s', 5000);
        await wait(async id => (await window.__TAURI_INTERNALS__.invoke('sessions_list')).find(s => s.id === id)?.state === 'waiting_input', ids[0], 'send turn did not finish');
        await cdp.evaluate(async id => { await window.__freeze.invoke('session_open', { id, limit: 200 }); await window.__freeze.invoke('session_transcript_page', { id, beforeSeq: null, limit: 200 }); }, ids[0]);
      }
      await cdp.evaluate(() => { window.__freeze.hold = []; });
      const quiet = terminals.at(-1);
      await open(quiet.title);
      await cdp.evaluate(() => document.querySelector('[data-testid=terminal-slot] .xterm-helper-textarea').focus());
      const terminalStart = Date.now();
      for (let i = 0; i < 10; i++) {
        await sleep(Math.max(0, terminalStart + i * 500 - Date.now()));
        // One key measures one echo; multi-key words also measure ordering between async PTY writes.
        const marker = TERMINAL_MARKERS[round * 10 + i];
        await cdp.evaluate(marker => {
          const m = window.__freeze;
          m.terminalMarker = marker;
          m.pendingTerminal = new Promise((resolve, reject) => {
            const el = document.querySelector('[data-testid=terminal-slot] .xterm-rows');
            const before = el.textContent.split(marker).length;
            const observer = new MutationObserver(() => { if (el.textContent.split(marker).length > before) { clearTimeout(timer); observer.disconnect(); const ms = performance.now() - m.terminalStart; m.terminal.push(ms); resolve(ms); } });
            observer.observe(el, { subtree: true, childList: true, characterData: true });
            const timer = setTimeout(() => { observer.disconnect(); reject(Error('terminal echo missing after 5s')); }, 5000);
          });
          const start = e => { m.terminalStart = e.timeStamp; document.removeEventListener('keydown', start, true); };
          document.addEventListener('keydown', start, true);
        }, marker);
        for (const char of marker) await key(char, char);
        await cdp.evaluate(() => window.__freeze.pendingTerminal);
      }
      await key('c', '', 2);
      for (let i = 0; i < 10; i++) await open(sessions[i % Math.min(2, sessions.length)].title);
      const counts = await cdp.evaluate(() => { const m = window.__freeze; return { keys: m.keys.length, terminal: m.terminal.length, send: m.send.length, agent: m.agent.length, deadlines: Object.fromEntries(Object.entries(m.deadlines).map(([k, v]) => [k, v.length])) }; });
      for (const command of ['session_open', 'session_transcript_page', 'session_send']) assert(counts.deadlines[command] >= (round + 1) * 10, `deadline ${command} missing at window ${round}`);
      out.windows.push({ round, attached, detached: Date.now(), counts });
      console.log('freeze window', round, JSON.stringify(counts));
      await cdp.close(); cdp = null; save();
    }
    while (Date.now() < end + 300) await sleep(Math.min(10000, end + 300 - Date.now()));
    cdp = await freezeConnection();
    const measured = await cdp.evaluate(async () => {
      const m = window.__freeze; m.stop = true; clearInterval(m.poll); cancelAnimationFrame(m.raf); m.eventObserver.disconnect(); m.mutations.disconnect();
      const grace = Date.now() + 30000;
      while ((Object.keys(m.pendingIPC).length || m.pendingSends) && Date.now() < grace) await new Promise(r => setTimeout(r, 50));
      if (Object.keys(m.pendingIPC).length || m.pendingSends) m.errors.push('IPC/send still pending after 30s collection grace');
      const { streamSeen, eventObserver, mutations, poll, raf, pendingSwitch, pendingTerminal, invoke, onKey, ...data } = m;
      return data;
    });
    out.raw = measured; out.errors.push(...measured.errors);
    out.metrics = Object.fromEntries(Object.keys(FREEZE_LIMITS).map(k => [k, statistics(measured[k].map(v => typeof v === 'number' ? v : v.ms))]));
    out.ipc_over_2s = [...measured.settings_get, ...measured.sessions_list].filter(v => v > 2000).length;
    out.composer = composerSummary(measured.keys, measured.entries);
    out.deadlines = Object.fromEntries(['session_open', 'session_transcript_page', 'session_reconnect', 'session_send', 'session_permission', 'session_answer_question'].map(k => [k, measured.deadlines[k]?.length ? statistics(measured.deadlines[k]) : { status: 'not measured', reason: k === 'session_reconnect' ? 'requires a remote disconnected session; local fake load only' : 'recording has no interactive request' }]));
    out.failed_emits = readdirSync(env.LOG_DIR).filter(n => n.startsWith('agent-console.log')).reduce((count, name) => count + (readFileSync(join(env.LOG_DIR, name)).subarray(logOffsets.get(name) ?? 0).toString('utf8').match(/could not emit/g)?.length ?? 0), 0);
    out.finished = Date.now(); out.complete = measured.done === true && out.finished - out.started >= MINUTES * 60000;
    if (!validProbeWindows(out.windows, out.started, MINUTES * 60000)) out.errors.push('probe windows overlap or extend past 95% of load duration');
    out.failures = freezeFailures(out, env.BASELINE ? JSON.parse(readFileSync(env.BASELINE, 'utf8')) : undefined);
    if (env.CHECK === '1' && !env.BASELINE) out.failures.push('CHECK=1 requires BASELINE with three runs');
    save(); console.log(JSON.stringify({ metrics: out.metrics, composer: out.composer, deadlines: out.deadlines, failed_emits: out.failed_emits, failures: out.failures }));
    if (out.errors.length || !out.complete || (env.CHECK === '1' && out.failures.length)) process.exitCode = 1;
  } catch (error) {
    if (cdp) out.diagnostic = await cdp.evaluate(() => ({ marker: window.__freeze?.terminalMarker, terminal: window.__freeze?.terminal, rows: [...document.querySelectorAll('[data-testid=terminal-slot] .xterm-rows > div')].map(el => el.textContent), focus: document.activeElement?.className, keys: window.__freeze?.keys, deadlines: Object.fromEntries(Object.entries(window.__freeze?.deadlines ?? {}).map(([k, v]) => [k, v.length])) })).catch(e => ({ unavailable: e.message }));
    out.errors.push(error.stack); save(); throw error;
  } finally {
    cdp ??= await freezeConnection().catch(() => null);
    if (cdp) {
      await cdp.evaluate(() => {
        const m = window.__freeze;
        if (!m) return;
        m.stop = true; clearInterval(m.poll); cancelAnimationFrame(m.raf); m.eventObserver?.disconnect(); m.mutations?.disconnect();
        document.removeEventListener('keydown', m.onKey, true);
      }).catch(e => out.errors.push(`cleanup observers: ${e.message}`));
      for (const id of ids) await invoke('session_sleep', { id }).catch(e => out.errors.push(`cleanup chat: ${e.message}`));
      for (const session of terminals) await invoke('pty_kill', { id: session.id }).catch(e => out.errors.push(`cleanup terminal: ${e.message}`));
      // These are folder-mode sessions created above, so deleting them removes only their fake transcript records.
      for (const id of [...ids, ...terminals.map(s => s.id)]) await invoke('session_delete', { id, deleteBranch: false }).catch(e => out.errors.push(`cleanup record: ${e.message}`));
      out.end_session_count = (await invoke('sessions_list').catch(e => { out.errors.push(`cleanup list: ${e.message}`); return []; })).length;
      if (out.end_session_count !== out.start_session_count) out.errors.push('cleanup session count differs from starting profile');
      await cdp.close();
    } else out.errors.push('cleanup: CDP unavailable; stop the owned E2E process tree');
    out.cleaned = out.errors.every(e => !e.startsWith('cleanup')); save();
    if (!out.cleaned) process.exitCode = 1;
  }
}

if (MODE === 'freeze') {
  await freeze();
  process.exit(process.exitCode ?? 0);
}
const { chromium } = createRequire(env.PLAYWRIGHT_MODULE ?? import.meta.url)('playwright-core');

// The recorded turn, with the initialize answer moved before the user line (so a replayed turn does not answer it again)
// and its 5 text deltas replaced by DELTAS of them.
const rows = readFileSync(join(dirname(fileURLToPath(import.meta.url)), '../fixtures/protocol/claude-partial.jsonl'), 'utf8').trim().split('\n').map(l => JSON.parse(l));
const answer = rows.find(r => r.msg.type === 'control_response');
const isDelta = r => r.msg.event?.type === 'content_block_delta';
const delta = rows.find(isDelta);
const turn = rows.filter(r => r !== answer && r.msg.request?.subtype !== 'initialize' && !isDelta(r));
const at = turn.findIndex(r => r.msg.event?.type === 'content_block_start') + 1;
const body = Array.from({ length: DELTAS }, () => ({ ...delta, msg: { ...delta.msg, event: { ...delta.msg.event, delta: { type: 'text_delta', text: 'soak text ' } } } }));
const fixture = [rows.find(r => r.msg.request?.subtype === 'initialize'), answer, ...turn.slice(0, at), ...body, ...turn.slice(at)];
const FIXTURE = join(dirname(OUT), `soak-turn-${DELTAS}.jsonl`);
writeFileSync(FIXTURE, fixture.map(r => JSON.stringify(r)).join('\n') + '\n');

async function attach() {
  let browser, page;
  for (let i = 0; i < 240 && !browser; i++) { try { browser = await chromium.connectOverCDP('http://127.0.0.1:9333'); } catch { await sleep(250); } }
  for (let i = 0; i < 120 && !page; i++) { page = browser.contexts().flatMap(c => c.pages()).find(p => /localhost|tauri/.test(p.url())); if (!page) await sleep(250); }
  return { browser, page };
}
let { browser, page } = await attach();
await page.waitForFunction(() => window.__TAURI_INTERNALS__, null, { polling: 100 });
const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args ?? {}]);

const s0 = await inv('settings_get');
// TOASTS=1 keeps the turn-done toasts on: one per finished turn of a session not on screen, several a second here
await inv('settings_set', { patch: { onboarding_done: true, notify_turn_done: env.TOASTS === '1', claude_path: win(FAKE), agents_launch: { ...s0.agents_launch, claude: { args: '', env: [['AC_FAKE_FIXTURE', win(FIXTURE)], ['AC_FAKE_PACE_MS', String(PACE_MS)], ['AC_FAKE_LOOP', '1']] } } } });
const known = (await inv('projects_list')).find(p => p.root_path.toLowerCase() === win(FOLDER).toLowerCase());
const project = known ?? (await inv('project_add', { input: { path: win(FOLDER), mode: 'folder' } })).find(p => p.root_path.toLowerCase() === win(FOLDER).toLowerCase());
// a first launch opens the onboarding dialog over the shell: load the page again now that it is marked done
await page.reload(); await page.waitForFunction(() => window.__TAURI_INTERNALS__ && document.getElementById('root')?.innerText.trim(), null, { polling: 100 });
const stamp = Date.now().toString(36);
const make = async n => Promise.all(Array.from({ length: n }, (_, i) => inv('session_create', { input: { project_id: project.id, mode: 'chat', agent: 'claude', run_setup: null, name: `${MODE}-${stamp}-${i}` } })));
const states = async ids => { const all = await inv('sessions_list'); return new Map(all.filter(s => ids.includes(s.id)).map(s => [s.id, s.state])); };
const send = id => inv('session_send', { id, text: 'Go on.', attachments: [], steer: false });
/** Every session done with its turn (a new session stays `starting` until its first message). */
const idle = async (ids, poll = 250) => { for (let i = 0; i < 1200; i++) { const now = await states(ids); if ([...now.values()].every(s => s === 'waiting_input')) return; await sleep(poll); } throw new Error(`sessions did not finish their turn: ${JSON.stringify([...(await states(ids)).values()])}`); };

/** The app and every process under it; WebView2 and the fake agents are counted apart. */
function sample() {
  const all = JSON.parse(execFileSync('powershell', ['-NoProfile', '-Command', 'Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,Name,CreationDate,HandleCount,ThreadCount,WorkingSetSize,PrivatePageCount,KernelModeTime,UserModeTime | ConvertTo-Json -Compress'], { encoding: 'utf8', windowsHide: true, maxBuffer: 64 << 20 }));
  const kids = new Map(), born = p => Number(/\d+/.exec(p.CreationDate)?.[0] ?? 0);
  for (const p of all) { if (!kids.has(p.ParentProcessId)) kids.set(p.ParentProcessId, []); kids.get(p.ParentProcessId).push(p); }
  // Windows reuses process ids, and a parent id is never updated: a "child" older than its parent is someone else's
  const tree = [], stack = [all.find(p => p.ProcessId === APP_PID)].filter(Boolean);
  while (stack.length) { const parent = stack.pop(); for (const c of kids.get(parent.ProcessId) ?? []) if (c.ProcessId !== APP_PID && born(c) >= born(parent)) { tree.push(c); stack.push(c); } }
  const mb = b => Math.round(Number(b) / 1048576 * 10) / 10;
  const sum = (list, k) => list.reduce((a, p) => a + Number(p[k]), 0);
  const group = list => ({ count: list.length, ws_mb: mb(sum(list, 'WorkingSetSize')), private_mb: mb(sum(list, 'PrivatePageCount')), handles: sum(list, 'HandleCount'), threads: sum(list, 'ThreadCount'), cpu_s: Math.round((sum(list, 'KernelModeTime') + sum(list, 'UserModeTime')) / 1e6) / 10 });
  const app = all.find(p => p.ProcessId === APP_PID);
  return { app: group(app ? [app] : []), webview: group(tree.filter(p => /msedgewebview2/i.test(p.Name))), renderer: { status: 'not measured: process command lines are private' }, agents: group(tree.filter(p => /fake/i.test(p.Name))), other: group(tree.filter(p => !/msedgewebview2|fake/i.test(p.Name))), other_names: [...new Set(tree.filter(p => !/msedgewebview2|fake/i.test(p.Name)).map(p => p.Name))] };
}
const pageSample = () => page.evaluate(() => ({ js_heap_mb: Math.round((performance.memory?.usedJSHeapSize ?? 0) / 104857.6) / 10, dom_nodes: document.getElementsByTagName('*').length }));

/** The first session open in the UI, as for a user watching it stream: through the palette, as the sidebar shows only
 *  10 sessions of a project. */
async function openFirst() {
  const name = `${MODE}-${stamp}-0`;
  await page.keyboard.press('Control+k'); await page.keyboard.type(name); await sleep(300); await page.keyboard.press('Enter'); await sleep(500);
  out.opened = await page.evaluate(n => document.body.innerText.split(n).length - 1, name);
  console.log('session 0 shown', out.opened, 'times');
}

if (MODE === 'detached') {
  const ids = (await make(SESSIONS)).map(s => s.id);
  await openFirst();
  await Promise.all(ids.map(send));
  out.attached = { ...sample(), ...(await pageSample()) };
  await browser.close().catch(() => {});
  out.samples = [];
  const t0 = Date.now();
  for (let next = t0; Date.now() < t0 + MINUTES * 60_000; next += 30_000) {
    await sleep(Math.max(0, next - Date.now()));
    const s = { t_s: Math.round((Date.now() - t0) / 1000), ...sample() };
    out.samples.push(s); save();
    console.log(s.t_s, 's app ws', s.app.ws_mb, 'priv', s.app.private_mb, 'h', s.app.handles, '| webview', s.webview.count, s.webview.ws_mb, 'priv', s.webview.private_mb, '| renderer', s.renderer.ws_mb, 'priv', s.renderer.private_mb);
  }
  process.exit(0);
} else if (MODE === 'throughput') {
  // send → the agent's state is back to waiting: deltas the core read, parsed and emitted per second
  const run = async n => {
    const ids = (await make(n)).map(s => s.id);
    await Promise.all(ids.map(send)); // the first turn also starts the agents: not timed
    await idle(ids);
    const t = Date.now();
    await Promise.all(ids.map(send));
    await sleep(100);
    await idle(ids, 20);
    const ms = Date.now() - t;
    return { sessions: n, ms, deltas_per_s: Math.round(n * DELTAS / (ms / 1000)) };
  };
  out.one = await run(1); save(); console.log('one', out.one);
  out.many = await run(SESSIONS); save(); console.log('many', out.many);
} else {
  const ids = (await make(SESSIONS)).map(s => s.id);
  await openFirst();
  const t0 = Date.now(), end = t0 + MINUTES * 60_000;
  // The loop runs in the page and the driver lets go of CDP while it runs: an attached CDP session keeps every IPC call
  // and its answer (Playwright enables Network), about 37 KB per `sessions_list` here, which reads as the WebView growing.
  // idle → sent → working → idle; a new session is `starting` until its first message, so each gets one at once.
  await page.evaluate(([ids, end]) => {
    const inv = window.__TAURI_INTERNALS__.invoke, soak = window.__soak = { turns: 0, sends: 0, failed: 0, page: [] };
    const seen = new Map(), sentAt = new Map();
    const send = id => { soak.sends++; seen.set(id, 'sent'); sentAt.set(id, Date.now()); inv('session_send', { id, text: 'Go on.', attachments: [], steer: false }).catch(() => soak.failed++); };
    ids.forEach(send);
    void (async () => {
      for (let next = Date.now(); Date.now() < end; await new Promise(r => setTimeout(r, 250))) {
        const now = new Map((await inv('sessions_list')).filter(s => ids.includes(s.id)).map(s => [s.id, s.state]));
        for (const id of ids) {
          const state = now.get(id), phase = seen.get(id);
          if (phase === 'sent' && state === 'working') seen.set(id, 'working');
          // a turn shorter than one poll is never seen working
          else if ((phase === 'working' || (phase === 'sent' && Date.now() - sentAt.get(id) > 15_000)) && state === 'waiting_input') { soak.turns++; send(id); }
        }
        if (Date.now() >= next) { soak.page.push({ t: Date.now(), turns: soak.turns, js_heap_mb: Math.round(performance.memory.usedJSHeapSize / 104857.6) / 10, dom_nodes: document.getElementsByTagName('*').length }); next += 30_000; }
      }
      soak.done = true;
    })();
  }, [ids, end]);
  await browser.close().catch(() => {});
  out.samples = [];
  for (let next = t0; Date.now() < end; next += 30_000) {
    await sleep(Math.max(0, next - Date.now()));
    const s = { t_s: Math.round((Date.now() - t0) / 1000), ...sample() };
    out.samples.push(s); save();
    console.log(s.t_s, 's app ws', s.app.ws_mb, 'priv', s.app.private_mb, 'h', s.app.handles, 'thr', s.app.threads, '| webview', s.webview.count, s.webview.ws_mb, 'priv', s.webview.private_mb, '| renderer', s.renderer.private_mb, '| agents', s.agents.count);
  }
  await sleep(1000);
  ({ browser, page } = await attach());
  Object.assign(out, await page.evaluate(() => window.__soak));
  for (const p of out.page) p.t_s = Math.round((p.t - t0) / 1000);
  save();
  console.log('turns', out.turns, 'sends', out.sends, 'failed', out.failed, 'last page sample', JSON.stringify(out.page.at(-1)));
}
await browser.close().catch(() => {});
process.exit(0);
