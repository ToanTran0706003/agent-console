// Floor and frame tools for docs/reviews/PERF.md "M24" (M24-T01, T02a). They use the soak harness's method: the page's own
// clocks, trusted keys through raw CDP, and no Network, Runtime or Log domain enabled in the page. This file never edits
// tools/e2e-soak.mjs or its judge.
//   node tools/e2e-profile.mjs --self-test
//   MODE=frames IN=run1.json[,run2.json,...] [OUT=<json>]     frame-interval distribution of finished freeze runs and
//                                                              whether frames.median is bimodal (offline, no app)
//   MODE=floor OUT=<json> FAKE=<fake-agent.exe> FOLDER=<empty folder> LOG_DIR=<E2E logs>
//                                                              the idle floor of every budget statistic on the running
//                                                              E2E app (CDP 9333), with no load
import assert from 'node:assert/strict';

// ---- pure parts (checked by --self-test, no app needed) ----

/** n, median, p95, p99 and max of non-negative numbers; null when there is none (the same as tools/e2e-soak.mjs). */
export function statistics(values) {
  return null;
}

/** Nearest-rank quantile of an ascending array. */
export function quantile(sorted, p) {
  return null;
}

/** Interval edges in ms of the frame histogram: 144 Hz is 6.9, 60 Hz is 16.7, the old freeze cadence about 105. */
export const FRAME_EDGES_MS = [5, 8, 12, 18, 25, 34, 50, 75, 95, 115, 150, 250];

/** Counts of `values` per bin: (-inf, e0), [e0, e1), ..., [e_last, +inf). Each bin is { from, to, count, share }. */
export function histogram(values, edges = FRAME_EDGES_MS) {
  return [];
}

/** Two-component Gaussian mixture on the log values, by EM from a 2-means start. null when there is no spread. */
export function fitTwoComponents(values) {
  return null;
}

/** Is the series bimodal? Ashman's D of the fitted mixture is at least 2 and each cluster holds at least 10%. */
export function bimodality(values) {
  return null;
}

/** n, statistics, percentiles p5..p99, histogram and the bimodality verdict of one series of frame intervals (ms). */
export function frameDistribution(values) {
  return null;
}

/** The distribution of each run and the verdict across runs: are the medians unstable, is any run bimodal. */
export function frameReport(runs) {
  return null;
}

/** The frame intervals a finished freeze run keeps (`raw.frames`); throws when the run has none. */
export function framesOf(run) {
  return null;
}

/** Event Timing summary of typed keys, as tools/e2e-soak.mjs reports it (threshold 16 ms, 8 ms granularity). */
export function composerSummary(keyTimes, entries) {
  return null;
}

/** The budget statistics whose idle floor is already above the budget: no code change can meet those. */
export function floorFlags(summary) {
  return null;
}

// ---- self-test ----

