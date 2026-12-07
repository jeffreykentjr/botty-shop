// Browser tests against the demo game: the good page passes every check, the known-bad
// page fails every check, and the commands return the right exit codes.

import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { CHECKS, runDemo } from "../demo/run.mjs";
import { launch, serveStatic, withGamePage } from "../lib/browser.mjs";
import { KIT } from "../lib/cli.mjs";
import { readPng } from "../lib/png.mjs";

let server, scratch;
const run = (script, ...args) => new Promise((done) => {
  const child = spawn(process.execPath, [join(KIT, "bin", script), ...args], { stdio: ["ignore", "pipe", "pipe"] });
  let stdout = "", stderr = "";
  child.stdout.on("data", (chunk) => { stdout += chunk; });
  child.stderr.on("data", (chunk) => { stderr += chunk; });
  child.on("close", (status) => done({ status, stdout, stderr }));
});
const json = (path) => JSON.parse(readFileSync(path, "utf8"));

before(async () => {
  server = await serveStatic(KIT);
  scratch = mkdtempSync(join(tmpdir(), "gd-harness-"));
});
after(async () => {
  await server.close();
  rmSync(scratch, { recursive: true, force: true });
});

test("demo: the good variant passes every check", { timeout: 180000 }, async () => {
  const result = await runDemo({ variant: "good", out: join(scratch, "good") });
  assert.deepEqual(result.checks.map((check) => check.name), CHECKS);
  assert.deepEqual(result.checks.filter((check) => !check.ok), []);
  assert.equal(result.ok, true);
  const shot = readPng(join(scratch, "good", "shots", "noon@390x844@t200.png"));
  assert.deepEqual([shot.width, shot.height, shot.channels], [390, 844, 3]);
  const row = json(join(scratch, "good", "route", "run-row.json"));
  assert.deepEqual(Object.keys(row), ["policy", "seed", "context", "initial", "at", "ending", "values", "actions", "slices"]);
  assert.equal(row.slices.length, 10);
  assert.equal(row.actions.length, row.at);
  const clip = json(join(scratch, "good", "phaser", "clip", "fold.json"));
  assert.deepEqual([clip.ok, clip.frames, clip.fps, clip.viewport, clip.mp4], [true, 90, 30, [640, 360], "fold.mp4"]);
  assert.ok(existsSync(join(scratch, "good", "phaser", "clip", "fold-f0045.png")));
  assert.equal(clip.end.state.penned, 1, "the scripted button click penned a ewe");
});

test("demo: the known-bad variant fails every check", { timeout: 180000 }, async () => {
  const result = await runDemo({ variant: "bad", out: join(scratch, "bad") });
  assert.equal(result.ok, false);
  assert.deepEqual(result.checks.filter((check) => check.ok).map((check) => check.name), [], "a check passed the known-bad page");
  const detail = Object.fromEntries(result.checks.map((check) => [check.name, check.detail]));
  assert.match(detail.determinism, /unseeded-random: Math\.random\(\) was called/);
  assert.match(detail.luma, /mean luma/);
  assert.match(detail.chroma, /chromaticity shift 0\.0 below 0\.02/);
  assert.match(detail.overlap, /overlaps/);
  assert.match(detail.contrast, /contrast 1\.29:1 below 4\.5:1/);
  assert.match(detail.motion, /of pixels changed, need 0\.1%/);
  assert.match(detail["first-minute"], /97 words on screen before the first action, limit 40/);
  assert.match(detail.invariants, /invariant accepted-illegal-action failed.*the saved trace reproduces it/);
  assert.match(detail["frame-budget"], /worst frame .* limit 250 ms at step 0/);
  assert.match(detail.diff, /5 of 5 shots differ/);
  assert.match(detail["scene-report"], /no entity shepherd/);
  assert.match(detail.continuous, /"x":470,"y":280\} was accepted, expected refused/);
  assert.match(detail["on-demand"], /180 of 180 frames drawn over 3000 ms of idle engine time/);
  assert.match(detail.clip, /invariant unseeded-random/);
  const trace = json(join(scratch, "bad", "bot", "failing-trace.json"));
  assert.equal(trace.events.at(-1).kind, "violation");
});

