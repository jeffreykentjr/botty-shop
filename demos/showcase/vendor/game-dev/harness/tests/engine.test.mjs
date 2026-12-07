// Unit tests for the engine-neutral parts, no browser: continuous-action legality, async
// (worker) acts, the render-on-demand signal, the WebGL counters, the Phaser glue against a
// stand-in Phaser game, and the mp4 encoder's determinism.

import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { choiceCount, createClock, installHarness, instrumentWebGL, isLegalAction, matchesLegal, sampleLegal } from "../src/install.mjs";
import { bootPhaser, phaserSceneReport, renderOnDemand } from "../src/phaser.mjs";
import * as fold from "../demo/phaser/rules.mjs";
import { bot } from "../lib/drive.mjs";
import { checkClip, encoder } from "../lib/clip.mjs";
import { encodePng } from "../lib/png.mjs";
import { KIT } from "../lib/cli.mjs";

const WALK = { type: "walk", $range: { x: [0, 100], y: [50, 60] } };

function fakeWindow(search = "?clock=fixed&seed=3") {
  let wall = 1000;
  return {
    location: { search }, performance: { now: () => (wall += 7) }, Date, Math: Object.create(Math),
    requestAnimationFrame: () => 0, cancelAnimationFrame: () => {}, setTimeout: () => 0, clearTimeout: () => {},
    setInterval: () => 0, clearInterval: () => {}, console: { error: () => {} }, innerWidth: 640, innerHeight: 360,
  };
}

/** The fold rules behind an adapter whose act answers later, like a worker. */
function workerGame({ lax = false, sync = false } = {}) {
  const game = {
    s: null, level: "fold-01", wakes: [],
    state: () => (game.s ? { ...game.s, key: fold.key(game.s) } : {}),
    legalActions: () => fold.actions(game.s),
    isLegal: fold.isLegal,
    act(action) {
      const apply = () => { game.s = fold.apply(game.s, action, { lax }); };
      if (sync) return apply();
      return new Promise((resolve) => setTimeout(resolve, 2)).then(apply);
    },
    reset: (seed, level) => new Promise((resolve) => setTimeout(resolve, 1)).then(() => { game.s = fold.initial(level, seed); }),
    wake: (reason) => game.wakes.push(reason),
  };
  game.ready = new Promise((resolve) => { game.markReady = resolve; });   // ready once the first reset has answered
  return game;
}

async function installedWorker(options = {}) {
  const target = fakeWindow();
  const game = workerGame(options);
  const harness = installHarness(game, { target });
  await game.reset(harness.seed, game.level);
  game.markReady();
  await harness.ready;
  return { target, game, harness };
}

test("legal: a $range template matches inside its box, by fixed fields, and nothing extra", () => {
  assert.ok(matchesLegal(WALK, { type: "walk", x: 0, y: 60 }));
  assert.ok(matchesLegal(WALK, { type: "walk", x: 42.5, y: 55.25 }));
  assert.ok(!matchesLegal(WALK, { type: "walk", x: 101, y: 55 }), "outside the range");
  assert.ok(!matchesLegal(WALK, { type: "walk", x: 5 }), "a missing free field");
  assert.ok(!matchesLegal(WALK, { type: "walk", x: 5, y: 55, run: true }), "an extra field");
  assert.ok(!matchesLegal(WALK, { type: "walk", x: "5", y: 55 }), "a string is not a number");
  assert.ok(!matchesLegal(WALK, { type: "walk", x: Number.NaN, y: 55 }));
  assert.ok(!matchesLegal(WALK, { type: "herd", x: 5, y: 55 }), "a fixed field differs");
  assert.ok(matchesLegal({ type: "pen" }, { type: "pen" }), "a discrete entry matches exactly");
});

test("legal: isLegal refines template matches only", () => {
  const list = [{ type: "pen" }, WALK];
  const noPond = (a) => !(a.x > 40 && a.x < 60);
  assert.ok(isLegalAction(list, { type: "pen" }, () => false), "a listed discrete action is legal whatever isLegal says");
  assert.ok(isLegalAction(list, { type: "walk", x: 10, y: 55 }, noPond));
  assert.ok(!isLegalAction(list, { type: "walk", x: 50, y: 55 }, noPond));
  assert.ok(!isLegalAction(list, { type: "walk", x: 500, y: 55 }, () => true), "isLegal cannot widen the range");
  assert.equal(choiceCount(list), 3);
  assert.equal(choiceCount([{ type: "a" }]), 1);
});

