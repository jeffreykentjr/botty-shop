# juice-kit

Game feel as data and a few primitives: trauma shake, eased tweens, hit pause, squash, flash, number roll and three event tiers, with a reduce-motion mode and recipes for games that have no hits. Plain ES modules with `.d.ts` files, no build step, no dependencies. The three.js adapter imports nothing; it touches fields every three.js camera, object and material already has.

Everything runs on the time you pass to `update()` and the RNG you pass to `createJuice()`, so a fixed clock and a seed give byte-identical captures.

Playbook: [04 game feel](../../playbooks/04-game-feel.md).

## Commands

Run from the repository root.

```sh
npm --prefix capabilities/juice-kit test              # 38 unit tests
npm --prefix capabilities/juice-kit run demo          # headless: every scene twice, fails if the runs differ
npm --prefix capabilities/juice-kit run demo:serve    # the page, at http://127.0.0.1:4174/demo/index.html
npm --prefix capabilities/juice-kit run gate          # lint fixtures/events.json, exit 0
npm --prefix capabilities/juice-kit run gate:negative # the three negative fixtures must all fail
node capabilities/juice-kit/bin/juice-gate.mjs capabilities/juice-kit/fixtures/negative/no-feedback.json  # exit 1
```

In a game that vendored the kit:

```sh
python3 tools/vendor.py juice-kit --game /path/to/game
node vendor/game-dev/juice-kit/bin/juice-gate.mjs src/feel/events.js
```

## Use

```js
// src/feel/events.js: the one table of everything the player can cause or witness
import { defineEvents } from "../../vendor/game-dev/juice-kit/src/index.js";
import { RECIPE_EVENTS } from "../../vendor/game-dev/juice-kit/src/recipes.js";

export const events = defineEvents({
  ...RECIPE_EVENTS,                                   // commit, consequence, flock-startle
  select: { tier: 1, sound: "tick" },
  latch:  { tier: 2, sound: "latch", particles: "dust", trauma: 0 },   // a local beat, no camera shake
  breach: { tier: 3, sound: "breach", particles: "spray", text: "Bank breached", maxPerSec: 0.5 },
});
```

```js
// src/feel/index.js
import { createJuice, prefersReducedMotion } from "../../vendor/game-dev/juice-kit/src/index.js";
import { createCameraShake, createSimStepper, flashTarget } from "../../vendor/game-dev/juice-kit/src/three.js";
import { events } from "./events.js";

export const juice = createJuice({
  rng: window.__game.rng("fx"),          // the effects stream; never the sim stream
  clock: window.__game.clock,            // update() with no argument reads clock.now()
  reduceMotion: settings.reduceMotion ?? prefersReducedMotion(),
  tokens: design.motion,                 // DESIGN.md motion.shake_max_px
  shake: { exponent: 2, maxAngleDeg: 1.5 },
});
juice.defineEvents(events);
juice.on((cue) => {                      // the game owns sound and particles
  if (cue.sound) audio.play(cue.sound, { detuneCents: cue.detune * 60, variant: cue.variant });
  if (cue.particleCount) particles.burst(cue.particles, cue.position, cue.particleCount);
  if (cue.text) hud.announce(cue.text);
});

const cameraShake = createCameraShake(juice, camera);
const stepWorld = createSimStepper(1000 / 60, () => world.step());   // Rapier fixed step

function frame() {
  const simMs = juice.update();          // presentation advances; simMs is held during a hit pause
  stepWorld(simMs);
  controls.update();
  cameraShake.render(renderer, scene);   // rotation-only shake, restored after the draw
}

// Anywhere in game code:
const gate = flashTarget(gateMesh.material, { object: gateMesh });
juice.fire("breach", { target: gate, at: gateMesh.position, direction: { x: 1, y: 0 } });
```

A 2D or DOM view applies `juice.shake2d()` instead: `ctx.translate(s.x, s.y); ctx.rotate(s.angle)`. Draw the HUD outside that transform.

