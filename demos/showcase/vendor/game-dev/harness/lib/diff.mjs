// Per-pixel comparison of two images and of two capture directories.

import { existsSync, mkdirSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { readPng, toRgb, writePng } from "./png.mjs";

/**
 * A pixel is changed when any channel differs by more than tolerance (0-255).
 * @returns {{ changed: number, total: number, fraction: number, max_delta: number, bbox: number[] | null, size_mismatch?: true }}
 */
export function diffImages(a, b, { tolerance = 0 } = {}) {
  if (a.width !== b.width || a.height !== b.height) {
    const total = Math.max(a.width * a.height, b.width * b.height);
    return { changed: total, total, fraction: 1, max_delta: 255, bbox: null, size_mismatch: true };
  }
  const left = toRgb(a).data;
  const right = toRgb(b).data;
  const total = a.width * a.height;
  let changed = 0, maxDelta = 0;
  let x0 = a.width, y0 = a.height, x1 = -1, y1 = -1;
  if (!left.equals(right)) {
    for (let i = 0; i < total; i += 1) {
      const o = i * 3;
      const delta = Math.max(Math.abs(left[o] - right[o]), Math.abs(left[o + 1] - right[o + 1]), Math.abs(left[o + 2] - right[o + 2]));
      if (delta > maxDelta) maxDelta = delta;
      if (delta > tolerance) {
        changed += 1;
        const x = i % a.width, y = (i - x) / a.width;
        if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y;
      }
    }
  }
  return { changed, total, fraction: changed / total, max_delta: maxDelta, bbox: changed ? [x0, y0, x1 - x0 + 1, y1 - y0 + 1] : null };
}

/** The candidate dimmed to a third, with changed pixels in magenta. */
export function diffPicture(a, b, { tolerance = 0 } = {}) {
  const left = toRgb(a).data, right = toRgb(b).data;
  const data = Buffer.alloc(right.length);
  for (let o = 0; o < right.length; o += 3) {
    const delta = Math.max(Math.abs(left[o] - right[o]), Math.abs(left[o + 1] - right[o + 1]), Math.abs(left[o + 2] - right[o + 2]));
    if (delta > tolerance) { data[o] = 255; data[o + 1] = 0; data[o + 2] = 255; }
    else { data[o] = right[o] / 3; data[o + 1] = right[o + 1] / 3; data[o + 2] = right[o + 2] / 3; }
  }
  return { width: b.width, height: b.height, channels: 3, data };
}

export const pngNames = (dir) => readdirSync(dir).filter((name) => name.toLowerCase().endsWith(".png")).sort();

/**
 * Compare every PNG in two directories by name.
 * A shot fails when its changed fraction exceeds maxFraction, its size differs, or it is in only one set.
 */
export function diffDirs(baseline, candidate, { tolerance = 0, maxFraction = 0, out = null } = {}) {
  for (const dir of [baseline, candidate]) if (!existsSync(dir)) throw new Error(`no such directory: ${dir}`);
  const base = pngNames(baseline), cand = pngNames(candidate);
  const names = [...new Set([...base, ...cand])].sort();
  const shots = [];
  for (const name of names) {
    if (!base.includes(name)) { shots.push({ name, ok: false, problem: "missing from the baseline" }); continue; }
    if (!cand.includes(name)) { shots.push({ name, ok: false, problem: "missing from the candidate" }); continue; }
    const a = readPng(join(baseline, name)), b = readPng(join(candidate, name));
    const result = diffImages(a, b, { tolerance });
    const row = { name, ok: !result.size_mismatch && result.fraction <= maxFraction, ...result };
    if (result.size_mismatch) row.problem = `size ${a.width}x${a.height} against ${b.width}x${b.height}`;
    else if (!row.ok) row.problem = `${result.changed} of ${result.total} pixels differ (${(result.fraction * 100).toFixed(4)}%)`;
    if (!row.ok && out && !result.size_mismatch) {
      mkdirSync(out, { recursive: true });
      writePng(join(out, name), diffPicture(a, b, { tolerance }));
      row.diff = join(out, name);
    }
    shots.push(row);
  }
  const failed = shots.filter((shot) => !shot.ok);
  return { ok: names.length > 0 && failed.length === 0, compared: names.length, failed: failed.length, tolerance, max_fraction: maxFraction, shots };
}
