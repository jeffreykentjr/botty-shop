// Everything the player can cause or witness, with its tier. Playbook 04 step 3.
// Sounds name entries in assets/audio/pack.json, or the synthesized cues in audio.js.
import { defineEvents } from "../../vendor/game-dev/juice-kit/src/index.js";

export const events = defineEvents({
  "ui.focus": { tier: 1, sound: "ui-focus", note: "move between part slots" },
  "ui.back": { tier: 1, sound: "ui-back", note: "leave the course for the garage" },
  "part.cycle": { tier: 1, sound: "ui-cycle", note: "next or previous part in a slot" },
  "part.mount": { tier: 2, sound: "part-mount", particles: "dust", trauma: 0, note: "a part drops onto its mount" },
  "part.refuse": { tier: 2, sound: "ui-refuse", particles: "dust", trauma: 0, text: "Rubs the arch", note: "a tire too tall for the arch bounces off" },
  "drive.start": { tier: 2, sound: "ui-confirm", trauma: 0, note: "the car leaves the turntable" },
  "lap.checkpoint": { tier: 1, sound: "checkpoint" },
  "lap.complete": { tier: 2, sound: "lap", trauma: 0, text: "Lap" },
  "lap.best": { tier: 2, sound: "lap-best", trauma: 0, text: "Best lap" },
  "hit.cone": { tier: 1, sound: "hit-cone", particles: "dust" },
  "hit.prop": { tier: 2, sound: "hit-crate", particles: "dust", trauma: 0.15, maxPerSec: 1 },
  "hit.scrape": { tier: 2, sound: "hit-scrape", particles: "sparks", trauma: 0.2, maxPerSec: 1 },
  "hit.wall": { tier: 3, sound: "hit-wall", particles: "sparks", trauma: 0.5, pauseMs: 40, maxPerSec: 0.8 },
});
