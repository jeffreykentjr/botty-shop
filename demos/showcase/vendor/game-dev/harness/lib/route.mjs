// gd-route: drive a scripted or bot route through window.__game and record telemetry.

import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { launch, withGamePage, withQuery } from "./browser.mjs";
import { act, advance, bot, input, shoot, snapshot } from "./drive.mjs";
import { choiceCount } from "../src/legal.mjs";
import { decodePng, normalizePng } from "./png.mjs";
import { diffImages } from "./diff.mjs";
import { agreement, firstMinute, wordsOnScreen } from "./firstminute.mjs";
import { frameProblems, frameStats, slices } from "./stats.mjs";

export const ROUTE_VERSION = 1;
export const MOTION_MIN = 0.001;      // changed-pixel fraction that counts as visible feedback
export const MOTION_TOLERANCE = 8;    // per-channel difference (0-255) below which a pixel is unchanged
export const FEEDBACK_WINDOW_MS = 100;

export function loadRoute(path) {
  const route = JSON.parse(readFileSync(path, "utf8"));
  if (route.version !== ROUTE_VERSION) throw new Error(`${path}: unsupported route version ${route.version}`);
  if (!Array.isArray(route.steps)) throw new Error(`${path}: steps must be a list`);
  return route;
}

const round = (n) => Math.round(n * 1000) / 1000;
const pad = (n) => String(n).padStart(3, "0");

const startRecorder = (page) => page.evaluate(() => {
  const raf = window.requestAnimationFrame.bind(window);
  const record = { frames: [], marks: [], on: true };
  let last = performance.now();
  const loop = (t) => { if (!record.on) return; record.frames.push(t - last); last = t; raf(loop); };
  window.__gdFrames = record;
  // Resolve on the first frame: a step that blocks before the recorder has a frame time would hide its hitch.
  return new Promise((started) => raf((t) => { last = t; raf(loop); started(); }));
});
const markStep = (page) => page.evaluate(() => { window.__gdFrames.marks.push(window.__gdFrames.frames.length); });
const stopRecorder = (page) => page.evaluate(() => { window.__gdFrames.on = false; return { frames: window.__gdFrames.frames, marks: window.__gdFrames.marks }; });

/**
 * @param {object} options url, route, out, frames, profile, worstMs, p95Ms, firstMinute (thresholds object or true),
 *                         gapMs, maxIdleMs, seed, viewport, readyMs, browserArgs, softwareGL
 * @returns {{ ok: boolean, record: object, problems: string[] }}
 */
