import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { lintEvents } from "../src/lint.js";
import { RECIPE_EVENTS } from "../src/recipes.js";

const kit = fileURLToPath(new URL("..", import.meta.url));
const gate = (...args) => spawnSync(process.execPath, ["bin/juice-gate.mjs", ...args], { cwd: kit, encoding: "utf8" });
const rules = (table) => lintEvents(table).map((problem) => `${problem.event}:${problem.rule}`);

test("the gate passes the good fixture", () => {
  const result = gate("fixtures/events.json");
  assert.equal(result.status, 0, result.stdout + result.stderr);
  assert.match(result.stdout, /1 of 1 event tables pass/);
});

test("the gate fails the negative fixture: an event with no feedback", () => {
  const result = gate("fixtures/negative/no-feedback.json");
  assert.equal(result.status, 1);
  assert.match(result.stdout, /FAIL fixtures\/negative\/no-feedback\.json/);
  assert.match(result.stdout, /commit: \[no-feedback\]/);
  assert.match(result.stdout, /harvest: \[tier\]/);
});

test("the gate fails constant shake and flat tiers", () => {
  const shake = gate("fixtures/negative/constant-shake.json");
  assert.equal(shake.status, 1);
  assert.match(shake.stdout, /footstep: \[constant-shake\]/);
  assert.match(shake.stdout, /rumble: \[rate\]/);
  const flat = gate("fixtures/negative/flat-tiers.json");
  assert.equal(flat.status, 1);
  assert.match(flat.stdout, /\[flat-tiers\] 4 of 5 events are tier 3/);
  assert.match(flat.stdout, /wolf-lunge: \[tier-ceiling\]/);
  assert.match(flat.stdout, /wolf-lunge: \[threat-telegraph\]/);
});

test("one bad table among good ones fails the run; --expect-fail inverts; no input is a usage error", () => {
  assert.equal(gate("fixtures/events.json", "fixtures/negative/no-feedback.json").status, 1);
  assert.equal(gate("--expect-fail", "fixtures/negative/no-feedback.json", "fixtures/negative/constant-shake.json",
    "fixtures/negative/flat-tiers.json").status, 0);
  assert.equal(gate("--expect-fail", "fixtures/events.json").status, 1);
  assert.equal(gate().status, 2);
  assert.equal(gate("fixtures/missing.json").status, 2);
});

test("the gate reads a JS module table", () => {
  const result = gate("test/fixtures/events.module.js");
  assert.equal(result.status, 0, result.stdout + result.stderr);
});

test("lint rules, one by one", () => {
  assert.deepEqual(rules({}), ["*:table"]);
  assert.deepEqual(rules([]), ["*:table"]);
  assert.deepEqual(rules({ a: { tier: 1, sound: "x" } }), []);
  assert.deepEqual(rules({ a: { tier: 1, sound: " " } }), ["a:no-feedback"]);
  assert.deepEqual(rules({ a: { tier: 1, sound: "x", pauseMs: 30 } }), ["a:tier-ceiling"]);
  assert.deepEqual(rules({ a: { tier: 3, sound: "x", pauseMs: 400, maxPerSec: 0.5 } }), ["a:tier-ceiling", "a:pause-length"]);
  // 0.3 trauma three times a second arrives slower than it decays; four times does not.
  assert.deepEqual(rules({ a: { tier: 2, sound: "x", maxPerSec: 3 } }), []);
  assert.deepEqual(rules({ a: { tier: 2, sound: "x", maxPerSec: 3.4 } }), ["a:constant-shake", "a:flash-rate"]);
  assert.deepEqual(rules({ a: { tier: 2, sound: "x", trauma: 0, maxPerSec: 5 } }), ["a:flash-rate"]);
  assert.deepEqual(rules({ a: { tier: 1, sound: "x", actor: "player", anticipationMs: 180 } }), ["a:player-anticipation"]);
  assert.deepEqual(rules({ a: { tier: 1, sound: "x", actor: "threat" } }), ["a:threat-telegraph"]);
  assert.deepEqual(rules({ a: { tier: 1, sound: "x", actor: "threat", telegraphMs: 300 } }), []);
  assert.deepEqual(rules({ a: { tier: 1, sound: "x", actor: "npc" } }), ["a:actor"]);
  // Three small tables may be all large; from four events up, a third at most.
  const large = { tier: 3, sound: "x", maxPerSec: 0.5 };
  assert.deepEqual(rules({ a: large, b: large }), []);
  assert.deepEqual(rules({ a: large, b: large, c: { tier: 1, sound: "x" }, d: { tier: 1, sound: "x" } }), ["*:flat-tiers"]);
  // Each event settles on its own (0.3 x 3/s = 0.9/s), but two of them together do not.
  const busy = { tier: 2, sound: "x", maxPerSec: 3 };
  assert.deepEqual(rules({ a: busy, b: busy }), ["*:constant-shake"]);
  assert.deepEqual(rules({ a: large, b: { tier: 2, sound: "x", maxPerSec: 1 }, c: { tier: 1, sound: "x" } }), []);
});

test("the recipe events and the good fixture agree with the lint", () => {
  assert.deepEqual(lintEvents({ ...RECIPE_EVENTS }), []);
  const fixture = JSON.parse(readFileSync(new URL("../fixtures/events.json", import.meta.url), "utf8")).events;
  for (const name of Object.keys(RECIPE_EVENTS)) assert.ok(fixture[name], `fixture carries ${name}`);
});
