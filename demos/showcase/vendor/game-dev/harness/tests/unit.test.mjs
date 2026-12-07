// Unit tests that need no browser: RNG streams, the engine clock, installHarness on a
// fake window, PNG and diff code, the first-minute checker and the offline commands.

import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { deflateSync } from "node:zlib";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { createClock, createStreams, installHarness, invariant, parseColor, streamSeed, STEP_MS } from "../src/install.mjs";
import * as rules from "../demo/rules.mjs";
import { decodePng, encodePng, normalizePng, toRgb } from "../lib/png.mjs";
import { diffDirs, diffImages } from "../lib/diff.mjs";
import { agreement, firstMinute, wordsOnScreen } from "../lib/firstminute.mjs";
import { frameProblems, frameStats, slices } from "../lib/stats.mjs";
import { bot } from "../lib/drive.mjs";
import { captureName, jobs, VIEWPORTS } from "../lib/capture.mjs";
import { KIT } from "../lib/cli.mjs";

const fixture = (...parts) => join(KIT, "fixtures", ...parts);
const run = (script, ...args) => spawnSync(process.execPath, [join(KIT, "bin", script), ...args], { encoding: "utf8" });

/** A stand-in for window with real-looking timing globals. */
function fakeWindow(search = "") {
  let wall = 1000;
  return {
    location: { search },
    performance: { now: () => (wall += 7) },
    Date,
    Math: Object.create(Math),
    requestAnimationFrame: () => { throw new Error("real requestAnimationFrame was called"); },
    cancelAnimationFrame: () => {},
    setTimeout: () => { throw new Error("real setTimeout was called"); },
    clearTimeout: () => {},
    setInterval: () => { throw new Error("real setInterval was called"); },
    clearInterval: () => {},
    console: { error: () => {} },
    innerWidth: 1280,
    innerHeight: 800,
  };
}

/** The demo rules behind the adapter a game gives installHarness. */
function demoGame({ leak = false } = {}) {
  const game = {
    s: null, steps: 0, renders: 0, level: "lower-field-01",
    state: () => ({ ...game.s, key: rules.key(game.s), is_win: rules.isWin(game.s), is_loss: rules.isLoss(game.s) }),
    legalActions: () => rules.actions(game.s),
    act(action) {
      if (leak && action.type === "release") { game.s = { ...game.s, turn: game.s.turn + 1, water: game.s.water - 3, delivered: game.s.delivered + 3 }; return; }
      game.s = rules.apply(game.s, action);
    },
    step: () => { game.steps += 1; },
    render: () => { game.renders += 1; },
    reset: (seed, level) => { game.s = rules.initial(level, seed); },
    sceneReport: () => ({ ui: [] }),
  };
  game.invariants = [invariant.nonNegative(game, "water"), invariant.finiteState(game),
    invariant.noDeadEnd(game, () => rules.isWin(game.s) || rules.isLoss(game.s))];
  return game;
}

function installed(search = "?clock=fixed&seed=7", options = {}, gameOptions = {}) {
  const target = fakeWindow(search);
  const game = demoGame(gameOptions);
  const harness = installHarness(game, { target, ...options });
  game.reset(harness.seed, game.level);
  return { target, game, harness };
}

test("rng: streams are seeded, named and independent", () => {
  const a = createStreams(7), b = createStreams(7);
  const sim = [a("sim")(), a("sim")(), a("sim")()];
  b("fx")(); b("fx")(); b("content")();           // drawing fx and content must not move sim
  assert.deepEqual([b("sim")(), b("sim")(), b("sim")()], sim);
  assert.notEqual(createStreams(7)("sim")(), createStreams(7)("fx")());
  assert.notEqual(createStreams(7)("sim")(), createStreams(8)("sim")());
  for (const value of sim) assert.ok(value >= 0 && value < 1);
  assert.equal(streamSeed(7, "sim"), streamSeed(7, "sim"));
  a.reset();
  assert.deepEqual([a("sim")(), a("sim")(), a("sim")()], sim);
});

test("rng: a stream is roughly uniform", () => {
  const next = createStreams(123)("sim");
  const buckets = Array(10).fill(0);
  for (let i = 0; i < 20000; i += 1) buckets[Math.floor(next() * 10)] += 1;
  for (const count of buckets) assert.ok(count > 1800 && count < 2200, `bucket ${count}`);
});

