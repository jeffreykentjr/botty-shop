// gd-clip: a deterministic clip of any engine's page under the harness fixed clock. Each frame
// is engine time 1000/fps after the last; scripted acts and inputs land on named frames; every
// frame is a filter-0 RGB PNG, hashed, and piped to ffmpeg for an mp4. With repeat 2 the clip
// is made again in a fresh page and every frame hash and the mp4 bytes must match.

import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { launch, withGamePage, withQuery } from "./browser.mjs";
import { act, input, shoot } from "./drive.mjs";
import { normalizePng } from "./png.mjs";

export const CLIP_VERSION = 1;

/**
 * clip.json: { version: 1, name, seed, fps, seconds, viewport: [w, h], query, stills: [frame...],
 *   at: [{ frame, act, expect? } | { frame, input }] }
 */
export function loadClip(path) {
  const spec = JSON.parse(readFileSync(path, "utf8"));
  return checkClip(spec, path);
}

export function checkClip(spec, where = "clip") {
  if (spec.version !== CLIP_VERSION) throw new Error(`${where}: unsupported clip version ${spec.version}`);
  if (!/^[a-z0-9][a-z0-9._-]*$/i.test(spec.name ?? "")) throw new Error(`${where}: name must be letters, digits, dot, dash or underscore`);
  for (const row of spec.at ?? []) {
    if (!Number.isInteger(row.frame) || row.frame < 0) throw new Error(`${where}: every "at" row needs a whole frame number`);
    if (!row.act && !row.input) throw new Error(`${where}: frame ${row.frame} needs act or input`);
  }
  return spec;
}

const sha = (buffer, n = 64) => createHash("sha256").update(buffer).digest("hex").slice(0, n);

/** Encode PNG frames to H.264 with every timestamp and tag fixed, so equal frames give equal bytes. */
export function encoder(path, fps, { ffmpeg = process.env.FFMPEG ?? "ffmpeg" } = {}) {
  const child = spawn(ffmpeg, ["-y", "-loglevel", "error", "-f", "image2pipe", "-framerate", String(fps), "-c:v", "png", "-i", "-",
    "-c:v", "libx264", "-preset", "medium", "-crf", "18", "-pix_fmt", "yuv420p", "-threads", "1",
    "-fflags", "+bitexact", "-flags:v", "+bitexact", "-map_metadata", "-1", "-movflags", "+faststart", path],
  { stdio: ["pipe", "ignore", "pipe"] });
  let stderr = "";
  let failed = null;
  child.stderr.on("data", (chunk) => { stderr += chunk; });
  child.on("error", (error) => { failed = error; });
  child.stdin.on("error", () => {});
  const closed = new Promise((done) => child.on("close", (status) => done(status)));
  return {
    async write(png) {
      if (failed) return;
      if (!child.stdin.write(png)) await new Promise((next) => { child.stdin.once("drain", next); child.once("close", next); });
    },
    async end() {
      child.stdin.end();
      const status = await closed;
      if (failed) throw new Error(failed.code === "ENOENT" ? `ffmpeg not found (${ffmpeg}); install it or pass --no-mp4` : failed.message);
      if (status !== 0) throw new Error(`ffmpeg exited ${status}: ${stderr.trim().split("\n").pop()}`);
    },
  };
}

