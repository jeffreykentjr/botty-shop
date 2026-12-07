// Rules for the demo game, written to the rules adapter contract (CONTRACTS.md section a):
// pure, synchronous, seeded, no clock and no rendering.
//
// A reservoir fills when you hold and waters the field when you release.
// Deliver the goal before the turns run out, and never let the reservoir overflow.

export const LEVELS = {
  "lower-field-01": { id: "lower-field-01", goal: 9, turns: 12, capacity: 8, start_water: 4, release: 3 },
};

const next = (rng) => (Math.imul(rng, 1664525) + 1013904223) >>> 0;

export function initial(level, seed) {
  const spec = typeof level === "string" ? LEVELS[level] : level;
  if (!spec) throw new RangeError(`unknown level ${level}`);
  return { level: spec.id, goal: spec.goal, turns: spec.turns, capacity: spec.capacity, release: spec.release,
    turn: 0, water: spec.start_water, delivered: 0, rng: seed >>> 0 };
}

export const isWin = (s) => s.delivered >= s.goal;
export const isLoss = (s) => !isWin(s) && (s.water > s.capacity || s.turn >= s.turns);

export function actions(s) {
  if (isWin(s) || isLoss(s)) return [];
  return s.water >= s.release ? [{ type: "hold" }, { type: "release" }] : [{ type: "hold" }];
}

export function apply(s, a) {
  if (!actions(s).some((legal) => legal.type === a?.type)) {
    throw new RangeError(a?.type === "release" && !isWin(s) && !isLoss(s) ? `needs ${s.release} water` : `illegal action ${JSON.stringify(a)}`);
  }
  if (a.type === "release") return { ...s, turn: s.turn + 1, water: s.water - s.release, delivered: s.delivered + s.release };
  const rng = next(s.rng);
  return { ...s, turn: s.turn + 1, water: s.water + 1 + ((rng >>> 16) % 3), rng };
}

export const score = (s) => s.delivered;
export const key = (s) => `t${s.turn}|w${s.water}|d${s.delivered}|r${s.rng}`;

/** 0 decided, 1 on a knife edge: deliveries still needed against turns left. */
export function tension(s) {
  if (isWin(s) || isLoss(s)) return 0;
  const needed = Math.ceil((s.goal - s.delivered) / s.release);
  return Math.min(1, needed / Math.max(1, s.turns - s.turn));
}
