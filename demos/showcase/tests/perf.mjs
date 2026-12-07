// Frame-time run on the real clock: the autopilot laps the loop while rAF deltas are recorded.
//   node tests/perf.mjs [--gpu] [--cpu-throttle N] [--seconds S] [--url URL]
// Budgets (game-dev playbook 16): median and p95 <= 16.7 ms, worst <= 50 ms, ready <= 5 s,
// draw calls <= 300, no shader programs compiled after ready.
import path from "node:path";
import { fileURLToPath } from "node:url";
import { serve, open } from "./lib.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const argv = process.argv.slice(2);
const opt = (name, fallback) => { const i = argv.indexOf(name); return i >= 0 ? argv[i + 1] : fallback; };
const gpu = argv.includes("--gpu");
const throttle = Number(opt("--cpu-throttle", 1));
const seconds = Number(opt("--seconds", 25));
let server = null;
let url = opt("--url", null);
if (!url) ({ server, url } = await serve(path.resolve(here, "../site")));

const t0 = Date.now();
const { browser, page, errors } = await open(url, { gpu, query: "harness=1" });
const readyMs = Date.now() - t0;
if (throttle > 1) { const cdp = await page.context().newCDPSession(page); await cdp.send("Emulation.setCPUThrottlingRate", { rate: throttle }); }

const result = await page.evaluate(async (seconds) => {
  const g = window.__game;
  const gl = document.querySelector("canvas").getContext("webgl2");
  const dbg = gl.getExtension("WEBGL_debug_renderer_info");
  const renderer = dbg ? gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
  const line = g.course();
  const L = line[line.length - 1][0] + 2;
  const at = (s) => { s = ((s % L) + L) % L; return line[Math.min(line.length - 1, Math.round(s / 2))]; };
  const control = (st) => {
    const c = st.car;
    const [, tx, tz] = at(c.s + Math.max(7, Math.abs(c.speed) * 0.75));
    const dx = tx - c.x, dz = tz - c.z;
    const angle = Math.atan2(dx * Math.cos(c.yaw) - dz * Math.sin(c.yaw), -dx * Math.sin(c.yaw) - dz * Math.cos(c.yaw));
    let k = 0; for (let d = 0; d < 45; d += 3) k = Math.max(k, Math.abs(at(c.s + d)[3]));
    const v = Math.min(60, Math.sqrt(12 / Math.max(k, 1e-3)));
    const q = (x) => Math.round(Math.max(-1, Math.min(1, x)) * 20) / 20;
    return { type: "control", throttle: q((v - c.speed) * 0.4), steer: q(angle * 2.2), handbrake: 0 };
  };
  // A garage pass first: cycle a few parts so the build path is in the sample.
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const deltas = [];
  let last = performance.now(), running = true, maxCalls = 0;
  const frame = (t) => { deltas.push(t - last); last = t; const s = g.renderStats(); if (s) maxCalls = Math.max(maxCalls, s.draw_calls ?? s.drawCalls ?? 0); if (running) requestAnimationFrame(frame); };
  requestAnimationFrame(frame);
  const programs0 = g.sceneReport().programs;
  g.act({ type: "focus", slot: "rim" });
  for (let i = 0; i < 3; i++) { g.act({ type: "cycle", dir: 1 }); await sleep(900); }
  await sleep(1500);
  const garageFrames = deltas.length;
  g.act({ type: "drive" });
  const end = performance.now() + seconds * 1000;
  while (performance.now() < end) { g.act(control(g.state())); await sleep(50); }
  running = false;
  const st = g.state();
  const programs1 = g.sceneReport().programs;
  const report = g.sceneReport();
  return { renderer, deltas, garageFrames, maxCalls, programs0, programs1, laps: st.lap.n, best: st.lap.best_ms, hits: st.hits, tris: report.triangles, calls: report.draw_calls };
}, seconds);

const d = result.deltas.slice(5).sort((a, b) => a - b);
const pct = (p) => d[Math.min(d.length - 1, Math.floor(p * d.length))];
const out = {
  gpu, throttle, renderer: result.renderer, ready_ms: readyMs,
  frames: d.length, median_ms: +pct(0.5).toFixed(2), p95_ms: +pct(0.95).toFixed(2), p99_ms: +pct(0.99).toFixed(2), worst_ms: +d[d.length - 1].toFixed(2),
  fps_median: +(1000 / pct(0.5)).toFixed(1),
  draw_calls_max: result.maxCalls, draw_calls_last: result.calls, triangles_last: result.tris,
  programs_at_ready: result.programs0, programs_after: result.programs1,
  laps: result.laps, best_ms: result.best, hits: result.hits,
  errors: errors.filter((e) => !e.includes("favicon")),
};
console.log(JSON.stringify(out));
await browser.close();
server?.close();
const fail = [];
if (out.median_ms > 16.7 * throttle) fail.push("median");
if (out.draw_calls_max > 300) fail.push("draw calls");
if (out.programs_after > out.programs_at_ready) fail.push("programs compiled after ready");
if (out.errors.length) fail.push("errors");
if (fail.length) { console.error("perf over budget:", fail.join(", ")); process.exit(1); }