## API

All durations are milliseconds.

| Call | Behaviour |
| --- | --- |
| `createJuice({ rng, clock, reduceMotion, tiers, limits, shake, tokens, onCue })` | One instance per game. `rng` defaults to a fixed seed. |
| `update(dtMs?)` | Advance. Returns simulation ms after hit pause. With no argument it reads `clock.now()`. |
| `defineEvents(table)` / `juice.defineEvents(table)` | Validate a table; the method also registers it. Throws on a bad tier, an unknown key or a bad range. |
| `fire(name, ctx)` | Apply the event's tier bundle to `ctx.target`, add trauma, pause, kick against `ctx.direction`, and hand a cue to every listener. Draws two RNG values per call. Returns the cue. |
| `on(listener)` | Receive cues: `{ event, tier, tierName, at, sound, particles, particleCount, text, variant, detune, position, value, flashed, reduced }`. |
| `addTrauma(x)` | Trauma is clamped to [0, 1] and decays linearly at 1 per second. |
| `shake2d()` | `{ x, y, angle }`: pixels and radians. Translation plus rotation. |
| `shake3d()` | `{ pitch, yaw, roll }` in radians. Rotation only, at most `maxAngleDeg`. |
| `kick(x, y, amount)` | Push the view along a direction and ease back in 120 ms. `fire` kicks opposite to `ctx.direction` on tier 3. |
| `hitPause(ms, scale = 0)` | Hold simulation time. Capped at 150 ms; a longer pause replaces a shorter one, pauses never add up. Tweens, shake and the HUD keep running. |
| `tween(obj, prop, to, ms, ease = "outCubic", { from, delay, sim, onDone })` | Ease a numeric property. A new tween on the same property replaces the old one. `sim: true` runs it on simulation time. |
| `squash(target, amount, ms = 180, { axis })` | Scale one axis by `1 - amount` and the others to keep volume, then recover with `outBack`. Negative `amount` stretches. |
| `flash(target, { ms = 80 })` | `target.flash` goes 1 to 0. Returns `false` when the cap of 3 per second dropped it. |
| `roll(obj, prop, to, ms = 400, { from, step = 1, format })` | Roll a displayed number; whole steps on the way, exactly `to` at the end. |
| `act({ anticipationMs, activeMs, recoveryMs, controlAtMs, onStrike, onControl, onDone })` | Phase an action on simulation time. Control returns at `controlAtMs` while recovery continues. |
| `after(ms, fn, { sim })` | One-shot timer on the kit's clock. |
| `setReduceMotion(bool)`, `state()`, `clear()`, `log` | Live switch, JSON snapshot, reset, the last 256 cues. |

Easings (31): `linear` and `in`, `out`, `inOut` of `Quad`, `Cubic`, `Quart`, `Quint`, `Sine`, `Expo`, `Circ`, `Back`, `Elastic`, `Bounce`. An unknown name throws. The default is `outCubic`; `linear` is there for meters and has to be asked for.

Flash targets are plain objects: the kit writes `target.flash` and `target.outline` (0 to 1), or calls `target.setFlash(v)` and `target.setOutline(v)` when they exist. `flashTarget(material, { color, object, outline })` from `src/three.js` builds one that tints `emissive` (or `color`) and restores it.

## Tiers

Defined in [`src/tiers.js`](src/tiers.js). Every number is a house default; pass `tiers` to `createJuice` to replace the table.

| Tier | Channels | Trauma | Shake at that trauma (squared / cubed) | Hit pause | Flash | Squash | Particles | Kick |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 small | 3: ease, squash, sound | 0 | 0 | 0 ms | 0 ms | 0.08 | 0 | 0 |
| 2 medium | 6: plus flash, particles, shake | 0.3 | 9% / 2.7% | 0 ms | 60 ms | 0.15 | 8 | 0 |
| 3 large | 8: plus pause, kick | 0.6 | 36% / 21.6% | 80 ms | 100 ms | 0.25 | 24 | 0.5 |

