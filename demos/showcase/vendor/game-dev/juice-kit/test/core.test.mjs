import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";
import {
  createJuice, defineEvents, easings, mulberry32, resolveEase, shakeFromTrauma, LIMITS, TIERS,
} from "../src/index.js";

const near = (actual, expected, eps = 1e-9) => assert.ok(Math.abs(actual - expected) <= eps, `${actual} != ${expected}`);
const run = (juice, ms, step = 1000 / 60) => {
  let sim = 0;
  for (let left = ms; left > 1e-9; left -= step) sim += juice.update(Math.min(step, left));
  return sim;
};

test("trauma clamps to [0, 1] and decays linearly", () => {
  const juice = createJuice();
  assert.equal(juice.addTrauma(0.4), 0.4);
  assert.equal(juice.addTrauma(5), 1);
  assert.equal(juice.addTrauma(-9), 0);
  juice.addTrauma(1);
  const samples = [];
  for (let i = 0; i < 12; i += 1) {
    juice.update(100);
    samples.push(juice.trauma);
  }
  // Equal steps of 0.1 per 100 ms: a straight line to zero in one second, then flat.
  samples.slice(0, 10).forEach((value, i) => near(value, 1 - (i + 1) * 0.1, 1e-9));
  assert.equal(samples[10], 0);
  assert.equal(samples[11], 0);
});

test("the decay rate is the configured rate, whatever the frame time", () => {
  const coarse = createJuice({ limits: { traumaDecayPerSec: 2 } });
  const fine = createJuice({ limits: { traumaDecayPerSec: 2 } });
  coarse.addTrauma(1);
  fine.addTrauma(1);
  coarse.update(250);
  run(fine, 250, 1);
  near(coarse.trauma, 0.5);
  near(fine.trauma, 0.5, 1e-9);
});

test("shake is trauma squared or cubed, with the report's cubic figures", () => {
  near(shakeFromTrauma(0.3, 3), 0.027);
  near(shakeFromTrauma(0.6, 3), 0.216);
  near(shakeFromTrauma(0.9, 3), 0.729);
  assert.equal(Math.round(shakeFromTrauma(0.3, 3) * 100), 3);
  assert.equal(Math.round(shakeFromTrauma(0.6, 3) * 100), 22);
  assert.equal(Math.round(shakeFromTrauma(0.9, 3) * 100), 73);
  near(shakeFromTrauma(0.3, 2), 0.09);
  const squared = createJuice({ shake: { exponent: 2 } });
  const cubed = createJuice({ shake: { exponent: 3 } });
  squared.addTrauma(0.6);
  cubed.addTrauma(0.6);
  near(squared.shake, 0.36);
  near(cubed.shake, 0.216);
  assert.throws(() => createJuice({ shake: { exponent: 1 } }), RangeError);
});

test("shake is bounded, smooth and zero at rest", () => {
  const juice = createJuice({ rng: mulberry32(7), shake: { maxAngleDeg: 2, maxRollDeg: 1, maxOffsetPx: 10 } });
  assert.deepEqual(juice.shake2d(), { x: 0, y: 0, angle: 0 });
  assert.deepEqual(juice.shake3d(), { pitch: 0, yaw: 0, roll: 0 });
  juice.addTrauma(1);
  const rad = Math.PI / 180;
  let previous = null;
  let moved = 0;
  for (let i = 0; i < 600; i += 1) {
    juice.addTrauma(1); // hold full trauma to test the envelope
    juice.update(1);
    const a = juice.shake3d();
    const b = juice.shake2d();
    assert.ok(Math.abs(a.pitch) <= 2 * rad + 1e-12 && Math.abs(a.yaw) <= 2 * rad + 1e-12 && Math.abs(a.roll) <= rad + 1e-12);
    assert.ok(Math.abs(b.x) <= 10 && Math.abs(b.y) <= 10 && Math.abs(b.angle) <= rad + 1e-12);
    if (previous) {
      // Smoothed noise: 1 ms apart, the offset moves a small fraction of its range. Raw random would jump.
      assert.ok(Math.abs(b.x - previous.x) < 1, `jump of ${Math.abs(b.x - previous.x)} px in 1 ms`);
      moved += Math.abs(b.x - previous.x);
    }
    previous = b;
  }
  assert.ok(moved > 10, "the shake should actually move");
  assert.ok(!("x" in juice.shake3d()), "3D shake carries rotation only");
});

