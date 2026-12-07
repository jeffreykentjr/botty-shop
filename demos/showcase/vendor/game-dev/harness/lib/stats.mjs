// Frame-time statistics and hitch attribution for gd-route --profile.

export function percentile(sorted, q) {
  if (!sorted.length) return 0;
  return sorted[Math.min(sorted.length - 1, Math.floor(q * (sorted.length - 1)))];
}

const round = (n) => Math.round(n * 100) / 100;

/**
 * @param {number[]} frames     frame intervals in ms, in order
 * @param {number[]} marks      marks[i] is the frame index at which step i began
 * @param {object[]} steps      route steps carrying programs and draw_calls
 * @param {number} hitchMs      a frame longer than this is a hitch
 */
export function frameStats(frames, marks = [], steps = [], hitchMs = 50) {
  const sorted = [...frames].sort((a, b) => a - b);
  const hitches = [];
  frames.forEach((value, frame) => {
    if (value <= hitchMs) return;
    let step = -1;
    for (let i = 0; i < marks.length; i += 1) if (marks[i] <= frame) step = i;
    const row = { frame, ms: round(value), step };
    if (step >= 0 && steps[step]) {
      const before = step > 0 ? steps[step - 1]?.programs : steps[step].programs_before;
      row.action = steps[step].action ?? null;
      row.programs = steps[step].programs ?? null;
      row.programs_delta = (steps[step].programs ?? 0) - (before ?? steps[step].programs ?? 0);
      row.cause = row.programs_delta > 0 ? "shader program compiled during this step" : "no new program; look at this step's work";
    }
    hitches.push(row);
  });
  return {
    frames: frames.length,
    median_ms: round(percentile(sorted, 0.5)),
    p95_ms: round(percentile(sorted, 0.95)),
    worst_ms: round(sorted.length ? sorted[sorted.length - 1] : 0),
    hitch_ms: hitchMs,
    hitches,
  };
}

/** Problems for the frame budget; empty when the route is inside it. */
export function frameProblems(stats, { worstMs, p95Ms } = {}) {
  const problems = [];
  if (worstMs !== undefined && stats.worst_ms > worstMs) {
    const worst = [...stats.hitches].sort((a, b) => b.ms - a.ms)[0];
    const where = worst && worst.step >= 0 ? ` at step ${worst.step} (${worst.cause})` : "";
    problems.push(`worst frame ${stats.worst_ms} ms, limit ${worstMs} ms${where}`);
  }
  if (p95Ms !== undefined && stats.p95_ms > p95Ms) problems.push(`p95 frame ${stats.p95_ms} ms, limit ${p95Ms} ms`);
  if ((worstMs !== undefined || p95Ms !== undefined) && stats.frames === 0) problems.push("no frames were recorded");
  return problems;
}

/** Resample a series to exactly n values by averaging equal slices; values are clamped to [0, 1]. */
export function slices(series, n = 10) {
  if (!series.length) return Array(n).fill(0);
  const out = [];
  for (let i = 0; i < n; i += 1) {
    const from = Math.floor((i * series.length) / n);
    const to = Math.max(from + 1, Math.floor(((i + 1) * series.length) / n));
    const part = series.slice(from, Math.min(to, series.length));
    const use = part.length ? part : [series[series.length - 1]];
    const mean = use.reduce((sum, value) => sum + value, 0) / use.length;
    out.push(Math.round(Math.min(1, Math.max(0, mean)) * 1000) / 1000);
  }
  return out;
}
