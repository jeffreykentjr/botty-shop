// Scripted playtests through window.__game, on the fixed clock.
//   node tests/playtest.mjs [--gpu] [--site DIR] [--url URL] [--shots DIR] [--no-shots] [--route NAME]
// Routes: build (the fit refusal), lap (autopilot round the loop), wall (drive into the armco),
// props (plough the cones). Each prints one JSON line; the process exits 1 on any failure.
import path from "node:path";
import fs from "node:fs";
import { fileURLToPath } from "node:url";
import { serve, open } from "./lib.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const argv = process.argv.slice(2);
const opt = (name, fallback) => { const i = argv.indexOf(name); return i >= 0 ? argv[i + 1] : fallback; };
const gpu = argv.includes("--gpu");
const shots = path.resolve(opt("--shots", path.resolve(here, "../../../target/showcase-shots")));
fs.mkdirSync(shots, { recursive: true });
const only = opt("--route", null);
const noShots = argv.includes("--no-shots");

let server = null;
let url = opt("--url", null);
if (!url) ({ server, url } = await serve(path.resolve(opt("--site", path.resolve(here, "../site")))));

const failures = [];
const check = (route, ok, what) => { if (!ok) failures.push(`${route}: ${what}`); };

// In-page helpers, installed once per page.
const helpers = () => {
  const g = window.__game;
  const line = g.course();
  const L = line[line.length - 1][0] + 2;
  const at = (s) => { s = ((s % L) + L) % L; const i = Math.min(line.length - 1, Math.round(s / 2)); return line[i]; };
  window.__bot = {
    line, L,
    run(ms) { g.clock.advance(ms); return g.state(); },
    // Advance in steps, yielding real time between them so fetches and decodes can land.
    async play(ms, { untilIdle = false } = {}) {
      const tick = () => new Promise((r) => g.clock.real.setTimeout(r, 0));
      for (let t = 0; t < ms || (untilIdle && g.state().busy && t < 20000); t += 50) { g.clock.advance(50); await tick(); }
      return g.state();
    },
    // Pure pursuit on the centerline with a curvature speed plan.
    control(st, { pace = 1, inside = 0 } = {}) {
      const c = st.car;
      const ahead = Math.max(7, Math.abs(c.speed) * 0.75);
      let [, tx, tz, tk] = at(c.s + ahead);
      if (inside && Math.abs(tk) > 1 / 60) {
        // Aim off the line toward the inside of the bend (course right normal is (-tz, tx)).
        const [, ax, az] = at(c.s + ahead - 2), [, bx, bz] = at(c.s + ahead + 2);
        const len = Math.hypot(bx - ax, bz - az) || 1, ux = (bx - ax) / len, uz = (bz - az) / len;
        tx += -uz * Math.sign(tk) * inside; tz += ux * Math.sign(tk) * inside;
      }
      const dx = tx - c.x, dz = tz - c.z;
      const fx = -Math.sin(c.yaw), fz = -Math.cos(c.yaw);
      const rx = Math.cos(c.yaw), rz = -Math.sin(c.yaw);
      const angle = Math.atan2(dx * rx + dz * rz, dx * fx + dz * fz);
      let kMax = 0;
      for (let d = 0; d < 45; d += 3) kMax = Math.max(kMax, Math.abs(at(c.s + d)[3]));
      const vTarget = Math.min(60, pace * Math.sqrt(12 / Math.max(kMax, 1e-3)));
      const throttle = Math.max(-1, Math.min(1, (vTarget - c.speed) * 0.4));
      const steer = Math.max(-1, Math.min(1, angle * 2.2));
      const q = (v) => Math.round(v * 20) / 20;
      return { type: "control", throttle: q(throttle), steer: q(steer), handbrake: 0 };
    },
    // Drive on until a bend tighter than 35 m starts about 20 m ahead.
    toBend() {
      let st = g.state();
      for (let t = 0; t < 60000; t += 50) {
        if (Math.abs(at(st.car.s + 20)[3]) > 1 / 35 && Math.abs(at(st.car.s)[3]) < 1 / 80) return st;
        g.act(this.control(st)); st = this.run(50);
      }
      return st;
    },
    drive(ms, opts) {
      let st = g.state();
      for (let t = 0; t < ms; t += 50) { g.act(this.control(st, opts)); st = this.run(50); if (g.halted) break; }
      return st;
    },
  };
};

async function page(query = "") {
  // Without screenshots nothing reads the pixels, so skip the draw: software GL on a small CI runner is the slow part.
  const o = await open(url, { gpu, query: `harness=1&clock=fixed${noShots ? "&draw=0" : ""}${query}` });
  await o.page.evaluate(helpers);
  return o;
}
const shot = (p, name) => (noShots ? null : p.screenshot({ path: path.join(shots, `${name}.png`) }));
const settle = (p, ms = 2500, untilIdle = true) => p.evaluate(([ms, untilIdle]) => window.__bot.play(ms, { untilIdle }), [ms, untilIdle]);

