// The demo world, shared by the headless run (run.mjs) and the page (index.html).
// It is a small game-shaped consumer: one event table, one juice instance, one
// cue listener that owns sound and particles, and a simulation stepped by the
// hit-pause-scaled dt that juice.update() returns.

import { createJuice, mulberry32 } from "../src/index.js";
import { commitResource, flockReact, landConsequence, RECIPE_EVENTS } from "../src/recipes.js";

export const EVENTS = {
  ...RECIPE_EVENTS,
  tap: { tier: 1, sound: "tick" },
  thud: { tier: 2, sound: "thud", particles: "dust", maxPerSec: 2 },
  crash: { tier: 3, sound: "crash", particles: "debris", text: "Bank breached", maxPerSec: 0.5 },
};

export const SCENES = ["tap", "thud", "crash", "commit", "consequence", "flock"];

export function createDemo({ seed = 1, reduceMotion = false, onCue } = {}) {
  const rng = mulberry32(seed);
  const juice = createJuice({ rng, reduceMotion });
  juice.defineEvents(EVENTS);

  const layout = mulberry32(seed ^ 0x9e3779b9); // content stream: placement only
  const world = {
    crate: { x: 250, y: 330, scale: { x: 1, y: 1 }, flash: 0, outline: 0 },
    pendulum: { angle: 0.9, velocity: 0 },
    heap: { x: 520, y: 360, amount: 12, scale: { x: 1, y: 1 }, flash: 0, outline: 0 },
    store: { value: 40 },
    focus: { x: 0, y: 0 },
    field: { x: 1500, y: 330, ink: 0, scale: { x: 1, y: 1 }, flash: 0, outline: 0 },
    flock: Array.from({ length: 28 }, (_, i) => ({
      x: 640 + (i % 7) * 34 + layout() * 14,
      y: 120 + Math.floor(i / 7) * 30 + layout() * 12,
      scale: { x: 1, y: 1 },
      turned: false,
    })),
    particles: [],
    banner: { text: "", alpha: 0 },
  };

  juice.on((cue) => {
    // Particles draw from the same fx stream, after the cue, in a fixed order.
    const origin = cue.position ?? world.crate;
    for (let i = 0; i < cue.particleCount; i += 1) {
      const angle = rng() * Math.PI * 2;
      const speed = 60 + rng() * 180;
      world.particles.push({ x: origin.x, y: origin.y, vx: Math.cos(angle) * speed, vy: Math.sin(angle) * speed - 80, life: 1 });
    }
    if (cue.text) {
      world.banner.text = cue.text;
      world.banner.alpha = 1;
      juice.tween(world.banner, "alpha", 0, 600, "inCubic", { delay: 900 });
    }
    onCue?.(cue);
  });

  const actions = {
    tap: () => juice.fire("tap", { target: world.crate, at: world.crate }),
    thud: () => juice.fire("thud", { target: world.crate, at: world.crate }),
    crash: () => juice.fire("crash", { target: world.crate, at: world.crate, direction: { x: 1, y: 0 } }),
    commit: () => {
      if (world.heap.amount < 3) return actions.restock();
      world.store.value += 3;
      return commitResource(juice, {
        heap: world.heap, heapTo: Math.round(world.heap.amount) - 3, figure: world.store, total: world.store.value, at: world.heap,
      });
    },
    restock: () => juice.tween(world.heap, "amount", 12, 400, "outBack"),
    consequence: () => {
      const home = { x: 0, y: 0 };
      return landConsequence(juice, {
        focus: world.focus, to: { x: 1020, y: 0 }, mark: world.field, target: world.field, at: world.field,
        onDone: () => {
          juice.tween(world.focus, "x", home.x, juice.reduceMotion ? 0 : 700, "inOutCubic", { delay: 900 });
        },
      });
    },
    flock: () => flockReact(juice, {
      members: world.flock, origin: { x: 640, y: 210 }, waveSpeed: 420,
      onReact: (member, entry) => { member.turned = entry.variant; },
    }),
  };

  function step(dtMs) {
    const simDt = juice.update(dtMs) / 1000;
    // Simulation: a pendulum. It stops dead during a hit pause while the HUD keeps moving.
    const p = world.pendulum;
    p.velocity += -9 * Math.sin(p.angle) * simDt;
    p.angle += p.velocity * simDt;
    // Presentation: particles run on frame time.
    const dt = dtMs / 1000;
    for (const particle of world.particles) {
      particle.vy += 500 * dt;
      particle.x += particle.vx * dt;
      particle.y += particle.vy * dt;
      particle.life -= dt * 1.6;
    }
    world.particles = world.particles.filter((particle) => particle.life > 0);
    return simDt * 1000;
  }

  return { juice, world, actions, step };
}

/** Run one scene for `ms` at a fixed 60 Hz step and return a JSON-serializable trace. */
export function runScene(name, { seed = 1, reduceMotion = false, ms = 2400 } = {}) {
  const cues = [];
  const demo = createDemo({ seed, reduceMotion, onCue: (cue) => cues.push(cue) });
  const frames = [];
  const stepMs = 1000 / 60;
  demo.actions[name]();
  for (let frame = 0; frame * stepMs < ms; frame += 1) {
    const simDt = demo.step(stepMs);
    const shake = demo.juice.shake2d();
    frames.push({
      t: demo.juice.time, simDt, trauma: demo.juice.trauma, shake: demo.juice.shake, offset: [shake.x, shake.y, shake.angle],
      crate: [demo.world.crate.scale.x, demo.world.crate.scale.y, demo.world.crate.flash, demo.world.crate.outline],
      heap: demo.world.heap.amount, store: demo.world.store.value,
      focus: demo.world.focus.x, ink: demo.world.field.ink,
      flock: demo.world.flock.map((member) => member.scale.y),
      particles: demo.world.particles.length,
    });
  }
  return { scene: name, seed, reduceMotion, cues, frames, state: demo.juice.state() };
}
