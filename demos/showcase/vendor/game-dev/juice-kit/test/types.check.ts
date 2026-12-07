// Compile-only check that the .d.ts files describe the API a TypeScript game uses.
// Run: npx -p typescript@5 tsc -p capabilities/juice-kit/test/tsconfig.json
import { createJuice, defineEvents, easings, mulberry32, prefersReducedMotion, TIERS, type Cue, type Juice } from "../src/index.js";
import { commitResource, flockReact, landConsequence, RECIPE_EVENTS } from "../src/recipes.js";
import { createCameraShake, createSimStepper, flashTarget } from "../src/three.js";
import { lintEvents, formatProblems } from "../src/lint.js";

const events = defineEvents({
  ...RECIPE_EVENTS,
  thud: { tier: 2, sound: "thud", particles: "dust", maxPerSec: 2 },
  crash: { tier: "large", sound: "crash", maxPerSec: 0.5 },
});
const juice: Juice = createJuice({
  rng: mulberry32(1), clock: { now: () => 0 }, reduceMotion: prefersReducedMotion(), tokens: { shake_max_px: 12 },
  shake: { exponent: 3, maxAngleDeg: 1 }, onCue: (cue: Cue) => void cue.sound,
});
juice.defineEvents(events);

const mesh = { scale: { x: 1, y: 1, z: 1 }, rotation: { x: 0, y: 0, z: 0 }, position: { x: 0, y: 0, z: 0 } };
const material = { emissive: { r: 0, g: 0, b: 0 }, color: { r: 1, g: 1, b: 1 } };
const target = flashTarget(material, { object: mesh });
const cue: Cue = juice.fire("crash", { target, at: mesh.position, direction: { x: 1, y: 0 } });
const simDt: number = juice.update(16.7);
const step = createSimStepper(1000 / 60, (ms: number) => void ms);
const steps: number = step(simDt);
juice.tween(mesh.position, "x", 4, 300, "outBack", { delay: 50, onDone: () => {} });
juice.tween(mesh.position, "y", 1, 300, easings.outBounce);
juice.squash(mesh, 0.2, 180, { axis: "y" });
const flashed: boolean = juice.flash(target);
juice.roll({ value: 0 }, "value", 100, 400, { format: (n) => `${n}` });
juice.hitPause(80);
juice.addTrauma(TIERS[2].trauma);
const act = juice.act({ anticipationMs: 50, activeMs: 50, recoveryMs: 200, controlAtMs: 150 });
const camera = createCameraShake(juice, mesh);
camera.apply();
camera.restore();
commitResource(juice, { heap: { amount: 3, scale: mesh.scale }, heapTo: 2, figure: { value: 1 }, total: 2 });
landConsequence(juice, { focus: mesh.position, to: { x: 4, z: 2 }, mark: { ink: 0 } });
flockReact(juice, { members: [mesh.position].map((p) => ({ ...p, scale: mesh.scale })), origin: { x: 0, z: 0 } });
const lines: string[] = formatProblems(lintEvents(events));
// @ts-expect-error unknown easing names are rejected at compile time
juice.tween(mesh.position, "x", 1, 100, "outCubicc");
// @ts-expect-error tier 4 does not exist
defineEvents({ a: { tier: 4, sound: "x" } });
export { cue, steps, flashed, act, lines };