test("legal: bots play templates at seeded points inside the range", () => {
  let n = 0;
  const point = sampleLegal(WALK, () => [0.25, 0.5][n++ % 2]);
  assert.deepEqual(point, { type: "walk", x: 25, y: 55 });
  const snap = { legal: [WALK] };
  const a = bot("random", 4), b = bot("random", 4);
  const picks = Array.from({ length: 20 }, () => a(snap));
  assert.deepEqual(picks, Array.from({ length: 20 }, () => b(snap)), "seeded");
  for (const pick of picks) assert.ok(matchesLegal(WALK, pick), JSON.stringify(pick));
  assert.ok(new Set(picks.map((p) => p.x)).size > 10, "spread over the range");
  assert.deepEqual(bot("guided", 1)({ legal: [WALK], guidance: { expects: { type: "walk", x: 1, y: 51 } } }), { type: "walk", x: 1, y: 51 });
});

test("install: continuous acts are judged against the template and the game's isLegal", async () => {
  const { harness } = await installedWorker({ sync: true });
  assert.equal(harness.act({ type: "walk", x: 100.5, y: 300.25 }).ok, true);
  assert.equal(harness.act({ type: "walk", x: 470, y: 280 }).ok, false, "the pond");
  assert.equal(harness.act({ type: "herd", dx: 3, dy: 0 }).ok, false, "outside the range");
  assert.equal(harness.halted, null);
  assert.equal(harness.isLegal({ type: "walk", x: 470, y: 280 }), false);
  assert.equal(harness.isLegal({ type: "walk", x: 100, y: 300 }), true);

  const lax = await installedWorker({ sync: true, lax: true });
  lax.harness.act({ type: "walk", x: 470, y: 280 });
  assert.equal(lax.harness.halted?.id, "accepted-illegal-action");
});

test("install: an act answered later is queued, recorded on the reply and replays", async () => {
  const { game, harness } = await installedWorker();
  const first = harness.act({ type: "walk", x: 100, y: 300 });
  const second = harness.act({ type: "herd", dx: -1, dy: 0 });        // queued behind the first
  assert.ok(first instanceof Promise && second instanceof Promise);
  assert.equal(harness.pending, 2);
  assert.equal(harness.idle(), false, "a reply is due");
  assert.equal(harness.trace.events.filter((e) => e.kind === "action").length, 0, "nothing is recorded before the reply");
  const [a, b] = await Promise.all([first, second]);
  assert.equal(a.key, "t1|p0|s100,300|d400,300");
  assert.equal(b.key, "t2|p0|s100,300|d352,300");
  assert.equal(harness.pending, 0);
  assert.deepEqual(game.wakes, ["act", "act"], "the game is woken after each reply");
  const refused = await harness.act({ type: "walk", x: 470, y: 280 });
  assert.deepEqual([refused.ok, refused.reason], [false, "into the pond"]);
  harness.clock.advance(100);
  const trace = harness.trace.export();
  const replay = await harness.trace.replay(trace);
  assert.equal(replay.ok, true);
  assert.equal(harness.state().key, b.key);
});

test("install: idle() is null for a game that does not say, and settled() steps until idle", async () => {
  const { harness } = await installedWorker();
  assert.equal(harness.idle(), null);
  const target = fakeWindow();
  let busyUntil = 0;
  const game = { ...workerGame({ sync: true }), idle: () => harness2.clock.now() >= busyUntil };
  const harness2 = installHarness(game, { target });
  await game.reset(1, "fold-01");
  busyUntil = 100;
  const result = await harness2.settled();
  assert.equal(result.idle, true);
  assert.ok(Math.abs(result.at_ms - 100) < 1e-6 && result.waited_ms >= 100 && result.waited_ms < 117, JSON.stringify(result));
  harness2.invalidate("resize");
  assert.deepEqual(game.wakes, ["resize"]);
});

/** WebGL prototypes that do nothing, so the counters can be checked without a browser. */
function glWindow() {
  const target = fakeWindow();
  class WebGLRenderingContext {}
  for (const name of ["drawArrays", "drawElements", "clear", "createProgram", "deleteProgram"]) WebGLRenderingContext.prototype[name] = () => {};
  class WebGL2RenderingContext extends WebGLRenderingContext {}
  WebGL2RenderingContext.prototype.drawElementsInstanced = () => {};
  target.WebGLRenderingContext = WebGLRenderingContext;
  target.WebGL2RenderingContext = WebGL2RenderingContext;
  target.queueMicrotask = queueMicrotask;
  return target;
}

