// Event-table lint. The gate (bin/juice-gate.mjs) and defineEvents() share these rules.

import { TIERS, LIMITS, tierNumber } from "./tiers.js";

export const EVENT_KEYS = Object.freeze([
  "tier", "sound", "particles", "particleCount", "text", "trauma", "pauseMs", "flashMs", "squash", "kick",
  "maxPerSec", "actor", "anticipationMs", "telegraphMs", "vary", "note",
]);

const isNumber = (value) => typeof value === "number" && Number.isFinite(value);

/** Resolve an event's channel values against its tier. */
export function effective(def, tiers = TIERS) {
  const tier = tiers[tierNumber(def.tier)];
  const pick = (key) => (isNumber(def[key]) ? def[key] : tier[key]);
  return {
    trauma: pick("trauma"), pauseMs: pick("pauseMs"), flashMs: pick("flashMs"),
    squash: pick("squash"), kick: pick("kick"),
    particleCount: isNumber(def.particleCount) ? def.particleCount : tier.particles,
  };
}

/**
 * Lint an event table. Returns a list of { event, rule, structural, message }.
 * Structural problems make the table unusable and defineEvents() throws on them;
 * the rest are design failures the gate reports.
 */
export function lintEvents(events, options = {}) {
  const tiers = options.tiers ?? TIERS;
  const limits = { ...LIMITS, ...options.limits };
  const problems = [];
  const add = (event, rule, message, structural = false) => problems.push({ event, rule, structural, message });

  if (!events || typeof events !== "object" || Array.isArray(events)) {
    add("*", "table", "the event table must be an object of name -> definition", true);
    return problems;
  }
  const names = Object.keys(events);
  if (names.length === 0) add("*", "table", "the event table is empty: every gameplay event needs an entry");

  for (const name of names) {
    const def = events[name];
    if (!def || typeof def !== "object") {
      add(name, "shape", "definition must be an object", true);
      continue;
    }
    const tierId = tierNumber(def.tier);
    if (!tierId) {
      add(name, "tier", `tier must be 1, 2 or 3 (small, medium, large); got ${JSON.stringify(def.tier)}`, true);
      continue;
    }
    for (const key of Object.keys(def)) {
      if (!EVENT_KEYS.includes(key)) add(name, "unknown-key", `unknown key "${key}"`, true);
    }
    for (const key of ["trauma", "pauseMs", "flashMs", "kick", "particleCount", "maxPerSec", "anticipationMs", "telegraphMs"]) {
      if (key in def && !(isNumber(def[key]) && def[key] >= 0)) add(name, "range", `${key} must be a number >= 0`, true);
    }
    if ("squash" in def && !(isNumber(def.squash) && Math.abs(def.squash) <= 0.9)) {
      add(name, "range", "squash must be a number in [-0.9, 0.9]", true);
    }
    if (problems.some((problem) => problem.event === name && problem.structural)) continue;

    // Every event confirms itself outside the visual channel.
    if (typeof def.sound !== "string" || def.sound.trim() === "") {
      add(name, "no-feedback", "no sound cue: every event needs a non-visual confirmation that survives reduce motion");
    }

    // An override stays inside its tier, so escalation keeps its meaning.
    const value = effective(def, tiers);
    const next = tiers[tierId + 1];
    const traumaCeiling = next ? next.trauma : 1;
    const pauseCeiling = next ? next.pauseMs : limits.maxPauseMs;
    if (value.trauma > traumaCeiling) {
      add(name, "tier-ceiling", `trauma ${value.trauma} exceeds the tier ${tierId} ceiling ${traumaCeiling}; raise the tier instead`);
    }
    if (value.pauseMs > pauseCeiling) {
      add(name, "tier-ceiling", `pauseMs ${value.pauseMs} exceeds the tier ${tierId} ceiling ${pauseCeiling}; raise the tier instead`);
    }
    if (value.pauseMs > limits.maxPauseMs) {
      add(name, "pause-length", `pauseMs ${value.pauseMs} exceeds ${limits.maxPauseMs} ms`);
    }

    // Constant shake: trauma arriving at least as fast as it decays never reaches zero.
    if (value.trauma > 0) {
      if (!isNumber(def.maxPerSec)) {
        add(name, "rate", "adds trauma but declares no maxPerSec (the most often it can fire in one second)");
      } else if (value.trauma * def.maxPerSec >= limits.traumaDecayPerSec) {
        add(name, "constant-shake",
          `trauma ${value.trauma} x ${def.maxPerSec}/s = ${(value.trauma * def.maxPerSec).toFixed(2)}/s, ` +
          `not below the ${limits.traumaDecayPerSec}/s decay: the screen never settles`);
      }
    }
    if (value.flashMs > 0 && isNumber(def.maxPerSec) && def.maxPerSec > limits.flashesPerSec) {
      add(name, "flash-rate", `flashes up to ${def.maxPerSec}/s; the cap is ${limits.flashesPerSec}/s`);
    }

    // Player actions favour responsiveness; threats favour readability.
    if (def.actor !== undefined && def.actor !== "player" && def.actor !== "threat") {
      add(name, "actor", `actor must be "player" or "threat"; got ${JSON.stringify(def.actor)}`, true);
    }
    if (def.actor === "player" && isNumber(def.anticipationMs) && def.anticipationMs > limits.playerAnticipationMaxMs) {
      add(name, "player-anticipation",
        `anticipationMs ${def.anticipationMs} exceeds ${limits.playerAnticipationMaxMs} ms: the control feels unresponsive`);
    }
    if (def.actor === "threat" && !(isNumber(def.telegraphMs) && def.telegraphMs >= limits.threatTelegraphMinMs)) {
      add(name, "threat-telegraph",
        `a threat needs telegraphMs of at least ${limits.threatTelegraphMinMs} ms so the player can respond`);
    }
  }

  // Constant shake across events: two events each under the decay rate can still, firing
  // together at their declared rates, add trauma faster than it decays.
  const rates = names.filter((name) => {
    const def = events[name];
    return def && typeof def === "object" && tierNumber(def.tier) && isNumber(def.maxPerSec) && effective(def, tiers).trauma > 0;
  }).map((name) => [name, effective(events[name], tiers).trauma * events[name].maxPerSec]);
  const combined = rates.reduce((sum, [, rate]) => sum + rate, 0);
  if (rates.length > 1 && combined >= limits.traumaDecayPerSec
      && rates.every(([, rate]) => rate < limits.traumaDecayPerSec)) {
    add("*", "constant-shake",
      `${rates.map(([name, rate]) => `${name} ${rate.toFixed(2)}/s`).join(" + ")} = ${combined.toFixed(2)}/s together, ` +
      `not below the ${limits.traumaDecayPerSec}/s decay: the screen never settles when they fire at once`);
  }

  // Escalation: if most events are large, large means nothing.
  const tiered = names.filter((name) => events[name] && tierNumber(events[name].tier));
  const large = tiered.filter((name) => tierNumber(events[name].tier) === 3);
  if (tiered.length >= 4 && large.length / tiered.length > limits.maxTier3Share + 1e-9) {
    add("*", "flat-tiers",
      `${large.length} of ${tiered.length} events are tier 3; at most ${Math.floor(tiered.length * limits.maxTier3Share)} may be`);
  }
  return problems;
}

export function formatProblems(problems) {
  return problems.map((problem) => `${problem.event}: [${problem.rule}] ${problem.message}`);
}
