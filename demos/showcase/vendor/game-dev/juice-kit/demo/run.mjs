#!/usr/bin/env node
// Headless demo: run every scene on a fixed clock and a seeded RNG, print what
// happened, and exit non-zero if two runs with the same seed differ.

import { createHash } from "node:crypto";
import { LIMITS, shakeFromTrauma, TIERS } from "../src/index.js";
import { runScene, SCENES } from "./scenes.js";

const hash = (value) => createHash("sha256").update(JSON.stringify(value)).digest("hex").slice(0, 12);
const pct = (value) => `${(value * 100).toFixed(1)}%`;
const pad = (value, width) => String(value).padEnd(width);

console.log("Tiers");
console.log(`  ${pad("tier", 10)}${pad("channels", 10)}${pad("trauma", 8)}${pad("pause", 8)}${pad("flash", 8)}${pad("squash", 8)}particles`);
for (const id of [1, 2, 3]) {
  const tier = TIERS[id];
  console.log(`  ${pad(`${id} ${tier.name}`, 10)}${pad(tier.channels.length, 10)}${pad(tier.trauma, 8)}${pad(`${tier.pauseMs} ms`, 8)}${pad(`${tier.flashMs} ms`, 8)}${pad(tier.squash, 8)}${tier.particles}`);
}

console.log("\nTrauma to shake");
console.log(`  ${pad("trauma", 8)}${pad("squared", 10)}cubed`);
for (const trauma of [0.3, 0.6, 0.9]) {
  console.log(`  ${pad(trauma, 8)}${pad(pct(shakeFromTrauma(trauma, 2)), 10)}${pct(shakeFromTrauma(trauma, 3))}`);
}
console.log(`  decay ${LIMITS.traumaDecayPerSec}/s, linear: a tier 3 event (0.6) settles in ${(0.6 / LIMITS.traumaDecayPerSec) * 1000} ms`);

console.log("\nScenes (seed 1, 60 Hz fixed step)");
let failed = false;
for (const name of SCENES) {
  const first = runScene(name);
  const second = runScene(name);
  const reduced = runScene(name, { reduceMotion: true });
  const same = hash(first) === hash(second);
  failed ||= !same;
  const peakShake = Math.max(...first.frames.map((frame) => frame.shake));
  const peakOffset = Math.max(...first.frames.map((frame) => Math.hypot(frame.offset[0], frame.offset[1])));
  const held = first.frames.filter((frame) => frame.simDt < 1e-9).length;
  const settled = first.frames.findIndex((frame, i) => i > 0 && frame.trauma === 0 && first.frames[i - 1].trauma > 0);
  const reducedOffset = Math.max(...reduced.frames.map((frame) => Math.hypot(frame.offset[0], frame.offset[1])));
  const reducedFlash = Math.max(...reduced.frames.map((frame) => frame.crate[2]));
  const reducedOutline = Math.max(...reduced.frames.map((frame) => Math.max(frame.crate[3])));
  console.log(`  ${name}`);
  for (const cue of first.cues) {
    console.log(`    cue @${Math.round(cue.at)} ms  ${cue.event}  tier ${cue.tier} (${cue.tierName})  sound=${cue.sound}` +
      `  particles=${cue.particleCount}  variant=${cue.variant}`);
  }
  console.log(`    peak shake ${pct(peakShake)}, peak offset ${peakOffset.toFixed(1)} px, sim frames held ${held}` +
    (settled > 0 ? `, settled at ${Math.round(first.frames[settled].t)} ms` : ""));
  if (name === "commit") {
    const low = Math.min(...first.frames.map((frame) => frame.heap));
    console.log(`    heap 12 -> ${first.frames.at(-1).heap} (overshoots to ${low.toFixed(2)}), figure 40 -> ${first.frames.at(-1).store}`);
  }
  if (name === "consequence") {
    const moveStart = first.frames.find((frame) => frame.focus !== 0);
    const inkStart = first.frames.find((frame) => frame.ink > 0);
    console.log(`    hold until ${Math.round(moveStart.t)} ms, ink starts at ${Math.round(inkStart.t)} ms, ink ${first.frames.at(-1).ink}`);
  }
  if (name === "flock") {
    const firstMove = (index) => first.frames.find((frame) => frame.flock[index] !== 1)?.t ?? -1;
    const times = first.frames[0].flock.map((_, index) => firstMove(index));
    console.log(`    ${times.filter((time) => time >= 0).length} of ${times.length} members react, ` +
      `first at ${Math.round(Math.min(...times))} ms, last at ${Math.round(Math.max(...times))} ms`);
  }
  console.log(`    reduce motion: peak offset ${reducedOffset.toFixed(1)} px, flash ${reducedFlash}, outline pulse ${reducedOutline.toFixed(2)}, ` +
    `cues ${reduced.cues.length}`);
  console.log(`    determinism: ${hash(first)} ${same ? "==" : "!="} ${hash(second)}`);
}

if (failed) {
  console.error("\nFAIL: two runs with the same seed differ.");
  process.exit(1);
}
console.log("\nEvery scene is byte-identical across two runs. Open the page with: npm --prefix capabilities/juice-kit run demo:serve");
