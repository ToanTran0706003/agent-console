// Real-app E2E for the settings packages (docs/reviews/E2E_SETTINGS.md). The isolated build (identifier
// com.agentconsole.e2e; a dev build on Vite 5320, or the release exe, whose page is http://tauri.localhost/) is started by
// PowerShell with WebView2's CDP port 9333, CLAUDE_CONFIG_DIR / CODEX_HOME
// pointed at fixtures and APPDATA at an empty fixture folder (so the Orca account import finds nothing); this script only
// connects, drives it through the UI and the app's own IPC, and writes the results JSON. It never touches the user's app
// (1420 / com.agentconsole.app) and never signs in or out. Needs playwright-core (not a project dependency), E2E_DIR with
// repo/, claude/, codex/, bin/fake-claude.exe (the test build of fake-agent) and claude-turn.jsonl, and WPN = e2e-toasts.py.
import { chromium } from 'playwright-core';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { cleanupMatches, fakeClaudeEnv, isAppPageUrl, scrollbackVerdict, whereInPreview } from './e2e-settings-lib.mjs';

const E = process.env.E2E_DIR, OUT = process.env.OUT, WPN = process.env.WPN;
const t0 = Number(process.env.APP_START || Date.now());
const win = p => p.replaceAll('/', '\\');
const sleep = ms => new Promise(r => setTimeout(r, ms));
const results = [];
const rec = (id, ok, evidence) => { results.push({ id, ok, evidence }); console.log(ok ? 'PASS' : 'FAIL', id, JSON.stringify(evidence).slice(0, 400)); writeFileSync(OUT, JSON.stringify(results, null, 2)); };

let browser;
for (let i = 0; i < 240 && !browser; i++) { try { browser = await chromium.connectOverCDP('http://127.0.0.1:9333'); } catch { await sleep(250); } }
const t_cdp = Date.now();
let page; for (let i = 0; i < 120 && !page; i++) { page = browser.contexts().flatMap(c => c.pages()).find(p => isAppPageUrl(p.url())); if (!page) await sleep(250); }
await page.waitForFunction(() => (document.getElementById('root')?.innerText ?? '').trim().length > 0, null, { timeout: 60000 });
const t_ui = Date.now();
const paint = await page.evaluate(() => ({ origin: performance.timeOrigin, fcp: performance.getEntriesByType('paint').find(e => e.name === 'first-contentful-paint')?.startTime ?? null, dcl: performance.getEntriesByType('navigation')[0]?.domContentLoadedEventEnd ?? null }));
rec('perf.first_paint', true, { start_to_cdp_ms: t_cdp - t0, start_to_navigation_ms: Math.round(paint.origin - t0), navigation_to_fcp_ms: paint.fcp && Math.round(paint.fcp), navigation_to_dcl_ms: paint.dcl && Math.round(paint.dcl), start_to_ui_text_ms: t_ui - t0 });

const inv = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args ?? {}]);
const step = async (id, fn) => { try { await fn(); } catch (e) { rec(id, false, { error: String(e?.message ?? e).slice(0, 600) }); } };
const set = patch => inv('settings_set', { patch });
const get = () => inv('settings_get');
const sessionById = async id => (await inv('sessions_list')).find(s => s.id === id);
const openInUi = async title => {
  // a project the UI did not add itself starts collapsed in the sidebar: open it first, as a user would
  const row = () => page.locator(`text="${title}" >> visible=true`);
  if (!(await row().count())) { await page.locator('text="repo" >> visible=true').first().click(); await sleep(800); }
  await row().first().click(); await sleep(2500);
};
const toasts = needle => Number(execFileSync('python', ['-I', WPN, needle], { encoding: 'utf8' }).split('\n')[0]);
const created = [];
const make = async (project, extra) => { const s = await inv('session_create', { input: { project_id: project.id, mode: 'terminal', agent: 'blank', run_setup: null, ...extra } }); created.push(s.id); return s; };