async function routeBuild() {
  const { browser, page: p, errors } = await page();
  const out = { route: "build" };
  await settle(p, 500);
  await shot(p, "garage");
  // Cycle the tires on the Panel Van until each one has been tried.
  const tried = [];
  const s0 = await p.evaluate(() => window.__game.state());
  await p.evaluate(() => window.__game.act({ type: "focus", slot: "tire" }));
  for (let i = 0; i < 12; i++) {
    const st = await p.evaluate(() => { window.__game.act({ type: "cycle", dir: 1 }); return window.__game.state(); });
    await settle(p, 1400);
    const after = await p.evaluate(() => window.__game.state());
    tried.push({ want: st.selection.tire, fitted: after.fitted.tire, refused: after.refused });
    if (after.refused) break;
  }
  const refusal = tried.find((t) => t.refused);
  out.tried = tried.map((t) => `${t.want}${t.refused ? ` refused ${t.refused.clearance_mm} mm` : ""}`);
  check("build", s0.selection.body === "panel-van", "starts on the Panel Van");
  check("build", refusal && refusal.refused.id === "tire.oversize@1" && refusal.refused.clearance_mm === -70, "oversize tire refused at -70 mm, as the book's inspection reports");
  check("build", refusal && refusal.fitted !== refusal.want, "refused tire never fitted");
  // Catch the refusal mid-bounce for the screenshot: cycle back, then forward again.
  await p.evaluate(() => { window.__game.act({ type: "cycle", dir: -1 }); });
  await settle(p, 1500);
  await p.evaluate(() => { window.__game.act({ type: "cycle", dir: 1 }); });
  await settle(p, 330, false);
  await shot(p, "garage-refused");
  await settle(p, 1500);
  // A body change with a mid build, then paint.
  await p.evaluate(() => { window.__game.act({ type: "focus", slot: "body" }); window.__game.act({ type: "cycle", dir: 1 }); });
  await settle(p, 700, false);
  await shot(p, "garage-building");
  await settle(p, 2500);
  await p.evaluate(() => { window.__game.act({ type: "focus", slot: "paint" }); window.__game.act({ type: "cycle", dir: 1 }); });
  await settle(p, 1000);
  const st = await p.evaluate(() => window.__game.state());
  out.after = { body: st.fitted.body, paint: st.fitted.paint, busy: st.busy };
  check("build", st.fitted.body === "trail-pickup" && !st.busy, "body change finishes");
  await shot(p, "garage-pickup");
  out.played = st.audio.played;
  check("build", st.audio.played.includes("ui-refuse") && st.audio.played.includes("part-mount"), "refuse and mount sounds play");
  out.errors = errors.filter((e) => !e.includes("favicon"));
  check("build", !out.errors.length, `page errors ${out.errors}`);
  check("build", !(await p.evaluate(() => window.__game.halted)), "no invariant halts");
  console.log(JSON.stringify(out));
  await browser.close();
}

async function routeLap() {
  const { browser, page: p, errors } = await page();
  const out = { route: "lap" };
  await p.evaluate(() => window.__game.act({ type: "drive" }));
  await settle(p, 1200);
  // Leave the paddock: follow the pit exit onto the line, then lap.
  let st = await p.evaluate(() => window.__bot.drive(3000));
  await shot(p, "drive-start");
  const t0 = Date.now();
  const marks = [];
  for (let i = 0; i < 40 && st.lap.n < 2; i++) {
    st = await p.evaluate(() => window.__bot.drive(4000));
    marks.push(Math.round(st.car.s));
    if (i === 3) await shot(p, "drive-corner");
    if (i === 6) await shot(p, "drive-mid");
  }
  out.laps = st.lap.n;
  out.best_ms = st.lap.best_ms;
  out.last_ms = st.lap.last_ms;
  out.hits = st.hits;
  out.wall_s = Math.round((Date.now() - t0) / 1000);
  out.s_trace = marks;
  check("lap", st.lap.n >= 2, `completed ${st.lap.n} laps`);
  check("lap", st.lap.best_ms && st.lap.best_ms < 70000, `best ${st.lap.best_ms}`);
  // Drift: throttle with handbrake through the next bend, a shot mid-slide.
  const slide = (from, to) => p.evaluate(([from, to]) => {
    const g = window.__game, bot = window.__bot;
    let st = g.state(), peak = 0;
    for (let t = from; t < to; t += 50) {
      const c = bot.control(st, { pace: 1.25 });
      const flick = t > 250 && t < 1100;
      g.act({ ...c, throttle: 1, steer: flick ? (c.steer < 0 ? -1 : 1) : c.steer, handbrake: flick ? 1 : 0 });
      st = bot.run(50);
      peak = Math.max(peak, Math.abs(st.car.slip));
    }
    st.peakDrift = peak;
    return st;
  }, [from, to]);
  await p.evaluate(() => window.__bot.toBend());
  const a = await slide(0, 1200);
  out.mid_drift = a.car;
  await shot(p, "drive-drift");
  st = await slide(1200, 2500);
  st.peakDrift = Math.max(a.peakDrift, st.peakDrift);
  out.peak_slip_rad = st.peakDrift;
  check("lap", st.peakDrift > 0.25, `handbrake swings the tail out (peak slip ${st.peakDrift} rad)`);
  st = await p.evaluate(() => window.__bot.drive(3000));
  out.recovered = { drift: st.car.drift, lateral: st.car.lateral };
  check("lap", st.car.drift < 0.2 && Math.abs(st.car.lateral) < 8, "recovers to the road after the drift");
  out.engine = st.audio;
  out.errors = errors.filter((e) => !e.includes("favicon"));
  check("lap", !out.errors.length, `page errors ${out.errors}`);
  check("lap", !(await p.evaluate(() => window.__game.halted)), "no invariant halts");
  console.log(JSON.stringify(out));
  await browser.close();
}