An event overrides any channel value (`trauma`, `pauseMs`, `flashMs`, `squash`, `kick`, `particleCount`) up to the default of the next tier. Past that, raise the tier.

## Reduce motion

`createJuice({ reduceMotion: true })` or `juice.setReduceMotion(true)`:

| Channel | Normal | Reduce motion |
| --- | --- | --- |
| Shake and kick | trauma squared or cubed | 0, in both `shake2d()` and `shake3d()` |
| Flash | `target.flash` 1 to 0, at most 3 per second | no flash; `target.outline` rises and falls once over 400 ms, at most 1 per second |
| Camera move in `landConsequence` | 600 ms ease | a cut at the same moment |
| Sound, text, particles, tweens, squash, number roll, hit pause | on | on |

Simulation timing is identical in both modes, so a replay does not depend on the setting.

## Recipes for games without hits

[`src/recipes.js`](src/recipes.js). Each fires one named event, so the tier table and the gate cover it.

| Recipe | Beat | Defaults |
| --- | --- | --- |
| `commitResource(juice, { heap, heapTo, figure, total })` | The heap moves to its new level with an overshoot, the HUD figure rolls to the new total, one sound. Tier 1: no shake, no pause. | heap 260 ms `outBack`, roll 400 ms |
| `landConsequence(juice, { focus, to, mark })` | Hold, move the camera focus to the place, then ink the result in. The event fires as the ink starts so the sound meets the visible change. Tier 2. | hold 250 ms, move 600 ms `inOutCubic`, ink 450 ms `outCubic` |
| `flockReact(juice, { members, origin, waveSpeed })` | The reaction spreads outward from the origin. Each member squashes once, one in three stretches instead, one sound for the whole flock, no camera shake. Returns the schedule. Tier 1. | wave 6 world units per second, jitter up to 40 ms, squash 0.15 over 220 ms |

The demo page plays all three beside the three hit tiers.

## Gate

`bin/juice-gate.mjs <events.json | events.js>` exits 1 when a table breaks a rule:

| Rule | Fails when |
| --- | --- |
| `tier` | an event has no tier, or one outside 1 to 3 |
| `no-feedback` | an event has no `sound`: nothing confirms it once motion is reduced |
| `rate` | an event adds trauma and declares no `maxPerSec` |
| `constant-shake` | trauma times `maxPerSec` is 1 per second or more for one event, or summed over the events that add trauma, so trauma can arrive as fast as it decays |
| `flash-rate` | a flashing event can fire more than 3 times a second |
| `tier-ceiling`, `pause-length` | an override exceeds the next tier's default, or a pause exceeds 150 ms |
| `flat-tiers` | with four or more events, more than a third are tier 3 |
| `player-anticipation` | a `player` event has `anticipationMs` over 100 |
| `threat-telegraph` | a `threat` event has `telegraphMs` under 300 |
| `unknown-key`, `range`, `actor`, `table` | a typo, a value out of range, or an empty table |

Negative fixtures in [`fixtures/negative/`](fixtures/negative): `no-feedback.json` (an event with no sound and one with no tier), `constant-shake.json`, `flat-tiers.json`. `test/gate.test.mjs` proves the gate exits 1 on each.

## Numbers the kit carries

- Cubic trauma gives about 3% amplitude at 0.3, 22% at 0.6 and 73% at 0.9; squared gives 9%, 36% and 81%.
- One fire in three sets `cue.variant`; play a harmless alternative on it.
- Particle sprites belong in one atlas baked at load; the cue gives the emitter id, the count and the position.

## Files

`src/index.js` core · `src/easing.js` · `src/noise.js` seeded RNG and smoothed noise · `src/tiers.js` tier and limit tables · `src/lint.js` gate rules · `src/recipes.js` · `src/three.js` camera, material and fixed-step adapters · `bin/juice-gate.mjs` · `demo/` · `fixtures/` · `test/`
