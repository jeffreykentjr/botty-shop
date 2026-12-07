// Legality for discrete and continuous actions.
//
// legalActions() lists discrete actions as they are ({ type: "pen" }). A continuous action, such
// as "walk to this ground point" or a herding direction, is listed once as a template whose
// "$range" maps each free number to an inclusive [min, max]:
//
//   { type: "walk", $range: { x: [0, 1280], y: [420, 800] } }
//   { type: "herd", dog: "cur", $range: { dx: [-1, 1], dy: [-1, 1] } }
//
// An action matches a template when its fixed fields equal the template's, its free fields are
// finite numbers inside their ranges, and it carries no other field. A game whose legal region is
// not a box (walkable ground with a pond in it) adds isLegal(action), which refines template
// matches only: a discrete action is legal exactly when it is listed.

export const RANGE = "$range";

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

/** True when a legalActions() entry is a continuous template. */
export const isContinuous = (entry) => Boolean(entry && typeof entry === "object" && entry[RANGE] && typeof entry[RANGE] === "object");

/** Does action match this one entry, exactly or inside its template? */
export function matchesLegal(entry, action) {
  if (!isContinuous(entry)) return same(entry, action);
  if (!action || typeof action !== "object") return false;
  const range = entry[RANGE];
  const fixed = Object.keys(entry).filter((key) => key !== RANGE);
  const free = Object.keys(range);
  for (const key of Object.keys(action)) if (!fixed.includes(key) && !free.includes(key)) return false;
  for (const key of fixed) if (!same(entry[key], action[key])) return false;
  for (const key of free) {
    const value = action[key];
    const [min, max] = range[key];
    if (typeof value !== "number" || !Number.isFinite(value) || value < min || value > max) return false;
  }
  return true;
}

/**
 * Is action legal against a legalActions() list? refine is the game's optional isLegal(action);
 * it is asked only when the action matched a template and no discrete entry.
 */
export function isLegalAction(list, action, refine) {
  let template = false;
  for (const entry of list ?? []) {
    if (!isContinuous(entry)) { if (same(entry, action)) return true; continue; }
    if (matchesLegal(entry, action)) template = true;
  }
  if (!template) return false;
  return typeof refine === "function" ? refine(action) !== false : true;
}

/** A concrete action drawn from an entry: a discrete entry as it is, a template at a seeded point. */
export function sampleLegal(entry, random) {
  if (!isContinuous(entry)) return entry;
  const { [RANGE]: range, ...fixed } = entry;
  const action = { ...fixed };
  for (const [key, [min, max]] of Object.entries(range)) action[key] = Math.round((min + (max - min) * random()) * 1000) / 1000;
  return action;
}

/** How many choices a list offers, for first-decision checks: a template counts as two on its own. */
export const choiceCount = (list) => (list ?? []).reduce((n, entry) => n + (isContinuous(entry) ? 2 : 1), 0);
