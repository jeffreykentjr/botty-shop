// The engine-neutral checks, run on the Phaser demo (demo/phaser/). demo/run.mjs calls them
// after the canvas demo's checks. The bad variant switches on one defect per check.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { KIT } from "../../lib/cli.mjs";
import { launch, withGamePage } from "../../lib/browser.mjs";
import { replayTrace, runRoute } from "../../lib/route.mjs";
import { clip, loadClip } from "../../lib/clip.mjs";

export const PHASER_CHECKS = ["scene-report", "continuous", "on-demand", "clip"];
const FIGURES = ["shepherd", "dog", "ewe-0", "ewe-1", "ewe-2", "ewe-3", "ewe-4", "ewe-5"];
const IDLE_MS = 3000;   // engine time the scene must sit through without a frame (default)
const WALL_MS = 1000;   // wall time on the real clock, likewise (default)

const page = (server, bad, query = "") => `${server.url}/demo/phaser/index.html?${bad ? `bad=${bad}&` : ""}${query}`;

async function inPage(server, bad, query, job) {
  const browser = await launch({ softwareGL: true });
  try {
    return await withGamePage(browser, page(server, bad, query), { viewport: [640, 360] }, async (p, context) => {
      const result = await job(p);
      return { ...result, errors: context.errors };
    });
  } finally {
    await browser.close();
  }
}

/** sceneReport with no three.js: draw counts from WebGL, every named figure placed inside the canvas. */
async function sceneReportCheck(server, bad) {
  const { report, three } = await inPage(server, bad, "clock=fixed", (p) => p.evaluate(async () => {
    await window.__game.settled();
    return { report: window.__game.sceneReport(), three: typeof window.THREE !== "undefined" };
  }));
  const problems = [];
  if (three) problems.push("three.js is on the page");
  for (const field of ["draw_calls", "triangles", "programs"]) if (!(report[field] > 0)) problems.push(`${field} is ${report[field]}`);
  const [cx, cy, cw, ch] = report.canvas_rect ?? [0, 0, 0, 0];
  for (const id of FIGURES) {
    const row = report.entities.find((entity) => entity.id === id);
    if (!row) { problems.push(`no entity ${id}`); continue; }
    const [x, y, w, h] = row.screen_rect;
    if (w <= 0 || h <= 0 || x < cx || y < cy || x + w > cx + cw || y + h > cy + ch) problems.push(`${id} at ${row.screen_rect} is outside the canvas`);
  }
  return { ok: problems.length === 0,
    detail: problems.length ? `${problems.length} problem(s): ${problems[0]}`
      : `${report.draw_calls} draw call(s), ${report.triangles} triangles, ${report.programs} program(s), ${report.entities.length} entities from Phaser` };
}

/** walk and herd as $range templates: inside accepted, outside or in the pond refused, bots sample them, the trace replays. */
async function continuousCheck(server, bad, out) {
  const url = page(server, bad);
  const route = { version: 1, name: "continuous", seed: 5, steps: [
    { act: { type: "walk", x: 180.5, y: 250.25 } },
    { act: { type: "walk", x: 470, y: 280 }, expect: "refused" },
    { act: { type: "walk", x: 300, y: 120 }, expect: "refused" },
    { act: { type: "herd", dx: -0.5, dy: 0.25 } },
    { act: { type: "herd", dx: -2, dy: 0 }, expect: "refused" },
    { bot: "random", count: 12 },
  ] };
  const run = await runRoute({ url, route, out: join(out, "continuous"), viewport: [640, 360], softwareGL: true });
  if (!run.ok) return { ok: false, detail: run.problems[0] };
  const replay = await replayTrace({ url, trace: readFileSync(join(out, "continuous", "trace.json"), "utf8"), viewport: [640, 360], softwareGL: true });
  const steps = run.record.steps;
  const refused = steps.filter((step) => !step.ok).length;
  return { ok: replay.ok, detail: `${steps.length} steps (${steps.length - refused} accepted, ${refused} refused as expected)`
    + (replay.ok ? "; the async trace replays" : `; replay diverged at event ${replay.firstDivergence}`) };
}

