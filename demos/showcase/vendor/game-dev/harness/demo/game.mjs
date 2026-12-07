// The demo game: a canvas scene with a DOM HUD, wired to the harness the way a real
// game is. boot({ bad }) switches on known defects, one per grader:
//
//   random    draws sparkle with Math.random            -> determinism fails (unseeded-random)
//   flat      ignores the time of day                   -> luma and chroma fail
//   late      shows an action's result 600 ms late      -> motion and feedback latency fail
//   layout    fixed-size, absolutely placed HUD         -> overlap fails
//   contrast  grey prompt on grey                       -> contrast fails
//   wordy     a wall of text before the first action    -> first-minute words fails
//   stale     the prompt never changes                  -> prompt agreement fails
//   lock      6 s of locked input after each action     -> idle gap fails
//   leak      release works with too little water       -> an invariant fires
//   hitch     400 ms of work on each release            -> the frame budget fails

import { installHarness, invariant, mulberry32, streamSeed } from "../src/install.mjs";
import * as rules from "./rules.mjs";

const DAY_MS = 60000;
const SKY = [ // phase, top, horizon, earth multiplier
  [0.00, [111, 177, 228], [207, 232, 245], 1.00], // noon
  [0.25, [90, 74, 138], [242, 162, 87], 0.85],    // dusk
  [0.50, [11, 16, 38], [28, 36, 68], 0.55],       // night
  [0.75, [127, 143, 199], [246, 193, 176], 0.80], // dawn
  [1.00, [111, 177, 228], [207, 232, 245], 1.00],
];
const INTRO = "Welcome, keeper of the sluice. Long ago the people of the lower field dug this reservoir by hand, and " +
  "every season since then one keeper has stood at the gate. The reservoir gathers rain whenever you wait, and the gate " +
  "lets it out whenever you choose, though never for free. Read every panel with care, weigh each turn, remember the " +
  "capacity, remember the goal, and remember that the season is short and the field is thirsty.";

const mix = (a, b, t) => a.map((v, i) => Math.round(v + (b[i] - v) * t));
const css = (c) => `rgb(${c[0]},${c[1]},${c[2]})`;