async function clipOnce(browser, url, spec, { dir, mp4, stills, readyMs }) {
  const fps = spec.fps ?? 30;
  const frames = Math.round((spec.seconds ?? 2) * fps);
  const viewport = spec.viewport ?? [1280, 800];
  const target = withQuery(url, { ...spec.query, clock: "fixed", seed: spec.seed ?? 1 });
  const byFrame = new Map();
  for (const row of spec.at ?? []) byFrame.set(row.frame, [...(byFrame.get(row.frame) ?? []), row]);
  return withGamePage(browser, target, { viewport, readyMs }, async (page, context) => {
    const problems = [];
    const mode = await page.evaluate(() => window.__game.clock.mode);
    if (mode !== "fixed") problems.push("the page ignored ?clock=fixed");
    const video = mp4 ? encoder(join(dir, `${spec.name}.mp4`), fps) : null;
    const hashes = [];
    const stepMs = 1000 / fps;
    try {
      for (let frame = 0; frame < frames; frame += 1) {
        for (const row of byFrame.get(frame) ?? []) {
          if (row.act) {
            const result = await act(page, row.act);
            const want = row.expect ?? "accepted";
            if ((result.ok ? "accepted" : "refused") !== want) problems.push(`frame ${frame}: ${JSON.stringify(row.act)} was ${result.ok ? "accepted" : `refused (${result.reason})`}`);
          } else if (!(await input(page, row.input))) {
            problems.push(`frame ${frame}: input produced no action`);
          }
        }
        // Frame 0 is the picture at ready; every later frame is one fps step of engine time on.
        const halted = await page.evaluate((ms) => { if (ms) window.__game.clock.advance(ms); return window.__game.halted; }, frame > 0 ? stepMs : 0);
        if (halted) { problems.push(`frame ${frame}: invariant ${halted.id}: ${halted.message}`); break; }
        const png = await shoot(page, (raw) => normalizePng(raw, `${spec.name} frame ${frame}`));
        hashes.push(sha(png, 16));
        if (stills.has(frame)) writeFileSync(join(dir, `${spec.name}-f${String(frame).padStart(4, "0")}.png`), png);
        if (video) await video.write(png);
      }
    } finally {
      // With no frame written (the run halted at ready) there is no mp4 to make, and nothing to say about it.
      if (video) await video.end().catch((error) => { if (hashes.length) problems.push(error.message); });
    }
    const end = await page.evaluate(() => ({ at_ms: window.__game.clock.now(), state: window.__game.state(), halted: window.__game.halted,
      render: window.__game.renderStats?.() ?? null }));
    if (end.halted && !problems.some((problem) => problem.includes(`invariant ${end.halted.id}`))) problems.push(`invariant ${end.halted.id}: ${end.halted.message}`);
    for (const error of context.errors) problems.push(`page error: ${error}`);
    return { problems, hashes, end, fps, frames, viewport, url: target };
  });
}

/**
 * @returns {{ ok, out, problems, frames, mp4, sha256 }}
 */
export async function clip({ url, spec, out, repeat = 2, mp4 = true, readyMs = 15000, browserArgs = [], softwareGL = true, log = () => {} }) {
  checkClip(spec);
  mkdirSync(out, { recursive: true });
  const repeatDir = join(out, "repeat");
  rmSync(repeatDir, { recursive: true, force: true });
  if (repeat > 1) mkdirSync(repeatDir, { recursive: true });
  const stills = new Set(spec.stills ?? []);
  const browser = await launch({ args: browserArgs, softwareGL });
  const problems = [];
  let first;
  const started = Date.now();
  try {
    first = await clipOnce(browser, url, spec, { dir: out, mp4, stills, readyMs });
    problems.push(...first.problems);
    log(`${spec.name}: ${first.frames} frames at ${first.fps} fps in ${((Date.now() - started) / 1000).toFixed(1)} s`);
    for (let run = 1; run < repeat; run += 1) {
      const again = await clipOnce(browser, url, spec, { dir: repeatDir, mp4, stills: new Set(), readyMs });
      problems.push(...again.problems.map((problem) => `run ${run + 1}: ${problem}`));
      const differ = first.hashes.map((hash, i) => (hash === again.hashes[i] ? -1 : i)).filter((i) => i >= 0);
      if (differ.length) problems.push(`run ${run + 1}: ${differ.length} of ${first.frames} frames differ from run 1, first at frame ${differ[0]}`);
      if (mp4 && !differ.length) {
        const a = readFileSync(join(out, `${spec.name}.mp4`)), b = readFileSync(join(repeatDir, `${spec.name}.mp4`));
        if (!a.equals(b)) problems.push(`run ${run + 1}: the mp4 differs from run 1 although every frame matches`);
      }
    }
  } catch (error) {
    problems.push(String(error?.message ?? error).split("\n")[0]);
  } finally {
    await browser.close();
  }
  const video = mp4 && first && existsSync(join(out, `${spec.name}.mp4`)) ? join(out, `${spec.name}.mp4`) : null;
  const summary = {
    version: CLIP_VERSION, name: spec.name, url: first?.url ?? url, fps: first?.fps, frames: first?.frames, viewport: first?.viewport,
    repeat, ok: problems.length === 0, problems, mp4: video ? `${spec.name}.mp4` : null,
    sha256: video ? sha(readFileSync(video)) : null, wall_s: Math.round((Date.now() - started) / 100) / 10,
    end: first?.end ?? null, hashes: first?.hashes ?? [],
  };
  writeFileSync(join(out, `${spec.name}.json`), `${JSON.stringify(summary, null, 1)}\n`);
  return { ...summary, out };
}
