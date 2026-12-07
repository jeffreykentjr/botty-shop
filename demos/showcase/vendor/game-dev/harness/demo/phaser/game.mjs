// The Phaser demo: a fold on a Phaser 4 stage, rules in a worker, the DOM for UI and the harness
// clock for time. It is the proof for the engine-neutral parts of the kit:
//
//   sceneReport   entities and draw counts from Phaser with no three.js on the page
//   continuous    walk (to any ground point) and herd (any direction) are $range templates
//   on demand     Phaser's loop sleeps until a rules reply or an input wakes it for one step
//   clip          deterministic png frames and an mp4 under the fixed clock (gd-clip)
//
// ?bad= switches on one defect per check:
//   names   the figures carry no names          -> the scene report lists no entities
//   lax     the worker accepts any walk or herd -> accepted-illegal-action
//   loop    the loop never sleeps               -> frames are drawn while idle
//   random  the shepherd sways by Math.random   -> unseeded-random, and the clip is not repeatable

import { installHarness } from "../../src/install.mjs";
import { bootPhaser, phaserSceneReport, renderOnDemand } from "../../src/phaser.mjs";
import * as rules from "./rules.mjs";

const { FIELD, GROUND, POND, FOLD } = rules;
const params = new URLSearchParams(location.search);
const bad = new Set((params.get("bad") ?? "").split(",").filter(Boolean));
const el = (id) => document.getElementById(id);

// The rules worker: one request in flight at a time (the harness queues acts).
const worker = new Worker(new URL("./worker.mjs", import.meta.url), { type: "module" });
let reply = { state: null, legal: [] };
let waiting = null;
worker.onmessage = ({ data }) => { reply = data; const done = waiting; waiting = null; done?.(data); };
const request = (message) => new Promise((resolve) => { waiting = resolve; worker.postMessage(message); });

let view = null;          // the scene, once created
let ondemand = null;      // { idle, wake } from renderOnDemand
let markReady;
const ready = new Promise((resolve) => { markReady = resolve; });

const guidance = () => {
  const s = reply.state;
  if (!s) return null;
  if (rules.isWin(s)) return { prompt: "The flock is penned.", hotspot: null, expects: null };
  if (reply.legal.some((a) => a.type === "pen")) return { prompt: "Pen a ewe.", hotspot: "btn-pen", expects: { type: "pen" } };
  return { prompt: "Send the dog to the fold with the arrow keys.", hotspot: null, expects: null };
};

const game = {
  build: "phaser-demo",
  level: "fold-01",
  state: () => (reply.state ? { ...reply.state, key: rules.key(reply.state), score: rules.score(reply.state), is_win: rules.isWin(reply.state) } : {}),
  legalActions: () => reply.legal,
  isLegal: rules.isLegal,
  // The reply decides: a refusal is a RangeError, as from a synchronous rules adapter.
  act: (action) => request({ op: "act", action }).then((r) => {
    if (!r.ok) throw new RangeError(r.reason);
    view?.show(r.state);
  }),
  reset: (seed, level) => request({ op: "reset", seed, level, lax: bad.has("lax") }).then((r) => view?.show(r.state, true)),
  guidance,
  ready,
  sceneReport: () => (phaserGame ? phaserSceneReport(phaserGame) : {}),
  idle: () => (ondemand ? ondemand.idle() : false),
  wake: (reason) => ondemand?.wake(reason),
};

const harness = installHarness(game);
await game.reset(harness.seed, game.level);

const Phaser = (await import("../../node_modules/phaser/dist/phaser.esm.min.js")).default;

const named = (object, name, category) => {
  if (!bad.has("names")) object.setName(name).setData("entity", { category, gameplay: true });
  return object;
};

class FoldScene extends Phaser.Scene {
  constructor() { super("fold"); }