export function boot({ bad = [], doc = document, win = window } = {}) {
  const params = new URLSearchParams(win.location.search);
  const flags = new Set([...bad, ...(params.get("bad") ?? "").split(",").filter(Boolean)]);
  const is = (name) => flags.has(name);
  const canvas = doc.getElementById("scene");
  const ctx = canvas.getContext("2d");
  const el = (id) => doc.getElementById(id);
  for (const name of ["layout", "contrast", "wordy"]) if (is(name)) doc.body.classList.add(`bad-${name}`);
  if (is("wordy")) el("intro").textContent = INTRO;

  let s = null;            // authoritative rules state
  let shown = null;        // the state the picture shows (lags s in the "late" variant)
  let gateUntil = -1;      // engine time until which the gate is open
  let rainUntil = -1;
  let lockUntil = -1;
  let drawOps = 0;
  let programs = 1;
  let harness = null;
  const now = () => harness.clock.now();
  const locked = () => now() < lockUntil;

  function show(state, type) {
    shown = state;
    if (type === "release") gateUntil = now() + 400;
    if (type === "hold") rainUntil = now() + 400;
  }

  const game = {
    build: "demo",
    level: "lower-field-01",
    state: () => ({ ...s, key: rules.key(s), score: rules.score(s), is_win: rules.isWin(s), is_loss: rules.isLoss(s) }),
    legalActions: () => (locked() ? [] : rules.actions(s)),
    tension: () => rules.tension(s),
    reset(seed, level) {
      s = rules.initial(level ?? "lower-field-01", seed);
      shown = s;
      gateUntil = rainUntil = lockUntil = -1;
    },
    // The one input path: buttons, keys and window.__game.act all land here.
    act(action) {
      if (locked()) return { ok: false, reason: "input is locked" };
      if (is("leak") && action.type === "release" && !rules.isWin(s) && !rules.isLoss(s)) {
        s = { ...s, turn: s.turn + 1, water: s.water - s.release, delivered: s.delivered + s.release };
      } else {
        s = rules.apply(s, action); // throws RangeError with the reason when the action is illegal
      }
      const state = s;
      if (is("late")) win.setTimeout(() => show(state, action.type), 600);
      else show(state, action.type);
      if (is("lock")) lockUntil = now() + 6000;
      if (is("hitch") && action.type === "release") {
        programs += 1; // stands in for a shader compiled on first use
        const real = harness.clock.real.now;
        for (const until = real() + 400; real() < until;);
      }
      return { ok: true };
    },
    step() {},
    render,
    guidance() {
      const release = { prompt: "Press Release to water the field.", hotspot: "btn-release", expects: { type: "release" } };
      if (is("stale")) return release;
      if (rules.isWin(s)) return { prompt: "The field is watered.", hotspot: null, expects: null };
      if (rules.isLoss(s)) return { prompt: s.water > s.capacity ? "The reservoir overflowed." : "The season is over.", hotspot: null, expects: null };
      if (s.turn === 0) return release;
      if (s.turn === 1 && s.water < s.release) return { prompt: "Press Hold to let the reservoir fill.", hotspot: "btn-hold", expects: { type: "hold" } };
      return { prompt: `Deliver ${s.goal} before turn ${s.turns}. Keep the reservoir under ${s.capacity + 1}.`, hotspot: null, expects: null };
    },
    sceneReport: () => ({
      draw_calls: drawOps, triangles: 0, programs,
      entities: [
        { id: "reservoir", category: "prop", asset: "reservoir", stage: "final", screen_rect: rect(0.06, 0.34, 0.22, 0.31), gameplay: true },
        { id: "gate-1", category: "prop", asset: "gate", stage: "final", screen_rect: rect(0.28, 0.5, 0.03, 0.15), gameplay: true },
        { id: "field", category: "terrain", asset: "field", stage: "final", screen_rect: rect(0.4, 0.65, 0.54, 0.1), gameplay: true },
      ],
    }),
  };
  game.invariants = [
    invariant.nonNegative(game, "water"),
    invariant.finiteState(game),
    invariant.noDeadEnd(game, () => rules.isWin(s) || rules.isLoss(s) || locked()),
    { id: "delivered-in-steps", check: () => (s.delivered % s.release === 0 ? true : `delivered=${s.delivered}`) },
  ];

  function rect(x, y, w, h) {
    return [Math.round(x * canvas.width), Math.round(y * canvas.height), Math.round(w * canvas.width), Math.round(h * canvas.height)];
  }

  function sky(phase) {
    for (let i = 1; i < SKY.length; i += 1) {
      if (phase <= SKY[i][0]) {
        const t = (phase - SKY[i - 1][0]) / (SKY[i][0] - SKY[i - 1][0]);
        return { top: mix(SKY[i - 1][1], SKY[i][1], t), horizon: mix(SKY[i - 1][2], SKY[i][2], t), earth: SKY[i - 1][3] + (SKY[i][3] - SKY[i - 1][3]) * t };
      }
    }
    return { top: SKY[0][1], horizon: SKY[0][2], earth: 1 };
  }

  function render() {
    const W = canvas.width, H = canvas.height;
    const t = now();
    const phase = is("flat") ? 0 : (t / DAY_MS) % 1;
    const light = sky(phase);
    const fill = (colour, x, y, w, h) => { ctx.fillStyle = css(colour); ctx.fillRect(Math.round(x * W), Math.round(y * H), Math.round(w * W), Math.round(h * H)); drawOps += 1; };
    const lit = (colour) => colour.map((v) => Math.round(v * light.earth));
    drawOps = 0;

    const gradient = ctx.createLinearGradient(0, 0, 0, H * 0.65);
    gradient.addColorStop(0, css(light.top));
    gradient.addColorStop(1, css(light.horizon));
    ctx.fillStyle = gradient;
    ctx.fillRect(0, 0, W, Math.round(H * 0.65));
    drawOps += 1;

    // Sun by day, moon by night, on one arc.
    const night = phase > 0.3 && phase < 0.7;
    const arc = night ? (phase - 0.3) / 0.4 : ((phase + 0.3) % 1) / 0.6;
    ctx.fillStyle = night ? "rgb(226,230,240)" : "rgb(255,236,170)";
    ctx.beginPath();
    ctx.arc(W * (0.15 + 0.7 * arc), H * (0.5 - 0.38 * Math.sin(Math.PI * arc)), Math.min(W, H) * 0.04, 0, Math.PI * 2);
    ctx.fill();
    drawOps += 1;

    fill(lit([77, 53, 38]), 0, 0.65, 1, 0.35);                       // earth
    fill(lit([110, 97, 80]), 0.05, 0.33, 0.24, 0.33);                // reservoir wall
    fill([24, 30, 44], 0.06, 0.34, 0.22, 0.31);                      // reservoir inside
    const level = Math.min(1, Math.max(0, shown.water) / (shown.capacity + 1));
    fill(lit([58, 124, 190]), 0.06, 0.65 - 0.31 * level, 0.22, 0.31 * level); // water

    // Sparkle on the water: seeded from the engine time, so a frame at time t is always the same frame.
    const bucket = Math.floor(t / 250);
    const sparkle = is("random") ? Math.random : mulberry32(streamSeed(harness.seed, `sparkle:${bucket}`));
    const dot = is("random") ? 6 : 2;
    ctx.fillStyle = "rgb(214,236,250)";
    for (let i = 0; i < (is("random") ? 60 : 24); i += 1) {
      ctx.fillRect(Math.round(W * (0.06 + 0.21 * sparkle())), Math.round(H * (0.65 - 0.31 * level * sparkle())), dot, dot);
    }
    drawOps += 1;

    const open = t < gateUntil;
    fill(lit(open ? [181, 67, 46] : [136, 92, 55]), 0.28, open ? 0.42 : 0.5, 0.03, 0.15); // gate
    if (open) fill(lit([88, 160, 222]), 0.31, 0.62, 0.62, 0.035);                          // water running to the field
    if (t < rainUntil) {
      const drops = harness.rng("fx");
      ctx.fillStyle = "rgb(190,214,236)";
      for (let i = 0; i < 90; i += 1) ctx.fillRect(Math.round(W * (0.05 + 0.24 * drops())), Math.round(H * (0.05 + 0.28 * drops())), 3, 12);
      drawOps += 1;
    }
    fill(lit([95, 122, 69]), 0.4, 0.65, 0.54, 0.012);                // field edge
    const rows = Math.round((Math.min(shown.delivered, shown.goal) / shown.goal) * 18);
    for (let i = 0; i < rows; i += 1) fill(lit([138, 148, 85]), 0.41 + i * 0.029, 0.6, 0.018, 0.05); // crop

    // HUD.
    el("hud-water").textContent = `Water ${shown.water}`;
    el("hud-field").textContent = `Field ${shown.delivered}/${shown.goal}`;
    el("hud-turn").textContent = `Turn ${shown.turn}/${shown.turns}`;
    const guide = game.guidance();
    el("prompt").textContent = guide.prompt;
    for (const id of ["btn-release", "btn-hold"]) {
      if (guide.hotspot === id) el(id).dataset.highlight = "";
      else delete el(id).dataset.highlight;
    }
  }

  function resize() {
    canvas.width = win.innerWidth;
    canvas.height = win.innerHeight;
  }

  harness = installHarness(game, { target: win });
  game.reset(harness.seed, game.level);
  resize();
  win.addEventListener("resize", () => { resize(); if (harness.clock.mode === "fixed") render(); });
  for (const id of ["btn-release", "btn-hold"]) el(id).addEventListener("click", () => harness.act({ type: el(id).dataset.action }));
  win.addEventListener("keydown", (event) => {
    if (event.key === "r" || event.key === " ") harness.act({ type: "release" });
    if (event.key === "h") harness.act({ type: "hold" });
  });
  harness.clock.start();
  return harness;
}
