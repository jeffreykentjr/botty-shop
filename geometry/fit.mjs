// Fit facts for spinning wheels, and an independent overlap check for replays.
//
// Facts: a wheel spins, so it sweeps a solid of revolution about its axle. For each
// lateral band of that solid we keep the largest radius any rim or tire point reaches
// (exact: the radius is convex, so its maximum over a triangle clipped to the band is
// at a vertex of the clipped polygon). For each obstacle near a hub we keep the
// smallest radius any obstacle point can take in that band while the wheel steers
// through its lock and rises through its travel. Steering moves a point along a circle
// about the vertical axis, so its lateral position x' and radius r satisfy
// r^2 = y'^2 + rho^2 - x'^2, which is smallest where |x'| is largest; travel only
// changes y'. Obstacle surfaces are sampled on a grid of spacing h and every reading is
// lowered by h, which makes the envelope a lower bound. Clearance is envelope minus
// profile, the radial room left at the same lateral position: negative means the
// obstacle sits inside the swept wheel.
//
// Overlap: an unrelated method for replays. Compose the real car, pose the wheel the
// way the game client does (steer about the vertical axis through the hub, spin about
// the axle), and count intersecting triangle pairs between the wheel and everything else.
import { readFile } from 'node:fs/promises';
import { Logger, NodeIO } from '@gltf-transform/core';
import { ALL_EXTENSIONS } from '@gltf-transform/extensions';

const quiet = new Logger(Logger.Verbosity.SILENT);
const io = () => new NodeIO().registerExtensions(ALL_EXTENSIONS).setLogger(quiet);

// --- 4x4 column-major affine helpers -------------------------------------------------
const mul = (a, b) => {
  const o = new Array(16).fill(0);
  for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++)
    for (let k = 0; k < 4; k++) o[c * 4 + r] += a[k * 4 + r] * b[c * 4 + k];
  return o;
};
const frameMatrix = ({ translation_m: t, rotation_xyzw: [x, y, z, w] }) => [
  1 - 2 * (y * y + z * z), 2 * (x * y + z * w), 2 * (x * z - y * w), 0,
  2 * (x * y - z * w), 1 - 2 * (x * x + z * z), 2 * (y * z + x * w), 0,
  2 * (x * z + y * w), 2 * (y * z - x * w), 1 - 2 * (x * x + y * y), 0,
  t[0], t[1], t[2], 1,
];
const invert = m => {
  const [a, b, c, d, e, f, g, h, i] = [m[0], m[4], m[8], m[1], m[5], m[9], m[2], m[6], m[10]];
  const A = e * i - f * h, B = -(d * i - f * g), C = d * h - e * g;
  const det = a * A + b * B + c * C;
  const r = [A, -(b * i - c * h), b * f - c * e, B, a * i - c * g, -(a * f - c * d), C, -(a * h - b * g), a * e - b * d]
    .map(v => v / det); // row-major 3x3 inverse
  const t = [m[12], m[13], m[14]];
  const o = [r[0], r[3], r[6], 0, r[1], r[4], r[7], 0, r[2], r[5], r[8], 0, 0, 0, 0, 1];
  for (let k = 0; k < 3; k++) o[12 + k] = -(o[k] * t[0] + o[4 + k] * t[1] + o[8 + k] * t[2]);
  return o;
};
const apply = (m, v) => [0, 1, 2].map(k => m[k] * v[0] + m[k + 4] * v[1] + m[k + 8] * v[2] + m[k + 12]);
const IDENTITY = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];

function triangles(node, matrixOf) {
  const out = [];
  node.traverse(d => {
    const m = matrixOf(d);
    for (const prim of d.getMesh()?.listPrimitives() ?? []) {
      const pos = prim.getAttribute('POSITION'), idx = prim.getIndices();
      if (!pos) continue;
      const v = [0, 0, 0], P = [];
      for (let i = 0; i < pos.getCount(); i++) { pos.getElement(i, v); P.push(apply(m, v)); }
      const n = idx ? idx.getCount() : pos.getCount();
      for (let i = 0; i + 2 < n; i += 3) {
        const g = j => (idx ? idx.getScalar(i + j) : i + j);
        out.push([P[g(0)], P[g(1)], P[g(2)]]);
      }
    }
  });
  return out;
}