// A fresh install opens the onboarding dialog, which is modal: close it the way a user would ("Để sau").
for (let i = 0; i < 20; i++) { const later = page.getByRole('button', { name: 'Để sau' }); if (await later.count()) { await later.first().click(); break; } await sleep(250); }
await sleep(500);
const stamp = Date.now().toString(36);
const root = `${E}/wt-root`; if (!existsSync(root)) mkdirSync(root);
const defaults = await get();
rec('info.defaults', true, { language: defaults.language, prefix: defaults.default_branch_prefix, worktree_root: defaults.worktree_root, terminal: { font_size: defaults.terminal.font_size, cursor_style: defaults.terminal.cursor_style, scrollback: defaults.terminal.scrollback, max_terminals: defaults.terminal.max_terminals, shell: defaults.terminal.shell }, notifications: defaults.notifications, usage: defaults.usage });

// --- G2: branch prefix + worktree location. The project exists BEFORE the prefix changes (the usual order for a user). ---
let project, session, capSession;
await step('g2', async () => {
  [project] = await inv('project_add', { input: { path: `${E}/repo`, mode: 'repo' } });
  await set({ default_branch_prefix: { custom: 'e2e' }, worktree_root: win(root) });
  session = await make(project, { name: `term-${stamp}` });
  const w = session.worktree;
  rec('g2.location', win(w.path).toLowerCase().startsWith(win(root).toLowerCase()), { path: w.path, root: win(root) });
  rec('g2.prefix_existing_project', w.branch.startsWith('e2e/'), { branch: w.branch, project_prefix: project.config?.branch_prefix });
  const repo2 = `${E}/repo2-${stamp}`;
  mkdirSync(repo2);
  execFileSync('git', ['init', '-q', '-b', 'main', repo2]);
  writeFileSync(`${repo2}/README.md`, 'e2e\n');
  execFileSync('git', ['-C', repo2, 'add', '.']);
  execFileSync('git', ['-C', repo2, '-c', 'user.name=e2e', '-c', 'user.email=e2e@example.invalid', 'commit', '-q', '-m', 'init']);
  const [p2] = await inv('project_add', { input: { path: repo2, mode: 'repo' } });
  const s2 = await make(p2, { name: `p2-${stamp}` });
  rec('g2.prefix_new_project', s2.worktree.branch.startsWith('e2e/'), { branch: s2.worktree.branch });
});

