// Botty Shop showcase: build a car from released parts, then drive it.
import * as T from "three";
import catalog from "virtual:catalog";
import sounds from "virtual:sounds";
import { installHarness, invariant } from "../vendor/game-dev/harness/src/install.mjs";
import { createJuice, prefersReducedMotion } from "../vendor/game-dev/juice-kit/src/index.js";
import { createCameraShake, createSimStepper } from "../vendor/game-dev/juice-kit/src/three.js";
import { events } from "./feel/events.js";
import { createLook } from "./look.js";
import { initPhysics, Physics, STEP } from "./physics.js";
import { createCourse, ROAD_HALF } from "./course.js";
import { createGarage, SLOTS, SLOT_TITLES } from "./car.js";
import { Vehicle, handling } from "./vehicle.js";
import { createCamera } from "./camera.js";
import { createInput } from "./input.js";
import { createAudio } from "./audio.js";
import { createFx } from "./fx.js";

const $ = (id) => document.getElementById(id);
const params = new URLSearchParams(location.search);
const harnessOn = params.get("harness") === "1";
// ?harness=1&draw=0 skips only the GPU draw; every update still runs. The playtests use it when they take no screenshots.
const draw = !(harnessOn && params.get("draw") === "0");
const STORE = "botty-shop-showcase";
const saved = (() => { try { return JSON.parse(localStorage.getItem(STORE) || "{}"); } catch { return {}; } })();
const save = (patch) => { Object.assign(saved, patch); try { localStorage.setItem(STORE, JSON.stringify(saved)); } catch { /* private mode */ } };

// ---- game state ---------------------------------------------------------------
const OPTIONS = {
  body: catalog.bodies.map((b) => ({ id: b.name, title: b.title })),
  paint: catalog.paints.map((p) => ({ id: p.color, title: p.name, color: p.color })),
  rim: catalog.parts.rim.map((p) => ({ id: p.id, title: p.title })),
  tire: catalog.parts.tire.map((p) => ({ id: p.id, title: p.title, supplier: p.supplier })),
  front: catalog.parts.front.map((p) => ({ id: p.id, title: p.title })),
  lamp: catalog.parts.lamp.map((p) => ({ id: p.id, title: p.title })),
  wing: catalog.parts.wing.map((p) => ({ id: p.id, title: p.title })),
  cargo: catalog.parts.cargo.map((p) => ({ id: p.id, title: p.title })),
};
// Start on the Panel Van: the body whose arch refuses the oversize tire.
const stockOf = (bodyName) => {
  const b = catalog.bodies.find((x) => x.name === bodyName);
  return { body: b.name, paint: b.paint.color, rim: b.stock.rim, tire: b.stock.tire, front: b.stock.front, lamp: b.stock.lamp, wing: b.stock.wing, cargo: b.stock.cargo };
};
const S = {
  mode: "loading",          // loading | garage | drive
  focus: 0,                 // index into SLOTS
  sel: saved.sel && catalog.bodies.some((b) => b.name === saved.sel.body) ? saved.sel : stockOf("panel-van"),
  fitted: null,             // the build on the car (a refused tire never gets here)
  refused: null,            // { slot, id, clearance_mm }
  control: { throttle: 0, steer: 0, handbrake: 0 },
  lap: { n: 0, running: false, start: 0, current: 0, best: null, last: null, checkpoints: 0, valid: true },
  hits: { cone: 0, prop: 0, wall: 0 },
  muted: !!saved.muted,
  reduceMotion: saved.reduceMotion ?? prefersReducedMotion(),
  busy: 0,
};

// ---- world --------------------------------------------------------------------
const canvas = $("view");
const look = createLook(canvas);
const cam = createCamera(canvas);
const input = createInput(window);
let physics, course, garage, car = null, vehicle = null, fx, audio, juice, shake, stepWorld;
const tmpV = new T.Vector3();