// Place one resolved occurrence exactly as the composer would, independently coded.
const sources = new Map(), placements = new Map();
async function placed(use) {
  const memo = JSON.stringify([use.id, use.part, use.frames ?? null, use.mount_m ?? null]);
  if (!placements.has(memo)) placements.set(memo, place(use));
  return placements.get(memo);
}
async function place(use) {
  const { part } = use;
  const file = part.source.file;
  if (file.startsWith('/') || file.split(/[\\/]/).includes('..')) throw Error('Asset dependency outside project: ' + file);
  if (!sources.has(file)) sources.set(file, await io().read(file));
  const doc = sources.get(file);
  const scene = doc.getRoot().getDefaultScene() ?? doc.getRoot().listScenes()[0];
  const all = []; scene.traverse(n => all.push(n));
  const matches = part.source.type === 'whole' ? scene.listChildren()
    : all.filter(n => n.getName() === part.source.node);
  if (!matches.length) throw Error(`${use.id}: unresolved part source`);
  const flip = part.forward === '+Z' ? [-1, 0, 0, 0, 0, 1, 0, 0, 0, 0, -1, 0, 0, 0, 0, 1] : IDENTITY;
  let frames = IDENTITY;
  for (const f of use.frames ?? []) frames = mul(frames, frameMatrix(f));
  const single = matches.length === 1;
  const out = [];
  for (const item of matches) {
    const copy = mul(flip, item.getWorldMatrix());
    let mount = single ? mul(frames, copy) : frames;
    if (use.mount_m) { mount = [...mount]; mount[12] = use.mount_m[0]; mount[13] = use.mount_m[1]; mount[14] = use.mount_m[2]; }
    // single: world = mount * copy^-1 * flip * d_world;  group: world = mount * flip * d_world
    const base = single ? mul(mount, mul(invert(copy), flip)) : mul(mount, flip);
    out.push(...triangles(item, d => mul(base, d.getWorldMatrix())));
  }
  const pivot = single ? (() => { const m = mul(frames, mul(flip, matches[0].getWorldMatrix())); if (use.mount_m) return use.mount_m; return [m[12], m[13], m[14]]; })()
    : use.mount_m ?? [frames[12], frames[13], frames[14]];
  return { tris: out, pivot };
}

// --- Facts ----------------------------------------------------------------------------
function clip(poly, axis, value, keepBelow) {
  const out = [];
  for (let i = 0; i < poly.length; i++) {
    const a = poly[i], b = poly[(i + 1) % poly.length];
    const ia = keepBelow ? a[axis] <= value : a[axis] >= value;
    const ib = keepBelow ? b[axis] <= value : b[axis] >= value;
    if (ia) out.push(a);
    if (ia !== ib) {
      const t = (value - a[axis]) / (b[axis] - a[axis]);
      out.push(a.map((v, k) => v + t * (b[k] - v)));
    }
  }
  return out;
}

function profile(tris, pivot, B) {
  const prof = new Float64Array(B.n).fill(0);
  for (const t of tris) {
    const q = t.map(p => [p[0] - pivot[0], p[1] - pivot[1], p[2] - pivot[2]]);
    const lo = Math.min(q[0][0], q[1][0], q[2][0]), hi = Math.max(q[0][0], q[1][0], q[2][0]);
    if (hi < -B.half || lo > B.half) throw Error('wheel wider than the band range');
    for (let b = B.index(lo); b <= B.index(hi); b++) {
      const poly = clip(clip(q, 0, B.lo(b), false), 0, B.lo(b + 1), true);
      for (const p of poly) prof[b] = Math.max(prof[b], Math.hypot(p[1], p[2]));
    }
  }
  return prof;
}

