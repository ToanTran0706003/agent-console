// Real-app timings for docs/reviews/PERF.md. Same isolated launch as tools/e2e-settings.mjs (identifier
// com.agentconsole.e2e, CDP 9333, APPDATA/CLAUDE_CONFIG_DIR/CODEX_HOME on fixtures), on a data folder seeded by
// `PERF_SEED_DIR=… PERF_SEED_FOLDER=… cargo test -p ac-core --release --test perf_budget perf_seed_app_data -- --ignored`
// (500 sessions, one with 5k transcript events). FILES_DIR is a folder of 20k + 5k files (src/m###/f#.rs, flat/f#.txt).
// Times are taken from node around CDP calls, so each includes a few ms of CDP round trip.
import { chromium } from 'playwright-core';
import { writeFileSync } from 'node:fs';

const OUT = process.env.OUT, FILES_DIR = process.env.FILES_DIR;
const t0 = Number(process.env.APP_START || Date.now());
const sleep = ms => new Promise(r => setTimeout(r, ms));
const out = {};
const note = (k, v) => { out[k] = v; console.log(k, JSON.stringify(v)); writeFileSync(OUT, JSON.stringify(out, null, 2)); };

let browser;
for (let i = 0; i < 240 && !browser; i++) { try { browser = await chromium.connectOverCDP('http://127.0.0.1:9333'); } catch { await sleep(250); } }
let page; for (let i = 0; i < 120 && !page; i++) { page = browser.contexts().flatMap(c => c.pages()).find(p => /localhost|tauri/.test(p.url())); if (!page) await sleep(250); }
await page.waitForFunction(() => (document.getElementById('root')?.innerText ?? '').includes('perf-'), null, { timeout: 60000, polling: 'raf' });
const ui = Date.now();
const nav = await page.evaluate(() => ({ origin: performance.timeOrigin, fcp: performance.getEntriesByType('paint').find(e => e.name === 'first-contentful-paint')?.startTime ?? null }));
note('start', { start_to_navigation_ms: Math.round(nav.origin - t0), navigation_to_fcp_ms: nav.fcp && Math.round(nav.fcp), start_to_fcp_ms: nav.fcp && Math.round(nav.origin - t0 + nav.fcp), start_to_sidebar_with_sessions_ms: ui - t0 });

const timed = (cmd, args) => page.evaluate(async ([c, a]) => { const t = performance.now(); const r = await window.__TAURI_INTERNALS__.invoke(c, a); return { ms: Math.round(performance.now() - t), r }; }, [cmd, args ?? {}]);
const list = await timed('sessions_list');
note('sessions_list_ipc', { ms: list.ms, rows: list.r.length, kib: Math.round(JSON.stringify(list.r).length / 1024) });
const ROWS = () => new Set([...document.querySelectorAll('nav.sidebar *')].filter(e => e.childElementCount === 0 && /^perf-\d+$|^perf-5k$/.test(e.textContent ?? '')).map(e => e.textContent)).size;
const rows = () => page.evaluate(ROWS);
if (!(await rows())) { await page.getByText('perf-folder', { exact: true }).first().click(); await page.waitForFunction(() => /perf-\d{3}|perf-5k/.test(document.querySelector('nav.sidebar')?.innerText ?? ''), null, { polling: 'raf' }); }
note('sidebar_dom', { session_rows_rendered: await rows(), dom_nodes: await page.evaluate(() => document.getElementsByTagName('*').length) });
// a project shows 10 sessions; "Hiện thêm 490 phiên" renders the other 490
{
  const t = Date.now();
  await page.getByRole('button', { name: /^Hiện thêm \d+ phiên$/ }).first().click();
  await page.waitForFunction(() => new Set([...document.querySelectorAll('nav.sidebar *')].filter(e => e.childElementCount === 0 && /^perf-\d+$|^perf-5k$/.test(e.textContent ?? '')).map(e => e.textContent)).size >= 500, null, { timeout: 60000, polling: 'raf' });
  note('sidebar_show_all_500', { click_to_rows_ms: Date.now() - t, session_rows_rendered: await rows(), dom_nodes: await page.evaluate(() => document.getElementsByTagName('*').length) });
}

// the grid of every session ("Xem song song")
{
  const t = Date.now();
  await page.getByText('Xem song song', { exact: true }).first().click();
  await page.waitForFunction(() => document.body.innerText.includes('perf-'), null, { polling: 'raf' });
  await sleep(50);
  note('parallel_view', { click_to_render_ms: Date.now() - t, dom_nodes: await page.evaluate(() => document.getElementsByTagName('*').length) });
  await page.keyboard.press('Escape');
  await sleep(500);
}

