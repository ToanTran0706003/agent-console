// Floor and frame tools for docs/reviews/PERF.md "M24" (M24-T01, T02a). They use the soak harness's method: the page's own
// clocks, trusted keys through raw CDP, and no Network, Runtime or Log domain enabled in the page. This file never edits
// tools/e2e-soak.mjs or its judge.
//   node tools/e2e-profile.mjs --self-test
//   MODE=frames IN=run1.json[,run2.json,...] [OUT=<json>]     frame-interval distribution of finished freeze runs and
//                                                              whether frames.median is bimodal (offline, no app)
//   MODE=profile AT=<load second> SECONDS=<n> OUT=<json> [MAP_DIR=<ui/dist>] [WAIT_S=<s>]
//                                                              a CPU profile of the running window during a freeze soak (T02a)
//   MODE=floor OUT=<json> FAKE=<fake-agent.exe> FOLDER=<empty folder> LOG_DIR=<E2E logs>
//                                                              the idle floor of every budget statistic on the running
//                                                              E2E app (CDP 9333), with no load
import assert from 'node:assert/strict';
import { SourceMap } from 'node:module';
import { existsSync, readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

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
  const ms = v => (Number.isFinite(v) ? v.toFixed(1) : '-');
  const lines = [];
  for (const run of report.runs) {
    lines.push(`### ${run.name}${run.started ? ` (started ${run.started})` : ''}: ${run.n} frame intervals`, '');
    if (!run.statistics) { lines.push('No frame intervals.', ''); continue; }
    const p = run.percentiles;
    lines.push('| p5 | p25 | p50 (median) | p75 | p95 | p99 | max | median sensitivity |', '|---:|---:|---:|---:|---:|---:|---:|---:|',
      `| ${ms(p.p5)} | ${ms(p.p25)} | ${ms(p.p50)} | ${ms(p.p75)} | ${ms(p.p95)} | ${ms(p.p99)} | ${ms(run.statistics.max)} | ${run.median_sensitivity.toFixed(2)} |`, '',
      '| interval (ms) | count | share |', '|---|---:|---:|');
    for (const bin of run.histogram) {
      const range = bin.from === null ? `< ${bin.to}` : bin.to === null ? `>= ${bin.from}` : `${bin.from} to ${bin.to}`;
      lines.push(`| ${range} | ${bin.count} | ${(100 * bin.share).toFixed(1)}% |`);
    }
    const m = run.bimodality;
    lines.push('', m.verdict === 'bimodal'
      ? `Bimodal: clusters near ${ms(m.medians_ms[0])} ms (${(100 * m.weights[0]).toFixed(0)}%) and ${ms(m.medians_ms[1])} ms (${(100 * m.weights[1]).toFixed(0)}%), D ${m.D.toFixed(1)}, valley ${m.valley_ratio.toFixed(2)}.`
      : `Bimodal: no (${m.verdict}${m.D === undefined ? '' : `, D ${m.D.toFixed(1)}, valley ${m.valley_ratio.toFixed(2)}`}).`, '');
  }
  lines.push(report.summary);
  return lines.join('\n');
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

/** Where the Event Timing duration of keydowns goes: input delay, our handler, and presentation (the rest). */
export function eventPhases(entries) {
  const rows = entries.filter(e => e.name === 'keydown' && Number.isFinite(e.processingStart) && Number.isFinite(e.processingEnd));
  const part = pick => statistics(rows.map(e => Math.max(0, pick(e))));
  return {
    n: rows.length,
    input_delay: part(e => e.processingStart - e.start),
    processing: part(e => e.processingEnd - e.processingStart),
    presentation: part(e => e.start + e.duration - e.processingEnd),
  };
}

// ---- profile parts (T02a): a CPU profile of the window under load, and what surrounds it ----

/**
 * Self time per function of a CDP Profiler.Profile. A sample lasts until the next one (timeDeltas[i + 1]); the last sample
 * gets the median delta. Entries merge by function, url, line and column. Pseudo nodes are counted apart: (idle),
 * (program) and (garbage collector); `scriptMs` is everything else. `busyShare` is the time that was not idle.
 */
export function selfTimes(profile) {
  const nodes = new Map(profile.nodes.map(n => [n.id, n]));
  const { samples, timeDeltas } = profile;
  const later = [...timeDeltas.slice(1)].sort((a, b) => a - b);
  const middle = later.length >> 1;
  const medianDelta = later.length ? (later.length % 2 ? later[middle] : (later[middle - 1] + later[middle]) / 2) : 0;
  const byLocation = new Map();
  let total = 0, idle = 0, program = 0, gc = 0, script = 0;
  samples.forEach((id, i) => {
    const us = i + 1 < samples.length ? timeDeltas[i + 1] : medianDelta;
    total += us;
    const frame = nodes.get(id)?.callFrame;
    if (!frame || frame.functionName === '(root)') return;
    if (frame.functionName === '(idle)') idle += us;
    else if (frame.functionName === '(program)') program += us;
    else if (frame.functionName === '(garbage collector)') gc += us;
    else {
      script += us;
      const key = `${frame.functionName}|${frame.url}|${frame.lineNumber}|${frame.columnNumber}`;
      const entry = byLocation.get(key) ?? { functionName: frame.functionName || '(anonymous)', url: frame.url, line: frame.lineNumber + 1, column: frame.columnNumber + 1, selfUs: 0 };
      entry.selfUs += us;
      byLocation.set(key, entry);
    }
  });
  const entries = [...byLocation.values()]
    .map(({ selfUs, ...rest }) => ({ ...rest, selfMs: selfUs / 1000, share: total ? selfUs / total : 0 }))
    .sort((a, b) => b.selfMs - a.selfMs || a.functionName.localeCompare(b.functionName));
  return { samples: samples.length, totalMs: total / 1000, idleMs: idle / 1000, programMs: program / 1000, gcMs: gc / 1000, scriptMs: script / 1000, busyShare: total ? (total - idle) / total : 0, entries };
}

/**
 * Where a generated position came from: { file, line, column } (1-based) through a SourceMap, or null. The name is left out on
 * purpose: Node's findEntry hands the previous segment's name to a segment that has none, so it cannot be trusted.
 */
export function originalLocation(entry, maps) {
  const map = maps.get(entry.url);
  if (!map) return null;
  const found = map.findEntry(entry.line - 1, entry.column - 1);
  if (!found || found.originalSource === undefined) return null;
  return { file: found.originalSource, line: found.originalLine + 1, column: found.originalColumn + 1 };
}

/** Window messages per second by event name, and the share of each that changed nothing: the payload equals the previous one for the same key. */
export function messageRates(messages, seconds) {
  const by = new Map();
  for (const m of messages) {
    const e = by.get(m.event) ?? { count: 0, noop: 0, compared: false, last: new Map() };
    e.count++;
    if (m.payload !== undefined && m.payload !== null) {
      e.compared = true;
      if (e.last.get(m.key) === m.payload) e.noop++;
      e.last.set(m.key, m.payload);
    }
    by.set(m.event, e);
  }
  return Object.fromEntries([...by].map(([event, e]) => [event, { count: e.count, per_second: e.count / seconds, noop: e.compared ? e.noop : null, noop_share: e.compared ? e.noop / e.count : null }]));
}

/** IPC calls per second by command, with the statistics of their durations (ms). */
export function callRates(calls, seconds) {
  const by = new Map();
  for (const c of calls) { if (!by.has(c.command)) by.set(c.command, []); by.get(c.command).push(c.ms); }
  return Object.fromEntries([...by].map(([command, ms]) => [command, { count: ms.length, per_second: ms.length / seconds, ...statistics(ms) }]));
}

/** What Performance.getMetrics changed between two readings: main-thread task, script, layout and style time against the wall clock. */
export function metricsDelta(before, after) {
  const read = reading => Object.fromEntries(reading.metrics.map(m => [m.name, m.value]));
  const a = read(before), b = read(after);
  const change = name => (b[name] ?? 0) - (a[name] ?? 0);
  const wall = b.Timestamp - a.Timestamp;
  return {
    wall_s: wall, task_s: change('TaskDuration'), script_s: change('ScriptDuration'), layout_s: change('LayoutDuration'), style_s: change('RecalcStyleDuration'),
    busy_share: change('TaskDuration') / wall, script_share: change('ScriptDuration') / wall, layout_share: change('LayoutDuration') / wall, style_share: change('RecalcStyleDuration') / wall,
    layouts_per_s: change('LayoutCount') / wall, style_recalcs_per_s: change('RecalcStyleCount') / wall,
    heap_delta_mb: change('JSHeapUsedSize') / 1048576, nodes_delta: change('Nodes'),
  };
}

/**
 * How many events fall in each `windowMs` window (the bridge flushes every 16 ms, so one window is one flush, and a flush is what
 * R-a would send as one window message): the windows with events, and the size of those windows as the statistics, raw and after the
 * bridge's own merge (`merge_key` in src-tauri/src/bridge.rs: a newer snapshot of the same thing replaces the pending one).
 * `rows` carry `t` (ms on one clock); `seconds` is how long the capture ran.
 */
export function batchSizes(rows, windowMs, seconds) {
  // What the bridge merges: snapshots of one thing (bridge.rs `merge_key`). Rows, removals, ended logins and the ledger never merge.
  const mergeable = new Set(['session-changed', 'queue-changed', 'commands-changed', 'models-changed', 'team-changed', 'settings-changed', 'usage-changed', 'projects-changed']);
  const raw = new Map(), merged = new Map();
  for (const row of rows) {
    if (!Number.isFinite(row.t)) continue;
    const window = Math.floor(row.t / windowMs);
    raw.set(window, (raw.get(window) ?? 0) + 1);
    const pending = merged.get(window) ?? { count: 0, keys: new Set() };
    if (mergeable.has(row.event)) {
      const key = `${row.event}|${row.key}`;
      if (!pending.keys.has(key)) { pending.keys.add(key); pending.count++; }
    } else pending.count++;
    merged.set(window, pending);
  }
  const sizes = counts => { const s = statistics(counts); return s && { median: s.median, p95: s.p95, max: s.max }; };
  return { windows: Math.ceil(seconds * 1000 / windowMs), nonempty: raw.size, raw: sizes([...raw.values()]), merged: sizes([...merged.values()].map(p => p.count)) };
}

/** Timer lateness (ms): the statistics and how many ticks were 16, 50 and 100 ms late or more. */
export function lagReport(latenessMs) {
  const over = limit => latenessMs.filter(v => v >= limit).length;
  return { ...statistics(latenessMs.map(v => Math.max(0, v))), over_16: over(16), over_50: over(50), over_100: over(100) };
}

/** The profile report as the markdown that PERF.md carries. */
export function formatProfileReport(report) {
  const pct = v => (Number.isFinite(v) ? `${(100 * v).toFixed(0)}%` : '-');
  const num = (v, digits = 1) => (Number.isFinite(v) ? v.toFixed(digits) : '-');
  const rate = v => (Number.isFinite(v) ? String(Math.round(v * 10) / 10) : '-'); // 30 stays 30, 3.46 is 3.5
  const lines = [`### Main thread under load (${report.seconds} s profiled)`, '',
    `Busy ${pct(report.busy_share)} of the sampled time (idle ${num(report.idle_ms, 0)} ms, garbage collector ${num(report.gc_ms, 0)} ms, program ${num(report.program_ms, 0)} ms).`, '',
    '| # | function | where | self ms | share |', '|---:|---|---|---:|---:|'];
  report.entries.slice(0, 10).forEach((e, i) => {
    const where = e.original ? `${e.original.file}:${e.original.line}` : `${e.url}:${e.line}`;
    lines.push(`| ${i + 1} | ${e.functionName} | ${where} | ${num(e.selfMs)} | ${pct(e.share)} |`);
  });
  const m = report.metrics;
  if (m) lines.push('', `Performance.getMetrics over ${num(m.wall_s)} s: main-thread tasks ${pct(m.busy_share)}, script ${pct(m.script_share)}, layout ${pct(m.layout_share)}, style ${pct(m.style_share)}; ${num(m.layouts_per_s)} layouts and ${num(m.style_recalcs_per_s)} style recalculations a second.`);
  const l = report.lag;
  if (l) lines.push('', `Timer lateness (${l.n} ticks): median ${num(l.median)}, p95 ${num(l.p95)}, p99 ${num(l.p99)}, max ${num(l.max)} ms; ticks late by 16 ms or more: ${l.over_16}, by 50 ms or more: ${l.over_50}, over 100 ms: ${l.over_100}.`);
  if (report.messages) {
    lines.push('', '| window message | per second | no-op share | no-op share ignoring updated_at |', '|---|---:|---:|---:|');
    for (const [event, r] of Object.entries(report.messages)) lines.push(`| ${event} | ${num(r.per_second)} | ${pct(r.noop_share)} | ${pct(r.noop_share_ignoring_updated_at)} |`);
    lines.push('', `Events delivered to the window: ${rate(Object.values(report.messages).reduce((sum, r) => sum + r.per_second, 0))} a second in total.`);
  }
  if (report.batches) {
    const b = report.batches, stat = s => (s ? `median ${rate(s.median)}, p95 ${rate(s.p95)}, max ${rate(s.max)}` : '-');
    lines.push('', `Events per 16 ms window (the size of one bridge flush): ${b.nonempty} of ${b.windows} windows hold events; raw ${stat(b.raw)}; after the bridge merge ${stat(b.merged)}.`);
  }
  for (const [event, c] of Object.entries(report.changes ?? {})) {
    const rows = Object.entries(c.signatures).sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
    lines.push('', `Changed fields between two \`${event}\` events of one session (${c.compared} compared):`, '', '| changed fields | events | share |', '|---|---:|---:|');
    for (const [signature, count] of rows.slice(0, 8)) lines.push(`| ${signature === '' ? '(nothing)' : signature.replaceAll(',', ', ')} | ${count} | ${pct(count / c.compared)} |`);
    const rest = rows.slice(8).reduce((sum, [, count]) => sum + count, 0);
    if (rest) lines.push(`| (${rows.length - 8} other combinations) | ${rest} | ${pct(rest / c.compared)} |`);
  }
  if (report.answers) lines.push('', `Answers delivered to invoke callbacks: ${rate(report.answers.per_second)} a second (the completed IPC calls, seen from the callbacks side).`);
  if (report.calls) {
    lines.push('', '| IPC command | per second | median ms | p95 ms |', '|---|---:|---:|---:|');
    for (const [command, r] of Object.entries(report.calls)) lines.push(`| ${command} | ${num(r.per_second)} | ${num(r.median)} | ${num(r.p95)} |`);
  }
  const c = report.channel;
  if (c) lines.push('', `Channel messages (terminal output and other channels, no event name): ${num(c.per_second, 0)} a second, ${num(c.bytes_per_s / 1e6)} MB a second.`);
  const probe = report.probe;
  if (probe) lines.push('', `Probe overhead (counting inside the window's own callbacks): ${num(probe.ms)} ms in ${probe.seconds} s, ${(100 * probe.ms / (probe.seconds * 1000)).toFixed(1)}% of one core; it is part of the figures above.`);
  return lines.join('\n');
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

/**
 * The probes the window carries during a profile capture. It is sent to the page as text, so it may use nothing of this module;
 * `host` is the page's window (the self-test passes a stand-in with the shapes of Tauri 2.12.6's scripts/core.js).
 * What it counts, and where (measured in the Tauri scripts, not assumed):
 *  - every callback, an event listener, a Channel and the answer of one invoke, is an entry of `__TAURI_INTERNALS__.callbacks`, a Map
 *    that Rust reaches through `runCallback`. Each entry is wrapped, now and (through the Map's own `set`) as it is made, and a message
 *    is classified by its shape: an event `{ event, id, payload }`, a channel message `{ message, index }`, otherwise an invoke's answer;
 *  - `invoke` and `callbacks` are defined with `value` alone, so they cannot be replaced: calls are counted where they all pass,
 *    the `fetch` to the ipc protocol (`http://ipc.localhost/<command>`).
 * Returns true once installed.
 */
export function installProbe(host = window) {
  const clock = () => host.performance.now();
  const p = host.__prof = { lag: [], msgs: [], calls: [], longtask: [], loaf: [], channel: { count: 0, bytes: 0 }, other: 0, changes: {}, probeMs: 0, counting: true, observers: [], undo: [] };
  const previous = new Map(); // event|key -> the last payload, to name the fields that changed
  // 1. the main thread's own clock: a 4 ms timer and how late each tick is, and the long tasks and animation frames the browser reports
  let last = clock();
  p.timer = host.setInterval(() => { const now = clock(); p.lag.push(Math.max(0, now - last - 4)); last = now; }, 4);
  for (const type of ['longtask', 'long-animation-frame']) {
    try {
      const observer = new host.PerformanceObserver(list => {
        for (const e of list.getEntries()) {
          const row = { start: e.startTime, duration: e.duration };
          if (type === 'long-animation-frame') row.scripts = (e.scripts ?? []).slice(0, 4).map(s => ({ invoker: s.invoker, fn: s.sourceFunctionName, url: s.sourceURL, position: s.sourceCharPosition, duration: s.duration }));
          (type === 'longtask' ? p.longtask : p.loaf).push(row);
        }
      });
      observer.observe({ type, buffered: false });
      p.observers.push(observer);
    } catch { /* this type is not supported in this WebView2 (or the stand-in has no observer) */ }
  }
  // 2. messages: keep the event name and a key, and the payload of the kinds that can be compared to spot a no-op
  const keyOf = (event, payload) => event === 'session-changed' ? payload?.id : payload?.session_id ?? payload?.lead_id ?? payload?.id ?? event;
  const comparable = new Set(['session-changed', 'queue-changed', 'settings-changed', 'projects-changed', 'usage-changed', 'team-changed', 'ledger-changed', 'commands-changed', 'models-changed']);
  const relaxed = (event, payload) => event === 'session-changed' && payload && typeof payload === 'object' ? JSON.stringify({ ...payload, updated_at: undefined }) : JSON.stringify(payload);
  // A short fingerprint of a payload (length and a 32-bit FNV-1a): the rows the page hands back stay small, and equal payloads still compare equal.
  const digest = text => {
    const s = text === undefined ? '' : text;
    let h = 2166136261;
    for (let i = 0; i < s.length; i++) { h ^= s.charCodeAt(i); h = Math.imul(h, 16777619); }
    return `${s.length.toString(36)}.${(h >>> 0).toString(36)}`;
  };
  const classify = arg => {
    if (arg && typeof arg === 'object' && typeof arg.event === 'string' && typeof arg.id === 'number' && 'payload' in arg) {
      const row = { event: arg.event, key: keyOf(arg.event, arg.payload), t: clock() };
      if (comparable.has(arg.event)) {
        row.strict = digest(JSON.stringify(arg.payload)); row.relaxed = digest(relaxed(arg.event, arg.payload));
        if (arg.payload && typeof arg.payload === 'object') {
          // which top-level fields differ from the last event of the same key: '' means nothing at all changed
          const id = `${arg.event}|${row.key}`, before = previous.get(id);
          previous.set(id, arg.payload);
          if (before) {
            const names = [];
            for (const name of new Set([...Object.keys(before), ...Object.keys(arg.payload)])) {
              const a = before[name], b = arg.payload[name];
              if (a !== b && JSON.stringify(a) !== JSON.stringify(b)) names.push(name);
            }
            const entry = p.changes[arg.event] || (p.changes[arg.event] = { compared: 0, signatures: {} });
            const signature = names.sort().join(',');
            entry.compared++;
            entry.signatures[signature] = (entry.signatures[signature] || 0) + 1;
          }
        }
      }
      p.msgs.push(row);
    } else if (arg && typeof arg === 'object' && 'message' in arg && typeof arg.index === 'number') {
      // a Channel message (terminal output, a login terminal, ...): no event name; count it and its text
      const body = arg.message;
      p.channel.count++;
      p.channel.bytes += typeof body === 'string' ? body.length : typeof body?.data === 'string' ? body.data.length : (body?.byteLength ?? 0);
    } else if (!(arg && typeof arg === 'object' && arg.end === true && typeof arg.index === 'number')) {
      p.other++; // the answer of an invoke (the end marker of a channel is neither)
    }
  };
  const wrap = original => {
    if (typeof original !== 'function' || original.__prof) return original;
    const wrapped = function (arg) {
      if (p.counting) {
        const t0 = clock();
        try { classify(arg); } catch { /* counting must never break the app */ }
        p.probeMs += clock() - t0;
      }
      return original.apply(this, arguments);
    };
    wrapped.__prof = original;
    return wrapped;
  };
  const callbacks = host.__TAURI_INTERNALS__?.callbacks;
  if (callbacks && typeof callbacks.set === 'function') {
    for (const [id, fn] of [...callbacks]) callbacks.set(id, wrap(fn));
    callbacks.set = function (id, fn) { return Map.prototype.set.call(this, id, wrap(fn)); };
    p.undo.push(() => {
      delete callbacks.set;
      for (const [id, fn] of [...callbacks]) if (fn && fn.__prof) callbacks.set(id, fn.__prof);
    });
  }
  // 3. IPC calls: invoke cannot be replaced, so count the fetch that every invoke makes
  const originalFetch = host.fetch;
  if (typeof originalFetch === 'function') {
    host.fetch = function (input, init) {
      let command = null, bytes = 0;
      const t0 = clock();
      if (p.counting) {
        try {
          const url = new URL(String(input && input.url ? input.url : input), host.location && host.location.href);
          if (url.hostname === 'ipc.localhost' || url.protocol === 'ipc:') {
            command = decodeURIComponent(url.pathname.replace(/^\//, ''));
            const body = init && init.body;
            bytes = typeof body === 'string' ? body.length : (body && body.byteLength) || 0;
          }
        } catch { /* a URL this cannot read is not an ipc call */ }
      }
      const t1 = clock();
      p.probeMs += t1 - t0;
      const result = originalFetch.apply(this, arguments);
      if (command !== null && result && typeof result.finally === 'function') {
        result.finally(() => { const t2 = clock(); if (p.counting) p.calls.push({ command, ms: t2 - t1, bytes }); p.probeMs += clock() - t2; }).catch(() => {});
      }
      return result;
    };
    p.undo.push(() => { host.fetch = originalFetch; });
  }
  return true;
}

/** Stops the probes, puts the page back as it was and returns what was counted; null when nothing is installed (so it is safe to call twice). */
export function finishProbe(host = window) {
  const p = host.__prof;
  if (!p) return null;
  p.counting = false;
  host.clearInterval(p.timer);
  for (const observer of p.observers) { try { observer.disconnect(); } catch { /* already gone */ } }
  for (const undo of p.undo.splice(0)) { try { undo(); } catch { /* the page changed it meanwhile */ } }
  delete host.__prof;
  return { lag: p.lag, msgs: p.msgs, calls: p.calls, longtask: p.longtask, loaf: p.loaf, channel: p.channel, other: p.other, changes: p.changes, probeMs: p.probeMs };
}

// ---- self-test ----

// originalLocation is not wrapped: null is one of its answers.
const impl = { bimodality, frameDistribution, frameReport, composerSummary, eventPhases, selfTimes, messageRates, callRates, metricsDelta, lagReport, formatProfileReport, installProbe, finishProbe, batchSizes };
if (process.argv.includes('--self-test')) {
  const cases = [];
  const test = (name, fn) => cases.push([name, fn]);
  // A function that returns nothing fails by assertion, never by a TypeError further down (red by assertion).
  const must = (value, what) => { assert(value !== null && value !== undefined, `${what} returned nothing`); return value; };
  const { bimodality, frameDistribution, frameReport, composerSummary, eventPhases, selfTimes, messageRates, callRates, metricsDelta, lagReport, formatProfileReport, installProbe, finishProbe, batchSizes } = Object.fromEntries(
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
  test('event phases split a keydown duration into input delay, processing and presentation', () => {
    const entries = [
      { name: 'keydown', start: 100, processingStart: 101, processingEnd: 104, duration: 16 },
      { name: 'keydown', start: 200, processingStart: 202, processingEnd: 210, duration: 24 },
      { name: 'input', start: 100, processingStart: 105, processingEnd: 106, duration: 16 },
      { name: 'keydown', start: 300, duration: 16 },
    ];
    const phases = eventPhases(entries);
    assert.equal(phases.n, 2, 'only keydowns with processing times count');
    assert.equal(phases.input_delay.median, 1.5);
    assert.equal(phases.processing.median, 5.5);
    assert.equal(phases.presentation.median, 13);
    assert.equal(eventPhases([]).n, 0);
  });
  // A small CDP profile: 8 samples. Sample i lasts timeDeltas[i + 1]; the last one lasts the median delta (2000 us).
  const frame = (functionName, url = '', lineNumber = -1, columnNumber = -1) => ({ functionName, scriptId: '1', url, lineNumber, columnNumber });
  const smallProfile = () => ({
    startTime: 0, endTime: 22500,
    nodes: [
      { id: 1, callFrame: frame('(root)'), children: [2, 3, 4, 5, 6] },
      { id: 2, callFrame: frame('render', 'app.js', 10, 2) },
      { id: 3, callFrame: frame('parse', 'app.js', 40, 0) },
      { id: 4, callFrame: frame('(idle)') },
      { id: 5, callFrame: frame('(garbage collector)') },
      { id: 6, callFrame: frame('render', 'app.js', 10, 2) },
    ],
    samples: [2, 6, 3, 4, 4, 4, 5, 2],
    timeDeltas: [500, 2000, 2000, 1000, 4000, 4000, 4000, 1000],
  });
  test('self times rank functions, merge equal locations and split idle, GC and script', () => {
    const r = selfTimes(smallProfile());
    assert.equal(r.totalMs, 20);
    assert.equal(r.idleMs, 12);
    assert.equal(r.gcMs, 1);
    assert.equal(r.programMs, 0);
    assert.equal(r.scriptMs, 7);
    assert.equal(r.busyShare, .4);
    assert.deepEqual(r.entries.map(e => [e.functionName, e.url, e.line, e.column, e.selfMs]), [['render', 'app.js', 11, 3, 6], ['parse', 'app.js', 41, 1, 1]]);
    assert.equal(r.entries[0].share, .3);
  });
  test('a source map finds the original file and line; a script without a map gives null', () => {
    const map = new SourceMap({ version: 3, file: 'app.js', sources: ['src/a.ts'], names: ['go'], mappings: 'AAAAA;AACA' });
    const maps = new Map([['app.js', map]]);
    assert.deepEqual(originalLocation({ url: 'app.js', line: 1, column: 1 }, maps), { file: 'src/a.ts', line: 1, column: 1 });
    assert.deepEqual(originalLocation({ url: 'app.js', line: 2, column: 1 }, maps), { file: 'src/a.ts', line: 2, column: 1 });
    assert.equal(originalLocation({ url: 'other.js', line: 1, column: 1 }, maps), null);
  });
  test('message rates count per second and call a payload equal to the previous one for the same key a no-op', () => {
    const messages = [
      ...['a', 'a', 'b', 'b', 'b'].map(payload => ({ event: 'session-changed', key: 's1', payload })),
      { event: 'session-changed', key: 's2', payload: 'x' },
      ...Array.from({ length: 10 }, () => ({ event: 'transcript-appended', key: 's1' })),
    ];
    const r = messageRates(messages, 2);
    assert.deepEqual(r['session-changed'], { count: 6, per_second: 3, noop: 3, noop_share: .5 });
    assert.deepEqual(r['transcript-appended'], { count: 10, per_second: 5, noop: null, noop_share: null });
  });
  test('call rates give a rate and the duration statistics per command', () => {
    const calls = [...Array.from({ length: 40 }, (_, i) => ({ command: 'sessions_list', ms: i + 1 })), { command: 'session_send', ms: 5 }];
    const r = callRates(calls, 4);
    assert.equal(r.sessions_list.count, 40);
    assert.equal(r.sessions_list.per_second, 10);
    assert.equal(r.sessions_list.p95, 38);
    assert.equal(r.session_send.count, 1);
  });
  test('metrics delta turns two Performance.getMetrics readings into shares of the wall clock', () => {
    const reading = (t, task, script, layout, style, layouts, recalcs, heap, nodes) => ({ metrics: [
      { name: 'Timestamp', value: t }, { name: 'TaskDuration', value: task }, { name: 'ScriptDuration', value: script },
      { name: 'LayoutDuration', value: layout }, { name: 'RecalcStyleDuration', value: style },
      { name: 'LayoutCount', value: layouts }, { name: 'RecalcStyleCount', value: recalcs },
      { name: 'JSHeapUsedSize', value: heap }, { name: 'Nodes', value: nodes }] });
    const d = metricsDelta(reading(100, 10, 6, 1, 1, 50, 60, 20e6, 1000), reading(120, 28, 15, 3, 2, 250, 460, 30e6, 1400));
    assert.equal(d.wall_s, 20);
    assert.equal(d.task_s, 18);
    assert.equal(d.busy_share, .9);
    assert.equal(d.script_share, .45);
    assert.equal(d.layout_share, .1);
    assert.equal(d.style_share, .05);
    assert.deepEqual([d.layouts_per_s, d.style_recalcs_per_s], [10, 20]);
    assert.equal(d.heap_delta_mb, 10 * 1e6 / 1048576);
    assert.equal(d.nodes_delta, 400);
  });
  test('lag report counts the ticks that were 16, 50 and 100 ms late', () => {
    const r = lagReport([0, 1, 2, 15, 16, 40, 50, 99, 100, 300]);
    assert.equal(r.n, 10);
    assert.deepEqual([r.over_16, r.over_50, r.over_100], [6, 4, 2]);
    assert.equal(r.max, 300);
  });
  test('the profile report names the top ten costs with their original place, the busy share and the rates', () => {
    const entries = Array.from({ length: 12 }, (_, i) => ({ functionName: `fn${i}`, url: 'app.js', line: i + 1, column: 1, selfMs: 100 - i, share: (100 - i) / 1000, original: i === 0 ? { file: 'src/a.ts', line: 7, column: 3 } : null }));
    const text = formatProfileReport({
      seconds: 20, busy_share: .93, idle_ms: 1400, gc_ms: 800, program_ms: 1200, entries,
      metrics: { wall_s: 20, task_s: 18, busy_share: .9, script_share: .45, layout_share: .1, style_share: .05, layouts_per_s: 10, style_recalcs_per_s: 20 },
      lag: { n: 100, median: 2, p95: 90, p99: 120, max: 150, over_16: 30, over_50: 12, over_100: 4 },
      messages: { 'session-changed': { count: 600, per_second: 30, noop: 400, noop_share: 2 / 3, noop_share_ignoring_updated_at: .8 } },
      probe: { ms: 120, seconds: 20 },
      calls: { sessions_list: { count: 80, per_second: 4, n: 80, median: 30, p95: 500, p99: 600, max: 700 } },
      channel: { count: 60000, per_second: 3000, bytes: 30000000, bytes_per_s: 1500000 },
      answers: { count: 400, per_second: 20 },
      changes: { 'session-changed': { compared: 1000, signatures: { updated_at: 900, 'state,updated_at': 80, '': 20 } } },
      batches: { windows: 1250, nonempty: 900, raw: { median: 5, p95: 12, max: 30 }, merged: { median: 3, p95: 8, max: 14 } },
    });
    assert(text.includes('Events per 16 ms window (the size of one bridge flush): 900 of 1250 windows hold events'), 'the batch line, with the windows that hold events');
    assert(text.includes('raw median 5, p95 12, max 30') && text.includes('after the bridge merge median 3, p95 8, max 14'), 'its raw and merged statistics');
    assert(text.includes('Changed fields between two `session-changed` events of one session (1000 compared)'), 'the heading of the changed-fields table');
    assert(/\| updated_at \| 900 \| 90% \|/.test(text) && /\| state, updated_at \| 80 \| 8% \|/.test(text), 'a signature with its count and share, the biggest first');
    assert(/\| \(nothing\) \| 20 \| 2% \|/.test(text), 'an event that changed nothing is named');
    assert(text.includes('Events delivered to the window: 30 a second in total'), 'the events of every kind added up (M-R3 asks for this number)');
    assert(text.includes('Answers delivered to invoke callbacks: 20 a second'), 'the completed IPC calls, seen from the callbacks side');
    assert(text.includes('Channel messages') && text.includes('3000') && text.includes('1.5 MB'), 'the channel traffic (terminal output) line');
    assert(/80%/.test(text), 'the no-op share that ignores updated_at');
    assert(text.includes('Probe overhead') && /0\.6%/.test(text), 'the cost of the probe itself, 120 ms in 20 s');
    assert(text.includes('fn0') && text.includes('src/a.ts:7'), 'the first cost with its original place');
    assert(text.includes('fn9') && !text.includes('fn10'), 'ten costs, no more');
    assert(/93(\.0)?%/.test(text), 'the busy share');
    assert(text.includes('session-changed') && /67(\.\d)?%/.test(text), 'a message rate and its no-op share');
    assert(text.includes('sessions_list') && text.includes('over 100 ms'), 'a call rate and the lag counts');
  });
  // A stand-in for the page with the shapes of Tauri 2.12.6's scripts/core.js: `callbacks` is a Map that `registerCallback` fills,
  // `invoke` and `callbacks` are defined with `value` alone (read-only), and every invoke is a fetch to ipc.localhost.
  const fakePage = () => {
    let clockMs = 0, serial = 0;
    const callbacks = new Map(), internals = {}, fetched = [];
    const registerCallback = (callback, once) => {
      const id = ++serial;
      callbacks.set(id, data => { if (once) callbacks.delete(id); return callback && callback(data); });
      return id;
    };
    Object.defineProperty(internals, 'callbacks', { value: callbacks });
    Object.defineProperty(internals, 'invoke', { value: () => Promise.reject(Error('not used')) });
    const page = {
      __TAURI_INTERNALS__: internals,
      performance: { now: () => (clockMs += 0.25) }, // every read costs 0.25 ms, so the probe's own cost must show
      location: { href: 'http://tauri.localhost/' },
      fetch: async input => { fetched.push(String(input)); clockMs += 40; return { ok: true }; },
      setInterval: () => 7, clearInterval: () => {}, // no PerformanceObserver on purpose: the probe goes on without it
    };
    return { page, callbacks, registerCallback, fetched };
  };
  test('the probe counts events and channel messages through the callbacks Map and passes every message on', () => {
    const { page, callbacks, registerCallback } = fakePage();
    const seen = [];
    const listener = registerCallback(data => { seen.push('event'); return 'kept'; });
    const channel = registerCallback(data => { seen.push('channel'); });
    assert.equal(installProbe(page), true);
    const changed = updatedAt => ({ event: 'session-changed', id: 3, payload: { id: 's1', updated_at: updatedAt, state: 'working' } });
    assert.equal(callbacks.get(listener)(changed(1)), 'kept', 'the handler still answers');
    callbacks.get(listener)(changed(2));
    callbacks.get(channel)({ message: { data: 'hello' }, index: 0 });
    callbacks.get(channel)({ message: { data: 'abc' }, index: 1 });
    callbacks.get(channel)({ end: true, index: 2 });
    assert.deepEqual(seen, ['event', 'event', 'channel', 'channel', 'channel'], 'every message reached its handler');
    const data = finishProbe(page);
    assert.deepEqual(data.msgs.map(m => [m.event, m.key]), [['session-changed', 's1'], ['session-changed', 's1']]);
    assert.notEqual(data.msgs[0].strict, data.msgs[1].strict, 'updated_at differs');
    assert.equal(data.msgs[0].relaxed, data.msgs[1].relaxed, 'and nothing else does');
    assert.deepEqual(data.channel, { count: 2, bytes: 8 }, 'two channel messages (the end marker is not one), the text of a PtyChunk counted');
    assert.equal(data.other, 0);
  });
  test('the probe names the fields that changed between two events of the same session', () => {
    const { page, callbacks, registerCallback } = fakePage();
    const listener = registerCallback(() => {});
    assert.equal(installProbe(page), true);
    const send = payload => callbacks.get(listener)({ event: 'session-changed', id: 3, payload });
    const base = { id: 's1', state: 'working', title: 'A', updated_at: 1, usage: { tokens: 10 } };
    send(base); // the first of s1: nothing to compare with
    send({ ...base, updated_at: 2 });
    send({ ...base, updated_at: 3 });
    send({ ...base, updated_at: 3 }); // nothing at all changed
    send({ ...base, updated_at: 4, state: 'waiting_input', usage: { tokens: 20 } });
    send({ id: 's2', state: 'working', title: 'B', updated_at: 1, usage: { tokens: 1 } }); // the first of s2
    callbacks.get(listener)({ event: 'transcript-appended', id: 4, payload: { session_id: 's1', item: { seq: 1 } } });
    const data = finishProbe(page);
    assert(data.changes, 'the probe hands back what changed');
    assert.deepEqual(data.changes['session-changed'], { compared: 4, signatures: { updated_at: 2, '': 1, 'state,updated_at,usage': 1 } });
    assert.equal(data.changes['transcript-appended'], undefined, 'only the kinds that can be compared are compared');
  });
  test('every message row carries the time the window ran its callback, in order', () => {
    const { page, callbacks, registerCallback } = fakePage();
    const listener = registerCallback(() => {});
    assert.equal(installProbe(page), true);
    for (let i = 0; i < 3; i++) callbacks.get(listener)({ event: 'transcript-appended', id: 4, payload: { session_id: 's1', item: { seq: i } } });
    const data = finishProbe(page);
    assert(data.msgs.every(m => typeof m.t === 'number'), 'each row has a time `t`');
    assert(data.msgs.every((m, i) => i === 0 || m.t > data.msgs[i - 1].t), 'and the times rise');
  });
  test('batch sizes count the events in each 16 ms window, raw and after the bridge merges snapshots of the same thing', () => {
    // 0-16 ms: three session-changed of s1, one of s2, two transcript rows; 16-32: one row; 48-64: two queue-changed of s1
    const rows = [
      ...[0, 2, 5].map(t => ({ event: 'session-changed', key: 's1', t })), { event: 'session-changed', key: 's2', t: 6 },
      { event: 'transcript-appended', key: 's1', t: 7 }, { event: 'transcript-appended', key: 's1', t: 9 },
      { event: 'transcript-appended', key: 's1', t: 20 },
      { event: 'queue-changed', key: 's1', t: 50 }, { event: 'queue-changed', key: 's1', t: 55 },
    ];
    const r = batchSizes(rows, 16, 0.064);
    assert.deepEqual([r.windows, r.nonempty], [4, 3], 'four windows in 64 ms, three of them hold events');
    assert.deepEqual(r.raw, { median: 2, p95: 6, max: 6 }, 'raw counts per non-empty window: 6, 1, 2');
    assert.deepEqual(r.merged, { median: 1, p95: 4, max: 4 }, 'after the merge: s1 and s2 once each plus two rows, one row, one queue-changed');
  });
  test('a message row stays small however big the payload is: it carries a fingerprint of the payload, not the payload', () => {
    const { page, callbacks, registerCallback } = fakePage();
    const listener = registerCallback(() => {});
    assert.equal(installProbe(page), true);
    const big = updatedAt => ({ id: 's1', title: 'x'.repeat(5000), updated_at: updatedAt });
    for (const updatedAt of [1, 2, 2]) callbacks.get(listener)({ event: 'session-changed', id: 3, payload: big(updatedAt) });
    const data = finishProbe(page);
    assert(data.msgs.every(row => JSON.stringify(row).length < 200), `rows are small, the first is ${JSON.stringify(data.msgs[0]).length} bytes`);
    // the no-op counts still work on the fingerprints
    const strict = messageRates(data.msgs.map(m => ({ event: m.event, key: m.key, payload: m.strict })), 1);
    const loose = messageRates(data.msgs.map(m => ({ event: m.event, key: m.key, payload: m.relaxed })), 1);
    assert.deepEqual([strict['session-changed'].count, strict['session-changed'].noop], [3, 1], 'only the third equals the one before it');
    assert.equal(loose['session-changed'].noop, 2, 'ignoring updated_at the second and the third do');
  });
  test('callbacks made after the probe started are counted too: an invoke answer is "other", and once still means once', () => {
    const { page, callbacks, registerCallback } = fakePage();
    assert.equal(installProbe(page), true);
    let answered = 0;
    const first = registerCallback(() => { answered++; }, true), second = registerCallback(() => { answered++; }, true);
    callbacks.get(first)({ sessions: [] });
    callbacks.get(second)(undefined);
    assert.equal(answered, 2);
    assert.equal(callbacks.has(first) || callbacks.has(second), false, 'a once callback is gone after it ran');
    assert.equal(finishProbe(page).other, 2);
  });
  test('invoke is left alone (it is read-only in Tauri) and calls are counted at the fetch to the ipc protocol', async () => {
    const { page, fetched } = fakePage();
    const invoke = page.__TAURI_INTERNALS__.invoke;
    assert.equal(installProbe(page), true);
    assert.equal(page.__TAURI_INTERNALS__.invoke, invoke);
    assert.deepEqual(await page.fetch('http://ipc.localhost/sessions_list', { method: 'POST', body: '{"a":1}' }), { ok: true }, 'the answer passes through');
    await page.fetch('http://ipc.localhost/plugin%3Aevent%7Clisten', { method: 'POST', body: new Uint8Array(10) });
    await page.fetch('http://tauri.localhost/assets/index.js');
    assert.equal(fetched.length, 3, 'every fetch reached the network');
    const data = finishProbe(page);
    assert.deepEqual(data.calls.map(c => [c.command, c.bytes]), [['sessions_list', 7], ['plugin:event|listen', 10]], 'two ipc calls, the asset is not one');
    assert(data.calls.every(c => c.ms >= 39 && c.ms < 45), `the duration is the fetch's: ${JSON.stringify(data.calls)}`);
  });
  test('finishing puts the page back: fetch, the Map and every wrapped callback are the originals, and nothing counts any more', async () => {
    const { page, callbacks, registerCallback } = fakePage();
    const originalFetch = page.fetch;
    const id = registerCallback(() => {}), registered = callbacks.get(id);
    assert.equal(installProbe(page), true);
    assert.notEqual(page.fetch, originalFetch, 'fetch is wrapped while the probe runs');
    assert.notEqual(callbacks.get(id), registered, 'so is the listener');
    const late = registerCallback(() => {});
    finishProbe(page);
    assert.equal(page.fetch, originalFetch);
    assert.equal(Object.hasOwn(callbacks, 'set'), false, 'the Map has its own set again');
    assert.equal(callbacks.get(id), registered, 'the listener is the very function that was registered');
    assert.equal(callbacks.get(late).__prof, undefined, 'a callback made during the probe is unwrapped too');
    assert.equal(page.__prof, undefined);
    await page.fetch('http://ipc.localhost/sessions_list');
    assert.equal(page.__prof, undefined, 'a fetch after the end leaves nothing behind');
  });
  test('the probe counts its own cost', () => {
    const { page, callbacks, registerCallback } = fakePage();
    const id = registerCallback(() => {});
    assert.equal(installProbe(page), true);
    for (let i = 0; i < 10; i++) callbacks.get(id)({ event: 'x', id: 1, payload: null });
    assert(finishProbe(page).probeMs > 0, 'ten counted messages cost something');
  });
  test('a floor above its budget is flagged', () => {
    const within = { settings_get: { p95: 4 }, sessions_list: { p95: 9 }, agent: { p95: 41 }, frames: { median: 6.9 }, composer: { fraction: .01 } };
    assert.deepEqual(floorFlags(within), []);
    assert.deepEqual(floorFlags({ ...within, frames: { median: 20 }, composer: { fraction: .3 } }), ['frames', 'composer']);
    assert.deepEqual(floorFlags({ ...within, agent: { p95: 51 } }), ['agent']);
  });

  let failed = 0;
  for (const [name, fn] of cases) {
    try { await fn(); console.log(`PASS ${name}`); } catch (error) { failed++; console.log(`FAIL ${name}: ${String(error.message).split('\n')[0]}`); }
  }
  console.log(failed ? `e2e-profile self-check: ${failed} of ${cases.length} FAILED` : `e2e-profile self-check PASS (${cases.length} cases)`);
  process.exit(failed ? 1 : 0);
}

// ---- command line ----

const env = process.env;
const isMain = Boolean(process.argv[1]) && resolve(process.argv[1]) === fileURLToPath(import.meta.url);
const writeOut = (file, data) => { mkdirSync(dirname(resolve(file)), { recursive: true }); writeFileSync(file, JSON.stringify(data, null, 2)); };

if (isMain && env.MODE === 'frames') {
  assert(env.IN, 'IN=run1.json[,run2.json,...] is required');
  const runs = env.IN.split(',').map(s => s.trim()).filter(Boolean).map(file => {
    const run = JSON.parse(readFileSync(file, 'utf8'));
    return { name: basename(file).replace(/\.json$/, ''), started: run.started ? new Date(run.started).toLocaleString('sv-SE') : null, frames: framesOf(run) };
  });
  const report = frameReport(runs);
  if (env.OUT) writeOut(env.OUT, report);
  console.log(formatFrameReport(report));
  process.exit(0);
}

// ---- floor mode: the idle floor of every budget statistic (needs the E2E app on CDP 9333; --self-test does not run it) ----

const win = p => p.replaceAll('/', '\\');
const sleep = ms => new Promise(r => setTimeout(r, ms));
const TERMINAL_MARKERS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ0123';

/** Raw page CDP as tools/e2e-soak.mjs does it: Runtime.evaluate and Input only; no Network, Runtime or Log domain enabled. */
async function cdpConnection() {
  const port = Number(env.CDP_PORT ?? 9333); // 9333 is the E2E app's; another port only for a stub page under test
  const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
  const target = targets.find(t => t.type === 'page' && /localhost|tauri/.test(t.url));
  assert(target, `isolated E2E page on CDP ${port}`);
  const socket = new WebSocket(target.webSocketDebuggerUrl), pending = new Map();
  let serial = 0;
  await new Promise((resolveOpen, rejectOpen) => { socket.onopen = resolveOpen; socket.onerror = rejectOpen; });
  socket.onmessage = ({ data }) => {
    const answer = JSON.parse(data), task = pending.get(answer.id);
    if (!task) return;
    clearTimeout(task.timer); pending.delete(answer.id);
    if (answer.error) task.reject(Error(JSON.stringify(answer.error))); else task.resolve(answer.result);
  };
  socket.onclose = () => { for (const task of pending.values()) { clearTimeout(task.timer); task.reject(Error('CDP connection closed')); } pending.clear(); };
  const call = (method, params = {}) => new Promise((resolveCall, rejectCall) => {
    const id = ++serial, timer = setTimeout(() => { pending.delete(id); rejectCall(Error(`CDP timed out: ${method}`)); }, 120000);
    pending.set(id, { resolve: resolveCall, reject: rejectCall, timer }); socket.send(JSON.stringify({ id, method, params }));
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

async function floor() {
  assert(env.OUT && env.FAKE && env.FOLDER, 'OUT, FAKE and FOLDER are required');
  assert(/fake[-_]?agent\.exe$/i.test(env.FAKE), 'use the test fake-agent executable');
  const pace = Number(env.PACE_MS ?? 30), streamSeconds = Number(env.STREAM_SECONDS ?? 60);
  const out = { version: 1, mode: 'floor', pace_ms: pace, stream_seconds: streamSeconds, started: Date.now(), errors: [], raw: {}, complete: false };
  const fixtureRoot = join(dirname(fileURLToPath(import.meta.url)), '../fixtures/protocol');
  const recording = name => readFileSync(join(fixtureRoot, name), 'utf8').trim().split('\n').map(JSON.parse);
  const textRows = recording('claude-partial.jsonl'), permissionRows = recording('claude-stream-json-permission.jsonl');
  const toolRows = permissionRows.filter(r => r._dir === 'cli->host' && r.msg?.message?.content?.some?.(b => b.type === 'tool_use' || b.type === 'tool_result'));
  assert.equal(toolRows.length, 2, 'one recorded Write and its result');
  const init = textRows.find(r => r.msg.request?.subtype === 'initialize'), answer = textRows.find(r => r.msg.type === 'control_response');
  const turn = textRows.filter(r => r !== init && r !== answer);
  const toolsAt = turn.findIndex(r => r.msg.type === 'assistant' && r.msg.message?.content?.some(b => b.type === 'text'));
  assert(toolsAt > 0);
  const fixturePath = join(dirname(resolve(env.OUT)), 'floor-turn.jsonl');
  mkdirSync(dirname(fixturePath), { recursive: true });
  writeFileSync(fixturePath, [init, answer, ...turn.slice(0, toolsAt), ...toolRows, ...turn.slice(toolsAt)].map(r => JSON.stringify(r)).join('\n') + '\n');
  let cdp, chat, term;
  const invoke = (command, args = {}) => cdp.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [command, args]);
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
    await cdp.evaluate(text => { const el = [...document.querySelectorAll('[role=dialog] input')].find(e => !e.closest('[data-closing]')); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, text); el.dispatchEvent(new Event('input', { bubbles: true })); }, title);
    await wait(text => [...document.querySelectorAll('.palette-row[aria-selected=true] .palette-text b')].find(e => !e.closest('[data-closing]'))?.textContent === text, title, 'palette target not ready');
    await key('Enter', '\r');
    await wait(text => document.querySelector('section.chat')?.getAttribute('aria-label') === text, title, 'session did not open');
  };
  const idle = id => wait(async sessionId => (await window.__TAURI_INTERNALS__.invoke('sessions_list')).find(s => s.id === sessionId)?.state === 'waiting_input', id, 'the chat did not become idle', 30000);
  try {
    cdp = await cdpConnection();
    await wait(() => !!window.__TAURI_INTERNALS__ && !!document.querySelector('.sidebar'), null, 'app not ready', 60000);
    assert(/[\\/]com\.agentconsole\.e2e[\\/]logs$/.test(await invoke('logs_dir')), 'refusing to change a non-E2E app');
    out.window = await cdp.evaluate(() => ({ visibility: document.visibilityState, focus: document.hasFocus(), dpr: devicePixelRatio, inner: [innerWidth, innerHeight], screen: [screen.width, screen.height] }));
    out.start_session_count = (await invoke('sessions_list')).length;
    const settings = await invoke('settings_get');
    await invoke('settings_set', { patch: { onboarding_done: true, notify_turn_done: false, claude_path: win(env.FAKE), terminal: { ...settings.terminal, gpu: 'off', shell: { kind: 'cmd' }, max_terminals: 4 }, agents_launch: { ...settings.agents_launch, claude: { args: '', env: [['AC_FAKE_FIXTURE', win(fixturePath)], ['AC_FAKE_PACE_MS', String(pace)], ['AC_FAKE_LOOP', '1'], ['AC_FAKE_STAMP', '1']] } } } });
    const project = (await invoke('projects_list')).find(p => p.root_path.toLowerCase() === win(env.FOLDER).toLowerCase()) ?? (await invoke('project_add', { input: { path: win(env.FOLDER), mode: 'folder' } })).find(p => p.root_path.toLowerCase() === win(env.FOLDER).toLowerCase());
    assert(project, 'fake folder project');
    const stamp = Date.now().toString(36);
    chat = await invoke('session_create', { input: { project_id: project.id, mode: 'chat', agent: 'claude', run_setup: null, name: `floor-${stamp}-chat` } });
    term = await invoke('session_create', { input: { project_id: project.id, mode: 'terminal', agent: 'blank', run_setup: null, name: `floor-${stamp}-term` } });
    await open(term.title);
    await wait(() => !!document.querySelector('[data-testid=terminal-slot] .xterm-helper-textarea'), null, 'terminal not ready');
    await open(chat.title);
    await sleep(3000); // the chat's agent is up and idle, nothing streaming

    // 1. the frame cadence of an idle page
    out.raw.raf_idle = await cdp.evaluate(seconds => new Promise(resolveGaps => {
      const gaps = [], end = performance.now() + seconds * 1000;
      let last = null;
      const tick = () => { const now = performance.now(); if (last !== null) gaps.push(now - last); last = now; if (now < end) requestAnimationFrame(tick); else resolveGaps(gaps); };
      requestAnimationFrame(tick);
    }), 10);

    // 2. IPC at idle: both commands at once every 250 ms, as the freeze loop asks
    out.raw.ipc = await cdp.evaluate(async count => {
      const inv = window.__TAURI_INTERNALS__.invoke, settingsGet = [], sessionsList = [];
      const timed = async command => { const t = performance.now(); await inv(command); return performance.now() - t; };
      for (let i = 0; i < count; i++) {
        const tick = performance.now();
        const [a, b] = await Promise.all([timed('settings_get'), timed('sessions_list')]);
        settingsGet.push(a); sessionsList.push(b);
        await new Promise(r => setTimeout(r, Math.max(0, 250 - (performance.now() - tick))));
      }
      return { settings_get: settingsGet, sessions_list: sessionsList };
    }, 100);

    // 3. composer keys at idle: Event Timing with the harness's threshold, 100 trusted keys at 20 a second
    await cdp.evaluate(() => {
      const m = window.__floor = { keys: [], keyRaf: [], entries: [], terminal: [], send: [], frames: [], agent: [], streamSeen: new Set(), started: Date.now() };
      // keyRaf: from each key's timestamp to the next frame callback, the "keydown to rAF" figure the M21 light run quoted
      m.onKey = e => {
        if (e.isTrusted && e.target.matches?.('.composer textarea') && e.key.length === 1 && !e.ctrlKey && !e.altKey && !e.metaKey) {
          m.keys.push(e.timeStamp);
          const t0 = e.timeStamp;
          requestAnimationFrame(() => m.keyRaf.push(Math.max(0, performance.now() - t0)));
        }
      };
      document.addEventListener('keydown', m.onKey, true);
      m.eventObserver = new PerformanceObserver(list => {
        for (const e of list.getEntries()) {
          if (!['keydown', 'input'].includes(e.name) || !e.target?.matches?.('.composer textarea')) continue;
          m.entries.push({ name: e.name, duration: e.duration, start: e.startTime, processingStart: e.processingStart, processingEnd: e.processingEnd, key: m.keys.findLastIndex(t => t <= e.startTime + .1), interaction: e.interactionId });
        }
      });
      m.eventObserver.observe({ type: 'event', durationThreshold: 16 });
      const el = document.querySelector('.composer textarea'); Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(el, ''); el.dispatchEvent(new Event('input', { bubbles: true })); el.focus();
    });
    const typingStart = Date.now(), typed = [];
    for (let i = 0; i < 100; i++) { await sleep(Math.max(0, typingStart + i * 50 - Date.now())); typed.push(key('a', 'a').catch(error => error)); }
    const typingError = (await Promise.all(typed)).find(result => result instanceof Error);
    if (typingError) throw typingError;
    await sleep(500);
    const composerRaw = await cdp.evaluate(() => ({ keys: window.__floor.keys, keyRaf: window.__floor.keyRaf, entries: window.__floor.entries }));
    out.raw.composer = composerRaw;

    // 3b. the control: a bare textarea outside React in the same page, the same trusted keys and the same observer. If it
    // shows the same share of keys at or over 16 ms, that share is the window's own key-to-presentation latency.
    await cdp.evaluate(() => {
      const m = window.__floor;
      const el = document.createElement('textarea');
      el.id = 'floor-control'; el.setAttribute('aria-hidden', 'true');
      el.style.cssText = 'position:fixed;right:8px;bottom:8px;width:200px;height:36px;z-index:2147483647';
      document.body.appendChild(el); el.focus();
      m.control = { keys: [], keyRaf: [], entries: [] };
      m.onControlKey = e => {
        if (e.isTrusted && e.target === el && e.key.length === 1) {
          m.control.keys.push(e.timeStamp);
          const t0 = e.timeStamp;
          requestAnimationFrame(() => m.control.keyRaf.push(Math.max(0, performance.now() - t0)));
        }
      };
      document.addEventListener('keydown', m.onControlKey, true);
      m.controlObserver = new PerformanceObserver(list => {
        for (const e of list.getEntries()) {
          if (!['keydown', 'input'].includes(e.name) || e.target !== el) continue;
          m.control.entries.push({ name: e.name, duration: e.duration, start: e.startTime, processingStart: e.processingStart, processingEnd: e.processingEnd, key: m.control.keys.findLastIndex(t => t <= e.startTime + .1), interaction: e.interactionId });
        }
      });
      m.controlObserver.observe({ type: 'event', durationThreshold: 16 });
    });
    const controlStart = Date.now(), controlTyped = [];
    for (let i = 0; i < 100; i++) { await sleep(Math.max(0, controlStart + i * 50 - Date.now())); controlTyped.push(key('a', 'a').catch(error => error)); }
    const controlError = (await Promise.all(controlTyped)).find(result => result instanceof Error);
    if (controlError) throw controlError;
    await sleep(500);
    const controlRaw = await cdp.evaluate(() => {
      const m = window.__floor;
      m.controlObserver.disconnect(); document.removeEventListener('keydown', m.onControlKey, true);
      document.getElementById('floor-control')?.remove();
      return m.control;
    });
    out.raw.control = controlRaw;

    // 4. Send at idle: 10 clicks, each until the own message row is committed
    for (let i = 0; i < 10; i++) {
      const text = `floor-click-${i}-${Date.now()}`;
      await cdp.evaluate(value => { const el = document.querySelector('.composer textarea'); Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(el, value); el.dispatchEvent(new Event('input', { bubbles: true })); }, text);
      await cdp.evaluate(async value => {
        await new Promise((resolveSend, rejectSend) => {
          let start;
          const committed = () => [...document.querySelectorAll('.tr-row.mine')].some(e => !e.closest('[data-pending-send]') && e.textContent.includes(value));
          const observer = new MutationObserver(() => { if (committed()) { clearTimeout(timer); observer.disconnect(); window.__floor.send.push(performance.now() - start); resolveSend(); } });
          observer.observe(document.querySelector('.chat-body'), { subtree: true, childList: true, characterData: true });
          const timer = setTimeout(() => { observer.disconnect(); rejectSend(Error('sent message missing after 5s')); }, 5000);
          start = performance.now(); document.querySelector('.composer button.send').click();
        });
      }, text);
      await idle(chat.id);
    }

    // 5. the quiet terminal: 30 distinct characters 500 ms apart, each timed from its trusted keydown to its echo
    await open(term.title);
    await cdp.evaluate(() => document.querySelector('[data-testid=terminal-slot] .xterm-helper-textarea').focus());
    const terminalStart = Date.now();
    for (let i = 0; i < 30; i++) {
      await sleep(Math.max(0, terminalStart + i * 500 - Date.now()));
      const marker = TERMINAL_MARKERS[i];
      await cdp.evaluate(char => {
        const m = window.__floor;
        m.pendingTerminal = new Promise((resolveEcho, rejectEcho) => {
          const el = document.querySelector('[data-testid=terminal-slot] .xterm-rows');
          const before = el.textContent.split(char).length;
          const observer = new MutationObserver(() => { if (el.textContent.split(char).length > before) { clearTimeout(timer); observer.disconnect(); const ms = performance.now() - m.terminalStart; m.terminal.push(ms); resolveEcho(ms); } });
          observer.observe(el, { subtree: true, childList: true, characterData: true });
          const timer = setTimeout(() => { observer.disconnect(); rejectEcho(Error('terminal echo missing after 5s')); }, 5000);
          const start = e => { m.terminalStart = e.timeStamp; document.removeEventListener('keydown', start, true); };
          document.addEventListener('keydown', start, true);
        });
      }, marker);
      await key(marker, marker);
      await cdp.evaluate(() => window.__floor.pendingTerminal);
    }
    await open(chat.title);

    // 6. a light stream: one chat, paced deltas, stdout-to-DOM latency of each stamped delta and the frame intervals while it streams
    await cdp.evaluate(([id, seconds]) => {
      const m = window.__floor;
      m.end = Date.now() + seconds * 1000; m.stop = false;
      m.mutations = new MutationObserver(records => {
        const rows = new Set();
        for (const r of records) {
          const target = r.target.nodeType === 3 ? r.target.parentElement : r.target;
          const row = target.closest?.('.tr-row.other'); if (row) rows.add(row);
          for (const node of r.addedNodes) if (node.nodeType === 1) { if (node.matches('.tr-row.other')) rows.add(node); for (const child of node.querySelectorAll('.tr-row.other')) rows.add(child); }
        }
        for (const row of rows) for (const match of (row.isConnected ? row.textContent : '').matchAll(/m21t(\d{13})x(\d+)/g)) {
          const token = `${row.closest('section.chat')?.getAttribute('aria-label')}:${match[0]}`;
          if (Number(match[1]) < m.streamStarted || m.streamSeen.has(token)) continue;
          m.streamSeen.add(token); m.agent.push({ ms: Date.now() - Number(match[1]), written: Number(match[1]), observed: Date.now() });
        }
      });
      m.streamStarted = Date.now();
      m.mutations.observe(document.getElementById('root'), { subtree: true, childList: true, characterData: true });
      let last = null;
      const frame = () => {
        if (m.stop) return;
        const now = performance.now();
        if (document.querySelector('.chat .bub[aria-busy=true]')) { if (last !== null) m.frames.push(now - last); last = now; } else last = null;
        m.raf = requestAnimationFrame(frame);
      }; m.raf = requestAnimationFrame(frame);
      let sentAt = 0, pending = false;
      m.poll = setInterval(async () => {
        if (Date.now() >= m.end || m.stop) { clearInterval(m.poll); m.done = true; return; }
        if (pending) return;
        pending = true;
        try {
          const all = await window.__TAURI_INTERNALS__.invoke('sessions_list');
          if (all.find(s => s.id === id)?.state === 'waiting_input' && Date.now() - sentAt >= 250) {
            sentAt = Date.now();
            await window.__TAURI_INTERNALS__.invoke('session_send', { id, text: 'Go on.', attachments: [], steer: false });
          }
        } finally { pending = false; }
      }, 250);
    }, [chat.id, streamSeconds]);
    await sleep(streamSeconds * 1000 + 1500);
    const streamed = await cdp.evaluate(() => {
      const m = window.__floor; m.stop = true; clearInterval(m.poll); cancelAnimationFrame(m.raf); m.eventObserver.disconnect(); m.mutations.disconnect();
      document.removeEventListener('keydown', m.onKey, true);
      return { frames: m.frames, agent: m.agent, terminal: m.terminal, send: m.send, done: m.done === true };
    });
    Object.assign(out.raw, { frames: streamed.frames, agent: streamed.agent, terminal: streamed.terminal, send: streamed.send });
    out.window_after = await cdp.evaluate(() => ({ visibility: document.visibilityState, focus: document.hasFocus() }));

    out.summary = {
      raf_idle: frameDistribution(out.raw.raf_idle),
      settings_get: statistics(out.raw.ipc.settings_get), sessions_list: statistics(out.raw.ipc.sessions_list),
      composer: composerSummary(composerRaw.keys, composerRaw.entries), composer_phases: eventPhases(composerRaw.entries), composer_key_to_frame: statistics(composerRaw.keyRaf),
      control: composerSummary(controlRaw.keys, controlRaw.entries), control_phases: eventPhases(controlRaw.entries), control_key_to_frame: statistics(controlRaw.keyRaf),
      send: statistics(out.raw.send), terminal: statistics(out.raw.terminal),
      agent: statistics(out.raw.agent.map(v => v.ms)), frames: statistics(out.raw.frames),
      stream_frames: frameDistribution(out.raw.frames),
    };
    out.floor_flags = floorFlags(out.summary);
    out.complete = streamed.done;
    out.finished = Date.now();
    writeOut(env.OUT, out);
    console.log(JSON.stringify({ window: out.window, summary: { ...out.summary, raf_idle: out.summary.raf_idle.statistics, stream_frames: undefined }, floor_flags: out.floor_flags, complete: out.complete }));
    if (!out.complete || out.errors.length) process.exitCode = 1;
  } catch (error) {
    out.errors.push(String(error.stack ?? error)); writeOut(env.OUT, out); throw error;
  } finally {
    cdp ??= await cdpConnection().catch(() => null);
    if (cdp) {
      await cdp.evaluate(() => { const m = window.__floor; if (!m) return; m.stop = true; clearInterval(m.poll); cancelAnimationFrame(m.raf); m.eventObserver?.disconnect(); m.mutations?.disconnect(); document.removeEventListener('keydown', m.onKey, true); }).catch(e => out.errors.push(`cleanup observers: ${e.message}`));
      if (chat) await invoke('session_sleep', { id: chat.id }).catch(e => out.errors.push(`cleanup chat: ${e.message}`));
      if (term) await invoke('pty_kill', { id: term.id }).catch(e => out.errors.push(`cleanup terminal: ${e.message}`));
      for (const session of [chat, term]) if (session) await invoke('session_delete', { id: session.id, deleteBranch: false }).catch(e => out.errors.push(`cleanup record: ${e.message}`));
      out.end_session_count = (await invoke('sessions_list').catch(e => { out.errors.push(`cleanup list: ${e.message}`); return []; })).length;
      if (out.end_session_count !== out.start_session_count) out.errors.push('cleanup session count differs from starting profile');
      await cdp.close();
    } else out.errors.push('cleanup: CDP unavailable; stop the owned E2E process tree');
    out.cleaned = out.errors.every(e => !e.startsWith('cleanup')); writeOut(env.OUT, out);
    if (!out.cleaned) process.exitCode = 1;
  }
}

// ---- profile mode: a CPU profile of the window under the freeze load (needs a running freeze soak; --self-test does not run it) ----

/**
 * Attach to the E2E app while `tools/e2e-soak.mjs MODE=freeze` runs its load, AT seconds after the load began (the page keeps
 * `window.__freeze.started`), and record SECONDS of: the CPU profile, Performance.getMetrics, the lateness of a 4 ms timer,
 * long tasks and long animation frames, the window messages by event name (with the no-op share) and the IPC calls by
 * command. The run is a diagnosis: it is never one of the judged baseline runs.
 */
async function profile() {
  assert(env.OUT, 'OUT is required');
  const at = Number(env.AT ?? 60), seconds = Number(env.SECONDS ?? 20), waitS = Number(env.WAIT_S ?? 420);
  assert(at >= 0 && seconds > 0 && seconds <= 60, 'AT >= 0 and 0 < SECONDS <= 60');
  const out = { version: 1, mode: 'profile', at_s: at, seconds, errors: [], complete: false };
  // 1. wait for the load, through short connections: nothing stays attached while the harness measures
  const waitUntil = Date.now() + waitS * 1000;
  let startedAt = null;
  while (Date.now() < waitUntil) {
    try {
      const probe = await cdpConnection();
      startedAt = await probe.evaluate(() => window.__freeze?.started ?? null).finally(() => probe.close());
    } catch (error) { out.errors.push(`wait: ${error.message}`); }
    if (startedAt !== null) break;
    await sleep(3000);
  }
  assert(startedAt !== null, `no freeze load began within ${waitS} s (window.__freeze.started is missing)`);
  while (Date.now() - startedAt < at * 1000) await sleep(Math.min(2000, at * 1000 - (Date.now() - startedAt)));
  const cdp = await cdpConnection();
  try {
    out.load_second = (Date.now() - startedAt) / 1000;
    out.window = await cdp.evaluate(() => ({ visibility: document.visibilityState, focus: document.hasFocus(), dpr: devicePixelRatio, inner: [innerWidth, innerHeight] }));
    // 2. the probes of the page
    await cdp.evaluate(installProbe);
    // 3. the capture
    await cdp.call('Performance.enable');
    await cdp.call('Profiler.enable');
    await cdp.call('Profiler.setSamplingInterval', { interval: 200 });
    const before = await cdp.call('Performance.getMetrics');
    out.captured_at = Date.now();
    await cdp.call('Profiler.start');
    await sleep(seconds * 1000);
    // The counters first, and on disk before anything else: the counts run of 02/12 03:00 lost its CDP connection while the profile was
    // being stopped, and the counts went with it.
    const page = await cdp.evaluate(finishProbe);
    const strict = messageRates(page.msgs.map(m => ({ event: m.event, key: m.key, payload: m.strict })), seconds);
    const loose = messageRates(page.msgs.map(m => ({ event: m.event, key: m.key, payload: m.relaxed })), seconds);
    for (const event of Object.keys(strict)) strict[event].noop_share_ignoring_updated_at = loose[event]?.noop_share ?? null;
    const counted = {
      lag: lagReport(page.lag), messages: strict, calls: callRates(page.calls, seconds),
      channel: { count: page.channel.count, per_second: page.channel.count / seconds, bytes: page.channel.bytes, bytes_per_s: page.channel.bytes / seconds },
      answers: { count: page.other, per_second: page.other / seconds },
      changes: page.changes,
      batches: batchSizes(page.msgs, 16, seconds),
      probe: { ms: page.probeMs, seconds },
      long_tasks: page.longtask.length, long_animation_frames: page.loaf.length,
      slowest_frames: [...page.loaf].sort((a, b) => b.duration - a.duration).slice(0, 5),
    };
    out.counted = counted;
    out.raw = { page_messages: page.msgs.length, loaf: page.loaf.slice(0, 200), longtask: page.longtask.slice(0, 200) };
    writeOut(env.OUT, out); // complete is still false: the CPU profile is not in yet
    console.log(formatProfileReport({ seconds, entries: [], ...counted }));
    const { profile: cpu } = await cdp.call('Profiler.stop');
    const after = await cdp.call('Performance.getMetrics');
    await cdp.call('Profiler.disable');
    await cdp.call('Performance.disable');
    // 4. the analysis
    const times = selfTimes(cpu);
    const maps = new Map();
    if (env.MAP_DIR) {
      for (const entry of times.entries.slice(0, 30)) {
        if (maps.has(entry.url) || !entry.url) continue;
        try {
          const file = join(env.MAP_DIR, new URL(entry.url).pathname + '.map');
          if (existsSync(file)) maps.set(entry.url, new SourceMap(JSON.parse(readFileSync(file, 'utf8'))));
        } catch { /* a url that is not a file of the build */ }
      }
    }
    const entries = times.entries.slice(0, 30).map(entry => ({ ...entry, original: originalLocation(entry, maps) }));
    out.report = {
      seconds, busy_share: times.busyShare, idle_ms: times.idleMs, gc_ms: times.gcMs, program_ms: times.programMs, script_ms: times.scriptMs, samples: times.samples,
      entries, metrics: metricsDelta(before, after), ...counted,
    };
    out.profile = cpu;
    out.complete = true;
    writeOut(env.OUT, out);
    console.log(formatProfileReport(out.report));
  } catch (error) {
    out.errors.push(String(error.stack ?? error)); writeOut(env.OUT, out); throw error;
  } finally {
    await cdp.evaluate(finishProbe).catch(() => {}); // a no-op when the capture already finished the probe; puts the page back after an error
    await cdp.close();
  }
}

if (isMain && env.MODE === 'profile') {
  await profile();
  process.exit(process.exitCode ?? 0);
}

if (isMain && env.MODE === 'floor') {
  await floor();
  process.exit(process.exitCode ?? 0);
}

if (isMain && !process.argv.includes('--self-test')) {
  console.error('usage: node tools/e2e-profile.mjs --self-test | MODE=frames IN=run.json[,run.json] [OUT=f.json] | MODE=floor OUT=f.json FAKE=fake-agent.exe FOLDER=<empty folder>');
  process.exit(2);
}