// --- T: terminal font / cursor / scrollback (+ shell choice), seen in the real xterm ---
// The release app draws a terminal on a canvas (the GPU renderer, Settings › Terminal › GPU, Auto = on when WebGL2 exists),
// and a canvas has no `.xterm-rows` to read. The setting is the user's own, so the check turns it off for this terminal
// (xterm falls back to its DOM renderer, which is what the 18/11 run read) and reads font, cursor, scrollback and shell
// from the DOM as before. Afterwards it puts the setting back and records which renderer the default setting gives.
await step('t.terminal', async () => {
  const s = await get();
  await set({ terminal: { ...s.terminal, gpu: 'off', font_size: 19, cursor_style: 'bar', scrollback: 1234, shell: { kind: 'cmd' } } });
  try {
    // the shell is chosen when a terminal starts (at session creation), so the check uses a terminal created after the change
    const xt = await make(project, { name: `xt-${stamp}` });
    await openInUi(xt.title);
    await page.waitForSelector('.xterm-rows', { timeout: 20000 });
    await page.locator('.xterm >> visible=true').first().click(); await sleep(1500);
    await page.keyboard.type('for /L %i in (1,1,3000) do @echo line%i'); await page.keyboard.press('Enter');
    await page.waitForFunction(() => /line3000/.test([...document.querySelectorAll('.xterm-rows')].find(r => r.getBoundingClientRect().width > 0)?.textContent ?? ''), null, { timeout: 90000 });
    await sleep(800);
    const dom = await page.evaluate(() => {
      const rows = [...document.querySelectorAll('.xterm-rows')].find(r => r.getBoundingClientRect().width > 0);
      const cursor = rows?.querySelector('.xterm-cursor');
      return { fontSize: rows ? getComputedStyle(rows).fontSize : null, cursorClass: cursor?.className ?? null, rows: rows?.children.length ?? 0, canvases: document.querySelectorAll('.xterm canvas').length };
    });
    const read = () => page.evaluate(() => [...[...document.querySelectorAll('.xterm-rows')].find(r => r.getBoundingClientRect().width > 0).children].map(r => r.textContent.trimEnd()));
    const box = await page.locator('.xterm-screen >> visible=true').first().boundingBox();
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    let top = null, prev = null;
    for (let round = 0; round < 60; round++) { for (let i = 0; i < 25; i++) await page.mouse.wheel(0, -5000); await sleep(150); top = (await read())[0]; if (top === prev) break; prev = top; }
    // lines kept = line<oldest>..line3000 plus the blank line and the prompt under it (1-2 rows): scrollback + viewport rows
    const sb = scrollbackVerdict(top, dom.rows, 1234, 3000);
    rec('t.font_size', dom.fontSize === '19px', { fontSize: dom.fontSize, renderer: dom.canvases ? 'canvas' : 'dom' });
    rec('t.cursor_style', /cursor-bar/.test(dom.cursorClass ?? ''), { cursorClass: dom.cursorClass });
    rec('t.scrollback', sb.ok, { oldest_line: top, kept_output_lines: sb.kept, viewport_rows: dom.rows, configured: 1234, default_would_keep_all: 'line1' });
    for (let i = 0; i < 1500; i++) await page.mouse.wheel(0, 5000);
    rec('t.shell_cmd', true, { note: 'the for /L loop only runs in cmd.exe; reaching line3000 proves the shell choice applied' });
  } finally {
    // the other checks run on the user's default renderer; a terminal opened from now on follows it
    await set({ terminal: { ...(await get()).terminal, gpu: s.terminal.gpu } });
  }
  // what the default setting gives in this build: a canvas under Auto when WebGL2 exists. Information, not a pass or fail.
  const def = await make(project, { name: `gpu-${stamp}` });
  await openInUi(def.title); await sleep(2500);
  const seen = await page.evaluate(() => ({ canvases: document.querySelectorAll('.xterm canvas').length, domRows: [...document.querySelectorAll('.xterm-rows')].some(r => r.getBoundingClientRect().width > 0) }));
  rec('info.renderer', true, { gpu_setting: s.terminal.gpu, ...seen });
});

// --- T: PTY cap ---
await step('t.max_terminals', async () => {
  const s = await get();
  const before = (await inv('pty_list')).length;
  await set({ terminal: { ...s.terminal, max_terminals: Math.max(1, before) } });
  const second = await make(project, { name: `cap-${stamp}` });
  // the refusal is a flash that fades: read it as soon as it shows
  await page.locator(`text="${second.title}" >> visible=true`).first().click();
  let line = null;
  for (let i = 0; i < 50 && !line; i++) { line = (await page.evaluate(() => document.body.innerText)).split(/\r?\n/).find(l => /quá nhiều terminal|Too many terminals/i.test(l)) ?? null; if (!line) await sleep(100); }
  await sleep(1000);
  const after = (await inv('pty_list')).length;
  capSession = second;
  rec('t.max_terminals', after === before && /^Đã mở quá nhiều terminal \(giới hạn \d+\)/.test(line ?? ''), { before, after, limit: Math.max(1, before), flash: line, state: (await sessionById(second.id))?.state });
  await set({ terminal: { ...s.terminal, max_terminals: 256 } });
});

// --- N: notifications switch, with a scripted agent (the test build of the fake CLI) finishing a turn ---
const turn = async name => {
  const s = await inv('session_create', { input: { project_id: project.id, mode: 'chat', agent: 'claude', run_setup: null, name } });
  created.push(s.id);
  await inv('session_send', { id: s.id, text: 'Say hello in five words.', attachments: [], steer: false });
  let now; for (let i = 0; i < 80; i++) { now = await sessionById(s.id); if (now?.state === 'waiting_input') break; await sleep(250); }
  await sleep(2500);
  return { state: now?.state, unread: now?.unread, toasts: toasts(name) };
};
await step('n.switch', async () => {
  const s = await get();
  await set({ claude_path: win(`${E}/bin/fake-claude.exe`), agents_launch: { ...s.agents_launch, claude: { args: '', env: fakeClaudeEnv(win(`${E}/claude-turn.jsonl`)) } }, notify_turn_done: true });
  await set({ notifications: { enabled: false, suppress_when_focused: false } });
  const off = await turn(`notify-off-${stamp}`);
  await set({ notifications: { enabled: true, suppress_when_focused: false } });
  const on = await turn(`notify-on-${stamp}`);
  rec('n.switch', off.state === 'waiting_input' && on.state === 'waiting_input' && off.toasts === 0 && on.toasts >= 1, { off, on });
});