test("gd-capture: writes shots, sidecars and a manifest, and --grade runs the graders", { timeout: 120000 }, async () => {
  const out = join(scratch, "capture");
  const good = await run("gd-capture.mjs", "--serve", KIT, "--url", "/demo/index.html", "--shots", join(KIT, "demo", "shots.json"), "--out", out,
    "--viewports", "1280x800", "--text-scales", "1,2", "--grade", "ui-overlap,contrast");
  assert.equal(good.status, 0, good.stdout + good.stderr);
  assert.match(good.stdout, /ok {3}noon@1280x800@t200/);
  assert.match(good.stdout, /overlap: pass[\s\S]*contrast: pass/);
  const manifest = json(join(out, "manifest.json"));
  assert.equal(manifest.ok, true);
  assert.equal(manifest.captures.length, 10);
  const sidecar = json(join(out, "noon@1280x800@t200.json"));
  assert.equal(sidecar.scene.text_scale, 2);
  assert.deepEqual(sidecar.scene.viewport, [1280, 800]);
  assert.equal(sidecar.state.key, "t0|w4|d0|r7");
  const chip = sidecar.scene.ui.find((row) => row.id === "hud-water");
  assert.deepEqual([chip.text, chip.font_px, chip.parent, chip.opaque], ["Water 4", 32, "hud", true]);
  assert.deepEqual(sidecar.scene.ui.find((row) => row.id === "goal").background, null, "text over the canvas is measured from pixels");
  assert.ok(existsSync(join(out, "repeat", "noon@1280x800.png")));

  const bad = await run("gd-capture.mjs", "--serve", KIT, "--url", "/demo/bad.html", "--shots", join(KIT, "demo", "shots.json"), "--out", join(scratch, "capture-bad"),
    "--viewports", "1280x800,390x844", "--text-scales", "1,2", "--grade", "overlap");
  assert.equal(bad.status, 1);
  assert.match(bad.stdout, /FAIL noon@1280x800 {2}invariant unseeded-random/);
  assert.match(bad.stdout, /leaves the 390x844 viewport/);
  assert.match(bad.stdout, /btn-release clips its content/);
});

test("collectUi: opacity, filters and blend modes leave colours to be measured from pixels", { timeout: 60000 }, async () => {
  const browser = await launch();
  try {
    const page = await browser.newPage({ viewport: { width: 400, height: 200 } });
    await page.goto(`${server.url}/fixtures/ui/faded.html`);
    await page.waitForFunction(() => window.rows);
    const rows = Object.fromEntries((await page.evaluate(() => window.rows)).map((row) => [row.id, row]));
    assert.deepEqual([rows.solid.color, rows.solid.background], [[0, 0, 0], [255, 255, 255]]);
    for (const id of ["faded", "faded-child", "filtered"]) {
      assert.equal(rows[id].background, null, id);
      assert.equal(rows[id].color, undefined, id);
    }
  } finally {
    await browser.close();
  }
});

test("gd-capture: a page that never becomes ready fails", { timeout: 60000 }, async () => {
  const dir = mkdtempSync(join(scratch, "never-"));
  writeFileSync(join(dir, "index.html"), "<!doctype html><title>no harness</title><p>nothing here</p>");
  writeFileSync(join(dir, "shots.json"), JSON.stringify({ version: 1, shots: [{ id: "title" }] }));
  const result = await run("gd-capture.mjs", "--serve", dir, "--shots", join(dir, "shots.json"), "--out", join(dir, "out"),
    "--viewports", "1280x800", "--text-scales", "1", "--ready-ms", "1500");
  assert.equal(result.status, 1);
  assert.match(result.stdout, /FAIL title@1280x800 {2}window\.__game\.ready did not resolve within 1500 ms/);
});

test("gd-route: a bot route records telemetry, and a refused action fails the route", { timeout: 120000 }, async () => {
  const out = join(scratch, "route-bot");
  const ok = await run("gd-route.mjs", "--url", `${server.url}/demo/index.html`, "--bot", "guided", "--steps", "30", "--out", out, "--frames", "--first-minute", "--seed", "11");
  assert.equal(ok.status, 0, ok.stdout + ok.stderr);
  const record = json(join(out, "record.json"));
  assert.equal(record.seed, 11);
  assert.equal(record.clock, "fixed");
  const step = record.steps[0];
  for (const field of ["at_ms", "key", "prompt", "hotspot", "idle_ms", "legal_before", "feedback_ms", "draw_calls", "programs", "agreement"]) {
    assert.ok(field in step, `step lacks ${field}`);
  }
  assert.ok(step.feedback_ms <= 100);
  assert.ok(existsSync(join(out, step.frame_before)) && existsSync(join(out, step.frame_after)));
  assert.equal(json(join(out, "trace.json")).seed, 11);

  // The same seed gives the same route, key for key.
  const again = join(scratch, "route-bot-2");
  await run("gd-route.mjs", "--url", `${server.url}/demo/index.html`, "--bot", "guided", "--steps", "30", "--out", again, "--seed", "11");
  assert.deepEqual(json(join(again, "record.json")).steps.map((s) => s.key), record.steps.map((s) => s.key));

  const routeFile = join(scratch, "refused.json");
  writeFileSync(routeFile, JSON.stringify({ version: 1, seed: 7, steps: [{ act: { type: "release" } }, { act: { type: "release" } }] }));
  const refused = await run("gd-route.mjs", "--url", `${server.url}/demo/index.html`, "--route", routeFile, "--out", join(scratch, "route-refused"));
  assert.equal(refused.status, 1);
  assert.match(refused.stdout, /FAIL step 1: \{"type":"release"\} was refused \(needs 3 water\), expected accepted/);
});

