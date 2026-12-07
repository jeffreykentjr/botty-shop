// Page renderer for the demo world. All behaviour lives in scenes.js and ../src;
// this file draws it, plays the cues and wires the buttons.

import { prefersReducedMotion } from "../src/index.js";
import { createDemo, SCENES } from "./scenes.js";

const params = new URLSearchParams(location.search);
const seed = Number(params.get("seed") ?? 1) >>> 0;
const canvas = document.getElementById("view");
const ctx = canvas.getContext("2d");
const W = canvas.width, H = canvas.height, GROUND = 400;
const INK = "#231a14", PAPER = "#f3ead4", ACCENT = "#b5432e", MID = "#6e6150", GREEN = "#5f7a45", STRAW = "#c0b570";
const el = (id) => document.getElementById(id);
const LABELS = { tap: "Small hit", thud: "Medium hit", crash: "Large hit", commit: "Commit grain", consequence: "Consequence lands", flock: "Startle flock" };

const reduceBox = el("reduce");
reduceBox.checked = params.has("reduce") ? params.get("reduce") === "1" : prefersReducedMotion();
const logLines = [];
const demo = createDemo({ seed, reduceMotion: reduceBox.checked, onCue: (cue) => { playCue(cue); logCue(cue); } });
const { juice, world, actions } = demo;
reduceBox.addEventListener("change", () => juice.setReduceMotion(reduceBox.checked));

// ---- sound: one synthesized voice per cue id, detuned per fire -----------

const VOICES = {
  tick: [880, "triangle", 0.05], thud: [140, "sine", 0.18], crash: [70, "sawtooth", 0.45], commit: [520, "triangle", 0.12],
  consequence: [196, "sine", 0.5], "flock-startle": [1200, "square", 0.08],
};
let audio = null;
function playCue(cue) {
  if (!el("sound").checked || !cue.sound || params.has("scene")) return;
  audio ??= new AudioContext();
  const [freq, type, seconds] = VOICES[cue.sound] ?? [440, "sine", 0.1];
  const osc = audio.createOscillator(), gain = audio.createGain();
  osc.type = type;
  // Up to 60 cents either way, and the one-in-three variant sits a fourth higher.
  osc.frequency.value = freq * 2 ** ((cue.detune * 60 + (cue.variant ? 500 : 0)) / 1200);
  gain.gain.setValueAtTime(0.0001, audio.currentTime);
  gain.gain.exponentialRampToValueAtTime(0.2, audio.currentTime + 0.005);
  gain.gain.exponentialRampToValueAtTime(0.0001, audio.currentTime + seconds);
  osc.connect(gain).connect(audio.destination);
  osc.start();
  osc.stop(audio.currentTime + seconds + 0.02);
}
function logCue(cue) {
  logLines.unshift(`${String(Math.round(cue.at)).padStart(6)} ms  ${cue.event.padEnd(14)} tier ${cue.tier}  ${cue.sound}` +
    `${cue.particleCount ? `  +${cue.particleCount} ${cue.particles}` : ""}${cue.variant ? "  variant" : ""}${cue.reduced ? "  reduced" : ""}`);
  logLines.length = Math.min(logLines.length, 7);
}

// ---- drawing ------------------------------------------------------------

function body(x, y, w, h, target, fill) {
  ctx.save();
  ctx.translate(x, y);
  ctx.scale(target.scale.x, target.scale.y);
  ctx.fillStyle = fill;
  ctx.fillRect(-w / 2, -h, w, h);
  if (target.flash > 0) {
    ctx.fillStyle = `rgba(255, 252, 240, ${target.flash})`;
    ctx.fillRect(-w / 2, -h, w, h);
  }
  ctx.lineWidth = 3 + 7 * (target.outline ?? 0);
  ctx.strokeStyle = target.outline > 0 ? ACCENT : INK;
  ctx.strokeRect(-w / 2, -h, w, h);
  ctx.restore();
}