test("hit pause holds simulation time and leaves presentation time running", () => {
  const juice = createJuice();
  const ui = { x: 0 };
  const sim = { x: 0 };
  juice.tween(ui, "x", 100, 100, "linear");
  juice.tween(sim, "x", 100, 100, "linear", { sim: true });
  assert.equal(juice.hitPause(60), 60);
  assert.equal(juice.timeScale, 0);
  assert.equal(juice.update(50), 0);
  near(ui.x, 50);
  assert.equal(sim.x, 0);
  // The pause ends 10 ms into this 50 ms frame: 40 ms of simulation time passes.
  near(juice.update(50), 40);
  assert.equal(juice.timeScale, 1);
  assert.equal(ui.x, 100);
  near(sim.x, 40);
  near(juice.time, 100);
  near(juice.simTime, 40);
});

test("hit pause is capped, does not stack, and can slow instead of stop", () => {
  const juice = createJuice();
  assert.equal(juice.hitPause(5000), LIMITS.maxPauseMs);
  assert.equal(juice.hitPause(40), LIMITS.maxPauseMs);
  near(run(juice, 1000), 1000 - LIMITS.maxPauseMs, 1e-6);
  juice.hitPause(100, 0.25);
  near(juice.update(100), 25);
});

test("tween eases, lands exactly, replaces a tween on the same property and has no linear default", () => {
  const juice = createJuice();
  const box = { x: 0 };
  let done = 0;
  const first = juice.tween(box, "x", 10, 200);
  juice.update(100);
  near(box.x, 10 * easings.outCubic(0.5));
  const second = juice.tween(box, "x", -5, 100, "outBack", { onDone: () => { done += 1; } });
  assert.equal(first.cancelled, true);
  juice.update(50);
  juice.update(60);
  assert.equal(box.x, -5);
  assert.equal(second.done, true);
  assert.equal(done, 1);
  assert.equal(juice.state().tweens, 0);
  assert.throws(() => juice.tween(box, "x", 1, 100, "outCubicc"), RangeError);
  const delayed = { x: 1 };
  juice.tween(delayed, "x", 2, 100, "linear", { delay: 50 });
  juice.update(50);
  assert.equal(delayed.x, 1);
  juice.update(50);
  near(delayed.x, 1.5);
});

test("every easing runs from 0 to 1; outBack overshoots", () => {
  const names = Object.keys(easings);
  assert.equal(names.length, 31);
  for (const name of names) {
    near(easings[name](0), 0, 1e-9);
    near(easings[name](1), 1, 1e-9);
    for (let i = 0; i <= 100; i += 1) assert.ok(Number.isFinite(easings[name](i / 100)), name);
  }
  let peak = 0;
  for (let i = 0; i <= 1000; i += 1) peak = Math.max(peak, easings.outBack(i / 1000));
  assert.ok(peak > 1.09 && peak < 1.11, `outBack peak ${peak}`);
  for (const name of ["outQuad", "outCubic", "outQuart", "outQuint", "outSine", "outExpo", "outCirc", "inOutCubic"]) {
    let last = 0;
    for (let i = 1; i <= 100; i += 1) {
      const value = easings[name](i / 100);
      assert.ok(value >= last - 1e-12 && value <= 1 + 1e-12, `${name} is monotonic in [0, 1]`);
      last = value;
    }
  }
  assert.equal(resolveEase(easings.outBack), easings.outBack);
});

test("squash preserves volume on every frame and recovers to the starting scale", () => {
  const juice = createJuice();
  const body = { scale: { x: 2, y: 3, z: 0.5 } };
  const volume = 2 * 3 * 0.5;
  juice.squash(body, 0.3);
  near(body.scale.y, 3 * 0.7);
  assert.ok(body.scale.x > 2 && body.scale.z > 0.5);
  let overshoot = false;
  for (let i = 0; i < 30; i += 1) {
    near(body.scale.x * body.scale.y * body.scale.z, volume, 1e-9);
    if (body.scale.y > 3) overshoot = true;
    juice.update(10);
    if (i === 3) juice.squash(body, 0.3); // a second hit mid-recovery must not drift the base
  }
  assert.ok(overshoot, "recovery overshoots (outBack)");
  assert.deepEqual(body.scale, { x: 2, y: 3, z: 0.5 });

  const sprite = { scale: { x: 1, y: 1 } };
  juice.squash(sprite, -0.2, 100); // stretch in 2D
  near(sprite.scale.y, 1.2);
  near(sprite.scale.x * sprite.scale.y, 1);
  run(juice, 120);
  assert.deepEqual(sprite.scale, { x: 1, y: 1 });
  assert.throws(() => juice.squash({}, 0.2), TypeError);
});

