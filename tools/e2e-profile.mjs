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
  if (!values.length) return null;
  assert(values.every(v => Number.isFinite(v) && v >= 0), 'finite nonnegative timings');
  const a = [...values].sort((x, y) => x - y), n = a.length;
  return { n, median: n % 2 ? a[(n - 1) / 2] : (a[n / 2 - 1] + a[n / 2]) / 2, p95: a[Math.ceil(.95 * n) - 1], p99: a[Math.ceil(.99 * n) - 1], max: a[n - 1] };
}

/** Nearest-rank quantile of an ascending array. */
export function quantile(sorted, p) {
  return sorted[Math.max(0, Math.ceil(p * sorted.length) - 1)];
}

/** Interval edges in ms of the frame histogram: 144 Hz is 6.9, 60 Hz is 16.7, the old freeze cadence about 105. */
export const FRAME_EDGES_MS = [5, 8, 12, 18, 25, 34, 50, 75, 95, 115, 150, 250];

/** Counts of `values` per bin: (-inf, e0), [e0, e1), ..., [e_last, +inf). Each bin is { from, to, count, share }. */
export function histogram(values, edges = FRAME_EDGES_MS) {
  const counts = new Array(edges.length + 1).fill(0);
  for (const v of values) {
    let bin = 0;
    while (bin < edges.length && v >= edges[bin]) bin++;
    counts[bin]++;
  }
  return counts.map((count, bin) => ({ from: bin === 0 ? null : edges[bin - 1], to: bin === edges.length ? null : edges[bin], count, share: values.length ? count / values.length : 0 }));
}

// A frame cadence tighter than this (in ln units, about 2%) is one cluster; the floor also keeps EM from collapsing.
const LN_SD_FLOOR = .02;
const normalPdf = (v, mean, sd) => Math.exp(-.5 * ((v - mean) / sd) ** 2) / (sd * Math.sqrt(2 * Math.PI));

/**
 * Two-component Gaussian mixture on the log values, by EM from a 2-means start. Components come ascending by mean.
 * `evidence` is BIC(one Gaussian) - BIC(mixture): above 10 the second component is worth its three extra parameters.
 * null when there is no spread to fit.
 */