const game = {
  build: "showcase",
  level: "test-loop",
  state: () => stateView(),
  legalActions: () => legal(),
  act: (a) => act(a),
  step: (dt) => stepWorld(juice.update(dt)),
  render: (alpha) => render(alpha),
  reset: async () => { goGarage(true); },
  guidance: () => guidance(),
  ready: null,
  renderer: look.renderer,
  sceneReport: () => ({
    viewport: [innerWidth, innerHeight],
    draw_calls: look.renderer.info.render.calls,
    triangles: look.renderer.info.render.triangles,
    programs: look.renderer.info.programs?.length ?? 0,
    materials: [...look.materials].map((m) => ({ id: m.name, factory: !!m.userData.factory })),
  }),
};
game.invariants = [
  invariant.finiteState(game),
  { id: "car-on-course", check: () => (!vehicle || S.mode !== "drive" || (Math.abs(vehicle.pose().x) < 320 && Math.abs(vehicle.pose().z) < 320) ? true : "car left the world") },
  { id: "car-on-ground", check: () => (!vehicle || Math.abs(vehicle.body.translation().y) < 0.01 ? true : `car y=${vehicle.body.translation().y}`) },
];
let readyResolve;
game.ready = new Promise((r) => { readyResolve = r; });
// three.js draws Math.random for object ids; the bundle is minified, so the harness cannot tell its
// frames apart. Seed it instead: src/ never calls Math.random (checked by tests/playtest.mjs).
const harness = installHarness(game, { countDraws: harnessOn, expose: true, seedMathRandom: true });
// For scripted drivers: the centerline every 2 m, as [s, x, z, curvature].
harness.course = () => course.pts.filter((_, i) => i % 2 === 0).map((p) => [Math.round(p.s * 10) / 10, Math.round(p.x * 100) / 100, Math.round(p.z * 100) / 100, Math.round(p.k * 1e4) / 1e4]);
document.documentElement.style.setProperty("--text-scale", String(harness.textScale));
// Under the fixed clock, CSS transitions would run on wall time and lag the game; turn them off.
if (harness.clock.mode === "fixed") document.documentElement.dataset.clock = "fixed";

function stateView() {
  const p = vehicle ? vehicle.pose() : { x: 0, z: 0, yaw: 0 };
  const near = course && vehicle ? course.nearest(p.x, p.z, S.trackHint ?? -1) : null;
  const r = (v, k = 100) => Math.round(v * k) / k;
  const st = {
    mode: S.mode,
    focus: SLOTS[S.focus],
    selection: { ...S.sel },
    fitted: S.fitted ? { ...S.fitted } : null,
    refused: S.refused,
    busy: S.busy > 0,
    car: vehicle ? { x: r(p.x), z: r(p.z), yaw: r(p.yaw, 1000), speed: r(vehicle.speed), slip: r(vehicle.slip, 1000), drift: r(vehicle.drift), surface: r(vehicle.surface), s: near ? r(near.s, 10) : 0, lateral: near ? r(near.lateral) : 0 } : null,
    lap: { n: S.lap.n, running: S.lap.running, current_ms: Math.round(S.lap.current), best_ms: S.lap.best, last_ms: S.lap.last, checkpoints: S.lap.checkpoints },
    hits: { ...S.hits },
    audio: audio ? { muted: S.muted, gear: audio.state.gear ?? null, rpm: Math.round(audio.state.rpm ?? 0), played: audio.log.slice(-12).map((e) => e.event) } : null,
    reduce_motion: S.reduceMotion,
    trauma: juice ? r(juice.trauma) : 0,
  };
  st.key = [S.mode, SLOTS[S.focus], Object.values(S.sel).join(","), S.refused?.id ?? "-", S.lap.n, st.car ? `${Math.round(p.x * 2)}:${Math.round(p.z * 2)}` : "-"].join("|");
  return st;
}

function legal() {
  if (S.mode === "garage") {
    return [
      ...SLOTS.map((slot) => ({ type: "focus", slot })),
      { type: "cycle", dir: 1 }, { type: "cycle", dir: -1 },
      ...(S.busy ? [] : [{ type: "drive" }]),
      { type: "mute" }, { type: "motion" },
    ];
  }
  if (S.mode === "drive") {
    return [
      { type: "control", $range: { throttle: [-1, 1], steer: [-1, 1], handbrake: [0, 1] } },
      { type: "reset" }, { type: "garage" }, { type: "mute" }, { type: "motion" },
    ];
  }
  return [];
}

function act(a) {
  switch (a.type) {
    case "focus": {
      const i = SLOTS.indexOf(a.slot);
      if (i < 0 || S.mode !== "garage") throw new RangeError("no such slot");
      if (i !== S.focus) { S.focus = i; juice.fire("ui.focus"); }
      renderGarageUi();
      return;
    }
    case "cycle": {
      if (S.mode !== "garage") throw new RangeError("not in the garage");
      cycle(SLOTS[S.focus], a.dir > 0 ? 1 : -1);
      return;
    }
    case "drive": {
      if (S.mode !== "garage" || S.busy) throw new RangeError("the car is still being built");
      startDrive();
      return;
    }
    case "garage": {
      if (S.mode !== "drive") throw new RangeError("not driving");
      goGarage(false);
      return;
    }
    case "reset": {
      if (S.mode !== "drive") throw new RangeError("not driving");
      resetOnTrack();
      return;
    }
    case "control": {
      if (S.mode !== "drive") throw new RangeError("not driving");
      S.control = { throttle: a.throttle, steer: a.steer, handbrake: a.handbrake };
      return;
    }
    case "mute": {
      S.muted = !S.muted; save({ muted: S.muted }); audio.setMuted(S.muted); renderSettings();
      return;
    }
    case "motion": {
      S.reduceMotion = !S.reduceMotion; save({ reduceMotion: S.reduceMotion }); applyMotion(); renderSettings();
      return;
    }
    default:
      throw new RangeError(`unknown action ${a.type}`);
  }
}