test("clock: fixed mode patches performance.now, Date, requestAnimationFrame and timers", () => {
  const target = fakeWindow();
  const calls = [];
  const clock = createClock({ mode: "fixed", target, step: () => calls.push("step"), render: () => calls.push("render") });
  assert.equal(clock.now(), 0);
  assert.equal(target.performance.now(), 0);
  assert.equal(target.Date.now(), Date.UTC(2000, 0, 1));
  assert.equal(new target.Date().getTime(), Date.UTC(2000, 0, 1));
  assert.equal(new target.Date(5).getTime(), 5);

  target.requestAnimationFrame((t) => calls.push(`raf@${t.toFixed(1)}`));
  const cancelled = target.requestAnimationFrame(() => calls.push("cancelled"));
  target.cancelAnimationFrame(cancelled);
  target.setTimeout(() => calls.push("timeout"), 30);
  const interval = target.setInterval(() => calls.push("tick"), 20);
  const dropped = target.setTimeout(() => calls.push("dropped"), 10);
  target.clearTimeout(dropped);

  assert.equal(clock.advance(50), 3);           // three 16.67 ms steps cover 50 ms
  assert.deepEqual(calls, ["step", "tick", "timeout", "step", "tick", "step", "raf@50.0", "render"]); // timers due in a tick fire before its step, earliest first
  assert.ok(Math.abs(target.performance.now() - 50) < 1e-9);
  assert.equal(target.Date.now(), Date.UTC(2000, 0, 1) + 50);
  target.clearInterval(interval);
  calls.length = 0;
  clock.advance(100);
  assert.deepEqual(calls.filter((c) => c === "tick"), []);
  assert.equal(calls.filter((c) => c === "step").length, 6);
  assert.equal(calls.filter((c) => c === "render").length, 1);

  assert.throws(() => clock.advance(-1), RangeError);
  clock.uninstall();
  assert.ok(target.performance.now() > 1000, "uninstall restores the real clock");
});

test("clock: a game with only a requestAnimationFrame loop gets one frame per step", () => {
  const target = fakeWindow();
  const clock = createClock({ mode: "fixed", target });
  const times = [];
  const loop = (t) => { times.push(Math.round(t)); target.requestAnimationFrame(loop); };
  target.requestAnimationFrame(loop);
  clock.advance(STEP_MS * 3);
  assert.deepEqual(times, [17, 33, 50]);
});

test("clock: real mode leaves the page alone and refuses advance", () => {
  const target = fakeWindow();
  const before = target.setTimeout;
  const clock = createClock({ mode: "real", target });
  assert.equal(target.setTimeout, before);
  assert.throws(() => clock.advance(16), /fixed clock/);
  assert.equal(clock.mode, "real");
});

test("clock: the real loop clamps a long frame at 250 ms", () => {
  let wall = 0;
  const queue = [];
  const target = { performance: { now: () => wall }, requestAnimationFrame: (cb) => queue.push(cb), cancelAnimationFrame: () => {}, Date };
  let steps = 0;
  const clock = createClock({ mode: "real", target, step: () => { steps += 1; } });
  clock.start();
  queue.shift()();              // first frame, no time passed
  wall += 5000;                 // a five second stall
  queue.shift()();
  assert.ok(steps === 14 || steps === 15, `catch-up is capped at the 250 ms clamp, ran ${steps} steps`);
  clock.stop();
});

test("install: reads seed, clock and text scale from the URL and exposes the contract", () => {
  const { target, harness } = installed("?clock=fixed&seed=42&text=2");
  assert.equal(target.__game, harness);
  assert.equal(harness.seed, 42);
  assert.equal(harness.clock.mode, "fixed");
  assert.equal(harness.textScale, 2);
  for (const name of ["state", "legalActions", "act", "sceneReport", "rng"]) assert.equal(typeof harness[name], "function");
  assert.ok(harness.ready instanceof Promise);
  assert.ok(Array.isArray(harness.invariants) && Array.isArray(harness.trace.events));
  assert.equal(installed("").harness.clock.mode, "real");
  assert.equal(installed("").harness.seed, 1);
  assert.throws(() => installHarness({}, { target: fakeWindow() }), /game.state must be a function/);
});

