import { defineEvents } from "../../src/index.js";

export const events = defineEvents({
  select: { tier: 1, sound: "tick" },
  commit: { tier: 1, sound: "commit" },
  harvest: { tier: 2, sound: "harvest", particles: "chaff", maxPerSec: 2 },
});