function guidance() {
  if (S.mode === "garage") return { prompt: S.busy ? "Building the car" : "Change parts, then drive", hotspot: "drive", expects: ["focus", "cycle", "drive"] };
  if (S.mode === "drive") return { prompt: S.lap.running ? "Finish the lap" : "Cross the start line to start the clock", hotspot: null, expects: ["control"] };
  return null;
}

// ---- garage -------------------------------------------------------------------
function optionIndex(slot) { return OPTIONS[slot].findIndex((o) => o.id === S.sel[slot]); }

function cycle(slot, dir) {
  const list = OPTIONS[slot];
  const i = (optionIndex(slot) + dir + list.length) % list.length;
  S.sel = { ...S.sel, [slot]: list[i].id };
  if (slot === "body") {
    // A new body comes with its released paint and stock parts unless you changed them.
    const old = stockOf(S.fitted.body), fresh = stockOf(list[i].id);
    for (const k of ["paint", "rim", "tire", "front", "lamp", "wing", "cargo"]) if (S.sel[k] === old[k] || (k === "tire" && S.refused)) S.sel[k] = fresh[k];
  }
  juice.fire("part.cycle", { value: { slot } });
  renderGarageUi();
  queueSync(slot);
  save({ sel: S.sel });
}

// Reconcile the car on the turntable with the selection, one change at a time.
let syncing = Promise.resolve();
function queueSync(slot) {
  S.busy++;
  syncing = syncing.then(() => sync(slot)).catch((e) => console.error(e)).finally(() => { S.busy--; renderGarageUi(); });
}

async function sync(slot) {
  const want = { ...S.sel };
  if (!car || want.body !== car.sel.body) return rebuild(want);
  if (slot === "paint" || want.paint !== car.sel.paint) repaint(want.paint);
  for (const k of ["rim", "front", "lamp", "wing", "cargo"]) if (want[k] !== car.sel[k]) await swapPart(k, want[k]);
  if (want.tire !== car.sel.tire) await tryTire(want.tire);
  else if (S.refused && S.refused.id !== want.tire) { S.refused = null; renderGarageUi(); }
}

function repaint(colorHex) {
  const mat = car.paintMaterial, from = mat.color.clone(), to = new T.Color(colorHex);
  const blend = { set k(v) { mat.color.copy(from).lerp(to, v); }, get k() { return 0; } };
  juice.tween(blend, "k", 1, S.reduceMotion ? 1 : 320, "outCubic", { from: 0 });
  car.sel.paint = colorHex;
  S.fitted.paint = colorHex;
  const c = car.root.position;
  for (let i = 0; i < 4; i++) fx.emit("dust", { x: c.x + (i - 1.5) * 0.9, y: 1.1, z: c.z }, 4, { color: colorHex, scale: 0.7 });
}

const drop = (obj, delayMs, fromY = 1.4) => new Promise((resolve) => {
  const rest = obj.userData.rest ? obj.userData.rest.y : obj.position.y;
  obj.position.y = rest + fromY;
  obj.visible = false;
  juice.after(delayMs, () => {
    obj.visible = true;
    juice.tween(obj.position, "y", rest, S.reduceMotion ? 1 : 300, "outBack", { onDone: resolve });
  });
});
const slideIn = (obj, side, delayMs, distance = 0.9) => new Promise((resolve) => {
  const x = obj.position.x;
  obj.position.x = x + side * distance;
  obj.visible = false;
  juice.after(delayMs, () => { obj.visible = true; juice.tween(obj.position, "x", x, S.reduceMotion ? 1 : 260, "outCubic", { onDone: resolve }); });
});
const lift = (obj, parent) => {
  juice.tween(obj.position, "y", obj.position.y + 0.7, 170, "inCubic", { onDone: () => parent.remove(obj) });
  juice.tween(obj.scale, "x", 0.01, 170, "inCubic"); juice.tween(obj.scale, "y", 0.01, 170, "inCubic"); juice.tween(obj.scale, "z", 0.01, 170, "inCubic");
};

function mountAt(obj) { const p = new T.Vector3(); obj.getWorldPosition(p); return p; }

async function swapPart(slot, id) {
  const made = await garage.swap(car, slot, id);
  if (slot !== "rim" && slot !== "tire") {
    for (const { old, parent } of made) lift(old, parent);
    await drop(made[0].obj, 60);
    landed(made[0].obj);
  } else {
    for (const { old, parent } of made) lift(old, parent);
    await Promise.all(made.map(({ obj }, i) => slideIn(obj, car.wheels[i].side, 40 + i * 55)));
    landed(car.wheels[0].hub, true);
  }
  S.fitted[slot] = id;
  updateStats();
}

