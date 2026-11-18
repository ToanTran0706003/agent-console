// Soak and streaming throughput for docs/reviews/PERF.md. Same isolated launch as tools/e2e-perf.mjs (identifier
// com.agentconsole.e2e, CDP 9333, CLAUDE_CONFIG_DIR / CODEX_HOME on fixtures). Every chat session runs FAKE, the test build
// of fake-agent, never a real agent CLI: it replays fixtures/protocol/claude-partial.jsonl with DELTAS text deltas per turn
// and PACE_MS before each line it writes, and plays the turn again for every message (AC_FAKE_LOOP).
//   MODE=soak: SESSIONS sessions, each sent its next message as soon as its turn ends, for MINUTES. Every 30 s it samples
//     the app process (APP_PID) and every process under it (working set, private bytes, handles, threads), the page's JS
//     heap and DOM size. One session is open in the UI, as for a user watching it stream.
//   MODE=throughput: PACE_MS 0; one long turn in one session, then in SESSIONS sessions at once.
// FOLDER is an empty folder for the project; OUT the JSON results. Needs playwright-core (not a project dependency).
import { chromium } from 'playwright-core';
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const env = process.env;
const MODE = env.MODE ?? 'soak', OUT = env.OUT, FAKE = env.FAKE, FOLDER = env.FOLDER, APP_PID = Number(env.APP_PID);
const SESSIONS = Number(env.SESSIONS ?? 10), MINUTES = Number(env.MINUTES ?? 20);
const DELTAS = Number(env.DELTAS ?? (MODE === 'soak' ? 60 : 20000)), PACE_MS = MODE === 'soak' ? Number(env.PACE_MS ?? 30) : 0;
const win = p => p.replaceAll('/', '\\');
const sleep = ms => new Promise(r => setTimeout(r, ms));
const out = { mode: MODE, sessions: SESSIONS, deltas_per_turn: DELTAS, pace_ms: PACE_MS, toasts: env.TOASTS === '1' };
const save = () => writeFileSync(OUT, JSON.stringify(out, null, 2));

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

let browser;
for (let i = 0; i < 240 && !browser; i++) { try { browser = await chromium.connectOverCDP('http://127.0.0.1:9333'); } catch { await sleep(250); } }
let page; for (let i = 0; i < 120 && !page; i++) { page = browser.contexts().flatMap(c => c.pages()).find(p => /localhost|tauri/.test(p.url())); if (!page) await sleep(250); }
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
  const all = JSON.parse(execFileSync('powershell', ['-NoProfile', '-Command', 'Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,Name,HandleCount,ThreadCount,WorkingSetSize,PrivatePageCount,KernelModeTime,UserModeTime | ConvertTo-Json -Compress'], { encoding: 'utf8', maxBuffer: 64 << 20 }));
  const kids = new Map();
  for (const p of all) { if (!kids.has(p.ParentProcessId)) kids.set(p.ParentProcessId, []); kids.get(p.ParentProcessId).push(p); }
  const tree = [], stack = [APP_PID];
  while (stack.length) for (const c of kids.get(stack.pop()) ?? []) { if (c.ProcessId !== APP_PID) { tree.push(c); stack.push(c.ProcessId); } }
  const mb = b => Math.round(Number(b) / 1048576 * 10) / 10;
  const sum = (list, k) => list.reduce((a, p) => a + Number(p[k]), 0);
  const group = list => ({ count: list.length, ws_mb: mb(sum(list, 'WorkingSetSize')), private_mb: mb(sum(list, 'PrivatePageCount')), handles: sum(list, 'HandleCount'), threads: sum(list, 'ThreadCount'), cpu_s: Math.round((sum(list, 'KernelModeTime') + sum(list, 'UserModeTime')) / 1e6) / 10 });
  const app = all.find(p => p.ProcessId === APP_PID);
  return { app: group(app ? [app] : []), webview: group(tree.filter(p => /msedgewebview2/i.test(p.Name))), agents: group(tree.filter(p => /fake/i.test(p.Name))), other: group(tree.filter(p => !/msedgewebview2|fake/i.test(p.Name))), other_names: [...new Set(tree.filter(p => !/msedgewebview2|fake/i.test(p.Name)).map(p => p.Name))] };
}
const pageSample = () => page.evaluate(() => ({ js_heap_mb: Math.round((performance.memory?.usedJSHeapSize ?? 0) / 104857.6) / 10, dom_nodes: document.getElementsByTagName('*').length }));

if (MODE === 'throughput') {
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
  // the first session open in the UI, as for a user watching it stream
  const row = () => page.locator(`text="${MODE}-${stamp}-0" >> visible=true`);
  if (!(await row().count())) await page.locator(`text="${project.name}" >> visible=true`).first().click().catch(() => {});
  await sleep(500); await row().first().click().catch(e => console.log('could not open the session in the UI', String(e)));
  // idle → sent → working → idle; a new session is `starting` until its first message, so each gets one at once
  const seen = new Map(ids.map(id => [id, 'sent'])), sentAt = new Map(ids.map(id => [id, Date.now()]));
  await Promise.all(ids.map(send));
  let turns = 0, sends = ids.length;
  const t0 = Date.now(), end = t0 + MINUTES * 60_000;
  out.samples = [];
  let next = t0;
  while (Date.now() < end) {
    const now = await states(ids);
    for (const id of ids) {
      const state = now.get(id), phase = seen.get(id);
      if (phase === 'sent' && state === 'working') seen.set(id, 'working');
      // a turn shorter than one poll is never seen working
      else if ((phase === 'working' || (phase === 'sent' && Date.now() - sentAt.get(id) > 15_000)) && state === 'waiting_input') { seen.set(id, 'idle'); turns++; }
      if (seen.get(id) === 'idle' && state === 'waiting_input') { seen.set(id, 'sent'); sentAt.set(id, Date.now()); sends++; void send(id).catch(e => console.log('send failed', String(e))); }
    }
    if (Date.now() >= next) {
      const s = { t_s: Math.round((Date.now() - t0) / 1000), turns, deltas_per_s: Math.round(turns * DELTAS / Math.max(1, (Date.now() - t0) / 1000)), states: Object.fromEntries([...new Set(now.values())].map(v => [v, [...now.values()].filter(x => x === v).length])), ...sample(), ...(await pageSample()) };
      out.samples.push(s); save();
      console.log(s.t_s, 's turns', turns, 'app ws', s.app.ws_mb, 'priv', s.app.private_mb, 'h', s.app.handles, 'thr', s.app.threads, '| webview', s.webview.count, s.webview.ws_mb, '| agents', s.agents.count, '| heap', s.js_heap_mb, 'dom', s.dom_nodes);
      next += 30_000;
    }
    await sleep(250);
  }
  out.turns = turns; out.sends = sends; save();
}
await browser.close().catch(() => {});
process.exit(0);