// Range of rho*sin(phi) for phi in [a, b], b - a < pi.
function sinRange(a, b) {
  let lo = Math.min(Math.sin(a), Math.sin(b)), hi = Math.max(Math.sin(a), Math.sin(b));
  const has = c => { const k = Math.ceil((a - c) / (2 * Math.PI)); return c + 2 * Math.PI * k <= b; };
  if (has(Math.PI / 2)) hi = 1;
  if (has(-Math.PI / 2)) lo = -1;
  return [lo, hi];
}

function envelope(tris, pivot, motion, reach, B, h, horizon) {
  const env = new Float64Array(B.n).fill(Infinity);
  const at = new Array(B.n).fill(null);
  const lock = motion.steer_max_rad, travel = motion.travel_m;
  // Points beyond the horizon cannot come within `horizon` of the swept wheel.
  const cut = Math.hypot(reach + horizon, B.half) + travel + h;
  const visit = t => {
    const c = [0, 1, 2].map(k => (t[0][k] + t[1][k] + t[2][k]) / 3);
    const span = Math.max(...t.map(p => Math.hypot(p[0] - c[0], p[1] - c[1], p[2] - c[2])));
    if (Math.hypot(c[0] - pivot[0], c[1] - pivot[1], c[2] - pivot[2]) - span > cut) return;
    {
      // The smallest distance to the axle any steer and travel can give is 1-Lipschitz in the point.
      const x = c[0] - pivot[0], y = c[1] - pivot[1], z = c[2] - pivot[2], rho = Math.hypot(x, z);
      const yt = y - Math.min(Math.max(y, 0), travel), alpha = Math.atan2(x, z);
      let s0 = Math.sin(alpha), s1 = s0;
      if (lock > 0) [s0, s1] = sinRange(alpha - lock, alpha + lock);
      const xlo = rho * s0, xhi = rho * s1;
      if (xlo - span - h > B.half || xhi + span + h < -B.half) return;
      const far = Math.max(Math.abs(xlo), Math.abs(xhi));
      if (Math.sqrt(Math.max(0, yt * yt + rho * rho - far * far)) - span - h > reach + horizon) return;
    }
    if (span > 8 * h) { // split large panels and reject the far pieces before sampling
      const m = [0, 1, 2].map(i => t[i].map((v, k) => (v + t[(i + 1) % 3][k]) / 2));
      for (const q of [[t[0], m[0], m[2]], [m[0], t[1], m[1]], [m[2], m[1], t[2]], m]) visit(q);
      return;
    }
    const e = (u, v) => Math.hypot(u[0] - v[0], u[1] - v[1], u[2] - v[2]);
    const n = Math.max(1, Math.ceil(Math.max(e(t[0], t[1]), e(t[1], t[2]), e(t[2], t[0])) / h));
    for (let i = 0; i <= n; i++) for (let j = 0; j <= n - i; j++) {
      const wa = i / n, wb = j / n, wc = 1 - wa - wb;
      const px = wa * t[0][0] + wb * t[1][0] + wc * t[2][0];
      const py = wa * t[0][1] + wb * t[1][1] + wc * t[2][1];
      const pz = wa * t[0][2] + wb * t[1][2] + wc * t[2][2];
      const x = px - pivot[0], y = py - pivot[1], z = pz - pivot[2];
      const rho = Math.hypot(x, z);
      const yt = y - Math.min(Math.max(y, 0), travel); // travel raises the wheel by 0..travel
      const alpha = Math.atan2(x, z);
      let s0 = Math.sin(alpha), s1 = s0;
      if (lock > 0) [s0, s1] = sinRange(alpha - lock, alpha + lock);
      const xlo = rho * s0 - h, xhi = rho * s1 + h;
      if (xhi < -B.half || xlo > B.half) continue;
      // Smallest radius this point can reach anywhere in the band range; skip if beyond the horizon.
      const reachX = Math.min(rho, Math.max(Math.abs(Math.max(xlo, -B.half)), Math.abs(Math.min(xhi, B.half))));
      if (Math.sqrt(Math.max(0, yt * yt + rho * rho - reachX * reachX)) - h > reach + horizon) continue;
      for (let b = Math.max(0, B.index(xlo)); b <= Math.min(B.n - 1, B.index(xhi)); b++) {
        const lo = Math.max(xlo, B.lo(b)), hi = Math.min(xhi, B.lo(b + 1));
        const xp = Math.min(rho, Math.max(Math.abs(lo), Math.abs(hi)));
        const r = Math.sqrt(Math.max(0, yt * yt + rho * rho - xp * xp)) - h;
        if (r < env[b]) {
          env[b] = r;
          const signed = Math.abs(lo) > Math.abs(hi) ? lo : hi;
          const ratio = Math.max(-1, Math.min(1, signed / Math.max(rho, 1e-9)));
          let steer = Math.asin(ratio) - alpha;
          steer = Math.atan2(Math.sin(steer), Math.cos(steer));
          if (Math.abs(steer) > lock) steer = Math.PI - Math.asin(ratio) - alpha, steer = Math.atan2(Math.sin(steer), Math.cos(steer));
          // The obstacle turns by -steer in the wheel's frame when the wheel steers by +steer.
          at[b] = { steer_rad: -Math.max(-lock, Math.min(lock, steer)), travel_m: y - yt, point_m: [px, py, pz] };
        }
      }
    }
  };
  for (const t of tris) visit(t);
  return { env, at };
}