function landed(obj, wheels = false) {
  juice.fire("part.mount", { target: { scale: car.chassis.scale }, at: mountAt(obj) });
  if (wheels) for (const w of car.wheels) fx.emit("dust", mountAt(w.hub).setY(0.1), 5);
}

function nearestWheel() {
  let best = car.wheels[0], d = Infinity;
  for (const w of car.wheels.slice(0, 2)) { const p = mountAt(w.hub); const k = p.distanceToSquared(cam.camera.position); if (k < d) { d = k; best = w; } }
  return best;
}

async function tryTire(id) {
  const clearance = await garage.clearance(car, id);
  if (clearance >= 0) {
    S.refused = null;
    await swapPart("tire", id);
    renderGarageUi();
    return;
  }
  // Refused: the tire tries the front-left hub, meets the arch and comes back off.
  const mm = Math.round(-clearance * 1000);
  S.refused = { slot: "tire", id, clearance_mm: -mm };
  renderGarageUi();
  const part = garage.byId.get(id);
  const meshes = await garage.load(part.file);
  const trial = new T.Group();
  const red = look.toonUnique("#8a2f25", "car/refused-tire");
  for (const { geometry } of meshes) { const m = new T.Mesh(geometry, red); m.castShadow = true; trial.add(m); }
  const w = nearestWheel();
  w.spin.add(trial);
  w.tire.visible = false;
  const out = w.side;
  trial.position.x = 0.9 * out;
  const t = trial.position;
  juice.tween(t, "x", 0.25 * out, S.reduceMotion ? 1 : 220, "outCubic", {
    onDone: () => {
      juice.fire("part.refuse", { target: { scale: car.chassis.scale }, at: mountAt(w.hub) });
      audio.play("tire-bounce", { gain: 0.9 });
      juice.tween(car.chassis.position, "y", 0.06, 90, "outCubic", { onDone: () => juice.tween(car.chassis.position, "y", 0, 260, "outBounce") });
      juice.tween(t, "x", 1.4 * out, S.reduceMotion ? 1 : 420, "inOutCubic", { delay: 260, onDone: () => { w.spin.remove(trial); w.tire.visible = true; } });
    },
  });
}

async function rebuild(want) {
  // Pick a tire that fits this body: the chosen one, else the last fitted, else stock.
  const old = car;
  if (old) {
    for (const o of [...old.root.children]) lift(o, old.root);
    juice.after(260, () => look.scene.remove(old.root));
  }
  const fresh = await garage.assemble({ ...want, tire: want.tire });
  let tire = want.tire;
  let refused = null;
  const tryIds = [want.tire, S.fitted?.tire, catalog.bodies.find((b) => b.name === want.body).stock.tire];
  for (const id of tryIds) {
    if (!id) continue;
    const c = await garage.clearance(fresh, id);
    if (c >= 0) { tire = id; break; }
    if (id === want.tire) refused = { slot: "tire", id, clearance_mm: Math.round(c * 1000) };
  }
  if (tire !== want.tire) await garage.swap(fresh, "tire", tire).then((made) => made.forEach(({ old: o, parent }) => parent.remove(o)));
  car = fresh;
  S.refused = refused;
  S.fitted = { ...want, tire };
  placeOnTurntable();
  look.scene.add(car.root);
  // Body first, then the wheels from the sides, then the fittings from above.
  const body = car.body;
  await drop(body, 0, 2.2);
  juice.fire("part.mount", { target: { scale: car.chassis.scale }, at: mountAt(body) });
  const wheelsIn = car.wheels.map((w, i) => slideIn(w.hub, w.side, 40 + i * 50, 1.1));
  const axles = ["FrontAxle", "RearAxle"].map((n) => car.root.getObjectByName(n)).map((a, i) => drop(a, i * 40, 0.6));
  await Promise.all([...wheelsIn, ...axles]);
  landed(car.wheels[0].hub, true);
  await Promise.all(["front", "lamp", "wing", "cargo"].map((k, i) => drop(car.mounts[k], i * 70, 1.0)));
  juice.fire("part.mount", { target: { scale: car.chassis.scale }, at: mountAt(car.mounts.cargo) });
  newVehicle();
  updateStats();
  renderGarageUi();
}

function placeOnTurntable() {
  const g = course.garagePose;
  car.root.position.set(g.x, 0.06, g.z);
  car.root.rotation.set(0, g.yaw, 0);
}