test("install: act returns ok and key, logs refusals with a reason, and runs the game's input path", async () => {
  const { harness } = installed();
  await harness.ready;
  assert.deepEqual(harness.legalActions(), [{ type: "hold" }, { type: "release" }]);
  const accepted = harness.act({ type: "release" });
  assert.deepEqual(accepted, { ok: true, key: "t1|w1|d3|r7" });
  const refused = harness.act({ type: "release" });
  assert.equal(refused.ok, false);
  assert.equal(refused.reason, "needs 3 water");
  assert.equal(refused.key, "t1|w1|d3|r7");
  const kinds = harness.trace.events.map((event) => [event.kind, event.result ?? event.label]);
  assert.deepEqual(kinds, [["checkpoint", "start"], ["action", "accepted"], ["action", "refused"]]);
  assert.equal(harness.trace.events[2].reason, "needs 3 water");
  assert.equal(harness.halted, null, "a refusal is not a violation");
  const exported = JSON.parse(harness.trace.export());
  assert.deepEqual(Object.keys(exported), ["version", "build", "seed", "level", "events"]);
  assert.equal(exported.version, 1);
  assert.equal(exported.seed, 7);
  assert.equal(exported.level, "lower-field-01");
});

test("install: clock.advance steps the game, renders once and stamps events with engine time", async () => {
  const { game, harness } = installed();
  await harness.ready;
  const renders = game.renders;
  harness.clock.advance(1200);
  assert.equal(game.steps, 72);
  assert.equal(game.renders, renders + 1);
  harness.act({ type: "release" });
  assert.equal(harness.trace.events.at(-1).at_ms, 1200);
});

test("install: a failing invariant halts the run and dumps the trace", async () => {
  const failures = [];
  const { target, harness } = installed("?clock=fixed&seed=7", { checkLegality: false, onViolation: (f) => failures.push(f) }, { leak: true });
  await harness.ready;
  harness.act({ type: "release" });                 // water 4 -> 1
  assert.equal(harness.halted, null);
  const result = harness.act({ type: "release" });  // water 1 -> -2
  assert.equal(result.ok, true);
  assert.equal(harness.halted.id, "water-non-negative");
  assert.equal(harness.halted.message, "water=-2");
  const last = harness.trace.events.at(-1);
  assert.deepEqual([last.kind, last.id, last.message], ["violation", "water-non-negative", "water=-2"]);
  assert.equal(failures.length, 1);
  assert.equal(target.__gameFailure.id, "water-non-negative");
  assert.equal(JSON.parse(target.__gameFailure.trace).events.length, 4);
  const after = harness.act({ type: "hold" });
  assert.deepEqual([after.ok, after.reason], [false, "halted by water-non-negative"]);
  assert.equal(harness.clock.advance(100), 0, "the clock stops with the run");
});

test("install: accepting an action outside legalActions is a violation", async () => {
  const { harness } = installed("?clock=fixed&seed=7", {}, { leak: true });
  await harness.ready;
  harness.act({ type: "release" });
  harness.act({ type: "release" });
  assert.equal(harness.halted.id, "accepted-illegal-action");
});

test("install: invariants also run after clock.advance", async () => {
  const { game, harness } = installed();
  await harness.ready;
  game.step = () => { game.s = { ...game.s, water: -1 }; };
  const again = installHarness(game, { target: fakeWindow("?clock=fixed") });
  again.clock.advance(STEP_MS);
  assert.equal(again.halted.id, "water-non-negative");
});

test("trace: a recorded run replays to the same keys, and a changed rule diverges", async () => {
  const { harness } = installed();
  await harness.ready;
  for (const type of ["release", "hold", "release", "hold"]) { harness.clock.advance(500); harness.act({ type }); }
  harness.trace.checkpoint("end");
  const json = harness.trace.export();

  const fresh = installed("?clock=fixed&seed=99");   // replay takes the seed from the trace
  await fresh.harness.ready;
  const same = await fresh.harness.trace.replay(json);
  assert.deepEqual(same, { ok: true, violations: [] });
  assert.equal(fresh.harness.trace.export(), json, "the replayed trace is byte-identical");

  const changed = JSON.parse(json);
  changed.events[2].key = "t2|w9|d3|r0";
  const diverged = await fresh.harness.trace.replay(JSON.stringify(changed));
  assert.equal(diverged.ok, false);
  assert.equal(diverged.firstDivergence, 2);
  await assert.rejects(fresh.harness.trace.replay(JSON.stringify({ version: 2, events: [] })), /unsupported trace version/);
});