test("gd-route: an invariant failure saves a trace that replays, and --expect clean passes on the fixed game", { timeout: 120000 }, async () => {
  const routeFile = join(scratch, "leak.json");
  writeFileSync(routeFile, JSON.stringify({ version: 1, seed: 7, steps: [{ act: { type: "release" } }, { act: { type: "release" } }, { act: { type: "hold" } }] }));
  const out = join(scratch, "route-leak");
  const leak = await run("gd-route.mjs", "--url", `${server.url}/demo/index.html?bad=leak`, "--route", routeFile, "--out", out);
  assert.equal(leak.status, 1);
  assert.match(leak.stdout, /FAIL invariant accepted-illegal-action failed at event 3/);
  const trace = join(out, "failing-trace.json");
  assert.equal(json(join(out, "record.json")).steps.length, 2, "the run stops at the violation");

  const same = await run("gd-route.mjs", "--url", `${server.url}/demo/index.html?bad=leak`, "--replay", trace);
  assert.equal(same.status, 0, same.stdout + same.stderr);
  const stillBroken = await run("gd-route.mjs", "--url", `${server.url}/demo/index.html?bad=leak`, "--replay", trace, "--expect", "clean");
  assert.equal(stillBroken.status, 1);
  const fixed = await run("gd-route.mjs", "--url", `${server.url}/demo/index.html`, "--replay", trace, "--expect", "clean");
  assert.equal(fixed.status, 0, fixed.stdout + fixed.stderr);
});

test("gd-route --profile: records frame times and fails the hitch budget on the slow variant", { timeout: 120000 }, async () => {
  const routeFile = join(scratch, "perf.json");
  writeFileSync(routeFile, JSON.stringify({ version: 1, seed: 7, steps: [{ act: { type: "release" } }, { act: { type: "hold" } }, { advance_ms: 300 }] }));
  const slow = await run("gd-route.mjs", "--url", `${server.url}/demo/index.html?bad=hitch`, "--route", routeFile, "--out", join(scratch, "perf-slow"), "--profile", "--worst-ms", "250");
  assert.equal(slow.status, 1);
  assert.match(slow.stdout, /FAIL worst frame [\d.]+ ms, limit 250 ms at step 0 \(shader program compiled during this step\)/);
  const record = json(join(scratch, "perf-slow", "record.json"));
  assert.equal(record.clock, "real");
  assert.ok(record.frame_ms.length > 10);
  assert.equal(record.frame_stats.hitches[0].programs_delta, 1);
  const clash = await run("gd-route.mjs", "--url", `${server.url}/demo/index.html`, "--route", routeFile, "--out", join(scratch, "perf-clash"), "--profile", "--frames");
  assert.equal(clash.status, 2);
});

test("page: the fixed clock freezes time between advances and real input goes through act", { timeout: 60000 }, async () => {
  const browser = await launch();
  try {
    const seen = await withGamePage(browser, `${server.url}/demo/index.html?clock=fixed&seed=7`, {}, async (page) => {
      const first = await page.evaluate(() => [performance.now(), Date.now(), window.__game.clock.now()]);
      await page.waitForTimeout(120);
      const later = await page.evaluate(() => [performance.now(), Date.now(), window.__game.clock.now()]);
      const fired = await page.evaluate(() => {
        const log = [];
        setTimeout(() => log.push("timeout"), 40);
        requestAnimationFrame(() => log.push("frame"));
        const before = [...log];
        window.__game.clock.advance(50);
        return { before, after: log, now: performance.now() };
      });
      await page.click("#btn-release");
      await page.keyboard.press("h");
      const events = await page.evaluate(() => window.__game.trace.events.map((event) => [event.kind, event.action?.type, event.result]));
      return { first, later, fired, events };
    });
    assert.deepEqual(seen.first, [0, Date.UTC(2000, 0, 1), 0]);
    assert.deepEqual(seen.later, seen.first, "wall time passing moves nothing");
    assert.deepEqual(seen.fired.before, []);
    assert.deepEqual(seen.fired.after, ["timeout", "frame"]);
    assert.ok(Math.abs(seen.fired.now - 50) < 1e-6);
    assert.deepEqual(seen.events, [["checkpoint", undefined, undefined], ["action", "release", "accepted"], ["action", "hold", "accepted"]]);
  } finally {
    await browser.close();
  }
});