test("flash jumps to 1, decays to 0 and is capped per second", () => {
  const juice = createJuice();
  const target = { flash: 0, outline: 0 };
  assert.equal(juice.flash(target, { ms: 80 }), true);
  assert.equal(target.flash, 1);
  juice.update(40);
  assert.ok(target.flash > 0 && target.flash < 1);
  juice.update(40);
  assert.equal(target.flash, 0);
  assert.equal(target.outline, 0);
  // Three per second pass; the fourth inside the same second is dropped.
  const results = [];
  for (let i = 0; i < 5; i += 1) {
    results.push(juice.flash(target));
    juice.update(100);
  }
  assert.deepEqual(results, [true, true, false, false, false]);
  assert.equal(juice.state().flashesDropped, 3);
  juice.update(600);
  assert.equal(juice.flash(target), true);
});

test("number roll shows whole numbers, never overshoots and lands exactly", () => {
  const juice = createJuice();
  const hud = { value: 100 };
  juice.roll(hud, "value", 137, 400);
  const seen = [];
  for (let i = 0; i < 30; i += 1) {
    juice.update(1000 / 60);
    seen.push(hud.value);
  }
  assert.equal(hud.value, 137);
  assert.ok(seen.every((value, i) => Number.isInteger(value) && value >= 100 && value <= 137 && (i === 0 || value >= seen[i - 1])));
  assert.ok(new Set(seen).size > 8, "the figure visibly rolls");
  // Formatted output keeps rolling from the numeric value, not the string.
  const label = { textContent: "" };
  juice.roll(label, "textContent", 12.5, 100, { from: 10, step: 0.5, format: (n) => `${n.toFixed(1)} t` });
  juice.update(100);
  assert.equal(label.textContent, "12.5 t");
  juice.roll(label, "textContent", 10, 100, { step: 0.5, format: (n) => `${n.toFixed(1)} t` });
  juice.update(50);
  assert.ok(Number.parseFloat(label.textContent) < 12.5 && Number.parseFloat(label.textContent) > 10);
  juice.update(50);
  assert.equal(label.textContent, "10.0 t");
});

test("act returns control at the chosen time while the follow-through continues, on simulation time", () => {
  const juice = createJuice();
  const order = [];
  const swing = juice.act({
    anticipationMs: 50, activeMs: 50, recoveryMs: 200, controlAtMs: 150,
    onStrike: () => order.push("strike"), onControl: () => order.push("control"), onDone: () => order.push("done"),
  });
  assert.equal(swing.phase, "anticipation");
  juice.update(50);
  assert.equal(swing.phase, "active");
  juice.hitPause(100);
  juice.update(100); // held: nothing advances
  assert.equal(swing.phase, "active");
  juice.update(100);
  assert.equal(swing.phase, "recovery");
  assert.equal(swing.control, true);
  assert.equal(swing.done, false);
  juice.update(150);
  assert.deepEqual(order, ["strike", "control", "done"]);
});

test("update reads the supplied clock, and rejects a bad dt", () => {
  let now = 5000;
  const juice = createJuice({ clock: { now: () => now } });
  assert.equal(juice.update(), 0);
  now += 16;
  assert.equal(juice.update(), 16);
  assert.equal(juice.time, 16);
  assert.throws(() => juice.update(-1), RangeError);
  assert.throws(() => juice.update(Number.NaN), RangeError);
  assert.throws(() => createJuice().update(), TypeError);
});

test("the tier table escalates: channels 3, 6, 8 and rising trauma, pause, flash, squash, particles", () => {
  assert.deepEqual([1, 2, 3].map((id) => TIERS[id].name), ["small", "medium", "large"]);
  assert.deepEqual([1, 2, 3].map((id) => TIERS[id].channels.length), [3, 6, 8]);
  assert.deepEqual([1, 2, 3].map((id) => TIERS[id].trauma), [0, 0.3, 0.6]);
  assert.deepEqual([1, 2, 3].map((id) => TIERS[id].pauseMs), [0, 0, 80]);
  for (const key of ["trauma", "pauseMs", "flashMs", "squash", "particles", "kick"]) {
    assert.ok(TIERS[1][key] <= TIERS[2][key] && TIERS[2][key] <= TIERS[3][key], key);
  }
  for (const id of [2, 3]) {
    for (const channel of TIERS[id - 1].channels) assert.ok(TIERS[id].channels.includes(channel));
  }
  for (const id of [1, 2, 3]) {
    assert.ok(TIERS[id].channels.includes("sound"), "every tier confirms by sound");
    assert.equal(TIERS[id].channels.includes("shake"), TIERS[id].trauma > 0);
    assert.equal(TIERS[id].channels.includes("pause"), TIERS[id].pauseMs > 0);
    assert.equal(TIERS[id].channels.includes("flash"), TIERS[id].flashMs > 0);
    assert.equal(TIERS[id].channels.includes("particles"), TIERS[id].particles > 0);
    assert.equal(TIERS[id].channels.includes("kick"), TIERS[id].kick > 0);
    assert.ok(TIERS[id].pauseMs <= LIMITS.maxPauseMs);
  }
});

