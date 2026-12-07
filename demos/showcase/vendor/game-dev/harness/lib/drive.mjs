// Page-side calls shared by gd-capture and gd-route.

import { mulberry32, streamSeed } from "../src/rng.mjs";
import { isLegalAction, sampleLegal } from "../src/legal.mjs";

/** Everything the node side reads after a step. */
export const snapshot = (page) => page.evaluate(() => {
  const game = window.__game;
  const state = game.state();
  const legal = game.legalActions();
  const scene = game.sceneReport();
  return {
    at_ms: Math.round(game.clock.now() * 1000) / 1000,
    key: String(state.key ?? ""),
    legal,
    guidance: game.guidance ? game.guidance() : null,
    tension: game.tension ? game.tension() : null,
    ui: scene.ui,
    draw_calls: scene.draw_calls,
    triangles: scene.triangles,
    programs: scene.programs,
    halted: game.halted,
    events: game.trace.events.length,
    over: Boolean(state.is_win || state.is_loss || state.over),
    is_win: Boolean(state.is_win),
    is_loss: Boolean(state.is_loss),
    score: typeof state.score === "number" ? state.score : null,
    mode: game.clock.mode,
    step_ms: game.clock.stepMs,
  };
});

export const act = (page, action) => page.evaluate((a) => window.__game.act(a), action);

/** Fixed clock: advance engine time. Real clock: wait on the wall clock. */
export async function advance(page, ms, mode) {
  if (ms <= 0) return;
  if (mode === "fixed") await page.evaluate((n) => { window.__game.clock.advance(n); }, ms);
  else await page.waitForTimeout(ms);
}

/** Real pointer or keyboard input. Returns the trace event it produced, or null. */
export async function input(page, spec) {
  const before = await page.evaluate(() => window.__game.trace.events.length);
  if (spec.kind === "click") {
    if (spec.selector) await page.click(spec.selector, { timeout: 5000 });
    else await page.mouse.click(spec.x, spec.y);
  } else if (spec.kind === "key") {
    await page.keyboard.press(spec.key);
  } else if (spec.kind === "move") {
    await page.mouse.move(spec.x, spec.y);
  } else {
    throw new Error(`unknown input kind ${JSON.stringify(spec.kind)} (use click, key or move)`);
  }
  // An act whose rules reply comes from a worker is recorded when the reply lands.
  return page.evaluate(async (from) => {
    const game = window.__game;
    if (game.pending && game.settled) await game.settled({ maxMs: 0 });
    return game.trace.events.slice(from).find((event) => event.kind === "action") ?? null;
  }, before);
}

/** Seeded action pickers for bot routes. Each takes a snapshot and returns an action or null. */
export function bot(name, seed) {
  const random = mulberry32(streamSeed(seed >>> 0, `bot:${name}`));
  // A continuous entry ($range) is played at a seeded point inside its range.
  const pick = (legal) => { const entry = legal[Math.floor(random() * legal.length)]; return entry ? sampleLegal(entry, random) : null; };
  const policies = {
    random: (snap) => pick(snap.legal),
    first: (snap) => (snap.legal[0] ? sampleLegal(snap.legal[0], () => 0.5) : null),
    // Follow the prompt when it asks for a legal action, otherwise choose at random.
    guided: (snap) => {
      const want = snap.guidance?.expects;
      if (want && isLegalAction(snap.legal, want)) return want;
      return pick(snap.legal);
    },
  };
  if (!policies[name]) throw new Error(`unknown bot ${JSON.stringify(name)} (use ${Object.keys(policies).join(", ")})`);
  return policies[name];
}

/** Screenshot the viewport as a filter-0 RGB PNG buffer. */
export async function shoot(page, normalize) {
  const raw = await page.screenshot({ type: "png", animations: "disabled", caret: "hide", scale: "css" });
  return normalize(raw);
}