export async function fitFacts(request) {
  const band = request.band_m ?? 0.002, h = request.sample_m ?? 0.002;
  const half = request.half_width_m ?? 0.2, horizon = request.horizon_m ?? 0.05;
  const n = Math.round((2 * half) / band);
  const B = { n, half, lo: b => -half + b * band, index: x => Math.min(n - 1, Math.max(0, Math.floor((x + half) / band))) };
  const hubs = {};
  for (const [slot, hub] of Object.entries(request.hubs)) {
    const profiles = {};
    let pivot = null, reach = 0;
    for (const [path, uses] of Object.entries(hub.spinning)) {
      profiles[path] = {};
      for (const use of uses) {
        const p = await placed(use);
        pivot ??= p.pivot;
        if (Math.hypot(...p.pivot.map((v, k) => v - pivot[k])) > 1e-6)
          throw Error(`${path}=${use.id}: spinning parts of ${slot} do not share a pivot`);
        const prof = profile(p.tris, pivot, B);
        profiles[path][use.id] = prof;
        reach = Math.max(reach, ...prof);
      }
    }
    const clearances = [];
    for (const [path, uses] of Object.entries(request.obstacles)) {
      if (path.startsWith(slot + '__') || (hub.mates ?? []).includes(path)) continue;
      for (const use of uses) {
        const { tris } = await placed(use);
        const { env, at } = envelope(tris, pivot, hub, reach, B, h, horizon);
        if (!env.some(Number.isFinite)) continue; // never within reach
        for (const [spath, byId] of Object.entries(profiles)) for (const [sid, prof] of Object.entries(byId)) {
          let best = Infinity, where = null;
          for (let b = 0; b < n; b++) if (prof[b] > 0 && env[b] - prof[b] < best) {
            best = env[b] - prof[b];
            where = { lateral_m: B.lo(b) + band / 2, ...at[b] };
          }
          if (Number.isFinite(best) && best <= horizon) clearances.push({ spinning: spath, part: sid, obstacle: path, against: use.id, clearance_m: best, at: where });
        }
      }
    }
    hubs[slot] = { pivot_m: pivot, reach_m: reach, clearances };
  }
  return { method: { band_m: band, sample_m: h, horizon_m: horizon }, hubs };
}