// transcript open of the 5k-event session
{
  const s = list.r.find(x => x.title === 'perf-5k');
  const ipc = await timed('session_open', { id: s.id });
  note('session_open_ipc_5k', { ms: ipc.ms, items: ipc.r.length, kib: Math.round(JSON.stringify(ipc.r).length / 1024) });
  await page.keyboard.press('Control+K'); await sleep(300);
  await page.keyboard.type('perf-5k'); await sleep(700);
  const t = Date.now();
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => document.body.innerText.includes('message 4999 '), null, { timeout: 60000, polling: 'raf' });
  const shown = Date.now() - t;
  await sleep(300);
  note('transcript_5k_ui', { enter_to_last_message_visible_ms: shown, dom_nodes: await page.evaluate(() => document.getElementsByTagName('*').length) });
  // scroll to the top and back: long-list jank shows here
  const scroll = await page.evaluate(async () => {
    const el = [...document.querySelectorAll('*')].filter(e => e.scrollHeight > e.clientHeight + 200 && getComputedStyle(e).overflowY !== 'visible').sort((a, b) => b.scrollHeight - a.scrollHeight)[0];
    if (!el) return null;
    const frames = []; let last = performance.now();
    const tick = () => { const now = performance.now(); frames.push(now - last); last = now; };
    for (let i = 0; i < 30; i++) { el.scrollTop = el.scrollHeight * (1 - i / 30); await new Promise(r => requestAnimationFrame(() => { tick(); r(); })); }
    frames.sort((a, b) => a - b);
    return { scroll_height_px: el.scrollHeight, frame_median_ms: Math.round(frames[15]), frame_max_ms: Math.round(frames[frames.length - 1]) };
  });
  note('transcript_5k_scroll', scroll);
}

// file tree of 20k + 5k files: a folder project on FILES_DIR, one blank terminal session in it, Details › Tệp
if (FILES_DIR) {
  const inv = (c, a) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [c, a ?? {}]);
  // a rerun on the same data folder finds the project and the session of the first run
  const project = (await inv('projects_list')).find(p => p.root_path === FILES_DIR) ?? (await inv('project_add', { input: { path: FILES_DIR, mode: 'folder' } }))[0];
  const s = (await inv('sessions_list')).find(x => x.title === 'files-20k') ?? await inv('session_create', { input: { project_id: project.id, mode: 'terminal', agent: 'blank', run_setup: null, name: 'files-20k' } });
  const root = await timed('files_list', { sessionId: s.id, dir: '' });
  const flat = await timed('files_list', { sessionId: s.id, dir: 'flat' });
  const find = await timed('files_find', { sessionId: s.id, query: 'f1999' });
  note('files_ipc', { list_root_ms: root.ms, root_entries: root.r.length, list_flat_5k_ms: flat.ms, flat_entries: flat.r.length, find_ms: find.ms, find_matches: find.r.paths?.length });
  await page.keyboard.press('Control+K'); await sleep(300); await page.keyboard.type('files-20k'); await sleep(700); await page.keyboard.press('Enter'); await sleep(1500);
  if (!(await page.getByRole('tab', { name: 'Tệp' }).count())) { await page.getByRole('button', { name: 'Chi tiết' }).first().click(); await sleep(500); }
  let t = Date.now();
  await page.getByRole('tab', { name: 'Tệp' }).first().click();
  await page.waitForFunction(() => [...document.querySelectorAll('[role=treeitem]')].some(e => e.textContent?.includes('flat')), null, { polling: 'raf' });
  note('files_tab_open', { click_to_root_rows_ms: Date.now() - t });
  t = Date.now();
  await page.locator('[role=treeitem]', { hasText: 'flat' }).first().click();
  await page.waitForFunction(() => document.querySelectorAll('[role=treeitem]').length > 1000, null, { timeout: 60000, polling: 'raf' });
  note('files_expand_5k', { click_to_rows_ms: Date.now() - t, rows: await page.evaluate(() => document.querySelectorAll('[role=treeitem]').length), dom_nodes: await page.evaluate(() => document.getElementsByTagName('*').length) });
  t = Date.now();
  await page.getByRole('searchbox', { name: 'Lọc theo tên' }).first().fill('f1999');
  await page.waitForFunction(() => [...document.querySelectorAll('[role=treeitem]')].some(e => /f1999\.rs/.test(e.textContent ?? '')), null, { timeout: 60000, polling: 'raf' });
  note('files_filter', { type_to_match_ms: Date.now() - t, note: 'includes the filter debounce' });
}
await browser.close().catch(() => {});
process.exit(0);