/** Phaser draws only when a rules reply or an input changes the picture. */
async function onDemandCheck(server, bad) {
  const fixed = await inPage(server, bad, "clock=fixed", (p) => p.evaluate(async (idleMs) => {
    const g = window.__game, frames = () => g.renderStats().frames;
    await g.settled({ maxMs: 2000 });
    let f = frames();
    g.clock.advance(idleMs);
    const idleBefore = frames() - f;
    f = frames();
    const replyAt = g.clock.now();
    await g.act({ type: "herd", dx: 0, dy: 0 });        // a reply that moves nothing: one frame
    const stillReply = frames() - f;
    const paintedAt = g.renderStats().last_frame_ms;
    g.clock.advance(idleMs);
    const afterStill = frames() - f - stillReply;
    f = frames();
    await g.act({ type: "walk", x: 200, y: 300 });      // a reply that starts a walk: frames until he stops
    const walk = await g.settled({ maxMs: 5000 });
    const walkFrames = frames() - f;
    f = frames();
    g.clock.advance(idleMs);
    return { idleBefore, stillReply, replyAt, paintedAt, afterStill, walkFrames, walkIdle: walk.idle, idleAfter: frames() - f, steps: idleMs / g.clock.stepMs };
  }, IDLE_MS));
  const real = await inPage(server, bad, "", (p) => p.evaluate(async (wallMs) => {
    const g = window.__game, frames = () => g.renderStats().frames, wait = (ms) => new Promise((r) => g.clock.real.setTimeout(r, ms));
    await g.settled({ maxMs: 2000 });
    let f = frames();
    await wait(wallMs);
    const idle = frames() - f;
    f = frames();
    await g.act({ type: "herd", dx: 0, dy: 0 });
    const reply = frames() - f;
    await g.settled({ maxMs: 2000 });
    f = frames();
    await wait(wallMs / 2);
    return { idle, reply, after: frames() - f };
  }, WALL_MS));
  const problems = [];
  if (fixed.idleBefore) problems.push(`${fixed.idleBefore} of ${fixed.steps} frames drawn over ${IDLE_MS} ms of idle engine time`);
  if (fixed.stillReply !== 1) problems.push(`a reply that moves nothing drew ${fixed.stillReply} frames, want 1`);
  if (fixed.paintedAt !== fixed.replyAt) problems.push(`the reply's frame was drawn at ${fixed.paintedAt} ms, not at the reply (${fixed.replyAt} ms)`);
  if (fixed.afterStill) problems.push(`${fixed.afterStill} frames drawn after the reply`);
  if (!fixed.walkIdle || fixed.walkFrames < 2) problems.push(`the walk drew ${fixed.walkFrames} frames and ${fixed.walkIdle ? "slept" : "never slept"}`);
  if (fixed.idleAfter) problems.push(`${fixed.idleAfter} frames drawn while idle after the walk`);
  if (real.idle || real.after) problems.push(`real clock: ${real.idle} frames in ${WALL_MS} ms idle, ${real.after} after the reply`);
  if (real.reply < 1) problems.push("real clock: the reply drew no frame");
  for (const error of [...fixed.errors, ...real.errors]) problems.push(`page error: ${error}`);
  return { ok: problems.length === 0, detail: problems.length ? `${problems.length} problem(s): ${problems[0]}`
    : `0 frames over ${IDLE_MS} ms idle; a still reply drew 1 frame at the reply; a walk drew ${fixed.walkFrames} then slept; real clock 0 frames in ${WALL_MS} ms` };
}

/** gd-clip: png frames and an mp4, twice, byte-identical. */
async function clipCheck(server, bad, out) {
  const spec = loadClip(join(KIT, "demo", "phaser", "clip.json"));
  if (bad) spec.query = { ...spec.query, bad };
  const result = await clip({ url: `${server.url}/demo/phaser/index.html`, spec, out: join(out, "clip") });
  return { ok: result.ok, detail: result.ok ? `${result.frames} frames at ${result.fps} fps twice, every frame and the mp4 identical (sha256 ${result.sha256.slice(0, 12)}), ${result.wall_s} s`
    : result.problems[0] };
}

export async function phaserChecks({ server, variant, out, add }) {
  const bad = (name) => (variant === "bad" ? name : "");
  const guard = async (name, job) => {
    try { const { ok, detail } = await job(); add(name, ok, detail); } catch (error) { add(name, false, String(error?.message ?? error).split("\n")[0]); }
  };
  await guard("scene-report", () => sceneReportCheck(server, bad("names")));
  await guard("continuous", () => continuousCheck(server, bad("lax"), out));
  await guard("on-demand", () => onDemandCheck(server, bad("loop")));
  await guard("clip", () => clipCheck(server, bad("random"), out));
}