// --- Overlap replay -------------------------------------------------------------------
function segTri(p, q, t) {
  const e1 = t[1].map((v, k) => v - t[0][k]), e2 = t[2].map((v, k) => v - t[0][k]);
  const d = q.map((v, k) => v - p[k]);
  const cr = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
  const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  const pv = cr(d, e2), det = dot(e1, pv);
  if (Math.abs(det) < 1e-14) return false;
  const tv = p.map((v, k) => v - t[0][k]);
  const u = dot(tv, pv) / det; if (u < 0 || u > 1) return false;
  const qv = cr(tv, e1), v = dot(d, qv) / det; if (v < 0 || u + v > 1) return false;
  const s = dot(e2, qv) / det; return s >= 0 && s <= 1;
}
const triTri = (a, b) => [0, 1, 2].some(i => segTri(a[i], a[(i + 1) % 3], b) || segTri(b[i], b[(i + 1) % 3], a));

export async function overlap(request) {
  const doc = await io().read(request.glb);
  const scene = doc.getRoot().getDefaultScene() ?? doc.getRoot().listScenes()[0];
  const wheel = [], other = [];
  for (const root of scene.listChildren()) {
    const name = root.getName();
    const tris = triangles(root, d => d.getWorldMatrix());
    if (request.wheel.includes(name)) wheel.push(...tris);
    else if (!(request.mates ?? []).includes(name)) other.push(...tris);
  }
  const P = request.pivot_m, cell = 0.02;
  const key = (i, j, k) => `${i},${j},${k}`;
  const grid = new Map();
  for (const t of other) {
    const lo = [0, 1, 2].map(k => Math.floor(Math.min(t[0][k], t[1][k], t[2][k]) / cell));
    const hi = [0, 1, 2].map(k => Math.floor(Math.max(t[0][k], t[1][k], t[2][k]) / cell));
    if ((hi[0] - lo[0] + 1) * (hi[1] - lo[1] + 1) * (hi[2] - lo[2] + 1) > 4096) continue; // huge panel far away
    for (let i = lo[0]; i <= hi[0]; i++) for (let j = lo[1]; j <= hi[1]; j++) for (let k = lo[2]; k <= hi[2]; k++) {
      const c = key(i, j, k); if (!grid.has(c)) grid.set(c, []); grid.get(c).push(t);
    }
  }
  const results = [];
  for (const pose of request.poses) {
    const s = pose.steer_rad, w = (pose.spin_deg ?? 0) * Math.PI / 180, tau = pose.travel_m ?? 0;
    const cs = Math.cos(s), ss = Math.sin(s), cw = Math.cos(w), sw = Math.sin(w);
    const move = p => {
      let [x, y, z] = [p[0] - P[0], p[1] - P[1], p[2] - P[2]];
      [y, z] = [cw * y - sw * z, sw * y + cw * z];   // spin about the axle (x)
      [x, z] = [cs * x + ss * z, -ss * x + cs * z];  // steer about vertical (y)
      return [x + P[0], y + P[1] + tau, z + P[2]];
    };
    let pairs = 0;
    const seen = new Set();
    for (const t0 of wheel) {
      const t = t0.map(move);
      const lo = [0, 1, 2].map(k => Math.floor(Math.min(t[0][k], t[1][k], t[2][k]) / cell));
      const hi = [0, 1, 2].map(k => Math.floor(Math.max(t[0][k], t[1][k], t[2][k]) / cell));
      seen.clear();
      for (let i = lo[0]; i <= hi[0]; i++) for (let j = lo[1]; j <= hi[1]; j++) for (let k = lo[2]; k <= hi[2]; k++)
        for (const o of grid.get(key(i, j, k)) ?? []) {
          if (seen.has(o)) continue; seen.add(o);
          if (triTri(t, o)) pairs++;
        }
    }
    results.push({ ...pose, intersecting_pairs: pairs });
  }
  return { glb: request.glb, results };
}

async function run(request) {
  if (request.fit) return fitFacts(request.fit);
  if (request.overlap) return overlap(request.overlap);
  throw Error('Expected a fit or overlap request');
}

{
  try {
    const chunks = [];
    for await (const chunk of process.stdin) chunks.push(chunk);
    console.log(JSON.stringify(await run(JSON.parse(Buffer.concat(chunks)))));
  } catch (error) { console.error(error.stack); process.exitCode = 1; }
}
