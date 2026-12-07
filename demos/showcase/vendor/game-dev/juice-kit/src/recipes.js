// Feel recipes for games without hits: management, building, herding.
// Each recipe fires one named event (so the tier table and the gate cover it)
// and composes the core primitives around it.

/** Events the recipes fire. Spread into your own table and retune. */
export const RECIPE_EVENTS = Object.freeze({
  commit: Object.freeze({ tier: 1, sound: "commit", text: "committed" }),
  consequence: Object.freeze({ tier: 2, sound: "consequence", particles: "dust", maxPerSec: 1 }),
  "flock-startle": Object.freeze({ tier: 1, sound: "flock-startle" }),
});

export const RECIPE_DEFAULTS = Object.freeze({
  commit: Object.freeze({ heapMs: 260, rollMs: 400 }),
  consequence: Object.freeze({ holdMs: 250, moveMs: 600, inkMs: 450 }),
  flock: Object.freeze({ waveSpeed: 6, jitterMs: 40, squash: 0.15, squashMs: 220 }),
});

/**
 * The player commits a resource: the heap moves with an overshoot, the HUD
 * figure rolls to the new total, and one sound confirms it.
 *
 * spec: { heap, heapProp = "amount", heapTo, figure, figureProp = "value", total, event = "commit", at }
 */
export function commitResource(juice, spec) {
  const d = RECIPE_DEFAULTS.commit;
  const cue = juice.fire(spec.event ?? "commit", { target: spec.heap, at: spec.at, value: spec.total });
  const handles = [];
  if (spec.heap && Number.isFinite(spec.heapTo)) {
    handles.push(juice.tween(spec.heap, spec.heapProp ?? "amount", spec.heapTo, spec.heapMs ?? d.heapMs, "outBack"));
  }
  if (spec.figure && Number.isFinite(spec.total)) {
    handles.push(juice.roll(spec.figure, spec.figureProp ?? "value", spec.total, spec.rollMs ?? d.rollMs,
      { format: spec.format }));
  }
  return { cue, totalMs: Math.max(spec.heapMs ?? d.heapMs, spec.rollMs ?? d.rollMs), handles };
}

/**
 * A consequence lands: hold, move the camera focus to where it happened, then
 * ink the result in. The event (sound, particles, trauma) fires as the ink starts,
 * so the sound meets the visible change.
 *
 * spec: { focus, to: {x, y, z?}, mark, markProp = "ink", event = "consequence", at, onLand, onDone }
 * Under reduce motion the camera cuts and the hold absorbs the move time.
 */
export function landConsequence(juice, spec) {
  const d = RECIPE_DEFAULTS.consequence;
  const holdMs = spec.holdMs ?? d.holdMs;
  const moveMs = spec.moveMs ?? d.moveMs;
  const inkMs = spec.inkMs ?? d.inkMs;
  const cut = juice.reduceMotion;
  const landAt = holdMs + moveMs;
  const markProp = spec.markProp ?? "ink";
  if (spec.mark) spec.mark[markProp] = 0;
  if (spec.focus && spec.to) {
    for (const axis of ["x", "y", "z"]) {
      if (!Number.isFinite(spec.to[axis]) || !Number.isFinite(spec.focus[axis])) continue;
      juice.tween(spec.focus, axis, spec.to[axis], cut ? 0 : moveMs, "inOutCubic", { delay: cut ? landAt : holdMs });
    }
  }
  const result = { cue: null, landAtMs: landAt, totalMs: landAt + inkMs, cut };
  juice.after(landAt, () => {
    result.cue = juice.fire(spec.event ?? "consequence", { target: spec.target, at: spec.at ?? spec.to });
    if (spec.mark) juice.tween(spec.mark, markProp, 1, inkMs, "outCubic", { from: 0, onDone: spec.onDone });
    spec.onLand?.(result.cue);
  });
  return result;
}

/**
 * A crowd or flock reacts to a point: the reaction spreads outward as a wave,
 * each member squashes once, one member in three takes the variation, and the
 * whole flock makes one sound. No camera shake: the flock is the surface.
 *
 * spec: { members: [{ x, y | z, scale }], origin: {x, y | z}, event = "flock-startle",
 *         waveSpeed (world units per second), jitterMs, squash, onReact(member, entry) }
 * Returns the schedule: [{ index, delayMs, variant }], in member order.
 */
export function flockReact(juice, spec) {
  const d = RECIPE_DEFAULTS.flock;
  const waveSpeed = spec.waveSpeed ?? d.waveSpeed;
  const jitterMs = spec.jitterMs ?? d.jitterMs;
  const amount = spec.squash ?? d.squash;
  const depth = (point) => (Number.isFinite(point.z) ? point.z : point.y);
  const cue = juice.fire(spec.event ?? "flock-startle", { at: spec.origin });
  const schedule = spec.members.map((member, index) => {
    const distance = Math.hypot(member.x - spec.origin.x, depth(member) - depth(spec.origin));
    // Two draws per member, always.
    const jitter = juice.rng() * jitterMs;
    const variant = juice.rng() < juice.limits.variationChance;
    const entry = { index, delayMs: (distance / waveSpeed) * 1000 + jitter, variant };
    juice.after(entry.delayMs, () => {
      if (member.scale) juice.squash(member, variant ? -amount / 2 : amount, spec.squashMs ?? d.squashMs);
      spec.onReact?.(member, entry);
    });
    return entry;
  });
  return { cue, schedule, totalMs: schedule.reduce((max, entry) => Math.max(max, entry.delayMs), 0) + (spec.squashMs ?? d.squashMs) };
}
