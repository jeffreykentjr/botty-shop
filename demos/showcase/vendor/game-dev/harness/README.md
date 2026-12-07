# harness

The testability contract and the tools that use it. `installHarness(game)` puts the [`window.__game` state API](../CONTRACTS.md#b-windowgame-state-api) on the page. It assumes no engine: three.js, Phaser 4 and plain canvas pages all work, and [`src/phaser.mjs`](src/phaser.mjs) is the Phaser glue. Four Playwright commands drive it: `gd-capture` (deterministic named shots), `gd-clip` (a deterministic png and mp4 clip), `gd-route` (scripted or bot play with telemetry) and `gd-diff` (pixel regression). `grade.py` grades captures from pixels and from the UI rectangle dump, and `gd-first-minute` checks the opening. Status: **working**.

The in-page module is plain ES modules with a `.d.mts` declaration file, no build step and no dependency. The commands need Node 22 and Playwright; the graders need Python 3 and nothing else.

## Install in a game

```sh
python3 tools/vendor.py harness --game /path/to/game      # copies the kit and shared/pngio.py
cd /path/to/game
npm install --save-dev playwright@1.65.1 && npx playwright install chromium
```

## Wire the page

```js
import { installHarness, invariant } from "./vendor/game-dev/harness/src/install.mjs";
import * as rules from "./rules/index.mjs";

let s;                                             // authoritative rules state
const game = {
  build: import.meta.env?.VITE_BUILD ?? "dev",
  level: "lower-field-01",
  state: () => ({ ...s, key: rules.key(s), score: rules.score(s), is_win: rules.isWin(s), is_loss: rules.isLoss(s) }),
  legalActions: () => rules.actions(s),
  act(action) { s = rules.apply(s, action); startFeedback(action); },   // RangeError = refused, with the reason
  step(dtMs) { world.step(dtMs); },                // one fixed simulation step
  render(alpha) { renderer.render(scene, camera); },
  reset(seed, level) { s = rules.initial(level, seed); },               // needed by trace.replay
  guidance: () => ({ prompt: promptText(), hotspot: "btn-release", expects: { type: "release" } }),
  tension: () => rules.tension(s),                 // optional: makes gd-route write a run row
  ready: Promise.all([assetsLoaded, renderer.compileAsync(scene, camera)]),
  renderer,                                        // draw calls, triangles and programs come from renderer.info
};
game.invariants = [
  invariant.nonNegative(game, "water"),
  invariant.finiteState(game),
  invariant.noDeadEnd(game, () => rules.isWin(s) || rules.isLoss(s)),
];

const harness = installHarness(game);              // reads ?seed=, ?clock=fixed and ?text= from the URL
game.reset(harness.seed, game.level);
button.addEventListener("click", () => harness.act({ type: "release" }));   // real input and the harness share one path
harness.clock.start();                             // real clock: fixed-step loop. Fixed clock: no-op
```

## Wire a Phaser 4 page

```js
import { installHarness } from "./vendor/game-dev/harness/src/install.mjs";
import { bootPhaser, phaserSceneReport, renderOnDemand } from "./vendor/game-dev/harness/src/phaser.mjs";

let ready, ondemand, phaserGame;
const game = {
  state, legalActions, isLegal, act, reset, guidance,              // as above; act may return a promise (a rules worker)
  ready: new Promise((resolve) => { ready = resolve; }),
  sceneReport: () => phaserSceneReport(phaserGame),                // entities: every visible object you setName() on
  idle: () => ondemand.idle(),
  wake: (reason) => ondemand.wake(reason),
};
const harness = installHarness(game);                              // before new Phaser.Game: the clock owns its loop
phaserGame = new Phaser.Game({ ..., fps: { smoothStep: false }, seed: [String(harness.seed)], input: { keyboard: false, mouse: false } });
ondemand = renderOnDemand(phaserGame, { busy: () => walking });    // sleep the loop when nothing changes
bootPhaser(phaserGame, harness).then(ready);                       // fixed clock: step until the first frame
```

- **Time.** Under `?clock=fixed` the harness turns `requestAnimationFrame` and `performance.now` into engine time, so Phaser's own `TimeStep` runs unchanged and draws one frame per step. Keep `fps.smoothStep: false`. Phaser's own `Math.random` calls (texture ids, its RNG seeding) are excused like three.js's: both frames in `node_modules/phaser/` or a `phaser-*.js` chunk. A scene that calls `Math.random` or `Phaser.Math.Between` is caught; use `harness.rng("fx")`.
- **Scene report.** Draw calls, triangles and programs are counted at the WebGL prototypes, so they need no engine hook. `setName("shepherd")` puts an object in `entities`; `setData("entity", { category: "character" })` adds fields to its row. Positions go through the object's camera and scroll factor into page pixels (rotation ignored).
- **Input.** Send real input through `harness.act`. Phaser's input plugins can stay off and the DOM handle pointer and keys; a click becomes `{ type: "walk", x, y }` through `camera.getWorldPoint`.
- **Render on demand.** `renderOnDemand` puts Phaser's loop to sleep after any frame where nothing is dirty, no tween runs in an active scene and `busy()` is false. The harness calls `wake()` after every act (and on `invalidate()`); wake resets Phaser's delta, so the sleep is not played as one long frame, and steps once at once. A rules reply that moves nothing therefore draws exactly one frame, at the reply's engine time, and nothing more until the next one.

## Continuous actions

`legalActions()` lists a continuous action once, as a template whose `$range` gives each free number an inclusive `[min, max]`; the other fields are fixed:

```js
legalActions: () => [
  { type: "walk", $range: { x: [24, 616], y: [196, 340] } },        // walk to any ground point
  { type: "herd", $range: { dx: [-1, 1], dy: [-1, 1] } },          // drive the dog in any direction
  ...(dogAtFold ? [{ type: "pen" }] : []),
],
isLegal: (a) => a.type !== "walk" || !inPond(a),                   // optional: refines template matches only
```

`act({ type: "walk", x: 180.5, y: 250 })` is legal when it matches a template and `isLegal` agrees; the legality violations (`accepted-illegal-action`, `refused-legal-action`) apply as for discrete actions. `__game.isLegal(action)` answers the same question for tools. Bots play a template at a seeded point inside its range, drawing again up to 8 times when `isLegal` says no. Send a held input (a pointer dragging the dog) when its intent changes, not every frame, or the trace grows by a row a frame.

Rules for the game side:

1. Read time from `harness.clock.now()` and randomness from `harness.rng("sim" | "content" | "fx")`. Each named stream is seeded from the seed and its name, so a new particle never moves the simulation. Under `?clock=fixed` an unseeded `Math.random()` or `crypto.getRandomValues()` returns a seeded draw and halts the run with the violation `unseeded-random`, so a rare draw fails every capture, not 3% of them. three.js drawing for itself is excused (its `generateUUID`, or a caller and its caller both in `node_modules/three/` or a `three-*.js` build chunk; split three into its own chunk with `manualChunks`, as the starter's `vite.config.js` does). Widen that with `allowRandom` (function names) or `allowLibraries` (regular expressions on stack frames), or pass `seedMathRandom: true` to seed `Math.random` for all third-party code with no violation.
2. Let the harness own the loop. `clock.start()` runs fixed update with variable render and clamps a long frame at 250 ms. Under `?clock=fixed` nothing moves until `clock.advance(ms)`, which runs fixed steps covering `ms`, renders one frame and runs the invariants.
3. Under `?clock=fixed` the page's `performance.now`, `Date`, `requestAnimationFrame`, `setTimeout` and `setInterval` all read the engine clock. Timers are the exception while loading: until `ready` resolves they run on the wall clock, so a loader that polls (three's `compileAsync`, an audio decoder) finishes. After `ready`, code that must wait on the wall clock uses `harness.clock.real.setTimeout`. Turn single patches off with `patch: { timers: false }`.
4. Mark each HUD element with `data-ui="<id>"`. Add `data-action="<type>"` to a control and `data-highlight` to the one the prompt points at. `sceneReport().ui` is built from these unless the game returns its own `ui` list.
5. Size UI text in `rem` or `em`. `?text=2` sets the root font size to 200%; canvas text reads `harness.textScale`.
6. In a production build, call `installHarness` only behind `?harness=1`.

What `window.__game` does beyond storing those callbacks:

| Member | Behaviour |
| --- | --- |
| `act(action)` | Runs `game.act`, appends an `action` event with `accepted` or `refused` and the reason, then runs every invariant. Accepting an action outside `legalActions()` or refusing one inside it is itself a violation. |
| `invariants` | Checked after each `act` and each `clock.advance`. A string result appends a `violation` event, stops the clock, refuses further input and stores `{ id, message, i, at_ms, trace }` on `window.__gameFailure`. |
| `trace.export()` | `{ version, build, seed, level, events }` as JSON. |
| `trace.replay(json)` | Resets the game to the trace's seed, re-applies every event at its engine time and returns `{ ok, firstDivergence?, violations }`. |
| `trace.checkpoint(label)` | Appends the current state key. |
| `sceneReport()` | The contract report: `draw_calls`, `triangles` and `programs` from the game's own report, else three.js `renderer.info`, else the WebGL counters; the DOM `ui` rows and `text_scale`. |
| `act(action)` with a promise | A game whose rules answer later (a worker) returns a promise from `act`. Acts run one at a time in call order; each is recorded, checked and followed by `wake` when its reply lands. In fixed mode the clock stays still while a reply is awaited. |
| `isLegal(action)` | Listed exactly, or inside a `$range` template and the game's `isLegal`. |
| `idle()`, `settled()`, `invalidate()` | Render on demand. `idle()` is the game's `idle()`, false while an act is pending, null when the game does not say. `settled({ maxMs })` waits for pending acts, then steps the fixed clock (or waits real frames) until `idle()` is not false. `invalidate(reason)` calls the game's `wake`. |
| `renderStats()` | `{ frames, draw_calls, triangles, programs, total_draw_calls, last_frame_ms }` counted at the WebGL calls. `frames` counts repaints (frames that drew or cleared); `last_frame_ms` is the clock time of the last one. Null without WebGL; `countDraws: false` turns it off. |
| `ready` | Resolves after `game.ready` and the fonts, with the first frame drawn. |

## Commands

Run from the game root. Each exits 0 on a pass, 1 on a failure and 2 on a usage error. `--serve DIR` serves a built game on a free port so no dev server is needed; `--url` is then a path.

```sh
H=vendor/game-dev/harness

# Named shots, one isolated page each, at 1280x800, 1920x1080 and 390x844 and at 100% and 200% text, captured twice.
node $H/bin/gd-capture.mjs --serve dist --url /index.html --shots shots.json --out shots/current \
  --grade overlap,contrast,luma,chroma --spec grade.json

# Fail on any pixel that differs from the kept baseline.
node $H/bin/gd-diff.mjs --baseline shots/baseline --candidate shots/current --out shots/diff

# A clip under the fixed clock: one PNG per frame, acts on their frames, an mp4, all made twice and compared.
node $H/bin/gd-clip.mjs --serve dist --url /index.html --clip clips/fold.json --out clips/fold

# Play a route under the fixed clock, measure feedback per action, check the first minute.
node $H/bin/gd-route.mjs --serve dist --url /index.html --route routes/first-minute.json --out runs/first-minute --frames --first-minute
python3 $H/graders/grade.py motion runs/first-minute

# Let a seeded bot play; any invariant failure saves runs/bot/failing-trace.json.
node $H/bin/gd-route.mjs --serve dist --url /index.html --bot random --steps 200 --seed 3 --out runs/bot

# Keep a failing trace as a regression test: after the fix no invariant may fire.
node $H/bin/gd-route.mjs --serve dist --url /index.html --replay tests/traces/negative-water.json --expect clean

# Frame times on the real clock, with each hitch attributed to a step.
node $H/bin/gd-route.mjs --serve dist --url /index.html --route routes/busy.json --out perf/current --worst-ms 50 --p95-ms 16.7
```

| Command | Fails when |
| --- | --- |
| `gd-capture` | `ready` does not resolve in `--ready-ms` (15000), the page ignores `?clock=fixed`, a step is refused, an invariant fires, the page logs an error, the second capture of a shot differs from the first, or a `--grade` grader fails |
| `gd-route` | An invariant fires (the trace is saved), an action's result differs from the step's `expect`, the page logs an error, a frame exceeds `--worst-ms` or the 95th percentile exceeds `--p95-ms`, or `--first-minute` finds a problem |
| `gd-route --replay` | `--expect same`: the trace does not reproduce event for event. `--expect clean`: an invariant fires |
| `gd-clip` | `ready` does not resolve, the page ignores `?clock=fixed`, an act's result differs from its `expect`, an input produces no action, an invariant fires (the clip stops there), the page logs an error, a frame of a later run differs from run 1, the mp4 differs although every frame matches, or ffmpeg is missing or fails |
| `gd-diff` | A shot has a pixel beyond `--tolerance` (0) in more than `--max-fraction` (0) of its pixels, changed size, or exists in only one set |
| `gd-first-minute` | Any limit in the table below is exceeded |

`shots.json`:

```json
{
  "version": 1,
  "seed": 7,
  "settle_frames": 2,
  "viewports": [[1280, 800], [1920, 1080], [390, 844]],
  "text_scales": [1, 2],
  "shots": [
    { "id": "noon" },
    { "id": "night", "advance_ms": 30000, "viewports": [[1280, 800]], "text_scales": [1] },
    { "id": "after-release", "query": { "level": "lower-field-01" },
      "steps": [{ "act": { "type": "release" } }, { "advance_ms": 1000 }, { "input": { "kind": "click", "selector": "#btn-hold" } }] }
  ]
}
```

Each capture is `<id>@<W>x<H>[@t200].png` beside a `.json` sidecar holding `state()` and `sceneReport()`; second captures go to `repeat/`. PNGs are re-encoded as filter-0 RGB so equal pixels give equal bytes.

`clip.json` (the demo's is [`demo/phaser/clip.json`](demo/phaser/clip.json)):

```json
{
  "version": 1, "name": "fold", "seed": 3, "fps": 30, "seconds": 3, "viewport": [640, 360], "stills": [0, 45, 89],
  "at": [
    { "frame": 5, "act": { "type": "walk", "x": 180, "y": 250 } },
    { "frame": 60, "input": { "kind": "click", "selector": "#btn-pen" } }
  ]
}
```

Frame 0 is the picture at `ready`; each later frame is `1000 / fps` ms of engine time after the one before, and a row's acts land before its frame is advanced to. `gd-clip` writes `<name>.mp4`, `<name>-fNNNN.png` for each still and `<name>.json` (per-frame hashes, the end state, `renderStats()`, the mp4's SHA-256 and wall time). It runs WebGL on SwiftShader (`--use-angle=swiftshader`), so the pixels are the same on any machine and no local GPU is touched; `GD_GPU=1` lets Chromium choose. `gd-capture` and `gd-route` take `--software-gl` for the same. The mp4 is H.264 at CRF 18, one encoder thread, `+bitexact` and no metadata, so equal frames give equal bytes. On this box, 90 frames at 640x360 take about 3.5 s a run.

`route.json` steps: `{ "act": action, "expect": "accepted" | "refused" }`, `{ "input": { "kind": "click", "selector" | "x", "y" } }`, `{ "input": { "kind": "key", "key": "r" } }`, `{ "advance_ms": n }`, `{ "bot": "random" | "first" | "guided", "count": n }`, `{ "checkpoint": "label" }`. Top-level `seed`, `gap_ms` (100), `viewport`, `query`, `policy`.

`gd-route` writes `record.json` (per step: `at_ms`, `key`, `prompt`, `hotspot`, `expects`, `idle_ms`, `legal_before`, `guided`, `draw_calls`, `programs`, `agreement`; with `--frames` also `feedback_ms`, `changed_fraction` and the two frame paths; with `--profile` also `frame_ms` and `frame_stats` with hitches), `trace.json`, `failing-trace.json` on a violation, and `run-row.json` ([run row](../CONTRACTS.md#e-run-row)) when the game supplies `tension()`.

## Graders

```sh
python3 $H/graders/grade.py determinism shots/current            # against shots/current/repeat, or pass two directories
python3 $H/graders/grade.py luma shots/current --spec grade.json  # without --spec: print the measurements
python3 $H/graders/grade.py chroma shots/current --spec grade.json
python3 $H/graders/grade.py motion before.png after.png           # or a gd-route --frames directory
python3 $H/graders/grade.py overlap shots/current
python3 $H/graders/grade.py contrast shots/current
```

| Grader | Measures | Fails when |
| --- | --- | --- |
| `determinism` | Pixels of the same shot from two isolated runs | any pixel differs, or a shot is in one set only |
| `luma` | Mean and standard deviation of Rec. 709 luma per shot, and the change in mean between two shots | a mean leaves its `[low, high]`, a spread is under `min_spread`, or a shift is under its `min` (per game, in `grade.json`) |
| `chroma` | Distance in CIE u'v' between the mean colours of two shots | a shift is under its `min` (per game) |
| `motion` | Fraction of pixels with a channel changed by more than 8 levels (default) | under 0.1% (`--min 0.001`) |
| `overlap` | UI rectangles from `sceneReport().ui` at every viewport and text scale | two rectangles overlap by more than 1 px (default) unless one is above the other in the `parent` chain or names it in `data-allow-overlap="id1 id2"` (a bare `data-allow-overlap` excuses every row; the rule is `shared/ui_overlap.py`, also used by the critic); one leaves the viewport; one clips or overflows its content; opaque UI covers more than 25% (default) of the viewport at 100% text |
| `contrast` | WCAG 2 contrast of each UI text row: declared colours, or the background measured from the capture when the text sits over the scene | under 4.5:1, or under 3:1 for text of 24 px or 18.66 px bold; a disabled control (`disabled` or `aria-disabled="true"`) is exempt |

`grade.json`:

```json
{
  "version": 1,
  "luma": {
    "shots": { "noon": { "mean": [0.45, 0.8], "min_spread": 0.05 }, "night": { "mean": [0.05, 0.3] } },
    "shifts": [{ "from": "noon", "to": "night", "min": 0.2 }]
  },
  "chroma": { "shifts": [{ "from": "noon", "to": "dusk", "min": 0.02 }] }
}
```

## First-minute limits

| Check | Limit | Flag |
| --- | --- | --- |
| Time to the first accepted input | 30 s (default) | `--first-input-ms` |
| Words on screen before the first action | 40 (default) | `--words` |
| Action to a changed-pixel fraction of 0.1% | 100 ms (default) | `--feedback-ms` |
| Time to the first unprompted choice between two or more legal actions | 90 s (default) | `--first-decision-ms` |
| Longest gap in which no input is accepted | 5 s (default) | `--idle-ms` |
| Prompt, hotspot and action after every step | agree | |

Agreement means: the prompt text is on screen, the action it asks for is legal now, the hotspot is the one highlighted control, that control triggers the asked action, and the prompt names the control's label.

## Demo, tests and gate

```sh
npm --prefix capabilities/harness ci && (cd capabilities/harness && npx playwright install chromium)
npm --prefix capabilities/harness test                         # node --test and unittest
node capabilities/harness/demo/run.mjs --variant good          # the gate: 14 of 14 checks pass, exit 0
node capabilities/harness/demo/run.mjs --variant bad           # the negative fixture: 0 of 14 pass, exit 1
```

The gate needs ffmpeg on the path.

[`demo/`](demo/game.mjs) is a small canvas game with a DOM HUD, built on [`demo/rules.mjs`](demo/rules.mjs) (a [rules adapter](../CONTRACTS.md#a-rules-adapter)). `demo/bad.html` and `?bad=` switch on one defect per check: unseeded sparkle (determinism), no time of day (luma, chroma), results shown 600 ms late (motion, feedback), a fixed-size absolute HUD (overlap), grey on grey (contrast), a wall of text, a prompt that never changes and locked input (first minute), a release that works without water (invariants), 400 ms of work per release (frame budget).

[`demo/phaser/`](demo/phaser/game.mjs) runs the last four checks on a Phaser 4.2.1 page (Phaser is a pinned dev dependency, served from `node_modules`). Its rules ([`demo/phaser/rules.mjs`](demo/phaser/rules.mjs)) run in a worker, so every act answers later, as a wasm rules worker does. A shepherd walks to any ground point, a dog is herded in any direction, and a ewe is penned when the dog stands by the fold.

| Check | Passes when | `?bad=` that fails it |
| --- | --- | --- |
| `scene-report` | No three.js on the page; draw calls, triangles and programs above 0; the shepherd, the dog and six ewes each have a rectangle inside the canvas | `names`: the figures carry no names |
| `continuous` | Walks and herds inside their ranges are accepted; a walk into the pond, a walk off the ground and a herd at twice the speed are refused; 12 random bot moves sampled from the templates are all accepted; the trace of async acts replays | `lax`: the worker accepts any walk or herd |
| `on-demand` | Fixed clock: 0 frames over 3,000 ms idle; a reply that moves nothing draws exactly 1 frame, at the reply's engine time; a walk draws until he stops, then 0 frames over the next 3,000 ms. Real clock: 0 frames in 1,000 ms idle, at least 1 for a reply, 0 in the 500 ms after | `loop`: the loop never sleeps |
| `clip` | `gd-clip` on `demo/phaser/clip.json` (90 frames at 30 fps, five herds, a button click, a canvas click): every frame and the mp4 identical across two fresh pages | `random`: the shepherd sways by `Math.random` |

## Telemetry for the critic

`gd-telemetry` assembles [`telemetry.json`](../CONTRACTS.md#g-telemetryjson), the file the critic's `verify_claims.py` checks claims against, from what the other commands and the bots already wrote:

```sh
node $H/bin/gd-telemetry.mjs --runs out/runs.jsonl --route out/win --shots out/shots --out out/telemetry.json
```

`--runs` takes run rows from a bot sweep and derives `duration_s`, `stuck_intervals`, `time_to_first_success_s` and `resource_curves` from each row's `timeline` and `resources`. `--route` adds one browser-driven run, and `perf` when the route was profiled. `--shots` adds one row per capture with its UI rectangles, the accessible names (`ax`) and the names painted inside the viewport.

## Contract members

[Contract (b)](../CONTRACTS.md#b-windowgame-state-api) lists every member the kit installs, including the optional ones: `guidance()`, `tension()`, `textScale`, `halted`, `clock.start()`, `clock.real`, `clock.loading`, `trace.checkpoint()`, `replay().violations`, `sceneReport().text_scale` and `ax`, and the `ui` row fields. The kit fills `ui` and `ax` from the DOM whenever the game's own scene report carries none, so a game returns `look.sceneReport()` and nothing else.

Chromium is launched with `--disable-partial-raster`: with partial raster on, 4 of 100 repeat captures of one shot differed by a single edge pixel.

Playbooks: [16 testability contract](../../playbooks/16-testability-contract.md), [01 first minute](../../playbooks/01-first-minute.md), [12 UI and readability](../../playbooks/12-ui-and-readability.md), [14 performance](../../playbooks/14-performance.md), [15 playtest and critique](../../playbooks/15-playtest-and-critique.md).
