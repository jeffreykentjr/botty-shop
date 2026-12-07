// gd-telemetry: assemble the telemetry file the critic's claim verifier reads (CONTRACTS.md section g)
// from what the other commands already write: run rows, gd-route records and gd-capture sidecars.

import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";

export const TELEMETRY_VERSION = 1;
export const STUCK_MS = 5000; // (default) a gap this long with no decision and no consequence is a stuck interval

const seconds = (ms) => Math.round(ms) / 1000;

function actionCounts(actions = []) {
  const counts = {};
  for (const action of actions) {
    const kind = typeof action === "string" ? action : action?.type ?? "";
    counts[kind] = (counts[kind] ?? 0) + 1;
  }
  return counts;
}

function gaps(times, endMs, stuckMs) {
  const marks = [...new Set([0, ...times, endMs])].filter(Number.isFinite).sort((a, b) => a - b);
  const out = [];
  for (let i = 1; i < marks.length; i += 1) {
    if (marks[i] - marks[i - 1] >= stuckMs) out.push({ from_s: seconds(marks[i - 1]), to_s: seconds(marks[i]) });
  }
  return out;
}

/** A run row with its `telemetry` object filled from the row's own `timeline` and `resources`. */
export function runTelemetry(row, { stuckMs = STUCK_MS } = {}) {
  const telemetry = { ...(row.telemetry ?? {}) };
  telemetry.action_counts ??= actionCounts(row.actions);
  const timeline = row.timeline;
  if (timeline && Number.isFinite(timeline.end_ms)) {
    telemetry.duration_s ??= seconds(timeline.end_ms);
    telemetry.stuck_intervals ??= gaps([...(timeline.decisions ?? []), ...(timeline.effects ?? [])], timeline.end_ms, stuckMs);
    if (telemetry.time_to_first_success_s === undefined && timeline.effects?.length) {
      telemetry.time_to_first_success_s = seconds(timeline.effects[0]);
    }
  }
  if (row.resources && telemetry.resource_curves === undefined) {
    telemetry.resource_curves = Object.fromEntries(Object.entries(row.resources).map(([name, r]) => [name, r.curve ?? []]));
  }
  const { timeline: _t, resources: _r, ...rest } = row;
  return { ...rest, telemetry };
}

/** One browser-driven run from a gd-route record.json. */
export function routeRun(record, { stuckMs = STUCK_MS } = {}) {
  const accepted = record.steps.filter((step) => step.ok);
  // Without game.tension() gd-route writes no run_row. The fallback still meets contract (e):
  // context as gd-route names it (trace level, then route name), no invented score, and flat
  // 0.5 slices marked as unmeasured so the tension lens can tell them from a measured curve.
  const row = record.run_row ?? {
    policy: "recorded", seed: record.seed, context: record.level ?? record.route ?? "route", initial: record.start?.key ?? "",
    at: accepted.length, ending: record.end?.is_win ? "win" : record.end?.is_loss ? "loss" : "timeout",
    values: Number.isFinite(record.end?.score) ? { score: record.end.score } : {}, actions: accepted.map((step) => step.action),
    slices: Array(10).fill(0.5),
  };
  const telemetry = {
    duration_s: seconds(record.end?.at_ms ?? 0),
    stuck_intervals: record.steps.filter((step) => (step.idle_ms ?? 0) >= stuckMs)
      .map((step) => ({ from_s: seconds(step.at_ms - step.idle_ms), to_s: seconds(step.at_ms) })),
    action_counts: actionCounts(row.actions),
  };
  if (!record.run_row) telemetry.slices_measured = false;
  if (accepted.length) telemetry.time_to_first_input_s = seconds(accepted[0].at_ms);
  if (record.frame_stats?.worst_ms > 0) telemetry.min_fps = Math.round(1000 / record.frame_stats.worst_ms);
  return { ...row, telemetry };
}

const intersects = (rect, viewport) => rect[0] < viewport[0] && rect[1] < viewport[1] && rect[0] + rect[2] > 0 && rect[1] + rect[3] > 0;

/** One shot row from a gd-capture sidecar. `painted` is the names of the UI rows drawn inside the viewport. */
export function shotRow(sidecar) {
  const scene = sidecar.scene ?? {};
  const viewport = sidecar.viewport ?? scene.viewport;
  const ui = scene.ui ?? [];
  const row = { id: sidecar.name ?? sidecar.shot, viewport, ui };
  if (Array.isArray(scene.ax)) {
    row.ax = scene.ax;
    row.painted = ui.filter((item) => item.name && (!viewport || intersects(item.rect, viewport))).map((item) => item.name);
  }
  return row;
}

function readRows(path) {
  const text = readFileSync(path, "utf8").trim();
  if (!text) return [];
  if (text.startsWith("[")) return JSON.parse(text);
  return text.split("\n").filter((line) => line.trim()).map((line) => JSON.parse(line));
}

/**
 * @param {object} inputs runs: run-row files (JSON array or JSON Lines); routes: gd-route output directories;
 *                        shots: gd-capture output directories; measurements: files holding a list of measurement rows
 */
export function assemble({ runs = [], routes = [], shots = [], measurements = [], build = null, stuckMs = STUCK_MS } = {}) {
  const out = { version: TELEMETRY_VERSION, build, runs: [], shots: [], measurements: [] };
  for (const path of runs) for (const row of readRows(path)) out.runs.push(runTelemetry(row, { stuckMs }));
  let worst = 0;
  for (const dir of routes) {
    const record = JSON.parse(readFileSync(statSync(dir).isDirectory() ? join(dir, "record.json") : dir, "utf8"));
    out.runs.push(routeRun(record, { stuckMs }));
    worst = Math.max(worst, record.frame_stats?.worst_ms ?? 0);
  }
  if (worst > 0) out.perf = { min_fps: Math.round(1000 / worst), worst_frame_ms: worst };
  for (const dir of shots) {
    const manifest = JSON.parse(readFileSync(join(dir, "manifest.json"), "utf8"));
    for (const capture of manifest.captures) {
      out.shots.push(shotRow(JSON.parse(readFileSync(join(dir, capture.report), "utf8"))));
    }
  }
  for (const path of measurements) out.measurements.push(...JSON.parse(readFileSync(path, "utf8")));
  return out;
}

export const listDirs = (root) => readdirSync(root).map((name) => join(root, name)).filter((path) => statSync(path).isDirectory());
