// Rules for the Phaser demo, to the rules adapter contract: pure, synchronous, seeded.
// The page runs them in a worker (worker.mjs), the way a game whose rules live in wasm does.
//
// A shepherd walks to any point of the ground, a dog is herded in any direction, and a ewe is
// penned when the dog stands by the fold. walk and herd are continuous: legalActions lists each
// once as a $range template, and isLegal keeps the shepherd out of the pond.

export const FIELD = { width: 640, height: 360 };
export const GROUND = { x: [24, 616], y: [196, 340] };
export const POND = { x: 470, y: 280, rx: 64, ry: 30 };
export const FOLD = { x: 40, y: 210, width: 110, height: 90 };
export const HERD_STEP = 48;

export function initial(level, seed) {
  return { level: level ?? "fold-01", turn: 0, flock: 6, penned: 0,
    shepherd: { x: 320, y: 240 }, dog: { x: 400, y: 300 }, rng: seed >>> 0 };
}

const inPond = ({ x, y }) => ((x - POND.x) / POND.rx) ** 2 + ((y - POND.y) / POND.ry) ** 2 <= 1;
const byFold = ({ x, y }) => x <= FOLD.x + FOLD.width + 40 && y >= FOLD.y - 20 && y <= FOLD.y + FOLD.height + 20;
const clamp = (v, [lo, hi]) => Math.min(hi, Math.max(lo, v));

export const isWin = (s) => s.penned >= s.flock;
export const isLoss = () => false;

export function actions(s) {
  if (isWin(s)) return [];
  const list = [
    { type: "walk", $range: { x: GROUND.x, y: GROUND.y } },
    { type: "herd", $range: { dx: [-1, 1], dy: [-1, 1] } },
  ];
  if (byFold(s.dog)) list.push({ type: "pen" });
  return list;
}

/** Refines the walk template: the shepherd does not walk into the pond. */
export const isLegal = (action) => action.type !== "walk" || !inPond(action);

export function apply(s, a, { lax = false } = {}) {
  const inside = (v, [lo, hi]) => typeof v === "number" && v >= lo && v <= hi;
  if (a?.type === "walk") {
    if (!lax && (!inside(a.x, GROUND.x) || !inside(a.y, GROUND.y))) throw new RangeError("off the ground");
    if (!lax && inPond(a)) throw new RangeError("into the pond");
    return { ...s, turn: s.turn + 1, shepherd: { x: a.x, y: a.y } };
  }
  if (a?.type === "herd") {
    if (!lax && (!inside(a.dx, [-1, 1]) || !inside(a.dy, [-1, 1]))) throw new RangeError("the dog cannot run that fast");
    const dog = { x: clamp(s.dog.x + a.dx * HERD_STEP, GROUND.x), y: clamp(s.dog.y + a.dy * HERD_STEP, GROUND.y) };
    return { ...s, turn: s.turn + 1, dog };
  }
  if (a?.type === "pen") {
    if (isWin(s) || !byFold(s.dog)) throw new RangeError("the dog is not at the fold");
    return { ...s, turn: s.turn + 1, penned: s.penned + 1 };
  }
  throw new RangeError(`illegal action ${JSON.stringify(a)}`);
}

const r = (n) => Math.round(n * 1000) / 1000;
export const key = (s) => `t${s.turn}|p${s.penned}|s${r(s.shepherd.x)},${r(s.shepherd.y)}|d${r(s.dog.x)},${r(s.dog.y)}`;
export const score = (s) => s.penned;
