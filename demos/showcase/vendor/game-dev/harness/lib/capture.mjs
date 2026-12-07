// gd-capture: one isolated page per shot, per viewport, per text scale.

import { mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { launch, withGamePage, withQuery } from "./browser.mjs";
import { act, advance, input, shoot, snapshot } from "./drive.mjs";
import { normalizePng } from "./png.mjs";
import { agreement } from "./firstminute.mjs";

export const VIEWPORTS = [[1280, 800], [1920, 1080], [390, 844]];
export const TEXT_SCALES = [1, 2];
export const SHOTS_VERSION = 1;

export function loadShots(path) {
  const spec = JSON.parse(readFileSync(path, "utf8"));
  if (spec.version !== SHOTS_VERSION) throw new Error(`${path}: unsupported shots version ${spec.version}`);
  if (!Array.isArray(spec.shots) || !spec.shots.length) throw new Error(`${path}: shots must be a non-empty list`);
  const ids = new Set();
  for (const shot of spec.shots) {
    if (!/^[a-z0-9][a-z0-9._-]*$/i.test(shot.id ?? "")) throw new Error(`${path}: shot id ${JSON.stringify(shot.id)} must be letters, digits, dot, dash or underscore`);
    if (ids.has(shot.id)) throw new Error(`${path}: shot id ${shot.id} is repeated`);
    ids.add(shot.id);
  }
  return spec;
}

export const captureName = (id, viewport, textScale) =>
  `${id}@${viewport[0]}x${viewport[1]}${textScale === 1 ? "" : `@t${Math.round(textScale * 100)}`}`;

/** Every (shot, viewport, text scale) job in a stable order. */
export function jobs(spec, { viewports, textScales } = {}) {
  const list = [];
  for (const shot of spec.shots) {
    // A list given on the command line wins over the shot's own, which wins over the file's.
    for (const viewport of viewports ?? shot.viewports ?? spec.viewports ?? VIEWPORTS) {
      for (const textScale of textScales ?? shot.text_scales ?? spec.text_scales ?? TEXT_SCALES) {
        list.push({ shot, viewport, textScale, name: captureName(shot.id, viewport, textScale) });
      }
    }
  }
  return list;
}

async function captureOne(browser, url, spec, job, options) {
  const seed = job.shot.seed ?? options.seed ?? spec.seed ?? 1;
  const target = withQuery(url, { ...spec.query, ...job.shot.query, clock: "fixed", seed, text: job.textScale === 1 ? undefined : job.textScale });
  return withGamePage(browser, target, { viewport: job.viewport, readyMs: options.readyMs }, async (page, context) => {
    const problems = [];
    let snap = await snapshot(page);
    if (snap.mode !== "fixed") problems.push("the page ignored ?clock=fixed");
    const steps = [...(job.shot.steps ?? [])];
    if (job.shot.advance_ms) steps.push({ advance_ms: job.shot.advance_ms });
    for (const [index, step] of steps.entries()) {
      if (step.act) {
        const result = await act(page, step.act);
        const want = step.expect ?? "accepted";
        if ((result.ok ? "accepted" : "refused") !== want) problems.push(`step ${index}: ${JSON.stringify(step.act)} was ${result.ok ? "accepted" : `refused (${result.reason})`}`);
      } else if (step.input) {
        const event = await input(page, step.input);
        if (!event) problems.push(`step ${index}: input produced no action`);
      } else if (step.advance_ms !== undefined) {
        await advance(page, step.advance_ms, "fixed");
      } else {
        problems.push(`step ${index}: needs act, input or advance_ms`);
      }
    }
    // The frame budget: a fixed number of steps before the shutter, the same on every run.
    const settle = job.shot.settle_frames ?? spec.settle_frames ?? 2;
    await advance(page, settle * snap.step_ms, "fixed");
    snap = await snapshot(page);
    if (snap.halted) problems.push(`invariant ${snap.halted.id}: ${snap.halted.message}`);
    for (const error of context.errors) problems.push(`page error: ${error}`);
    const png = await shoot(page, (raw) => normalizePng(raw, job.name));
    const report = await page.evaluate(() => ({ state: window.__game.state(), scene: window.__game.sceneReport() }));
    return {
      png,
      problems,
      sidecar: {
        version: 1, name: job.name, shot: job.shot.id, viewport: job.viewport, text_scale: job.textScale, seed, url: target,
        at_ms: snap.at_ms, ready_ms: context.ready_ms, state: report.state, scene: report.scene,
        guidance: snap.guidance, agreement: agreement(snap), problems,
      },
    };
  });
}

/**
 * Capture every job. With repeat >= 2 each job is captured again in a fresh page and the
 * pixels must match.
 * @returns {{ ok: boolean, out: string, captures: object[], problems: string[] }}
 */
export async function capture({ url, spec, out, repeat = 2, seed, viewports, textScales, readyMs = 15000, browserArgs = [], softwareGL = false, log = () => {} }) {
  mkdirSync(out, { recursive: true });
  const repeatDir = join(out, "repeat");
  rmSync(repeatDir, { recursive: true, force: true });
  if (repeat > 1) mkdirSync(repeatDir, { recursive: true });
  const browser = await launch({ args: browserArgs, softwareGL });
  const captures = [];
  const problems = [];
  try {
    for (const job of jobs(spec, { viewports, textScales })) {
      const row = { name: job.name, file: `${job.name}.png`, report: `${job.name}.json`, shot: job.shot.id, viewport: job.viewport, text_scale: job.textScale, ok: true, problems: [] };
      try {
        const first = await captureOne(browser, url, spec, job, { seed, readyMs });
        writeFileSync(join(out, row.file), first.png);
        writeFileSync(join(out, row.report), `${JSON.stringify(first.sidecar, null, 1)}\n`);
        row.problems.push(...first.problems);
        for (let run = 1; run < repeat; run += 1) {
          const again = await captureOne(browser, url, spec, job, { seed, readyMs });
          writeFileSync(join(repeatDir, row.file), again.png);
          if (!again.png.equals(first.png)) row.problems.push(`capture ${run + 1} differs from capture 1 (see repeat/${row.file})`);
          if (again.sidecar.state?.key !== first.sidecar.state?.key) row.problems.push(`capture ${run + 1} reached state ${again.sidecar.state?.key}, capture 1 reached ${first.sidecar.state?.key}`);
        }
      } catch (error) {
        row.problems.push(String(error?.message ?? error).split("\n")[0]);
      }
      row.ok = row.problems.length === 0;
      for (const problem of row.problems) problems.push(`${row.name}: ${problem}`);
      log(`${row.ok ? "ok  " : "FAIL"} ${row.name}${row.ok ? "" : `  ${row.problems[0]}`}`);
      captures.push(row);
    }
  } finally {
    await browser.close();
  }
  const manifest = { version: 1, url, repeat, ok: problems.length === 0, captures };
  writeFileSync(join(out, "manifest.json"), `${JSON.stringify(manifest, null, 1)}\n`);
  return { ok: manifest.ok, out, captures, problems };
}