test("trace: a failing trace reproduces its violation, and stops reproducing once the bug is fixed", async () => {
  const broken = installed("?clock=fixed&seed=7", {}, { leak: true });
  await broken.harness.ready;
  broken.harness.act({ type: "release" });
  broken.harness.act({ type: "release" });
  const failing = broken.target.__gameFailure.trace;

  const again = installed("?clock=fixed&seed=7", {}, { leak: true });
  await again.harness.ready;
  const reproduced = await again.harness.trace.replay(failing);
  assert.equal(reproduced.ok, true);
  assert.deepEqual(reproduced.violations.map((v) => v.id), ["accepted-illegal-action"]);

  const fixed = installed("?clock=fixed&seed=7");
  await fixed.harness.ready;
  const clean = await fixed.harness.trace.replay(failing);
  assert.deepEqual(clean.violations, []);
  assert.equal(clean.ok, false, "the recorded run no longer happens");
});

test("install: sceneReport fills the contract fields and reads a three.js renderer", () => {
  const target = fakeWindow("?clock=fixed");
  const game = demoGame();
  game.sceneReport = () => ({ ui: [{ id: "hud", rect: [0, 0, 10, 10], opaque: true, diegetic: "non-diegetic" }] });
  game.renderer = { info: { render: { calls: 212, triangles: 148000 }, programs: Array(9).fill({}) } };
  game.reset(1, game.level);
  const report = installHarness(game, { target }).sceneReport();
  assert.deepEqual([report.version, report.viewport, report.draw_calls, report.triangles, report.programs], [1, [1280, 800], 212, 148000, 9]);
  assert.deepEqual([report.materials, report.entities, report.ui.length, report.text_scale], [[], [], 1, 1]);
});

test("install: seedMathRandom makes Math.random repeat", () => {
  const draw = () => { const target = fakeWindow("?seed=5"); const game = demoGame(); game.reset(5, game.level); installHarness(game, { target, seedMathRandom: true }); return [target.Math.random(), target.Math.random()]; };
  assert.deepEqual(draw(), draw());
});

test("install: in fixed mode an unseeded Math.random or getRandomValues call is a violation, every run", () => {
  for (const call of [(t) => t.Math.random(), (t) => t.crypto.getRandomValues(new Uint32Array(2))]) {
    const target = fakeWindow("?clock=fixed&seed=3");
    target.crypto = { getRandomValues: () => { throw new Error("real crypto was called"); } };
    const game = demoGame();
    const harness = installHarness(game, { target });
    game.reset(harness.seed, game.level);
    call(target);
    assert.equal(harness.halted?.id, "unseeded-random");
    assert.equal(harness.trace.events.filter((e) => e.kind === "violation").length, 1);
  }
  // seeded draws: two installs produce the same values, and real mode is left alone
  const draws = () => { const t = fakeWindow("?clock=fixed&seed=3"); const g = demoGame(); g.reset(3, g.level); installHarness(g, { target: t }); return [t.Math.random(), t.Math.random()]; };
  assert.deepEqual(draws(), draws());
  const real = fakeWindow("?seed=3");
  const before = real.Math.random;
  const g = demoGame();
  g.reset(3, g.level);
  installHarness(g, { target: real });
  assert.equal(real.Math.random, before);
});

test("rules: the demo rules meet the adapter contract", () => {
  let s = rules.initial("lower-field-01", 7);
  const frozen = JSON.stringify(s);
  const next = rules.apply(s, { type: "hold" });
  assert.equal(JSON.stringify(s), frozen, "apply never mutates");
  assert.deepEqual(JSON.parse(JSON.stringify(next)), next);
  assert.throws(() => rules.apply(rules.apply(s, { type: "release" }), { type: "release" }), RangeError);
  const random = createStreams(3)("bot");
  for (let i = 0; i < 100 && rules.actions(s).length; i += 1) s = rules.apply(s, rules.actions(s)[Math.floor(random() * rules.actions(s).length)]);
  assert.equal(rules.actions(s).length, 0);
  assert.ok(rules.isWin(s) !== rules.isLoss(s));
});