export function fitTwoComponents(values) {
  const x = values.filter(v => v > 0).map(Math.log), n = x.length;
  if (n < 4) return null;
  const sorted = [...x].sort((a, b) => a - b);
  if (sorted[0] === sorted[n - 1]) return null;
  let centre = [sorted[Math.floor(.25 * (n - 1))], sorted[Math.floor(.75 * (n - 1))]];
  if (centre[0] === centre[1]) centre = [sorted[0], sorted[n - 1]];
  const cluster = new Array(n).fill(0);
  for (let pass = 0; pass < 100; pass++) {
    let changed = false;
    const sum = [0, 0], count = [0, 0];
    for (let i = 0; i < n; i++) {
      const k = Math.abs(x[i] - centre[0]) <= Math.abs(x[i] - centre[1]) ? 0 : 1;
      if (k !== cluster[i]) changed = true;
      cluster[i] = k; sum[k] += x[i]; count[k]++;
    }
    if (!count[0] || !count[1]) return null;
    centre = [sum[0] / count[0], sum[1] / count[1]];
    if (!changed && pass) break;
  }
  const mean = [0, 0], sd = [0, 0], weight = [0, 0];
  for (const k of [0, 1]) {
    const own = x.filter((_, i) => cluster[i] === k);
    weight[k] = own.length / n; mean[k] = own.reduce((s, v) => s + v, 0) / own.length;
    sd[k] = Math.max(LN_SD_FLOOR, Math.sqrt(own.reduce((s, v) => s + (v - mean[k]) ** 2, 0) / own.length));
  }
  let logLikelihood = -Infinity, iterations = 0;
  for (; iterations < 300; iterations++) {
    const share = new Array(n);
    let next = 0;
    for (let i = 0; i < n; i++) {
      const a = weight[0] * normalPdf(x[i], mean[0], sd[0]), b = weight[1] * normalPdf(x[i], mean[1], sd[1]);
      const total = a + b || Number.MIN_VALUE;
      share[i] = a / total; next += Math.log(total);
    }
    const n0 = share.reduce((s, v) => s + v, 0), n1 = n - n0;
    if (n0 < 1e-6 || n1 < 1e-6) { logLikelihood = next; break; }
    mean[0] = share.reduce((s, v, i) => s + v * x[i], 0) / n0;
    mean[1] = share.reduce((s, v, i) => s + (1 - v) * x[i], 0) / n1;
    sd[0] = Math.max(LN_SD_FLOOR, Math.sqrt(share.reduce((s, v, i) => s + v * (x[i] - mean[0]) ** 2, 0) / n0));
    sd[1] = Math.max(LN_SD_FLOOR, Math.sqrt(share.reduce((s, v, i) => s + (1 - v) * (x[i] - mean[1]) ** 2, 0) / n1));
    weight[0] = n0 / n; weight[1] = n1 / n;
    const converged = Math.abs(next - logLikelihood) < 1e-9 * Math.abs(next);
    logLikelihood = next;
    if (converged) break;
  }
  const grand = x.reduce((s, v) => s + v, 0) / n;
  const grandSd = Math.max(LN_SD_FLOOR, Math.sqrt(x.reduce((s, v) => s + (v - grand) ** 2, 0) / n));
  const oneLogLikelihood = x.reduce((s, v) => s + Math.log(normalPdf(v, grand, grandSd)), 0);
  const evidence = (-2 * oneLogLikelihood + 2 * Math.log(n)) - (-2 * logLikelihood + 5 * Math.log(n));
  const order = mean[0] <= mean[1] ? [0, 1] : [1, 0];
  const components = order.map(k => ({ weight: weight[k], mean_log: mean[k], sd_log: sd[k], median_ms: Math.exp(mean[k]) }));
  const D = Math.SQRT2 * Math.abs(components[1].mean_log - components[0].mean_log) / Math.sqrt(components[0].sd_log ** 2 + components[1].sd_log ** 2);
  // A valley between the two means on a kernel density of the log values, the bandwidth from the within-cluster spread.
  // A flat or smoothly skewed series can still fit two overlapping Gaussians; without a dip it has no second mode.
  const bandwidth = Math.max(.01, 1.06 * Math.sqrt(weight[0] * sd[0] ** 2 + weight[1] * sd[1] ** 2) * n ** -.2);
  const density = at => { let s = 0; for (const v of x) { const z = (at - v) / bandwidth; s += Math.exp(-.5 * z * z); } return s; };
  const [a, b] = [components[0].mean_log, components[1].mean_log];
  let valley = Infinity;
  for (let step = 1; step < 60; step++) valley = Math.min(valley, density(a + (b - a) * step / 60));
  const peak = Math.min(density(a), density(b));
  return { n, components, D, evidence, valley_ratio: peak > 0 ? valley / peak : 1, iterations };
}

const MIN_SAMPLES = 100, MIN_D = 2, MIN_WEIGHT = .1, MIN_EVIDENCE = 10, MAX_VALLEY_RATIO = .6;

/**
 * Is the series bimodal? All of: Ashman's D of the fitted mixture is at least 2 (clean separation), each cluster holds at
 * least 10% of the samples, the mixture beats one Gaussian by more than 10 BIC points, and the density has a real dip
 * between the clusters (valley under 60% of the lower peak). A cluster under 10% is a tail, not a second mode.
 */
export function bimodality(values) {
  const n = values.length;
  if (n < MIN_SAMPLES) return { verdict: 'too few samples', n };
  const fit = fitTwoComponents(values);
  if (!fit) return { verdict: 'unimodal', reason: 'no spread', n };
  const [low, high] = fit.components;
  const bimodal = fit.D >= MIN_D && Math.min(low.weight, high.weight) >= MIN_WEIGHT && fit.evidence > MIN_EVIDENCE && fit.valley_ratio < MAX_VALLEY_RATIO;
  return {
    verdict: bimodal ? 'bimodal' : 'unimodal', n, D: fit.D, evidence: fit.evidence, valley_ratio: fit.valley_ratio,
    weights: [low.weight, high.weight], medians_ms: [low.median_ms, high.median_ms], ratio: high.median_ms / low.median_ms,
  };
}