function newVehicle() {
  vehicle?.free();
  const b = car.box, f = car.bodySpec.frames;
  const yMin = 0.22;
  const bounds = {
    half: [(b.max.x - b.min.x) / 2 - 0.02, (b.max.y - yMin) / 2, (b.max.z - b.min.z) / 2 - 0.02],
    centerY: (b.max.y + yMin) / 2,
    centerZ: (b.max.z + b.min.z) / 2,
    wheelbase: f.WheelRL[2] - f.WheelFL[2],
  };
  vehicle = new Vehicle(physics, bounds, handling(S.fitted && { body: car.bodySpec, tire: car.parts.tire, wing: car.parts.wing, front: car.parts.front }));
  vehicle.radius = car.parts.tire.dims[1] / 2;
  const g = course.garagePose;
  vehicle.place(g.x, g.z, g.yaw);
  vehicle.body.setEnabled(S.mode === "drive");
}

let lastStats = null;
function updateStats() {
  if (!car) return;
  const h = handling({ body: car.bodySpec, tire: car.parts.tire, wing: car.parts.wing, front: car.parts.front });
  const now = { speed: `${Math.round(h.vmax * 3.6)} km/h`, grip: `${(h.grip / 15.5).toFixed(2)}`, weight: `${h.mass.toLocaleString("en-US")} kg` };
  for (const k of ["speed", "grip", "weight"]) {
    const el = $(`stat-${k}`);
    if (lastStats && lastStats[k] !== now[k]) { el.dataset.changed = ""; harness.clock.real.setTimeout(() => delete el.dataset.changed, 900); }
    el.textContent = now[k];
  }
  lastStats = now;
}

function renderGarageUi() {
  const body = catalog.bodies.find((b) => b.name === S.sel.body);
  $("car-name").textContent = body.title;
  $("car-facts").textContent = body.family;
  const ul = $("slots");
  if (!ul.children.length) {
    SLOTS.forEach((slot) => {
      const li = document.createElement("li");
      li.dataset.ui = `slot-${slot}`;
      li.dataset.action = "focus";
      li.innerHTML = `<span class="label"></span><button class="arrow" type="button" data-action="cycle" aria-label="Previous">‹</button><span class="value"></span><button class="arrow" type="button" data-action="cycle" aria-label="Next">›</button>`;
      li.querySelector(".label").textContent = SLOT_TITLES[slot];
      const [prev, next] = li.querySelectorAll("button");
      prev.setAttribute("aria-label", `Previous ${SLOT_TITLES[slot].toLowerCase()}`);
      next.setAttribute("aria-label", `Next ${SLOT_TITLES[slot].toLowerCase()}`);
      li.addEventListener("click", () => harness.act({ type: "focus", slot }));
      prev.addEventListener("click", (e) => { e.stopPropagation(); harness.act({ type: "focus", slot }); harness.act({ type: "cycle", dir: -1 }); });
      next.addEventListener("click", (e) => { e.stopPropagation(); harness.act({ type: "focus", slot }); harness.act({ type: "cycle", dir: 1 }); });
      ul.append(li);
    });
  }
  SLOTS.forEach((slot, i) => {
    const li = ul.children[i];
    const opt = OPTIONS[slot][optionIndex(slot)];
    const value = li.querySelector(".value");
    value.textContent = "";
    if (slot === "paint") { const sw = document.createElement("span"); sw.className = "swatch"; sw.style.background = opt.color; value.append(sw); }
    value.append(opt.title + (opt.supplier ? " (supplier)" : ""));
    if (S.refused && S.refused.slot === slot && S.refused.id === S.sel[slot]) value.dataset.refused = ""; else delete value.dataset.refused;
    if (i === S.focus) li.dataset.highlight = ""; else delete li.dataset.highlight;
  });
  $("fit").textContent = S.refused && S.refused.id === S.sel.tire
    ? `${garage.byId.get(S.refused.id).title} tires rub the arch by ${-S.refused.clearance_mm} mm. The car keeps ${garage.byId.get(S.fitted.tire).title}.`
    : "";
  $("drive").disabled = S.busy > 0;
}

function renderSettings() {
  $("sound").textContent = S.muted ? "Sound off" : "Sound on";
  $("sound").setAttribute("aria-pressed", String(!S.muted));
  $("motion").textContent = S.reduceMotion ? "Reduced motion" : "Full motion";
  $("motion").setAttribute("aria-pressed", String(S.reduceMotion));
}
function applyMotion() { juice?.setReduceMotion(S.reduceMotion); cam.rig.reduceMotion = S.reduceMotion; }

let toastTimer = null;
function toast(text, tone = "") {
  const el = $("toast");
  el.textContent = text;
  el.dataset.tone = tone;
  el.dataset.on = "";
  if (toastTimer) toastTimer.cancel();
  toastTimer = juice.after(2200, () => delete el.dataset.on);
}