export async function runRoute({ url, route, out, frames = false, profile = false, worstMs, p95Ms, firstMinute: fm = null,
  gapMs, maxIdleMs = 10000, seed, viewport, readyMs = 15000, browserArgs = [], softwareGL = false, motionMin = MOTION_MIN,
  motionTolerance = MOTION_TOLERANCE, feedbackWindowMs = FEEDBACK_WINDOW_MS }) {
  if (frames && profile) throw new Error("--frames needs the fixed clock and --profile the real clock; run them as two routes");
  mkdirSync(out, { recursive: true });
  if (frames) mkdirSync(join(out, "frames"), { recursive: true });
  const mode = profile ? "real" : (route.clock ?? "fixed");
  const useSeed = seed ?? route.seed ?? 1;
  const gap = gapMs ?? route.gap_ms ?? FEEDBACK_WINDOW_MS;
  const size = viewport ?? route.viewport ?? [1280, 800];
  const target = withQuery(url, { ...route.query, clock: mode, seed: useSeed });
  const problems = [];
  const browser = await launch({ args: browserArgs, softwareGL });
  let record;
  try {
    record = await withGamePage(browser, target, { viewport: size, readyMs }, async (page, context) => {
      let snap = await snapshot(page);
      if (snap.mode !== mode) problems.push(`the page runs the ${snap.mode} clock, the route needs ${mode}`);
      const start = { at_ms: snap.at_ms, key: snap.key, legal_count: snap.legal.length, prompt: snap.guidance?.prompt ?? null,
        hotspot: snap.guidance?.hotspot ?? null, words: wordsOnScreen(snap), agreement: agreement(snap),
        draw_calls: snap.draw_calls, programs: snap.programs, ready_ms: context.ready_ms };
      const steps = [];
      const tension = [];
      const accepted = [];
      let ended = null;
      let pendingIdle = 0;
      let unsettled = null; // a step whose prompt check waits for the game to accept input again
      const settle = () => {
        if (unsettled && (snap.legal.length || snap.over)) { unsettled.agreement = agreement(snap); unsettled = null; }
      };
      if (profile) await startRecorder(page);

      const waitForLegal = async () => {
        // The game accepts nothing: wait, and count it as idle time.
        let waited = 0;
        while (!snap.legal.length && !snap.over && !snap.halted && waited < maxIdleMs) {
          const slice = mode === "fixed" ? snap.step_ms : 50;
          await advance(page, slice, mode);
          waited += slice;
          snap = await snapshot(page);
        }
        return waited;
      };

      const doAction = async (kind, payload, expect) => {
        pendingIdle += await waitForLegal();
        settle();
        if (snap.halted) return false;
        const i = steps.length;
        const before = snap;
        const row = { i, kind, at_ms: before.at_ms, idle_ms: round(pendingIdle), legal_before: choiceCount(before.legal),
          guided: Boolean(before.guidance?.expects), programs_before: before.programs };
        pendingIdle = 0;
        let beforeImage = null;
        if (frames) {
          const png = await shoot(page, (raw) => normalizePng(raw, "frame"));
          row.frame_before = `frames/${pad(i)}-before.png`;
          writeFileSync(join(out, row.frame_before), png);
          beforeImage = decodePng(png);
        }
        if (profile) await markStep(page);
        if (kind === "act") {
          row.action = payload;
          const result = await act(page, payload);
          row.ok = result.ok;
          if (!result.ok) row.reason = result.reason;
        } else {
          row.input = payload;
          const event = await input(page, payload);
          row.action = event?.action ?? null;
          row.ok = event?.result === "accepted";
          if (!row.ok) row.reason = event?.reason ?? "input produced no action";
        }
        // Advance the gap. With --frames, step one tick at a time until the picture changes.
        let elapsed = 0;
        if (frames && row.ok) {
          row.feedback_ms = null;
          row.feedback_window_ms = feedbackWindowMs;
          let png = null;
          while (elapsed < feedbackWindowMs - 1e-6) {
            await advance(page, before.step_ms, mode);
            elapsed += before.step_ms;
            png = await shoot(page, (raw) => normalizePng(raw, "frame"));
            const change = diffImages(beforeImage, decodePng(png), { tolerance: motionTolerance });
            row.changed_fraction = Math.round(change.fraction * 1e6) / 1e6;
            if (change.fraction >= motionMin) { row.feedback_ms = round(elapsed); break; }
          }
          row.frame_after = `frames/${pad(i)}-after.png`;
          writeFileSync(join(out, row.frame_after), png);
        }
        if (gap > elapsed) await advance(page, gap - elapsed, mode);
        snap = await snapshot(page);
        Object.assign(row, { key: snap.key, legal_count: snap.legal.length, prompt: snap.guidance?.prompt ?? null,
          hotspot: snap.guidance?.hotspot ?? null, expects: snap.guidance?.expects ?? null, agreement: [],
          draw_calls: snap.draw_calls, programs: snap.programs });
        // Check the prompt once input is open again, so a short lock after an action is not a stale prompt.
        unsettled = row;
        settle();
        steps.push(row);
        if (row.ok) { accepted.push(row.action); if (typeof snap.tension === "number") tension.push(snap.tension); }
        const want = expect ?? "accepted";
        if ((row.ok ? "accepted" : "refused") !== want) {
          problems.push(`step ${i}: ${JSON.stringify(row.action ?? row.input)} was ${row.ok ? "accepted" : `refused (${row.reason})`}, expected ${want}`);
        }
        return !snap.halted;
      };

      outer: for (const [index, step] of route.steps.entries()) {
        if (snap.halted) break;
        if (step.act) {
          if (!await doAction("act", step.act, step.expect)) break;
        } else if (step.input) {
          if (!await doAction("input", step.input, step.expect)) break;
        } else if (step.advance_ms !== undefined) {
          await advance(page, step.advance_ms, mode);
          pendingIdle += step.advance_ms;
          snap = await snapshot(page);
        } else if (step.bot) {
          const policy = bot(step.bot, useSeed);
          for (let n = 0; n < (step.count ?? 50); n += 1) {
            pendingIdle += await waitForLegal();
            if (snap.halted) break outer;
            // A point drawn from a $range template may fall where the game's isLegal says no
            // (a pond in the field): draw again, up to 8 times.
            let choice = policy(snap);
            for (let tries = 0; choice && tries < 8 && !(await page.evaluate((a) => window.__game.isLegal?.(a) ?? true, choice)); tries += 1) choice = policy(snap);
            if (!choice) { ended = snap.over ? "over" : "no legal action"; break; }
            if (!await doAction("act", choice)) break outer;
          }
        } else if (step.checkpoint !== undefined) {
          await page.evaluate((label) => { window.__game.trace.checkpoint(label); }, String(step.checkpoint));
        } else {
          problems.push(`route step ${index}: needs act, input, advance_ms, bot or checkpoint`);
        }
      }

      await waitForLegal();
      settle();
      snap = await snapshot(page);
      const trace = await page.evaluate(() => window.__game.trace.export());
      writeFileSync(join(out, "trace.json"), `${trace}\n`);
      const trace0 = JSON.parse(trace);
      const result = { version: 1, url: target, seed: useSeed, clock: mode, viewport: size, gap_ms: gap,
        route: route.name ?? null, level: trace0.level ?? null, start, steps, end: { at_ms: snap.at_ms, key: snap.key, over: snap.over, is_win: snap.is_win,
          is_loss: snap.is_loss, score: snap.score, ended }, errors: context.errors };
      if (snap.halted) {
        result.violation = snap.halted;
        writeFileSync(join(out, "failing-trace.json"), `${trace}\n`);
        problems.push(`invariant ${snap.halted.id} failed at event ${snap.halted.i}: ${snap.halted.message} (trace saved to ${join(out, "failing-trace.json")})`);
      }
      for (const error of context.errors) {
        if (!snap.halted || !error.includes("[harness] invariant")) problems.push(`page error: ${error}`);
      }
      if (profile) {
        const recorded = await stopRecorder(page);
        result.frame_ms = recorded.frames.map((value) => Math.round(value * 100) / 100);
        result.frame_stats = frameStats(recorded.frames, recorded.marks, steps, worstMs ?? 50);
        problems.push(...frameProblems(result.frame_stats, { worstMs, p95Ms }));
      }
      if (tension.length) {
        // A run row (CONTRACTS.md section e) for bot-metrics and the critic.
        result.run_row = { policy: route.policy ?? route.steps.find((step) => step.bot)?.bot ?? "recorded", seed: useSeed,
          context: trace0.level ?? route.name ?? "route", initial: start.key, at: accepted.length,
          ending: snap.is_win ? "win" : snap.is_loss ? "loss" : "timeout", values: { score: snap.score ?? 0 },
          actions: accepted, slices: slices(tension, 10) };
        writeFileSync(join(out, "run-row.json"), `${JSON.stringify(result.run_row)}\n`);
      }
      return result;
    });
  } finally {
    await browser.close();
  }
  if (fm) {
    record.first_minute = firstMinute(record, fm === true ? {} : fm);
    problems.push(...record.first_minute.problems.map((problem) => `first minute: ${problem}`));
  }
  record.ok = problems.length === 0;
  record.problems = problems;
  writeFileSync(join(out, "record.json"), `${JSON.stringify(record, null, 1)}\n`);
  return { ok: record.ok, record, problems };
}

/** Replay a saved trace in a fresh page. expect "same": it reproduces exactly. expect "clean": no invariant fires. */
export async function replayTrace({ url, trace, expect = "same", viewport = [1280, 800], readyMs = 15000, browserArgs = [], softwareGL = false }) {
  const recorded = typeof trace === "string" ? JSON.parse(trace) : trace;
  const target = withQuery(url, { clock: "fixed", seed: recorded.seed, level: recorded.level ?? undefined });
  const browser = await launch({ args: browserArgs, softwareGL });
  try {
    return await withGamePage(browser, target, { viewport, readyMs }, async (page) => {
      const result = await page.evaluate((json) => window.__game.trace.replay(json), JSON.stringify(recorded));
      const problems = [];
      if (expect === "same" && !result.ok) problems.push(`replay diverged at event ${result.firstDivergence}`);
      if (expect === "clean") for (const v of result.violations) problems.push(`invariant ${v.id} fired at event ${v.i}: ${v.message}`);
      return { ...result, ok: problems.length === 0, reproduced: result.ok, expect, problems };
    });
  } finally {
    await browser.close();
  }
}