test("gl: draw calls, triangles, programs and frames are counted at the WebGL prototypes", async () => {
  const target = glWindow();
  const stats = instrumentWebGL(target);
  assert.equal(instrumentWebGL(target), stats, "installed once");
  const gl = new target.WebGL2RenderingContext();
  gl.createProgram(); gl.createProgram(); gl.deleteProgram({});
  gl.clear(); gl.drawElements(4, 600); gl.drawArrays(5, 0, 10); gl.drawElementsInstanced(4, 6, 0, 0, 50);
  assert.deepEqual([stats.frames, stats.draw_calls, stats.triangles, stats.programs], [1, 3, 200 + 8 + 100, 1]);
  await Promise.resolve();                       // the microtask checkpoint closes the frame
  gl.drawArrays(4, 0, 3);
  assert.deepEqual([stats.frames, stats.draw_calls, stats.triangles, stats.total_draw_calls], [2, 1, 1, 4]);
  stats.endFrame();
  gl.clear();
  assert.deepEqual([stats.frames, stats.draw_calls], [3, 0], "a cleared frame with no draws is still a frame");
});

test("install: sceneReport counts any WebGL engine, and the fixed clock closes a frame per step", async () => {
  const target = glWindow();
  const gl = new target.WebGLRenderingContext();
  const game = { ...workerGame({ sync: true }), sceneReport: () => ({ entities: [{ id: "shepherd" }] }) };
  const harness = installHarness(game, { target, search: "?clock=fixed" });
  await game.reset(1, "fold-01");
  const loop = () => { gl.clear(); gl.drawElements(4, 30); gl.drawElements(4, 30); target.requestAnimationFrame(loop); };
  target.requestAnimationFrame(loop);
  harness.clock.advance(1000);                   // one synchronous task, 60 engine frames
  const stats = harness.renderStats();
  assert.equal(stats.frames, 60);
  assert.equal(stats.draw_calls, 2);
  assert.ok(Math.abs(stats.last_frame_ms - 1000) < 1e-6);
  const report = harness.sceneReport();
  assert.deepEqual([report.draw_calls, report.triangles, report.programs, report.entities.length], [2, 20, 0, 1]);
});

/** Enough of Phaser.Game for the glue: loop, events, scenes, canvas. */
function fakePhaser({ tweens = [] } = {}) {
  const listeners = new Map();
  const events = {
    on: (name, fn) => listeners.set(name, [...(listeners.get(name) ?? []), fn]),
    once: (name, fn) => { const wrap = (...a) => { listeners.set(name, listeners.get(name).filter((f) => f !== wrap)); fn(...a); }; events.on(name, wrap); },
    emit: (name, ...a) => { for (const fn of [...(listeners.get(name) ?? [])]) fn(...a); },
  };
  const shepherd = { name: "shepherd", type: "Container", visible: true, alpha: 1, depth: 2, scrollFactorX: 1, scrollFactorY: 1,
    getBounds: () => ({ x: 100, y: 200, width: 20, height: 40 }), getData: (k) => (k === "entity" ? { category: "character" } : undefined) };
  const hill = { name: "hill", type: "Ellipse", visible: true, alpha: 1, depth: 0, scrollFactorX: 0.5, scrollFactorY: 1,
    getBounds: () => ({ x: 100, y: 100, width: 50, height: 10 }) };
  const hidden = { name: "ghost", visible: false, getBounds: () => ({ x: 0, y: 0, width: 1, height: 1 }) };
  const unnamed = { name: "", visible: true, getBounds: () => ({ x: 0, y: 0, width: 1, height: 1 }) };
  const scene = {
    sys: { settings: { key: "fold" } },
    cameras: { main: { x: 0, y: 0, width: 640, height: 360, zoom: 1, scrollX: 30, scrollY: 0, originX: 0.5, originY: 0.5 } },
    children: { list: [hill, { list: [shepherd], visible: true }, hidden, unnamed] },
    tweens: { getTweens: () => tweens },
  };
  const phaser = {
    events, isRunning: false, renders: 0,
    canvas: { width: 640, height: 360, getBoundingClientRect: () => ({ x: 0, y: 20, width: 1280, height: 720 }) },
    scene: { getScenes: () => [scene] },
    loop: {
      running: true, resets: 0,
      sleep() { this.running = false; }, resetDelta() { this.resets += 1; },
      wake() { this.running = true; phaser.step(); },
    },
    step() { phaser.renders += 1; events.emit("postrender"); },
  };
  return phaser;
}