/**
 * n, statistics, percentiles p5..p99, histogram, the bimodality verdict and the median's sensitivity of one series of frame
 * intervals (ms). `median_sensitivity` is (p55 - p45) / median: how far the median moves when 10% of the samples cross it.
 */
export function frameDistribution(values) {
  const stats = statistics(values);
  if (!stats) return { n: 0, statistics: null, percentiles: null, median_sensitivity: null, histogram: [], bimodality: bimodality(values) };
  const sorted = [...values].sort((a, b) => a - b);
  return {
    n: values.length, statistics: stats,
    percentiles: { p5: quantile(sorted, .05), p25: quantile(sorted, .25), p50: stats.median, p75: quantile(sorted, .75), p95: quantile(sorted, .95), p99: quantile(sorted, .99) },
    median_sensitivity: stats.median > 0 ? (quantile(sorted, .55) - quantile(sorted, .45)) / stats.median : null,
    histogram: histogram(values), bimodality: bimodality(values),
  };
}

/**
 * The distribution of each run and the verdict across runs. The median is unstable when the run medians differ by 2x or more,
 * or when one run's median is fragile: a shift of 10% of its samples across the median moves it by half its value or more.
 */
export function frameReport(runs) {
  const each = runs.map(run => {
    const distribution = frameDistribution(run.frames);
    return { name: run.name, started: run.started ?? null, ...distribution, median_fragile: distribution.median_sensitivity >= .5 };
  });
  const medians = each.map(run => run.statistics?.median).filter(Number.isFinite);
  const spread = medians.length ? { min: Math.min(...medians), max: Math.max(...medians), ratio: Math.max(...medians) / Math.min(...medians) } : null;
  const bimodalRuns = each.filter(run => run.bimodality.verdict === 'bimodal').map(run => run.name);
  const unstable = Boolean(spread && spread.ratio >= 2) || each.some(run => run.median_fragile);
  const summary = `frames.median ${unstable ? 'is NOT a stable signal here' : 'looks stable here'}: run medians ${medians.map(m => m.toFixed(1)).join(', ')} ms` +
    `${spread ? ` (max/min ${spread.ratio.toFixed(2)})` : ''}; bimodal runs: ${bimodalRuns.length ? bimodalRuns.join(', ') : 'none'}`;
  return { runs: each, median_spread: spread, bimodal_runs: bimodalRuns, median_unstable: unstable, summary };
}

/** The frame report as the markdown that PERF.md carries: per run a percentile table, the histogram and the verdict. */
export function formatFrameReport(report) {
  return '';
}

/** The frame intervals a finished freeze run keeps (`raw.frames`); throws when the run has none. */
export function framesOf(run) {
  const frames = run?.raw?.frames;
  if (!Array.isArray(frames) || !frames.length) throw new Error('the run has no raw.frames (is it a finished freeze run?)');
  return frames.map(v => (typeof v === 'number' ? v : v.ms));
}