const impl = { bimodality, frameDistribution, frameReport, composerSummary };
if (process.argv.includes('--self-test')) {
  const cases = [];
  const test = (name, fn) => cases.push([name, fn]);
  // A function that returns nothing fails by assertion, never by a TypeError further down (red by assertion).
  const must = (value, what) => { assert(value !== null && value !== undefined, `${what} returned nothing`); return value; };
  const { bimodality, frameDistribution, frameReport, composerSummary } = Object.fromEntries(
    Object.entries(impl).map(([name, fn]) => [name, (...args) => must(fn(...args), name)]));
  // A fixed seed keeps every case repeatable.
  const rng = seed => () => { seed = (seed + 0x6d2b79f5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
  const normal = r => Math.sqrt(-2 * Math.log(1 - r())) * Math.cos(2 * Math.PI * r());
  const lognormal = (r, medianMs, sdLn, count) => Array.from({ length: count }, () => medianMs * Math.exp(sdLn * normal(r)));

  test('statistics match the soak harness', () => {
    assert.deepEqual(statistics(Array.from({ length: 30 }, (_, i) => i + 1)), { n: 30, median: 15.5, p95: 29, p99: 30, max: 30 });
    assert.equal(statistics([]), null);
  });
  test('quantile is nearest rank', () => {
    const hundred = Array.from({ length: 100 }, (_, i) => i + 1);
    assert.equal(quantile(hundred, .95), 95);
    assert.equal(quantile(hundred, .05), 5);
    assert.equal(quantile([7], .99), 7);
  });
  test('histogram counts every value once, with open ends', () => {
    const bins = histogram([3, 6, 10, 20, 100, 300]);
    assert.equal(bins.length, FRAME_EDGES_MS.length + 1);
    assert.equal(bins.reduce((sum, b) => sum + b.count, 0), 6);
    assert.deepEqual([bins[0].count, bins[1].count, bins[2].count, bins[4].count, bins[9].count, bins.at(-1).count], [1, 1, 1, 1, 1, 1]);
    assert.equal(bins[0].from, null);
    assert.equal(bins.at(-1).to, null);
    assert(Math.abs(bins.reduce((sum, b) => sum + b.share, 0) - 1) < 1e-9);
  });
  test('one cluster is not bimodal, however wide', () => {
    const r = rng(1);
    for (const [median, sd] of [[16.7, .15], [105, .08], [6.9, .3]]) {
      const verdict = bimodality(lognormal(r, median, sd, 800));
      assert.equal(verdict.verdict, 'unimodal', `median ${median} sd ${sd}: ${JSON.stringify(verdict)}`);
    }
  });
  test('two separate clusters are bimodal, with their weights and medians', () => {
    const r = rng(2);
    const values = [...lognormal(r, 25, .1, 600), ...lognormal(r, 105, .08, 400)];
    const verdict = bimodality(values);
    assert.equal(verdict.verdict, 'bimodal');
    assert(verdict.D >= 2, `D ${verdict.D}`);
    assert(Math.abs(verdict.weights[0] - .6) < .05 && Math.abs(verdict.weights[1] - .4) < .05, JSON.stringify(verdict.weights));
    assert(Math.abs(verdict.medians_ms[0] - 25) < 3 && Math.abs(verdict.medians_ms[1] - 105) < 8, JSON.stringify(verdict.medians_ms));
  });
  test('a cluster under 10% does not make a series bimodal', () => {
    const r = rng(3);
    const verdict = bimodality([...lognormal(r, 105, .05, 970), ...lognormal(r, 16, .05, 30)]);
    assert.equal(verdict.verdict, 'unimodal');
  });
  test('too few samples and no spread are named, not guessed', () => {
    assert.equal(bimodality(Array(50).fill(16.7)).verdict, 'too few samples');
    assert.equal(bimodality(Array(500).fill(16.7)).verdict, 'unimodal');
    assert.equal(fitTwoComponents(Array(500).fill(16.7)), null);
  });
  test('a frame distribution carries percentiles in order, a histogram and the verdict', () => {
    const r = rng(4);
    const d = frameDistribution([...lognormal(r, 25, .1, 600), ...lognormal(r, 105, .08, 400)]);
    assert.equal(d.n, 1000);
    const p = d.percentiles;
    assert(p.p5 <= p.p25 && p.p25 <= p.p50 && p.p50 <= p.p75 && p.p75 <= p.p95 && p.p95 <= p.p99);
    assert.equal(d.percentiles.p50, d.statistics.median);
    assert.equal(d.histogram.reduce((sum, b) => sum + b.count, 0), 1000);
    assert.equal(d.bimodality.verdict, 'bimodal');
  });
  test('run medians that differ by 2x or more are unstable even when no run is bimodal', () => {
    const r = rng(5);
    const run = (name, median) => ({ name, frames: lognormal(r, median, .08, 600) });
    const apart = frameReport([run('a', 25), run('b', 105), run('c', 106)]);
    assert.equal(apart.median_unstable, true);
    assert(apart.median_spread.ratio >= 2);
    const alike = frameReport([run('a', 105), run('b', 106), run('c', 104)]);
    assert.equal(alike.median_unstable, false);
    assert.equal(alike.bimodal_runs.length, 0);
  });
  test('a bimodal run with the median near the boundary is fragile', () => {
    const r = rng(6);
    const values = [...lognormal(r, 25, .08, 520), ...lognormal(r, 105, .08, 480)];
    const report = frameReport([{ name: 'a', frames: values }]);
    assert.deepEqual(report.bimodal_runs, ['a']);
    assert.equal(report.median_unstable, true);
  });
  test('framesOf reads raw.frames and refuses a run without it', () => {
    assert.deepEqual(framesOf({ raw: { frames: [16.7, 17.1] } }), [16.7, 17.1]);
    assert.throws(() => framesOf({ raw: {} }), /raw\.frames/);
    assert.throws(() => framesOf({}), /raw\.frames/);
  });
  test('composer summary follows the soak harness', () => {
    const keyTimes = Array.from({ length: 100 }, (_, i) => i * 50);
    assert.equal(composerSummary(keyTimes, []).p95, '< 16 ms (censored, 0 of 100 keys >= 16 ms)');
    const entries = [16, 24, 32, 40, 48, 80].map((duration, key) => ({ duration, key }));
    assert.equal(composerSummary(keyTimes, entries).p95, 16);
    assert.equal(composerSummary(keyTimes, [...entries, entries[0]]).keys_at_threshold, 6);
    assert.equal(composerSummary(keyTimes, [{ name: 'keydown', start: 6000, key: 99, duration: 80 }]).ignored_entries, 1);
  });
  test('a floor above its budget is flagged', () => {
    const within = { settings_get: { p95: 4 }, sessions_list: { p95: 9 }, agent: { p95: 41 }, frames: { median: 6.9 }, composer: { fraction: .01 } };
    assert.deepEqual(floorFlags(within), []);
    assert.deepEqual(floorFlags({ ...within, frames: { median: 20 }, composer: { fraction: .3 } }), ['frames', 'composer']);
    assert.deepEqual(floorFlags({ ...within, agent: { p95: 51 } }), ['agent']);
  });

  let failed = 0;
  for (const [name, fn] of cases) {
    try { fn(); console.log(`PASS ${name}`); } catch (error) { failed++; console.log(`FAIL ${name}: ${String(error.message).split('\n')[0]}`); }
  }
  console.log(failed ? `e2e-profile self-check: ${failed} of ${cases.length} FAILED` : `e2e-profile self-check PASS (${cases.length} cases)`);
  process.exit(failed ? 1 : 0);
}