function draw() {
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.fillStyle = PAPER;
  ctx.fillRect(0, 0, W, H);

  const shake = juice.shake2d();
  ctx.translate(W / 2 + shake.x, H / 2 + shake.y);
  ctx.rotate(shake.angle);
  ctx.translate(-W / 2 - world.focus.x, -H / 2);

  ctx.strokeStyle = INK;
  ctx.lineWidth = 3;
  ctx.beginPath();
  ctx.moveTo(-200, GROUND);
  ctx.lineTo(2400, GROUND);
  ctx.stroke();

  // Simulation: the pendulum.
  const p = world.pendulum, px = 110, py = 150, length = 150;
  ctx.beginPath();
  ctx.moveTo(px, py);
  ctx.lineTo(px + Math.sin(p.angle) * length, py + Math.cos(p.angle) * length);
  ctx.stroke();
  ctx.fillStyle = MID;
  ctx.beginPath();
  ctx.arc(px + Math.sin(p.angle) * length, py + Math.cos(p.angle) * length, 16, 0, Math.PI * 2);
  ctx.fill();
  ctx.stroke();
  ctx.fillStyle = INK;
  ctx.font = "15px Georgia, serif";
  ctx.fillText("simulation", px - 34, py - 12);

  body(world.crate.x, GROUND, 90, 90, world.crate, STRAW);

  // The heap: one sack per unit, the top one partial while the tween runs.
  const heap = world.heap;
  ctx.save();
  ctx.translate(heap.x, GROUND);
  ctx.scale(heap.scale.x, heap.scale.y);
  for (let i = 0; i < Math.ceil(heap.amount - 1e-6); i += 1) {
    const part = Math.min(1, heap.amount - i);
    const col = i % 4, rowIndex = Math.floor(i / 4);
    ctx.fillStyle = STRAW;
    ctx.fillRect(-64 + col * 32, -(rowIndex + 1) * 22 + (1 - part) * 20, 30, 20 * part);
    ctx.strokeRect(-64 + col * 32, -(rowIndex + 1) * 22 + (1 - part) * 20, 30, 20 * part);
  }
  ctx.restore();
  ctx.fillStyle = INK;
  ctx.fillText("granary heap", heap.x - 44, GROUND + 24);

  // The flock.
  for (const member of world.flock) {
    ctx.save();
    ctx.translate(member.x, member.y + 14);
    ctx.scale(member.scale.x * (member.turned ? -1 : 1), member.scale.y);
    ctx.fillStyle = PAPER;
    ctx.beginPath();
    ctx.ellipse(0, -9, 12, 9, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.lineWidth = 2;
    ctx.stroke();
    ctx.fillStyle = INK;
    ctx.beginPath();
    ctx.arc(11, -13, 4, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }

  // The field, far to the right: furrows ink in from the left as field.ink goes 0 -> 1.
  const field = world.field;
  ctx.save();
  ctx.translate(field.x, GROUND);
  ctx.scale(field.scale.x, field.scale.y);
  ctx.lineWidth = 3 + 7 * field.outline;
  ctx.strokeStyle = field.outline > 0 ? ACCENT : INK;
  ctx.strokeRect(-150, -150, 300, 150);
  ctx.strokeStyle = GREEN;
  ctx.lineWidth = 5;
  for (let i = 0; i < 9; i += 1) {
    const reach = Math.max(0, Math.min(1, field.ink * 1.6 - i * 0.07));
    ctx.beginPath();
    ctx.moveTo(-136, -14 - i * 15);
    ctx.lineTo(-136 + 272 * reach, -14 - i * 15);
    ctx.stroke();
  }
  if (field.flash > 0) {
    ctx.fillStyle = `rgba(255, 252, 240, ${field.flash})`;
    ctx.fillRect(-150, -150, 300, 150);
  }
  ctx.restore();
  ctx.fillStyle = INK;
  ctx.fillText("the far field", field.x - 40, GROUND + 24);

  ctx.fillStyle = ACCENT;
  for (const particle of world.particles) {
    ctx.globalAlpha = Math.max(0, particle.life);
    ctx.fillRect(particle.x - 3, particle.y - 3, 6, 6);
  }
  ctx.globalAlpha = 1;

  // HUD: screen space, never shaken.
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.fillStyle = INK;
  ctx.font = "700 34px Georgia, serif";
  ctx.fillText(`Store ${world.store.value}`, 24, 48);
  if (juice.timeScale < 1) {
    ctx.font = "15px Georgia, serif";
    ctx.fillText("hit pause: simulation held", 24, 72);
  }
  if (world.banner.alpha > 0) {
    ctx.globalAlpha = world.banner.alpha;
    ctx.font = "700 44px Georgia, serif";
    ctx.fillStyle = ACCENT;
    ctx.fillText(world.banner.text, W / 2 - ctx.measureText(world.banner.text).width / 2, 110);
    ctx.globalAlpha = 1;
  }

  const state = juice.state();
  const view3d = juice.shake3d();
  const deg = (radians) => ((radians * 180) / Math.PI).toFixed(2).padStart(6);
  el("trauma").style.width = `${state.trauma * 100}%`;
  el("shake").style.width = `${state.shake * 100}%`;
  el("traumaValue").textContent = state.trauma.toFixed(2);
  el("shakeValue").textContent = `${(state.shake * 100).toFixed(0)}%`;
  el("readout").textContent =
    `2D view   x ${shake.x.toFixed(1).padStart(6)} px  y ${shake.y.toFixed(1).padStart(6)} px  roll ${deg(shake.angle)} deg\n` +
    `3D camera pitch ${deg(view3d.pitch)}  yaw ${deg(view3d.yaw)}  roll ${deg(view3d.roll)} deg (rotation only)\n` +
    `time scale ${state.timeScale}   tweens ${state.tweens}   timers ${state.timers}   flashes dropped ${state.flashesDropped}`;
  el("log").textContent = logLines.join("\n") || "Cues appear here.";
}

// ---- input and loop -----------------------------------------------------

SCENES.forEach((name, i) => {
  const button = document.createElement("button");
  button.innerHTML = `${LABELS[name]}<kbd>${i + 1}</kbd>`;
  button.addEventListener("click", () => actions[name]());
  el("buttons").append(button);
});
addEventListener("keydown", (event) => {
  const index = Number(event.key) - 1;
  if (SCENES[index]) actions[SCENES[index]]();
  if (event.key.toLowerCase() === "r") {
    reduceBox.checked = !reduceBox.checked;
    juice.setReduceMotion(reduceBox.checked);
  }
});

if (params.has("scene")) {
  // Fixed-clock capture: ?scene=crash&at=120&seed=1 renders exactly one frame.
  actions[params.get("scene")]();
  const stepMs = 1000 / 60;
  for (let elapsed = 0; elapsed < Number(params.get("at") ?? 0); elapsed += stepMs) demo.step(stepMs);
  draw();
  window.__juiceDemo = { state: juice.state(), log: juice.log };
  document.documentElement.dataset.ready = "1";
} else {
  let last = null;
  const frame = (now) => {
    demo.step(last === null ? 0 : Math.min(now - last, 100));
    last = now;
    draw();
    requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
}