test("phaser: renderOnDemand sleeps after a frame with nothing moving and wakes for one step", () => {
  const tweens = [];
  const phaser = fakePhaser({ tweens });
  const ondemand = renderOnDemand(phaser);
  assert.equal(ondemand.idle(), false, "dirty before the first frame");
  phaser.step();
  assert.equal(phaser.loop.running, false);
  assert.equal(ondemand.idle(), true);
  ondemand.wake("act");
  assert.deepEqual([phaser.renders, phaser.loop.resets, phaser.loop.running], [2, 1, false], "one step at once, delta reset, asleep again");
  tweens.push({});
  ondemand.wake("act");
  assert.equal(phaser.loop.running, true, "a running tween keeps the loop awake");
  assert.equal(ondemand.idle(), false);
  tweens.length = 0;
  phaser.step();
  assert.equal(phaser.loop.running, false);
  const always = renderOnDemand(fakePhaser(), { enabled: false });
  assert.equal(always.idle(), false);
});

test("phaser: the scene report places named, visible objects in page pixels through the camera", () => {
  const report = phaserSceneReport(fakePhaser());
  assert.deepEqual(report.canvas_rect, [0, 20, 1280, 720]);
  assert.deepEqual(report.entities.map((e) => e.id), ["hill", "shepherd"]);
  const [hill, shepherd] = report.entities;
  // canvas pixels are 2 page pixels; the camera has scrolled 30 px; the hill scrolls at half speed
  assert.deepEqual(shepherd.screen_rect, [140, 420, 40, 80]);
  assert.deepEqual(hill.screen_rect, [170, 220, 100, 20]);
  assert.deepEqual([shepherd.category, shepherd.scene, shepherd.depth], ["character", "fold", 2]);
});

test("phaser: bootPhaser steps the fixed clock until the first frame", async () => {
  const target = fakeWindow();
  const phaser = fakePhaser();
  const clock = createClock({ mode: "fixed", target });
  let steps = 0;
  const loop = () => { steps += 1; if (steps === 3) phaser.step(); target.requestAnimationFrame(loop); };
  const booted = bootPhaser(phaser, { clock });
  phaser.isRunning = true;
  target.requestAnimationFrame(loop);
  phaser.events.emit("ready");
  await booted;
  assert.equal(steps, 3);
  assert.ok(Math.abs(clock.now() - 3 * clock.stepMs) < 1e-9);
});

test("clip: the spec is checked and the encoder gives equal bytes for equal frames", { skip: spawnSync(process.env.FFMPEG ?? "ffmpeg", ["-version"]).error ? "no ffmpeg" : false }, async () => {
  assert.throws(() => checkClip({ version: 1, name: "a b" }), /name/);
  assert.throws(() => checkClip({ version: 1, name: "a", at: [{ frame: 1.5, act: {} }] }), /whole frame/);
  const dir = mkdtempSync(join(tmpdir(), "gd-clip-"));
  try {
    const frames = Array.from({ length: 12 }, (_, i) => {
      const data = Buffer.alloc(32 * 16 * 3);
      for (let p = 0; p < 32 * 16; p += 1) data.set([(p * 7 + i * 20) % 256, (i * 30) % 256, p % 256], p * 3);
      return encodePng({ width: 32, height: 16, channels: 3, data });
    });
    for (const name of ["a.mp4", "b.mp4"]) {
      const video = encoder(join(dir, name), 30);
      for (const png of frames) await video.write(png);
      await video.end();
    }
    const a = readFileSync(join(dir, "a.mp4")), b = readFileSync(join(dir, "b.mp4"));
    assert.ok(a.length > 500);
    assert.ok(a.equals(b));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("gd-clip: usage errors exit 2", () => {
  const run = (...args) => spawnSync(process.execPath, [join(KIT, "bin", "gd-clip.mjs"), ...args], { encoding: "utf8" });
  assert.equal(run().status, 2);
  assert.equal(run("--nope").status, 2);
  assert.match(run("--help").stdout, /mp4/);
});