async function routeWall() {
  const { browser, page: p, errors } = await page();
  const out = { route: "wall" };
  await p.evaluate(() => window.__game.act({ type: "drive" }));
  await settle(p, 500);
  let st = await p.evaluate(() => window.__bot.drive(9000));
  // Full throttle, steer hard toward the outside barrier.
  st = await p.evaluate(() => {
    const g = window.__game, bot = window.__bot;
    let st = g.state(), peak = 0, minSpeed = 99;
    const before = st.car.speed;
    for (let t = 0; t < 3000; t += 50) {
      g.act({ type: "control", throttle: 1, steer: t < 1200 ? 0.6 : 0, handbrake: 0 });
      st = bot.run(50);
      peak = Math.max(peak, st.trauma);
      if (st.hits.wall) minSpeed = Math.min(minSpeed, Math.abs(st.car.speed));
    }
    return { st, peak, before, minSpeed };
  });
  out.hits = st.st.hits;
  out.peak_trauma = st.peak;
  out.entry_speed = st.before;
  out.lateral = st.st.car.lateral;
  check("wall", st.st.hits.wall >= 1, "the armco is hit");
  check("wall", Math.abs(st.st.car.lateral) < 16, `held by the barrier (lateral ${st.st.car.lateral})`);
  check("wall", st.st.audio.played.some((e) => e.startsWith("hit-")), "impact sound plays");
  await shot(p, "drive-wall");
  await p.evaluate(() => window.__game.act({ type: "reset" }));
  st = await p.evaluate(() => window.__bot.run(200));
  check("wall", Math.abs(st.car.lateral) < 1, "reset puts the car on the line");
  out.errors = errors.filter((e) => !e.includes("favicon"));
  check("wall", !out.errors.length, `page errors ${out.errors}`);
  check("wall", !(await p.evaluate(() => window.__game.halted)), "no invariant halts");
  console.log(JSON.stringify(out));
  await browser.close();
}

async function routeProps() {
  const { browser, page: p, errors } = await page();
  const out = { route: "props" };
  await p.evaluate(() => window.__game.act({ type: "drive" }));
  await settle(p, 300);
  // Cut every apex for a lap: aim 3 m inside the line, where the cones stand.
  const st = await p.evaluate(() => {
    const g = window.__game, bot = window.__bot;
    let st = g.state(), lat = [0, 0];
    for (let t = 0; t < 40000 && st.hits.cone < 3; t += 50) {
      g.act(bot.control(st, { pace: 0.7, inside: 7.7 }));
      st = bot.run(50);
      lat = [Math.min(lat[0], st.car.lateral), Math.max(lat[1], st.car.lateral)];
    }
    st.latRange = lat;
    return st;
  });
  out.hits = st.hits;
  out.lateral_range = st.latRange;
  out.played = st.audio.played.filter((e) => e.startsWith("hit-"));
  check("props", st.hits.cone >= 1, "cones get hit");
  check("props", out.played.includes("hit-cone"), "cone sound plays");
  await shot(p, "drive-cones");
  out.errors = errors.filter((e) => !e.includes("favicon"));
  check("props", !out.errors.length, `page errors ${out.errors}`);
  check("props", !(await p.evaluate(() => window.__game.halted)), "no invariant halts");
  console.log(JSON.stringify(out));
  await browser.close();
}

const routes = { build: routeBuild, lap: routeLap, wall: routeWall, props: routeProps };
for (const [name, fn] of Object.entries(routes)) {
  if (only && only !== name) continue;
  try { await fn(); } catch (e) { failures.push(`${name}: ${e.stack ?? e}`); }
}
server?.close();
if (failures.length) { console.error(failures.join("\n")); process.exit(1); }
console.log("playtest ok");