/** Event Timing summary of typed keys, as tools/e2e-soak.mjs reports it (threshold 16 ms, 8 ms granularity). */
export function composerSummary(keyTimes, entries) {
  const keys = keyTimes.length, entriesSeen = entries.length;
  // Palette chords also target the composer; only a typed key's exact start belongs to its latency.
  entries = entries.filter(e => e.name !== 'keydown' || Math.abs(e.start - keyTimes[e.key]) < .1);
  assert(entries.every(e => Number.isInteger(e.key) && e.key >= 0 && e.key < keys && Number.isFinite(e.duration)), 'every Event Timing entry must map to a typed key');
  const durations = new Map();
  for (const e of entries) if (e.key >= 0 && e.duration >= 16) durations.set(e.key, Math.max(durations.get(e.key) ?? 16, e.duration));
  const seen = [...durations.values()].sort((a, b) => a - b), count = seen.length;
  const censored = `< 16 ms (censored, ${count} of ${keys} keys >= 16 ms)`;
  // Rank the whole key population; below-threshold keys have bounds, never fabricated durations.
  const rank = p => seen[Math.ceil(p * keys) - (keys - count) - 1] ?? censored;
  return { keys, entries: entriesSeen, ignored_entries: entriesSeen - entries.length, keys_at_threshold: count, fraction: count / keys, duration_threshold_ms: 16, granularity_ms: 8, median: rank(.5), p95: rank(.95), max: count ? seen.at(-1) : null, observed_entries: statistics(entries.map(e => e.duration)) };
}

// [summary key, statistic, budget, a value equal to the budget fails too]: PERF.md "M21 budgets", the five that M24 reopens.
const FLOOR_BUDGETS = [['settings_get', 'p95', 100, false], ['sessions_list', 'p95', 100, false], ['agent', 'p95', 50, false], ['frames', 'median', 17, false], ['composer', 'fraction', .05, true]];

/** The budget statistics whose idle floor is already above the budget: no code change can meet those. */
export function floorFlags(summary) {
  return FLOOR_BUDGETS.filter(([key, stat, budget, inclusive]) => {
    const value = summary[key]?.[stat];
    return Number.isFinite(value) && (inclusive ? value >= budget : value > budget);
  }).map(([key]) => key);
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
  test('a flat spread has no valley: not bimodal, and its median is stable', () => {
    const r = rng(7);
    const values = Array.from({ length: 1000 }, () => 10 + 110 * r());
    const verdict = bimodality(values);
    assert.equal(verdict.verdict, 'unimodal', JSON.stringify(verdict));
    assert(frameDistribution(values).median_sensitivity < .5);
  });
  test('a second cluster of 12% is bimodal, and a median in the big cluster stays stable', () => {
    const r = rng(8);
    const values = [...lognormal(r, 105, .08, 880), ...lognormal(r, 210, .15, 120)];
    assert.equal(bimodality(values).verdict, 'bimodal');
    const d = frameDistribution(values);
    assert(d.median_sensitivity < .5, `sensitivity ${d.median_sensitivity}`);
    assert.equal(frameReport([{ name: 'a', frames: values }]).median_unstable, false);
  });
  test('median sensitivity is p55 minus p45 against the median', () => {
    const r = rng(9);
    const tight = frameDistribution(lognormal(r, 105, .05, 1000));
    assert(tight.median_sensitivity < .1, `tight ${tight.median_sensitivity}`);
    const split = frameDistribution([...lognormal(r, 25, .08, 500), ...lognormal(r, 105, .08, 500)]);
    assert(split.median_sensitivity > 1, `split ${split.median_sensitivity}`);
  });
  test('the frame report prints each run with its percentiles, histogram and verdict', () => {
    const r = rng(10);
    const report = frameReport([
      { name: 'base1', started: '2026-12-01T21:40:00', frames: [...lognormal(r, 25, .08, 600), ...lognormal(r, 105, .08, 400)] },
      { name: 'base2', frames: lognormal(r, 105, .05, 800) },
    ]);
    const text = formatFrameReport(report);
    assert(text.includes('base1') && text.includes('base2') && text.includes('2026-12-01T21:40:00'), 'run names and hour');
    assert(text.includes('p95') && text.includes('median sensitivity'), 'percentile table');
    assert(/Bimodal: clusters near 2\d\.\d ms \(\d+%\) and 10\d\.\d ms/.test(text), 'the bimodal run names its clusters');
    assert(/Bimodal: no/.test(text), 'the single-cluster run says no');
    assert(text.includes(report.summary), 'the summary line');
    assert(text.split('\n').filter(line => line.startsWith('| ')).length > 20, 'a histogram row per bin');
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