test("png: every filter type decodes, and captures normalise to filter 0", () => {
  const width = 5, height = 4, channels = 4;
  const data = Buffer.alloc(width * height * channels);
  for (let i = 0; i < data.length; i += 1) data[i] = (i * 37 + 11) & 0xff;
  const paeth = (a, b, c) => { const p = a + b - c, pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c); return pa <= pb && pa <= pc ? a : pb <= pc ? b : c; };
  const stride = width * channels;
  const raw = Buffer.alloc(height * (stride + 1));
  for (let y = 0; y < height; y += 1) {
    const filter = [1, 2, 3, 4][y];
    raw[y * (stride + 1)] = filter;
    for (let x = 0; x < stride; x += 1) {
      const left = x >= channels ? data[y * stride + x - channels] : 0;
      const up = y ? data[(y - 1) * stride + x] : 0;
      const corner = y && x >= channels ? data[(y - 1) * stride + x - channels] : 0;
      const predicted = [0, left, up, (left + up) >> 1, paeth(left, up, corner)][filter];
      raw[y * (stride + 1) + 1 + x] = (data[y * stride + x] - predicted) & 0xff;
    }
  }
  const plain = encodePng({ width, height, channels, data });
  // Swap the IDAT of a filter-0 file for the filtered raster: same header, same CRC routine.
  const filtered = Buffer.concat([plain.subarray(0, 33), pngChunk("IDAT", deflateSync(raw)), pngChunk("IEND", Buffer.alloc(0))]);
  assert.deepEqual(decodePng(filtered).data, data);
  assert.deepEqual(decodePng(plain).data, data);
  const normal = decodePng(normalizePng(filtered));
  assert.equal(normal.channels, 3);
  assert.deepEqual(normal.data, toRgb({ width, height, channels, data }).data);
  assert.deepEqual(normalizePng(filtered), normalizePng(plain), "identical pixels encode to identical bytes");
  assert.throws(() => decodePng(Buffer.from("not a png")), /invalid PNG signature/);
});