// --- E: Open in runs the configured program with the session folder ---
await step('e.open_in', async () => {
  const s = await get();
  const marker = `${E}/open-in-${stamp}.txt`;
  if (existsSync(marker)) rmSync(marker);
  await set({ general: { ...s.general, open_in: [{ id: 'e2e', label: 'E2E cmd', program: 'C:\\Windows\\System32\\cmd.exe', args: ['/c', 'echo', '{path}', '>', win(marker)] }] } });
  await inv('open_in', { id: 'e2e', path: session.worktree.path });
  for (let i = 0; i < 40 && !existsSync(marker); i++) await sleep(250);
  const wrote = existsSync(marker) ? readFileSync(marker, 'utf8').trim() : null;
  let unknown = 'ok'; try { await inv('open_in', { id: 'missing', path: session.worktree.path }); } catch (e) { unknown = String(e); }
  rec('e.open_in', wrote !== null && wrote.toLowerCase() === win(session.worktree.path).toLowerCase() && unknown !== 'ok', { marker_content: wrote, expected: win(session.worktree.path), unknown_id: unknown });
  await set({ general: { ...s.general } });
});

// --- WC: the cleanup preview follows the rules ---
// A session that has never run is removable at once by "merged" (its branch has no commit of its own, so it is merged into
// the default branch), but not by "unchanged": that rule waits a day after the last activity (cleanup.rs
// UNCHANGED_AFTER_SECS = 86 400 since 2c28557b), so 'no_rule_matched' is the designed answer for a session made minutes ago.
await step('wc.preview', async () => {
  const s = await get();
  const rules = (merged, unchanged) => ({ cleanup: { ...s.cleanup, merged, unchanged, inactive: false } });
  await set(rules(false, false));
  const none = await inv('cleanup_preview');
  await set(rules(true, false));
  const merged = await inv('cleanup_preview');
  await set(rules(false, true));
  const unchanged = await inv('cleanup_preview');
  const stopped = { rules_off: whereInPreview(none, capSession.id), merged_on: whereInPreview(merged, capSession.id), unchanged_on: whereInPreview(unchanged, capSession.id) };
  const running = { rules_off: whereInPreview(none, session.id), merged_on: whereInPreview(merged, session.id), unchanged_on: whereInPreview(unchanged, session.id) };
  rec('wc.preview', cleanupMatches(stopped, running), { stopped_session: stopped, running_session: running });
  await set({ cleanup: { ...s.cleanup } });
});

// --- S: usage statistics read local transcripts only after opt-in ---
await step('s.usage_opt_in', async () => {
  const s = await get();
  await set({ usage: { ...s.usage, claude_enabled: false, codex_enabled: false } });
  const off = await inv('usage_stats', { range: 'd7' });
  await set({ usage: { ...s.usage, claude_enabled: true, scope: 'all' } });
  let on; for (let i = 0; i < 20; i++) { on = await inv('usage_stats', { range: 'd7' }); if (on.days.length) break; await sleep(500); }
  const input = on.days.filter(d => d.model === 'claude-e2e').reduce((n, d) => n + Number(d.input), 0);
  rec('s.usage_opt_in', off.days.length === 0 && input === 300, { off_days: off.days.length, on_days: on.days.length, claude_e2e_input: input });
  await set({ usage: { ...s.usage } });
});

await step('teardown', async () => { for (const id of created.reverse()) await inv('session_delete', { id, deleteBranch: true }).catch(() => {}); });
writeFileSync(OUT, JSON.stringify(results, null, 2));
await browser.close().catch(() => {});
process.exit(0);