  create() {
    const add = this.add;
    // Parallax: the camera follows the shepherd a little; far layers move less.
    add.rectangle(0, 0, FIELD.width * 1.4, 200, 0x9fc2d8).setOrigin(0).setScrollFactor(0);
    add.ellipse(160, 200, 520, 120, 0x7f9b8a).setScrollFactor(0.3);
    add.ellipse(520, 205, 560, 110, 0x6e8c78).setScrollFactor(0.3);
    add.rectangle(-80, 180, FIELD.width + 160, 24, 0x4e6b45).setOrigin(0).setScrollFactor(0.7);
    add.rectangle(-80, GROUND.y[0] - 8, FIELD.width + 160, FIELD.height, 0x7d9a4f).setOrigin(0);
    named(add.ellipse(POND.x, POND.y, POND.rx * 2, POND.ry * 2, 0x5d8aa8), "pond", "prop");
    const fold = add.graphics();
    fold.lineStyle(4, 0x5a4026).strokeRect(FOLD.x, FOLD.y, FOLD.width, FOLD.height);
    this.sheep = [];
    for (let i = 0; i < 6; i += 1) {
      const sheep = add.ellipse(250 + (i % 3) * 46, 300 + Math.floor(i / 3) * 22, 30, 18, 0xf1ece0).setStrokeStyle(2, 0x3b3228);
      this.sheep.push(named(sheep, `ewe-${i}`, "animal"));
    }
    const body = add.rectangle(0, -14, 14, 28, 0x6d4b2b).setStrokeStyle(2, 0x2a1d12);
    const head = add.circle(0, -34, 7, 0xe2bf96).setStrokeStyle(2, 0x2a1d12);
    this.shepherd = named(add.container(0, 0, [body, head]), "shepherd", "character");
    this.shepherd.setSize(16, 44);
    this.dog = named(add.ellipse(0, 0, 26, 12, 0x2f2a24), "dog", "animal");
    this.show(reply.state, true);
    view = this;
  }

  /** Bring the picture to a rules state: tweens for walking and running, a cut for penning. */
  show(state, instant = false) {
    const { shepherd, dog } = state;
    const move = (target, to, speed) => {
      const distance = Math.hypot(to.x - target.x, to.y - target.y);
      if (instant || distance < 0.5) { target.setPosition(to.x, to.y); return; }
      this.tweens.add({ targets: target, x: to.x, y: to.y, duration: Math.round((distance / speed) * 1000), ease: "Sine.easeInOut" });
    };
    move(this.shepherd, shepherd, 220);
    move(this.dog, dog, 400);
    this.sheep.forEach((sheep, i) => {
      if (i < state.penned) sheep.setPosition(FOLD.x + 22 + (i % 3) * 32, FOLD.y + 26 + Math.floor(i / 3) * 34);
    });
    updateUi();
  }

  update() {
    this.cameras.main.scrollX = Math.round((this.shepherd.x - FIELD.width / 2) * 0.15);
    if (bad.has("random")) this.shepherd.angle = (Math.random() - 0.5) * 4;
  }
}

function updateUi() {
  const s = reply.state;
  el("tally").textContent = `Penned ${s.penned} of ${s.flock}`;
  const g = guidance();
  el("prompt").textContent = g?.prompt ?? "";
  const pen = el("btn-pen");
  const legal = reply.legal.some((a) => a.type === "pen");
  pen.disabled = !legal;
  if (g?.hotspot === "btn-pen") pen.setAttribute("data-highlight", ""); else pen.removeAttribute("data-highlight");
}

const phaserGame = new Phaser.Game({
  type: Phaser.WEBGL,
  parent: "stage",
  width: FIELD.width,
  height: FIELD.height,
  backgroundColor: "#1d2a1f",
  banner: false,
  scale: { mode: Phaser.Scale.FIT, autoCenter: Phaser.Scale.CENTER_BOTH },
  fps: { smoothStep: false },       // deterministic deltas: the harness clock drives the frames
  seed: [String(harness.seed)],
  render: { antialias: true, preserveDrawingBuffer: true },
  input: { keyboard: false, mouse: false, touch: false, gamepad: false },  // input is the DOM's, below
  audio: { noAudio: true },
  scene: [FoldScene],
});
ondemand = renderOnDemand(phaserGame, { enabled: !bad.has("loop") });
bootPhaser(phaserGame, harness).then(markReady);
window.__phaser = phaserGame;

// Real input goes through harness.act, the same path the tools use.
phaserGame.canvas.addEventListener("pointerdown", (event) => {
  if (!view) return;
  const box = phaserGame.canvas.getBoundingClientRect();
  const px = ((event.clientX - box.x) * phaserGame.canvas.width) / box.width;
  const py = ((event.clientY - box.y) * phaserGame.canvas.height) / box.height;
  const point = view.cameras.main.getWorldPoint(px, py);
  harness.act({ type: "walk", x: Math.round(point.x), y: Math.round(point.y) });
});
addEventListener("keydown", (event) => {
  const dir = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[event.key];
  if (dir) harness.act({ type: "herd", dx: dir[0], dy: dir[1] });
});
el("btn-pen").addEventListener("click", () => harness.act({ type: "pen" }));
