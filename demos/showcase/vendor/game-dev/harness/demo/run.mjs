#!/usr/bin/env node
// Runs the whole kit against the demo game: captures, determinism, the pixel and UI
// graders, a route with frames, the first-minute checks, an invariant route, a frame
// budget route and a diff against a baseline capture; then, on the Phaser demo, the
// scene report, continuous actions, render on demand and a repeatable clip.
//
//   node demo/run.mjs --variant good    every check passes, exit 0
//   node demo/run.mjs --variant bad     every check fails, exit 1

import { mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { parseArgs } from "node:util";
import { KIT, grade } from "../lib/cli.mjs";
import { serveStatic } from "../lib/browser.mjs";
import { capture, loadShots } from "../lib/capture.mjs";
import { loadRoute, replayTrace, runRoute } from "../lib/route.mjs";
import { diffDirs } from "../lib/diff.mjs";
import { PHASER_CHECKS, phaserChecks } from "./phaser/checks.mjs";

export const CHECKS = ["determinism", "luma", "chroma", "overlap", "contrast", "motion", "first-minute", "invariants", "frame-budget", "diff",
  ...PHASER_CHECKS];

/**
 * @returns {{ ok: boolean, checks: Array<{ name: string, ok: boolean, detail: string }> }}
 */
export async function runDemo({ variant = "good", out = join(KIT, "out", variant), log = () => {} } = {}) {
  if (!["good", "bad"].includes(variant)) throw new Error("--variant takes good or bad");
  rmSync(out, { recursive: true, force: true });
  mkdirSync(out, { recursive: true });
  const server = await serveStatic(KIT);
  const page = `${server.url}/demo/${variant === "good" ? "index.html" : "bad.html"}`;
  const checks = [];
  const add = (name, ok, detail) => { checks.push({ name, ok, detail }); log(`${ok ? "pass" : "FAIL"}  ${name.padEnd(13)} ${detail}`); };
  const firstLine = (text) => text.trim().split("\n").filter((line) => line.startsWith("FAIL"))[0] ?? text.trim().split("\n").pop();
  try {
    // 1. Captures, each in an isolated page, twice.
    const shots = join(out, "shots");
    const captured = await capture({ url: page, spec: loadShots(join(KIT, "demo", "shots.json")), out: shots });
    const differing = captured.problems.filter((problem) => problem.includes("differs from capture 1"));
    const other = captured.problems.filter((problem) => !differing.includes(problem));
    add("determinism", differing.length === 0 && other.length === 0,
      differing.length ? `${differing.length} of ${captured.captures.length} captures differ between two isolated runs`
        : other.length ? other[0] : `${captured.captures.length} captures identical across two isolated runs`);

    // 2. Graders over the captures.
    const spec = join(KIT, "demo", "grade.json");
    for (const [name, args] of [["luma", ["luma", shots, "--spec", spec]], ["chroma", ["chroma", shots, "--spec", spec]],
      ["overlap", ["overlap", shots]], ["contrast", ["contrast", shots]]]) {
      const result = grade(args);
      writeFileSync(join(out, `${name}.txt`), result.stdout + result.stderr);
      add(name, result.ok, firstLine(result.stdout || result.stderr));
    }

    // 3. A route with frames: motion and the first minute.
    const routeDir = join(out, "route");
    // The bad route leaves out the random sparkle, which would count as motion.
    const routeUrl = variant === "good" ? page : `${server.url}/demo/index.html?bad=late,wordy,stale,lock`;
    const route = await runRoute({ url: routeUrl, route: loadRoute(join(KIT, "demo", variant === "good" ? "route.json" : "route-bad.json")),
      out: routeDir, frames: true, firstMinute: true });
    const motion = grade(["motion", routeDir]);
    writeFileSync(join(out, "motion.txt"), motion.stdout + motion.stderr);
    add("motion", motion.ok, firstLine(motion.stdout || motion.stderr));
    const minute = route.record.first_minute;
    add("first-minute", minute.ok && route.ok, minute.ok && !route.ok ? route.problems[0]
      : minute.ok ? `first input ${minute.metrics.time_to_first_input_ms} ms, ${minute.metrics.words_before_first_action} words, feedback ${minute.metrics.feedback_ms_worst} ms, decision ${minute.metrics.time_to_first_decision_ms} ms, idle ${minute.metrics.longest_idle_ms} ms`
        : `${minute.problems.length} problem(s): ${minute.problems[0]}`);

    // 4. Invariants: a bot route must finish clean; the bad variant leaks water.
    const botDir = join(out, "bot");
    const botUrl = variant === "good" ? page : `${server.url}/demo/index.html?bad=leak`;
    const botRoute = variant === "good" ? { version: 1, name: "bot-random", steps: [{ bot: "random", count: 40 }] }
      : { version: 1, name: "leak", steps: [{ act: { type: "release" } }, { act: { type: "release" } }, { act: { type: "hold" } }] };
    const botRun = await runRoute({ url: botUrl, route: botRoute, out: botDir });
    let detail = botRun.ok ? `${botRun.record.steps.length} bot steps, no invariant fired, ended ${botRun.record.end.key}` : botRun.problems[0];
    let invariantsOk = botRun.ok;
    if (botRun.record.violation) {
      // The failing trace is a regression test: it must reproduce.
      const replay = await replayTrace({ url: botUrl, trace: readFileSync(join(botDir, "failing-trace.json"), "utf8"), expect: "same" });
      detail += replay.ok ? "; the saved trace reproduces it" : "; the saved trace does not reproduce it";
    } else if (botRun.ok) {
      const replay = await replayTrace({ url: botUrl, trace: readFileSync(join(botDir, "trace.json"), "utf8"), expect: "same" });
      invariantsOk = replay.ok;
      detail += replay.ok ? "; replay matches" : `; replay diverged at event ${replay.firstDivergence}`;
    }
    add("invariants", invariantsOk, detail);

    // 5. Frame budget on the real clock. The bad variant burns 400 ms on each release.
    const perfDir = join(out, "perf");
    const perfUrl = variant === "good" ? page : `${server.url}/demo/index.html?bad=hitch`;
    const perf = await runRoute({ url: perfUrl, route: { version: 1, name: "perf", steps: [{ act: { type: "release" } }, { act: { type: "hold" } }, { advance_ms: 300 }] },
      out: perfDir, profile: true, worstMs: 250 });
    const stats = perf.record.frame_stats;
    add("frame-budget", perf.ok, perf.ok ? `${stats.frames} frames, median ${stats.median_ms} ms, worst ${stats.worst_ms} ms (limit 250 ms)` : perf.problems[0]);

    // 6. gd-diff: the good page against itself is clean; the bad page against the good page is not.
    const baseline = join(out, "baseline");
    const basePage = `${server.url}/demo/index.html`;
    const small = { spec: loadShots(join(KIT, "demo", "shots.json")), viewports: [[1280, 800]], textScales: [1], repeat: 1 };
    await capture({ url: basePage, out: baseline, ...small });
    const candidate = join(out, "candidate");
    await capture({ url: page, out: candidate, ...small });
    const diff = diffDirs(baseline, candidate, { out: join(out, "diff") });
    add("diff", diff.ok, diff.ok ? `${diff.compared} shots match the baseline` : `${diff.failed} of ${diff.compared} shots differ from the baseline`);

    // 7. The engine-neutral checks on a Phaser 4 page: scene report, continuous actions, render on demand, clip.
    await phaserChecks({ server, variant, out: join(out, "phaser"), add });
  } finally {
    await server.close();
  }
  const ok = checks.every((check) => check.ok);
  writeFileSync(join(out, "summary.json"), `${JSON.stringify({ variant, ok, checks }, null, 1)}\n`);
  return { ok, checks, out };
}

if (process.argv[1] && resolve(process.argv[1]) === resolve(new URL(import.meta.url).pathname)) {
  const { values } = parseArgs({ options: { variant: { type: "string", default: "good" }, out: { type: "string" } } });
  runDemo({ variant: values.variant, out: values.out ? resolve(values.out) : undefined, log: (line) => process.stdout.write(`${line}\n`) })
    .then((result) => {
      const failed = result.checks.filter((check) => !check.ok).length;
      process.stdout.write(`${values.variant}: ${result.checks.length - failed} of ${result.checks.length} checks pass -> ${result.out}\n`);
      process.exitCode = result.ok ? 0 : 1;
    }, (error) => { process.stderr.write(`${error?.stack ?? error}\n`); process.exitCode = 2; });
}
