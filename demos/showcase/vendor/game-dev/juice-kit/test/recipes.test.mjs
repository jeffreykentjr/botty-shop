import assert from "node:assert/strict";
import { test } from "node:test";
import { createJuice, mulberry32 } from "../src/index.js";
import { commitResource, flockReact, landConsequence, RECIPE_DEFAULTS, RECIPE_EVENTS } from "../src/recipes.js";

const make = (options = {}) => {
  const cues = [];
  const juice = createJuice({ rng: mulberry32(5), onCue: (cue) => cues.push(cue), ...options });
  juice.defineEvents({ ...RECIPE_EVENTS });
  return { juice, cues };
};
const run = (juice, ms, each) => {
  for (let elapsed = 0; elapsed < ms - 1e-9; elapsed += 10) {
    juice.update(10);
    each?.(elapsed + 10);
  }
};

test("commit: the heap overshoots and settles, the figure rolls to the total, one sound, no shake", () => {
  const { juice, cues } = make();
  const heap = { amount: 10, scale: { x: 1, y: 1, z: 1 } };
  const figure = { value: 40 };
  const result = commitResource(juice, { heap, heapTo: 7, figure, total: 37 });
  assert.equal(cues.length, 1);
  assert.deepEqual([cues[0].event, cues[0].tier, cues[0].sound, cues[0].value], ["commit", 1, "commit", 37]);
  assert.equal(juice.trauma, 0);
  assert.equal(juice.timeScale, 1);
  let lowest = heap.amount;
  const figures = [];
  run(juice, result.totalMs, () => {
    lowest = Math.min(lowest, heap.amount);
    figures.push(figure.value);
  });
  assert.ok(lowest < 7, "the heap overshoots past its new level (ease-out-back)");
  assert.equal(heap.amount, 7);
  assert.equal(figure.value, 37);
  assert.ok(figures.every((value, i) => Number.isInteger(value) && (i === 0 || value <= figures[i - 1])));
  assert.deepEqual(heap.scale, { x: 1, y: 1, z: 1 });
  assert.equal(result.totalMs, Math.max(RECIPE_DEFAULTS.commit.heapMs, RECIPE_DEFAULTS.commit.rollMs));
});

test("consequence: hold, then the camera moves, then the sound lands as the ink starts", () => {
  const { juice, cues } = make();
  const focus = { x: 0, y: 5, z: 0 };
  const mark = { ink: 1 };
  const landed = [];
  const result = landConsequence(juice, { focus, to: { x: 10, z: -4 }, mark, onLand: (cue) => landed.push(cue.at) });
  const { holdMs, moveMs, inkMs } = RECIPE_DEFAULTS.consequence;
  assert.deepEqual([result.landAtMs, result.totalMs, result.cut], [holdMs + moveMs, holdMs + moveMs + inkMs, false]);
  assert.equal(mark.ink, 0);

  run(juice, holdMs);
  assert.deepEqual(focus, { x: 0, y: 5, z: 0 }, "nothing moves during the hold");
  assert.equal(cues.length, 0);

  run(juice, moveMs / 2);
  assert.ok(Math.abs(focus.x - 5) < 1e-6 && Math.abs(focus.z + 2) < 1e-6, "halfway through an in-out move");
  assert.equal(mark.ink, 0);

  run(juice, moveMs / 2);
  assert.deepEqual(focus, { x: 10, y: 5, z: -4 });
  assert.equal(cues.length, 1);
  assert.deepEqual([cues[0].event, cues[0].tier, cues[0].at], ["consequence", 2, holdMs + moveMs]);
  assert.deepEqual(landed, [holdMs + moveMs]);
  assert.equal(result.cue, cues[0]);

  run(juice, inkMs / 2);
  assert.ok(mark.ink > 0.5 && mark.ink < 1, "ink eases out: past half by the midpoint");
  run(juice, inkMs / 2);
  assert.equal(mark.ink, 1);
});

test("consequence under reduce motion: the camera cuts and the beat keeps its length", () => {
  const { juice, cues } = make({ reduceMotion: true });
  const focus = { x: 0, y: 5, z: 0 };
  const mark = { ink: 0 };
  const result = landConsequence(juice, { focus, to: { x: 10, z: -4 }, mark });
  assert.equal(result.cut, true);
  run(juice, result.landAtMs - 10);
  assert.deepEqual(focus, { x: 0, y: 5, z: 0 });
  run(juice, 10);
  assert.deepEqual(focus, { x: 10, y: 5, z: -4 });
  assert.equal(cues.length, 1);
  assert.equal(juice.shake, 0);
  run(juice, RECIPE_DEFAULTS.consequence.inkMs);
  assert.equal(mark.ink, 1);
});

test("flock: the reaction spreads outward from the origin, one sound for the whole flock, no shake", () => {
  const { juice, cues } = make();
  const members = [];
  for (let i = 0; i < 30; i += 1) members.push({ id: i, x: (i % 6) * 2, z: Math.floor(i / 6) * 2, scale: { x: 1, y: 1, z: 1 } });
  const reacted = [];
  const result = flockReact(juice, { members, origin: { x: 0, z: 0 }, onReact: (member, entry) => reacted.push([member.id, juice.time, entry.variant]) });
  assert.equal(cues.length, 1);
  assert.equal(cues[0].event, "flock-startle");
  assert.equal(juice.trauma, 0);
  assert.equal(result.schedule.length, 30);
  const { waveSpeed, jitterMs } = RECIPE_DEFAULTS.flock;
  result.schedule.forEach((entry, i) => {
    const base = (Math.hypot(members[i].x, members[i].z) / waveSpeed) * 1000;
    assert.ok(entry.delayMs >= base && entry.delayMs < base + jitterMs);
  });
  assert.ok(result.schedule[29].delayMs > result.schedule[0].delayMs + 1500);
  const variants = result.schedule.filter((entry) => entry.variant).length;
  assert.ok(variants >= 4 && variants <= 16, `${variants} of 30 take the variation`);

  run(juice, 400);
  const early = reacted.length;
  assert.ok(early >= 1 && early < 30, "the near members have reacted, the far ones have not");
  assert.ok(reacted.every(([id]) => Math.hypot(members[id].x, members[id].z) <= (400 / 1000) * waveSpeed + 1e-9));
  run(juice, result.totalMs);
  assert.equal(reacted.length, 30);
  for (const member of members) assert.deepEqual(member.scale, { x: 1, y: 1, z: 1 });
  // A variant stretches where the others squash.
  const again = make().juice;
  const pair = [{ x: 0, y: 0, scale: { x: 1, y: 1 } }];
  const one = flockReact(again, { members: pair, origin: { x: 0, y: 0 }, jitterMs: 0 });
  again.update(0);
  assert.equal(pair[0].scale.y, one.schedule[0].variant ? 1 + RECIPE_DEFAULTS.flock.squash / 2 : 1 - RECIPE_DEFAULTS.flock.squash);
});

test("recipes are deterministic for a seed", () => {
  const trace = (seed) => {
    const juice = createJuice({ rng: mulberry32(seed) });
    juice.defineEvents({ ...RECIPE_EVENTS });
    const members = Array.from({ length: 12 }, (_, i) => ({ x: i, y: i % 3, scale: { x: 1, y: 1 } }));
    const out = [flockReact(juice, { members, origin: { x: 0, y: 0 } }).schedule];
    for (let i = 0; i < 200; i += 1) {
      juice.update(1000 / 60);
      out.push(members.map((member) => member.scale.y));
    }
    return JSON.stringify(out);
  };
  assert.equal(trace(9), trace(9));
  assert.notEqual(trace(9), trace(10));
});