// ---- driving ------------------------------------------------------------------
function startDrive() {
  S.mode = "drive";
  $("garage").hidden = true;
  $("hud").hidden = false;
  vehicle.body.setEnabled(true);
  const g = course.startPose;
  vehicle.place(g.x, g.z, g.yaw);
  prevS = null;
  cam.rig.chase.ready = false;
  S.control = { throttle: 0, steer: 0, handbrake: 0 };
  S.lap = { n: 0, running: false, start: 0, current: 0, best: S.lap.best, last: null, checkpoints: 0, valid: true };
  S.hits = { cone: 0, prop: 0, wall: 0 };
  S.driveStarted = harness.clock.now();
  cam.go("chase");
  juice.fire("drive.start");
  $("prompt").textContent = "Cross the line to start the clock";
  $("drive-keys").style.opacity = "1";
  renderLap();
}

function goGarage(silent) {
  if (S.mode === "drive" && !silent) juice.fire("ui.back");
  S.mode = "garage";
  $("garage").hidden = false;
  $("hud").hidden = true;
  if (vehicle) { const g = course.garagePose; vehicle.place(g.x, g.z, g.yaw); vehicle.body.setEnabled(false); }
  if (car) { placeOnTurntable(); car.chassis.rotation.set(0, 0, 0); for (const w of car.wheels) w.hub.rotation.set(0, 0, 0); }
  course.resetProps();
  fx.clearSkids();
  cam.go("garage");
  renderGarageUi();
}

function resetOnTrack() {
  const p = vehicle.pose();
  const n = course.nearest(p.x, p.z, S.trackHint ?? -1);
  const q = course.pts[n.i];
  vehicle.place(q.x, q.z, Math.atan2(-q.tx, -q.tz));
  S.lap.valid = false;
  cam.rig.chase.ready = false;
}

const fmt = (ms) => {
  if (ms == null) return "";
  const m = Math.floor(ms / 60000), s = (ms % 60000) / 1000;
  return `${m}:${s.toFixed(2).padStart(5, "0")}`;
};
function renderLap() {
  $("lap-time").textContent = fmt(S.lap.running ? S.lap.current : 0);
  $("best").textContent = S.lap.best != null ? `Best ${fmt(S.lap.best)}` : "";
  $("last").textContent = S.lap.last != null ? `Last ${fmt(S.lap.last)}` : "";
}

const CHECKS = [0.25, 0.5, 0.75];
let prevS = null;
function trackLap(now) {
  const p = vehicle.pose();
  const n = course.nearest(p.x, p.z, S.trackHint ?? -1);
  S.trackHint = n.i;
  const L = course.length;
  if (prevS != null && n.dist < ROAD_HALF + 16) {
    const crossedForward = prevS > L - 40 && n.s < 40;
    const crossedBack = prevS < 40 && n.s > L - 40;
    if (crossedForward) {
      if (S.lap.running && S.lap.checkpoints === CHECKS.length) {
        const ms = Math.round(now - S.lap.start);
        S.lap.last = ms;
        S.lap.n++;
        const best = S.lap.best == null || ms < S.lap.best;
        if (best && S.lap.valid) { S.lap.best = ms; juice.fire("lap.best"); toast(`Best lap ${fmt(ms)}`, "best"); }
        else { juice.fire("lap.complete"); toast(S.lap.valid ? `Lap ${fmt(ms)}` : `Lap ${fmt(ms)}, reset used`); }
      }
      S.lap.running = true;
      S.lap.start = now;
      S.lap.checkpoints = 0;
      S.lap.valid = true;
    } else if (crossedBack) {
      S.lap.running = false;
    }
    for (let c = S.lap.checkpoints; c < CHECKS.length; c++) {
      if (prevS < CHECKS[c] * L && n.s >= CHECKS[c] * L && n.s - prevS < 30) { S.lap.checkpoints = c + 1; juice.fire("lap.checkpoint"); }
    }
  }
  prevS = n.s;
  if (S.lap.running) S.lap.current = now - S.lap.start;
  return n;
}

// The fixed step: input, car, physics, contacts, lap.
let pendingHits = [];
let lastControlKey = "";
function simStep() {
  const now = harness.clock.now();
  for (const press of input.takePresses()) handlePress(press);
  if (S.mode === "drive") {
    const c = input.drive();
    const key = `${c.throttle},${c.steer},${c.handbrake}`;
    if (key !== lastControlKey) { lastControlKey = key; harness.act({ type: "control", ...c }); }
    const near = course.nearest(vehicle.pose().x, vehicle.pose().z, S.trackHint ?? -1);
    const onRoad = Math.abs(near.lateral) < ROAD_HALF + 1.2 || inPaddock(vehicle.pose());
    vehicle.update(S.control, onRoad ? 1 : 0);
    // Contacts from the last step, now that we know how much speed they took.
    if (pendingHits.length) {
      const impact = vehicle.impact;
      for (const h of pendingHits) hit(h, impact);
      pendingHits = [];
    }
  }
  physics.step();
  if (vehicle) pendingHits.push(...physics.drainStarts(vehicle.collider.handle));
  if (S.mode === "drive") trackLap(now);
  else pendingHits = [];
}
function inPaddock(p) { const b = course.paddock; return p.x > b.x0 && p.x < b.x1 && p.z > b.z0 - 3 && p.z < b.z1; }