function pngChunk(kind, data) {
  // encodePng is the only writer in the kit, so borrow its chunk framing through a 1x1 image.
  const head = Buffer.alloc(8);
  head.writeUInt32BE(data.length, 0);
  head.write(kind, 4, "latin1");
  const crcTable = pngChunk.table ??= Array.from({ length: 256 }, (_, n) => { let c = n; for (let k = 0; k < 8; k += 1) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
  let crc = 0xffffffff;
  for (const byte of Buffer.concat([head.subarray(4), data])) crc = crcTable[(crc ^ byte) & 0xff] ^ (crc >>> 8);
  const tail = Buffer.alloc(4);
  tail.writeUInt32BE((crc ^ 0xffffffff) >>> 0, 0);
  return Buffer.concat([head, data, tail]);
}

test("diff: counts changed pixels, honours tolerance and reports the changed box", () => {
  const image = (fill) => ({ width: 10, height: 10, channels: 3, data: Buffer.alloc(300, fill) });
  const a = image(100), b = image(100);
  assert.equal(diffImages(a, b).changed, 0);
  b.data[3 * (2 * 10 + 4)] = 105;                   // pixel (4, 2) red +5
  b.data[3 * (7 * 10 + 6) + 1] = 200;               // pixel (6, 7) green +100
  const exact = diffImages(a, b);
  assert.deepEqual([exact.changed, exact.fraction, exact.max_delta, exact.bbox], [2, 0.02, 100, [4, 2, 3, 6]]);
  assert.equal(diffImages(a, b, { tolerance: 8 }).changed, 1);
  assert.equal(diffImages(a, { width: 5, height: 10, channels: 3, data: Buffer.alloc(150) }).size_mismatch, true);
});

test("gd-diff: passes on an identical set and fails on the changed fixture", () => {
  const same = run("gd-diff.mjs", "--baseline", fixture("diff", "baseline"), "--candidate", fixture("diff", "same"));
  assert.equal(same.status, 0, same.stdout + same.stderr);
  const out = mkdtempSync(join(tmpdir(), "gd-diff-"));
  try {
    const changed = run("gd-diff.mjs", "--baseline", fixture("diff", "baseline"), "--candidate", fixture("diff", "changed"), "--out", out);
    assert.equal(changed.status, 1);
    assert.match(changed.stdout, /DIFF gate\.png {2}48 of 2560 pixels differ \(1\.8750%\)/);
    const picture = decodePng(readFileSync(join(out, "gate.png")));
    assert.equal(picture.width, 64);
    assert.equal(run("gd-diff.mjs", "--baseline", fixture("diff", "baseline"), "--candidate", fixture("diff", "changed"), "--max-fraction", "0.02").status, 0);
    assert.equal(run("gd-diff.mjs", "--baseline", fixture("diff", "baseline"), "--candidate", out).status, 1, "a diff picture is not the baseline");
  } finally {
    rmSync(out, { recursive: true, force: true });
  }
  assert.equal(run("gd-diff.mjs", "--baseline", fixture("diff", "baseline")).status, 2);
  assert.equal(run("gd-diff.mjs", "--baseline", fixture("diff", "baseline"), "--candidate", fixture("records")).status, 1, "an empty set never passes");
  assert.equal(diffDirs(fixture("diff", "baseline"), fixture("diff", "same")).compared, 1);
});

test("first minute: the good record passes every limit", () => {
  const result = firstMinute(JSON.parse(readFileSync(fixture("records", "good.json"), "utf8")));
  assert.deepEqual(result.problems, []);
  assert.equal(result.ok, true);
  assert.deepEqual(result.metrics, {
    time_to_first_input_ms: 0, words_before_first_action: 21, feedback_ms_worst: 16.667, feedback_steps_measured: 7,
    time_to_first_decision_ms: 400, agreement_problems: 0, longest_idle_ms: 0, steps: 8,
  });
  assert.equal(run("gd-first-minute.mjs", "--record", fixture("records", "good.json")).status, 0);
  const strict = run("gd-first-minute.mjs", "--record", fixture("records", "good.json"), "--words", "10", "--feedback-ms", "10");
  assert.equal(strict.status, 1);
  assert.match(strict.stdout, /21 words on screen before the first action, limit 10/);
  assert.match(strict.stdout, /feedback after 16\.667 ms, limit 10 ms/);
});

test("first minute: the known-bad record fails words, feedback, decision, agreement and idle", () => {
  const result = firstMinute(JSON.parse(readFileSync(fixture("records", "bad.json"), "utf8")));
  assert.equal(result.ok, false);
  const text = result.problems.join("\n");
  assert.match(text, /97 words on screen before the first action, limit 40/);
  assert.match(text, /no visible change within 100 ms/);
  assert.match(text, /no unprompted choice between two or more actions was reached/);
  assert.match(text, /stale prompt/);
  assert.match(text, /longest idle gap 5900 ms, limit 5000 ms/);
  assert.equal(run("gd-first-minute.mjs", "--record", fixture("records", "bad.json")).status, 1);
});

test("first minute: prompt, hotspot and action must agree", () => {
  const release = { type: "release" };
  const ui = [
    { id: "prompt", text: "Press Release to water the field." },
    { id: "btn-release", text: "Release", action: "release", highlight: true },
    { id: "btn-hold", text: "Hold", action: "hold" },
  ];
  const guide = { prompt: "Press Release to water the field.", hotspot: "btn-release", expects: release };
  assert.deepEqual(agreement({ guidance: guide, legal: [{ type: "hold" }, release], ui }), []);
  assert.deepEqual(agreement({ guidance: null, legal: [], ui }), []);
  assert.match(agreement({ guidance: guide, legal: [{ type: "hold" }], ui })[0], /stale prompt/);
  assert.match(agreement({ guidance: { ...guide, hotspot: "btn-hold" }, legal: [release], ui }).join("\n"), /btn-hold is not highlighted[\s\S]*triggers hold, the prompt asks for release[\s\S]*does not name the highlighted control "Hold"/);
  assert.match(agreement({ guidance: guide, legal: [release], ui: ui.slice(1) })[0], /is not on screen/);
  assert.match(agreement({ guidance: { ...guide, hotspot: null }, legal: [release], ui })[0], /no hotspot is highlighted/);
  assert.equal(wordsOnScreen({ ui, guidance: guide }), 8);
  assert.equal(wordsOnScreen({ ui: [], guidance: guide }), 6);
});

test("stats: frame percentiles, hitch attribution and the budget", () => {
  const frames = [16.7, 16.7, 16.6, 120, 16.7, 16.8, 16.7, 16.7, 16.7, 16.7];
  const steps = [{ action: { type: "hold" }, programs_before: 9, programs: 9 }, { action: { type: "release" }, programs: 10 }];
  const stats = frameStats(frames, [0, 3], steps, 50);
  assert.deepEqual([stats.frames, stats.median_ms, stats.worst_ms, stats.hitches.length], [10, 16.7, 120, 1]);
  assert.deepEqual([stats.hitches[0].step, stats.hitches[0].programs_delta, stats.hitches[0].cause], [1, 1, "shader program compiled during this step"]);
  assert.deepEqual(frameProblems(stats, { worstMs: 150, p95Ms: 130 }), []);
  assert.match(frameProblems(stats, { worstMs: 50 })[0], /worst frame 120 ms, limit 50 ms at step 1 \(shader program compiled/);
  assert.match(frameProblems(stats, { p95Ms: 16.7 })[0], /p95 frame/);
  assert.deepEqual(frameProblems(frameStats([], [], [], 50), { worstMs: 50 }), ["no frames were recorded"]);
  assert.equal(slices([0.2, 0.4, 0.6], 10).length, 10);
  assert.deepEqual(slices([0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1], 10), Array(10).fill(0.5));
  assert.deepEqual(slices([5, -1], 2), [1, 0]);
});

test("bots: seeded, repeatable and guided by the prompt", () => {
  const legal = [{ type: "hold" }, { type: "release" }];
  const picks = (seed) => { const policy = bot("random", seed); return Array.from({ length: 20 }, () => policy({ legal }).type).join(""); };
  assert.equal(picks(7), picks(7));
  assert.notEqual(picks(7), picks(8));
  assert.deepEqual(bot("first", 1)({ legal }), { type: "hold" });
  assert.deepEqual(bot("guided", 1)({ legal, guidance: { expects: { type: "release" } } }), { type: "release" });
  assert.equal(bot("random", 1)({ legal: [] }), null);
  assert.throws(() => bot("speedrunner", 1), /unknown bot/);
});

test("capture: the default job list covers three viewports at 100% and 200% text", () => {
  assert.deepEqual(VIEWPORTS, [[1280, 800], [1920, 1080], [390, 844]]);
  const list = jobs({ shots: [{ id: "title" }] });
  assert.deepEqual(list.map((job) => job.name), ["title@1280x800", "title@1280x800@t200", "title@1920x1080", "title@1920x1080@t200", "title@390x844", "title@390x844@t200"]);
  assert.equal(captureName("a", [390, 844], 1.5), "a@390x844@t150");
});

test("ui: computed colours parse", () => {
  assert.deepEqual(parseColor("rgb(35, 26, 20)"), [35, 26, 20, 1]);
  assert.deepEqual(parseColor("rgba(0, 0, 0, 0.5)"), [0, 0, 0, 0.5]);
  assert.deepEqual(parseColor("rgb(10 20 30 / 0.25)"), [10, 20, 30, 0.25]);
  assert.deepEqual(parseColor("color(srgb 1 0.5 0)"), [255, 127.5, 0, 1]);
  assert.equal(parseColor("oklch(0.5 0.1 20)"), null);
});

test("package: the module ships its declarations and every kit.json entry point", () => {
  assert.ok(existsSync(join(KIT, "src", "install.d.mts")), "a .mjs module is typed by a .d.mts beside it");
  const kit = JSON.parse(readFileSync(join(KIT, "kit.json"), "utf8"));
  for (const entry of kit.entry_points) assert.ok(existsSync(join(KIT, entry)), entry);
  assert.equal(kit.status, "working");
});

test("commands: usage errors exit 2", () => {
  assert.equal(run("gd-capture.mjs").status, 2);
  assert.equal(run("gd-route.mjs").status, 2);
  assert.equal(run("gd-first-minute.mjs").status, 2);
  assert.equal(run("gd-diff.mjs", "--nope").status, 2);
  assert.match(run("gd-capture.mjs", "--help").stdout, /1280x800,1920x1080,390x844/);
});

// ---------- telemetry ----------

test("telemetry: a run row's timeline and resources become the verifier's fields", async () => {
  const { runTelemetry, routeRun, shotRow } = await import("../lib/telemetry.mjs");
  const run = runTelemetry({ policy: "novice", seed: 1, context: "a", ending: "loss", at: 3, values: { score: 1 },
    actions: [{ type: "hold" }, { type: "release" }, { type: "hold" }],
    timeline: { decisions: [0, 1500, 9000], forced: [], effects: [1500], end_ms: 9500 },
    resources: { water: { in: 4, out: 3, curve: [4, 4, 5, 2, 2, 3, 3, 4, 4, 5] } } });
  assert.deepEqual(run.telemetry.action_counts, { hold: 2, release: 1 });
  assert.equal(run.telemetry.duration_s, 9.5);
  assert.equal(run.telemetry.time_to_first_success_s, 1.5);
  assert.deepEqual(run.telemetry.stuck_intervals, [{ from_s: 1.5, to_s: 9 }]);
  assert.deepEqual(run.telemetry.resource_curves.water.length, 10);
  assert.equal(run.timeline, undefined);

  const route = routeRun({ seed: 3, route: "first", start: { key: "k0" }, end: { at_ms: 12000, is_win: true, score: 6 },
    frame_stats: { worst_ms: 40 },
    steps: [{ ok: true, action: { type: "release" }, at_ms: 6000, idle_ms: 6000 }, { ok: false, action: { type: "release" }, at_ms: 6100, idle_ms: 0 }] });
  assert.equal(route.policy, "recorded");
  assert.equal(route.ending, "win");
  assert.deepEqual(route.actions, [{ type: "release" }]);
  assert.deepEqual(route.telemetry.stuck_intervals, [{ from_s: 0, to_s: 6 }]);
  assert.equal(route.telemetry.min_fps, 25);
  // the fallback row meets contract (e): ten slices, context as gd-route names it, no invented score
  assert.deepEqual([route.context, route.values, route.slices.length, route.telemetry.slices_measured], ["first", { score: 6 }, 10, false]);
  const levelled = routeRun({ seed: 3, route: "first", level: "lower-field-01", start: { key: "k0" }, end: { at_ms: 10 }, steps: [] });
  assert.deepEqual([levelled.context, levelled.values, levelled.ending], ["lower-field-01", {}, "timeout"]);

  const shot = shotRow({ name: "open@1280x800", viewport: [1280, 800], scene: { ax: ["Release", "Hold", "Ghost"],
    ui: [{ id: "a", name: "Release", rect: [10, 10, 80, 30] }, { id: "b", name: "Hold", rect: [2000, 10, 80, 30] }] } });
  assert.equal(shot.id, "open@1280x800");
  assert.deepEqual(shot.painted, ["Release"]);   // Hold is off the viewport, Ghost has no rectangle
  assert.deepEqual(shot.ax, ["Release", "Hold", "Ghost"]);
});

test("clock: timers stay on the wall clock while loading and move to engine time after loaded()", async () => {
  const target = { ...fakeWindow(), setTimeout: (...args) => setTimeout(...args), clearTimeout: (id) => clearTimeout(id) };
  const clock = createClock({ mode: "fixed", target, loading: true });
  let early = 0;
  let late = 0;
  await new Promise((done) => { target.setTimeout(() => { early += 1; done(); }, 1); });   // fires with no advance()
  assert.equal(early, 1);
  clock.loaded();
  target.setTimeout(() => { late += 1; }, 30);
  await new Promise((done) => setTimeout(done, 40));
  assert.equal(late, 0);                                                                    // engine time has not moved
  clock.advance(34);
  assert.equal(late, 1);
  clock.uninstall();
});