test("fire applies the tier bundle and hands a cue to the listener", () => {
  const cues = [];
  const juice = createJuice({ rng: mulberry32(3), onCue: (cue) => cues.push(cue) });
  juice.defineEvents({
    tap: { tier: 1, sound: "tick" },
    thud: { tier: "medium", sound: "thud", particles: "dust", maxPerSec: 1 },
    crash: { tier: 3, sound: "crash", particles: "debris", maxPerSec: 0.5 },
    latch: { tier: 2, sound: "latch", trauma: 0 },
  });
  const target = { scale: { x: 1, y: 1, z: 1 }, flash: 0 };

  juice.fire("tap", { target });
  assert.equal(juice.trauma, 0);
  assert.equal(juice.timeScale, 1);
  assert.equal(target.flash, 0);
  near(target.scale.y, 1 - TIERS[1].squash);

  const thud = juice.fire("thud", { target, at: { x: 4, y: 0 }, value: 9 });
  near(juice.trauma, 0.3);
  assert.equal(target.flash, 1);
  assert.equal(juice.timeScale, 1);
  assert.deepEqual([thud.tier, thud.tierName, thud.sound, thud.particles, thud.particleCount], [2, "medium", "thud", "dust", 8]);
  assert.deepEqual(thud.position, { x: 4, y: 0 });
  assert.equal(thud.value, 9);

  juice.fire("crash", { target, direction: { x: 1, y: 0 } });
  near(juice.trauma, 0.9);
  assert.equal(juice.timeScale, 0);
  near(juice.state().pauseMs, 80);
  assert.ok(juice.shake2d().x < 0 || juice.shake3d().yaw !== 0, "the view kicks against the direction of fire");
  assert.equal(cues.length, 3);
  assert.deepEqual(cues.map((cue) => cue.index), [0, 1, 2]);

  // A medium event tuned down to the smallest surface: no trauma, still a sound.
  const before = juice.trauma;
  assert.equal(juice.fire("latch").trauma, 0);
  assert.equal(juice.trauma, before);
  assert.throws(() => juice.fire("nope"), /no event named/);
});

test("the kick pushes opposite to the direction of fire and eases back to zero", () => {
  const juice = createJuice({ shake: { maxOffsetPx: 10, kickMs: 120 } });
  juice.defineEvents({ shot: { tier: 3, sound: "shot", trauma: 0, pauseMs: 0, maxPerSec: 1 } });
  juice.fire("shot", { direction: { x: 2, y: 0 } });
  const first = juice.shake2d();
  near(first.x, -5); // kick 0.5 of 10 px, against +x
  near(first.y, 0);
  juice.update(60);
  assert.ok(juice.shake2d().x < 0 && juice.shake2d().x > -5);
  juice.update(60);
  assert.equal(juice.shake2d().x, 0);
});

test("one fire in three takes the variation, and detune spreads the repeats", () => {
  const juice = createJuice({ rng: mulberry32(11) });
  juice.defineEvents({ tap: { tier: 1, sound: "tick" }, plain: { tier: 1, sound: "tick", vary: false } });
  let variants = 0;
  const detunes = new Set();
  for (let i = 0; i < 3000; i += 1) {
    const cue = juice.fire("tap");
    variants += cue.variant ? 1 : 0;
    detunes.add(cue.detune);
    assert.ok(cue.detune >= -1 && cue.detune < 1);
  }
  assert.ok(Math.abs(variants / 3000 - 1 / 3) < 0.03, `variation rate ${variants / 3000}`);
  assert.ok(detunes.size > 2900);
  assert.equal(juice.fire("plain").variant, false);
  assert.equal(juice.log.length, 256, "the cue log is bounded");
});

test("defineEvents rejects a table the kit cannot run", () => {
  const juice = createJuice();
  assert.throws(() => juice.defineEvents({ a: { tier: 4, sound: "x" } }), /tier must be 1, 2 or 3/);
  assert.throws(() => juice.defineEvents({ a: { tier: 1, sound: "x", shakee: 1 } }), /unknown key "shakee"/);
  assert.throws(() => juice.defineEvents({ a: { tier: 1, sound: "x", trauma: -1 } }), /trauma must be a number/);
  assert.throws(() => defineEvents({ a: {} }), RangeError);
  const table = { a: { tier: "small", sound: "x" } };
  assert.equal(defineEvents(table), table);
  assert.equal(juice.defineEvents(table).a.tier, 1);
});

