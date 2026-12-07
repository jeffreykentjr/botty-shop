// The three event tiers as data. Every number here is a house default; a game
// overrides a tier by passing its own table to createJuice({ tiers }).

export const CHANNELS = Object.freeze(["ease", "squash", "sound", "flash", "particles", "shake", "pause", "kick"]);

export const TIERS = Object.freeze({
  1: Object.freeze({
    name: "small",
    channels: Object.freeze(["ease", "squash", "sound"]),
    trauma: 0, pauseMs: 0, flashMs: 0, squash: 0.08, particles: 0, kick: 0,
  }),
  2: Object.freeze({
    name: "medium",
    channels: Object.freeze(["ease", "squash", "sound", "flash", "particles", "shake"]),
    trauma: 0.3, pauseMs: 0, flashMs: 60, squash: 0.15, particles: 8, kick: 0,
  }),
  3: Object.freeze({
    name: "large",
    channels: Object.freeze(["ease", "squash", "sound", "flash", "particles", "shake", "pause", "kick"]),
    trauma: 0.6, pauseMs: 80, flashMs: 100, squash: 0.25, particles: 24, kick: 0.5,
  }),
});

/** Ceilings shared by the runtime and the gate. */
export const LIMITS = Object.freeze({
  maxPauseMs: 150,            // longest single hit pause
  flashesPerSec: 3,           // flashes allowed in any one-second window
  reducedPulsesPerSec: 1,     // outline pulses allowed per second under reduce motion
  traumaDecayPerSec: 1,       // linear decay: full trauma is gone in one second
  variationChance: 1 / 3,     // one event in three takes the harmless variation
  maxTier3Share: 1 / 3,       // at most a third of a game's events are large
  playerAnticipationMaxMs: 100,
  threatTelegraphMinMs: 300,
});

export const TIER_NAMES = Object.freeze({ small: 1, medium: 2, large: 3 });

/** Accept 1 | 2 | 3 or "small" | "medium" | "large". Returns 1, 2, 3 or undefined. */
export function tierNumber(tier) {
  if (tier === 1 || tier === 2 || tier === 3) return tier;
  return TIER_NAMES[tier];
}