function hit(h, impact) {
  const at = vehicle.pose();
  const where = { x: at.x, y: 0.5, z: at.z };
  if (h.kind === "cone") {
    S.hits.cone++;
    juice.fire("hit.cone", { at: where, value: { gain: Math.min(1, 0.4 + Math.abs(vehicle.speed) / 25) } });
  } else if (h.kind === "hay" || h.kind === "crate" || h.kind === "drum") {
    S.hits.prop++;
    juice.fire("hit.prop", { at: where, value: { sound: h.kind === "hay" ? "hit-hay" : h.kind === "drum" ? "hit-scrape" : "hit-crate", gain: Math.min(1, 0.3 + impact / 8) } });
  } else if (impact > 5) {
    S.hits.wall++;
    juice.fire("hit.wall", { at: where, value: { gain: Math.min(1, 0.5 + impact / 15) } });
  } else if (impact > 0.8) {
    S.hits.wall++;
    juice.fire("hit.scrape", { at: where, value: { gain: Math.min(1, 0.3 + impact / 5) } });
  }
}

function handlePress(press) {
  if (S.mode === "garage") {
    if (press === "up") harness.act({ type: "focus", slot: SLOTS[(S.focus + SLOTS.length - 1) % SLOTS.length] });
    else if (press === "down") harness.act({ type: "focus", slot: SLOTS[(S.focus + 1) % SLOTS.length] });
    else if (press === "left") harness.act({ type: "cycle", dir: -1 });
    else if (press === "right") harness.act({ type: "cycle", dir: 1 });
    else if (press === "confirm" && !S.busy) harness.act({ type: "drive" });
  } else if (S.mode === "drive") {
    if (press === "back") harness.act({ type: "garage" });
    else if (press === "reset") harness.act({ type: "reset" });
  }
  if (press === "mute") harness.act({ type: "mute" });
  if (press === "motion") harness.act({ type: "motion" });
  lastInputAt = harness.clock.now();
}
let lastInputAt = 0;

// ---- render -------------------------------------------------------------------
let lastRender = null;
const lean = { roll: 0, pitch: 0, prevSpeed: 0 };
const smokeTimer = { t: 0 };
function render() {
  const now = harness.clock.now();
  const dt = lastRender == null ? STEP : Math.min(0.1, (now - lastRender) / 1000);
  lastRender = now;
  if (S.mode === "loading") return;
  if (car && vehicle && S.mode === "drive") {
    const p = vehicle.pose();
    car.root.position.set(p.x, 0, p.z);
    car.root.rotation.set(0, p.yaw, 0);
    // Body lean: roll into the slide, squat and dive with the throttle.
    const latAcc = vehicle.yawRate * vehicle.speed;
    const lonAcc = (vehicle.speed - lean.prevSpeed) / Math.max(dt, 1e-3);
    lean.prevSpeed = vehicle.speed;
    const k = 1 - Math.exp(-dt * 8);
    lean.roll += (Math.max(-0.09, Math.min(0.09, -latAcc * 0.006)) - lean.roll) * k;
    lean.pitch += (Math.max(-0.05, Math.min(0.05, lonAcc * 0.004)) - lean.pitch) * k;
    car.chassis.rotation.set(lean.pitch, 0, lean.roll);
    const spin = (vehicle.speed / (vehicle.radius || 0.42)) * dt;
    for (const w of car.wheels) {
      w.spin.rotation.x -= spin;
      if (w.front) w.hub.rotation.y = -vehicle.steer;
    }
    // Rear tires: skid marks and smoke when sliding, grass bits off the road.
    const right = { x: Math.cos(p.yaw), z: -Math.sin(p.yaw) };
    const slide = Math.max(vehicle.drift, Math.min(1, Math.abs(vehicle.slip) * 2.2)) * Math.min(1, Math.abs(vehicle.speed) / 6);
    car.wheels.slice(2).forEach((w, i) => {
      w.hub.getWorldPosition(tmpV);
      fx.skid(i, tmpV, right, vehicle.surface > 0.5 ? slide - 0.25 : 0);
    });
    smokeTimer.t += dt;
    if (smokeTimer.t > 0.05) {
      smokeTimer.t = 0;
      for (const w of car.wheels.slice(2)) {
        w.hub.getWorldPosition(tmpV);
        if (slide > 0.45 && vehicle.surface > 0.5) fx.emit("smoke", { x: tmpV.x, y: 0.25, z: tmpV.z }, 1, { scale: 0.6 + slide * 0.6 });
        if (vehicle.surface < 0.5 && Math.abs(vehicle.speed) > 5) fx.emit("grass", { x: tmpV.x, y: 0.2, z: tmpV.z }, 2);
      }
    }
    audio.setEngine({ on: true, speed: vehicle.speed, vmax: vehicle.stats.vmax, throttle: Math.abs(S.control.throttle), slip: Math.max(Math.abs(vehicle.slip), vehicle.drift * 0.6), grass: 1 - vehicle.surface });
    $("kmh").textContent = String(Math.round(Math.abs(vehicle.speed) * 3.6));
    renderLap();
    const showPrompt = !S.lap.running && S.lap.n === 0 ? "1" : "0";
    if ($("prompt").style.opacity !== showPrompt) $("prompt").style.opacity = showPrompt;
    if (now - S.driveStarted > 9000) $("drive-keys").style.opacity = "0";
  } else if (audio) {
    audio.setEngine({ on: false, speed: 0, vmax: 30, throttle: 0, slip: 0, grass: 0 });
  }
  course.syncProps();
  fx.update(dt, canvas.clientHeight || 800);
  const center = car ? car.root.position : new T.Vector3(course.garagePose.x, 0, course.garagePose.z);
  const p = vehicle ? vehicle.pose() : { x: 0, z: 0, yaw: 0 };
  const vel = vehicle ? vehicle.body.linvel() : { x: 0, z: 0 };
  cam.update(dt, { center, car: { ...p, speed: vehicle ? vehicle.speed : 0, vel }, idle: now - lastInputAt > 3000 });
  look.resize(cam.camera);
  look.followSun(S.mode === "drive" ? tmpV.set(p.x, 0, p.z) : center);
  if (draw) shake.render(look.renderer, look.scene);
}