function scripted(seed, reduceMotion = false) {
  const juice = createJuice({ rng: mulberry32(seed), reduceMotion });
  juice.defineEvents({
    tap: { tier: 1, sound: "tick" },
    thud: { tier: 2, sound: "thud", particles: "dust", maxPerSec: 1 },
    crash: { tier: 3, sound: "crash", particles: "debris", maxPerSec: 0.5 },
  });
  const target = { scale: { x: 1, y: 1, z: 1 }, flash: 0, outline: 0 };
  const hud = { value: 0 };
  const trace = [];
  for (let frame = 0; frame < 240; frame += 1) {
    if (frame === 5) juice.fire("tap", { target });
    if (frame === 20) juice.fire("thud", { target });
    if (frame === 60) juice.fire("crash", { target, direction: { x: 0.6, y: -0.8 } });
    if (frame === 61) juice.roll(hud, "value", 250, 500);
    const simDt = juice.update(1000 / 60);
    trace.push([simDt, juice.trauma, juice.shake2d(), juice.shake3d(), { ...target.scale }, target.flash, target.outline, hud.value]);
  }
  return JSON.stringify({ trace, log: juice.log, state: juice.state() });
}

test("the same seed and the same calls give byte-identical output; a different seed does not", () => {
  assert.equal(scripted(42), scripted(42));
  assert.notEqual(scripted(42), scripted(43));
});

test("the kit never reads the wall clock or Math.random", () => {
  const folder = new URL("../src/", import.meta.url);
  for (const name of readdirSync(folder).filter((file) => file.endsWith(".js"))) {
    const source = readFileSync(new URL(name, folder), "utf8");
    assert.ok(!/Math\.random|Date\.now|performance\.now|new Date|setTimeout|requestAnimationFrame/.test(source), name);
  }
});

test("reduce motion: no shake, no kick, an outline pulse in place of the flash, one pulse per second", () => {
  const cues = [];
  const juice = createJuice({ rng: mulberry32(42), reduceMotion: true, onCue: (cue) => cues.push(cue) });
  juice.defineEvents({ crash: { tier: 3, sound: "crash", particles: "debris", text: "Dam breached", maxPerSec: 0.5 } });
  const target = { scale: { x: 1, y: 1, z: 1 }, flash: 0, outline: 0 };
  const cue = juice.fire("crash", { target, direction: { x: 1, y: 0 } });
  // Sound and text confirmation survive; so do the pause and the squash.
  assert.deepEqual([cue.sound, cue.text, cue.reduced, cue.flashed], ["crash", "Dam breached", true, true]);
  assert.equal(juice.timeScale, 0);
  assert.ok(target.scale.y < 1);
  near(juice.trauma, 0.6);
  let outlinePeak = 0;
  for (let i = 0; i < 60; i += 1) {
    juice.update(10);
    assert.equal(juice.shake, 0);
    assert.deepEqual(juice.shake2d(), { x: 0, y: 0, angle: 0 });
    assert.deepEqual(juice.shake3d(), { pitch: 0, yaw: 0, roll: 0 });
    assert.equal(target.flash, 0, "no luminance flash");
    outlinePeak = Math.max(outlinePeak, target.outline);
  }
  assert.ok(outlinePeak > 0.99, "the outline pulses once");
  assert.equal(target.outline, 0);

  // One pulse per second.
  const again = createJuice({ reduceMotion: true });
  assert.equal(again.flash(target), true);
  again.update(500);
  assert.equal(again.flash(target), false);
  again.update(500);
  assert.equal(again.flash(target), true);

  // The switch is live: turning it off brings the shake back from the same trauma.
  juice.addTrauma(0.5);
  juice.setReduceMotion(false);
  assert.ok(juice.shake > 0);
  assert.equal(juice.reduceMotion, false);
});

test("reduce motion leaves simulation timing untouched", () => {
  const timing = (reduceMotion) => {
    const out = JSON.parse(scripted(42, reduceMotion));
    return out.trace.map((row) => row[0]);
  };
  assert.deepEqual(timing(true), timing(false));
});

test("DESIGN.md motion tokens set the 2D shake ceiling", () => {
  assert.equal(createJuice({ tokens: { shake_max_px: 6 } }).shakeConfig.maxOffsetPx, 6);
  assert.equal(createJuice().shakeConfig.maxOffsetPx, 12);
});