// ---- boot ---------------------------------------------------------------------
async function boot() {
  $("loading-text").textContent = "Loading parts";
  await initPhysics();
  physics = new Physics();
  course = createCourse(look, physics, harness.rng("content"));
  garage = createGarage(look, catalog);
  fx = createFx(look, harness.rng("fx-particles"));
  audio = createAudio(sounds, harness.rng("audio"));
  juice = createJuice({ rng: harness.rng("fx"), clock: harness.clock, reduceMotion: S.reduceMotion, shake: { exponent: 2, maxAngleDeg: 1.2 } });
  juice.defineEvents(events);
  shake = createCameraShake(juice, cam.camera);
  stepWorld = createSimStepper(STEP * 1000, simStep);
  juice.on((cue, ctx) => {
    const sound = ctx.value?.sound ?? cue.sound;
    if (sound) audio.play(sound, { detune: cue.detune, variant: cue.variant, gain: ctx.value?.gain ?? 1 });
    if (cue.particleCount && cue.position) {
      const kind = cue.particles === "sparks" ? "sparks" : "dust";
      fx.emit(kind, cue.position, Math.round(cue.particleCount * (kind === "sparks" ? 1.5 : 1)));
    }
  });
  applyMotion();
  renderSettings();
  audio.setMuted(S.muted);
  for (const id of ["drive", "sound", "motion"]) {
    $(id).addEventListener("click", () => harness.act({ type: $(id).dataset.action }));
  }
  window.addEventListener("gamepadconnected", () => { document.body.dataset.pad = ""; });
  window.addEventListener("keydown", () => { delete document.body.dataset.pad; });

  // First car: every part of the starting build plus the bodies' neighbors.
  S.fitted = { ...S.sel };
  const audioLoad = audio.load().catch((e) => console.warn("audio", e));
  car = null;
  S.mode = "garage";
  S.busy++;
  await rebuildQuiet();
  S.busy--;
  renderGarageUi();
  updateStats();
  cam.go("garage");
  cam.rig.blend = 1;
  await audioLoad;
  look.renderer.compile(look.scene, cam.camera);
  $("loading").dataset.done = "";
  harness.clock.real.setTimeout(() => $("loading").remove(), 700);
  readyResolve();
}

// The first build appears at once (no drop-in) so the first frame is the car.
async function rebuildQuiet() {
  const want = { ...S.sel };
  const fresh = await garage.assemble(want);
  let tire = want.tire;
  if ((await garage.clearance(fresh, tire)) < 0) tire = catalog.bodies.find((b) => b.name === want.body).stock.tire;
  if (tire !== want.tire) await garage.swap(fresh, "tire", tire).then((made) => made.forEach(({ old: o, parent }) => parent.remove(o)));
  car = fresh;
  S.fitted = { ...want, tire };
  S.sel = { ...want, tire };
  placeOnTurntable();
  look.scene.add(car.root);
  newVehicle();
}

// Pause on a hidden tab; the harness clock clamps the gap on return.
document.addEventListener("visibilitychange", () => { if (document.hidden) audio?.setEngine({ on: false, speed: 0, vmax: 30, throttle: 0, slip: 0, grass: 0 }); });

boot().then(() => harness.clock.start()).catch((e) => {
  console.error(e);
  $("loading-text").textContent = "This browser could not start the 3D view. It needs WebGL 2.";
});
