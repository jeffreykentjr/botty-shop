// The test loop: an 800 m closed circuit through dry hills, built from one
// spline. Road, curbs, barriers, terrain, props and their colliders all come
// from the same samples, so what you see is what you hit.
import * as T from "three";
import { mergeGeometries } from "three/addons/utils/BufferGeometryUtils.js";

// Control points (x, z) in meters, driven in this order. Start line at the first.
const CONTROL = [[0, 0], [70, 0], [125, 4], [160, -14], [178, -50], [170, -92], [146, -118], [112, -120], [92, -100],
  [86, -72], [66, -50], [34, -52], [10, -74], [-14, -104], [-52, -122], [-94, -108], [-118, -70], [-110, -30], [-78, -4], [-36, 2]];

export const ROAD_HALF = 6;
const BARRIER = 13.5;

// Integer hash noise: bit-exact everywhere, no Math.random.
function hash2(x, y) {
  let h = (Math.imul(x | 0, 374761393) + Math.imul(y | 0, 668265263)) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}
function valueNoise(x, y) {
  const xi = Math.floor(x), yi = Math.floor(y), xf = x - xi, yf = y - yi;
  const s = (t) => t * t * (3 - 2 * t);
  const a = hash2(xi, yi), b = hash2(xi + 1, yi), c = hash2(xi, yi + 1), d = hash2(xi + 1, yi + 1);
  return a + (b - a) * s(xf) + (c - a) * s(yf) + (a - b - c + d) * s(xf) * s(yf);
}
export const fbm = (x, y) => valueNoise(x, y) * 0.6 + valueNoise(x * 2.1 + 17, y * 2.1 - 9) * 0.3 + valueNoise(x * 4.3, y * 4.3) * 0.1;

function catmull(p0, p1, p2, p3, t) {
  const tj = (ti, a, b) => ti + Math.sqrt(Math.hypot(b[0] - a[0], b[1] - a[1]));
  const t0 = 0, t1 = tj(t0, p0, p1), t2 = tj(t1, p1, p2), t3 = tj(t2, p2, p3);
  const tt = t1 + (t2 - t1) * t;
  const lerp = (a, b, ta, tb) => [(tb - tt) / (tb - ta) * a[0] + (tt - ta) / (tb - ta) * b[0], (tb - tt) / (tb - ta) * a[1] + (tt - ta) / (tb - ta) * b[1]];
  const a1 = lerp(p0, p1, t0, t1), a2 = lerp(p1, p2, t1, t2), a3 = lerp(p2, p3, t2, t3);
  const b1 = lerp(a1, a2, t0, t2), b2 = lerp(a2, a3, t1, t3);
  return lerp(b1, b2, t1, t2);
}

/** Samples every ~1 m: x, z, tangent, right normal, curvature, distance. */
function sampleTrack() {
  const dense = [];
  const n = CONTROL.length;
  for (let i = 0; i < n; i++) {
    for (let k = 0; k < 60; k++) dense.push(catmull(CONTROL[(i - 1 + n) % n], CONTROL[i], CONTROL[(i + 1) % n], CONTROL[(i + 2) % n], k / 60));
  }
  let total = 0;
  const cum = [0];
  for (let i = 1; i <= dense.length; i++) {
    const a = dense[i - 1], b = dense[i % dense.length];
    total += Math.hypot(b[0] - a[0], b[1] - a[1]);
    cum.push(total);
  }
  const count = Math.round(total);
  const step = total / count;
  const pts = [];
  let j = 0;
  for (let i = 0; i < count; i++) {
    const s = i * step;
    while (cum[j + 1] < s) j++;
    const f = (s - cum[j]) / (cum[j + 1] - cum[j]);
    const a = dense[j], b = dense[(j + 1) % dense.length];
    pts.push({ x: a[0] + (b[0] - a[0]) * f, z: a[1] + (b[1] - a[1]) * f, s });
  }
  for (let i = 0; i < count; i++) {
    const p = pts[i], prev = pts[(i - 1 + count) % count], next = pts[(i + 1) % count];
    const tx = next.x - prev.x, tz = next.z - prev.z, tl = Math.hypot(tx, tz);
    p.tx = tx / tl; p.tz = tz / tl;
    p.rx = -p.tz; p.rz = p.tx; // right-hand normal when looking along the tangent in x-z (y up): (-tz, tx) points right
  }
  for (let i = 0; i < count; i++) {
    const p = pts[i], prev = pts[(i - 3 + count) % count], next = pts[(i + 3) % count];
    const cross = prev.tx * next.tz - prev.tz * next.tx;
    p.k = Math.asin(Math.max(-1, Math.min(1, cross))) / (6 * step); // signed curvature, + turns toward +right
  }
  return { pts, length: total, step };
}

export function createCourse(look, physics, rng) {
  const { toon } = look;
  const track = sampleTrack();
  const { pts, length } = track;
  const N = pts.length;
  const group = new T.Group();
  group.name = "course";

  // ---- lookup ------------------------------------------------------------
  function nearest(x, z, hint = -1) {
    let best = -1, bestD = Infinity;
    const scan = (from, to) => {
      for (let k = from; k <= to; k++) {
        const i = ((k % N) + N) % N, p = pts[i];
        const d = (p.x - x) ** 2 + (p.z - z) ** 2;
        if (d < bestD) { bestD = d; best = i; }
      }
    };
    if (hint >= 0) scan(hint - 25, hint + 25);
    if (hint < 0 || bestD > 30 * 30) { bestD = Infinity; for (let i = 0; i < N; i += 4) { const p = pts[i]; const d = (p.x - x) ** 2 + (p.z - z) ** 2; if (d < bestD) { bestD = d; best = i; } } scan(best - 4, best + 4); }
    const p = pts[best];
    const lateral = (x - p.x) * p.rx + (z - p.z) * p.rz;
    return { i: best, s: p.s, lateral, dist: Math.sqrt(bestD) };
  }

  // Barrier offsets per side: base distance, pulled in on the inside of tight bends,
  // pushed out along the start straight to take in the paddock (+right side).
  const offsetL = new Float32Array(N), offsetR = new Float32Array(N);
  const paddock = (s) => {
    const d = Math.min(Math.abs(s), Math.abs(s - length));
    const signed = s > length / 2 ? s - length : s;
    const lo = -70, hi = 55;
    if (signed < lo - 30 || signed > hi + 30) return 0;
    const ramp = (v) => v * v * (3 - 2 * v);
    if (signed < lo) return ramp((signed - (lo - 30)) / 30);
    if (signed > hi) return ramp(1 - (signed - hi) / 30);
    return d >= 0 ? 1 : 1;
  };
  for (let i = 0; i < N; i++) {
    let minR = Infinity, minL = Infinity;
    for (let k = -18; k <= 18; k++) {
      const q = pts[(i + k + N) % N];
      if (q.k > 0) minR = Math.min(minR, 1 / q.k); else if (q.k < 0) minL = Math.min(minL, -1 / q.k);
    }
    offsetR[i] = Math.min(BARRIER, minR * 0.78) + 30 * paddock(pts[i].s);
    offsetL[i] = Math.min(BARRIER, minL * 0.78);
  }
  const at = (i, side, off) => { const p = pts[(i + N) % N]; return [p.x + p.rx * off * side, p.z + p.rz * off * side]; };

  // ---- road ribbon, edge lines and curbs ----------------------------------
  function ribbon(inner, outer, y, colorAt) {
    const pos = [], col = [], idx = [];
    for (let i = 0; i <= N; i++) {
      const p = pts[i % N];
      for (const off of [inner, outer]) {
        const o = typeof off === "function" ? off(i % N) : off;
        pos.push(p.x + p.rx * o, y, p.z + p.rz * o);
        if (colorAt) { const c = colorAt(i % N, o); col.push(c.r, c.g, c.b); }
      }
      if (i < N) { const a = i * 2; idx.push(a, a + 1, a + 2, a + 1, a + 3, a + 2); }
    }
    const g = new T.BufferGeometry();
    g.setAttribute("position", new T.Float32BufferAttribute(pos, 3));
    if (colorAt) g.setAttribute("color", new T.Float32BufferAttribute(col, 3));
    g.setIndex(idx);
    g.computeVertexNormals();
    return g;
  }
  const asphalt = new T.Color(look.toon("world.0").color), seam = new T.Color(look.toon("world.1").color);
  const road = new T.Mesh(ribbon(-ROAD_HALF - 0.4, ROAD_HALF + 0.4, 0.02, (i, o) => {
    const n = fbm(pts[i].s * 0.08, o * 0.25);
    return asphalt.clone().lerp(seam, n > 0.62 ? 0.55 : n * 0.25);
  }), toon("#ffffff", { vertexColors: true, polygonOffset: true, name: "road" }));
  road.receiveShadow = true;
  group.add(road);
  for (const side of [-1, 1]) {
    const [a, b] = [side * (ROAD_HALF - 0.35), side * (ROAD_HALF - 0.1)].sort((m, n) => m - n);
    const line = new T.Mesh(ribbon(a, b, 0.03), toon("paper", { polygonOffset: true }));
    line.receiveShadow = true;
    group.add(line);
  }
  // Curbs on both sides wherever the bend is tighter than 55 m.
  const red = new T.Color(look.toon("world.5").color), cream = new T.Color(look.toon("paper").color);
  const curbGeoms = [];
  for (const side of [-1, 1]) {
    let run = [];
    const flush = () => {
      if (run.length > 6) {
        // Each quad gets its own corners and one color, so the stripes have hard edges.
        const pos = [], col = [], idx = [];
        const edge = (p, o, y) => [p.x + p.rx * o * side, y, p.z + p.rz * o * side];
        for (let j = 0; j < run.length - 1; j++) {
          const p = pts[run[j]], q = pts[run[j + 1]];
          const c = Math.floor(((p.s + q.s) / 2) / 1.6) % 2 ? red : cream;
          const a = pos.length / 3;
          pos.push(...edge(p, ROAD_HALF - 0.2, 0.035), ...edge(p, ROAD_HALF + 1.1, 0.06), ...edge(q, ROAD_HALF - 0.2, 0.035), ...edge(q, ROAD_HALF + 1.1, 0.06));
          for (let k = 0; k < 4; k++) col.push(c.r, c.g, c.b);
          side > 0 ? idx.push(a, a + 1, a + 2, a + 1, a + 3, a + 2) : idx.push(a, a + 2, a + 1, a + 1, a + 2, a + 3);
        }
        const g = new T.BufferGeometry();
        g.setAttribute("position", new T.Float32BufferAttribute(pos, 3));
        g.setAttribute("color", new T.Float32BufferAttribute(col, 3));
        g.setIndex(idx);
        g.computeVertexNormals();
        curbGeoms.push(g);
      }
      run = [];
    };
    for (let i = 0; i < N; i++) {
      let tight = false;
      for (let k = -6; k <= 6; k++) if (Math.abs(pts[(i + k + N) % N].k) > 1 / 55) tight = true;
      if (tight) run.push(i); else flush();
    }
    flush();
  }
  const curbs = new T.Mesh(mergeGeometries(curbGeoms), toon("#ffffff", { vertexColors: true, polygonOffset: true, name: "curbs" }));
  curbs.receiveShadow = true;
  group.add(curbs);

  // Checkered start line.
  {
    const p = pts[0];
    const g = [];
    for (let a = 0; a < 12; a++) for (let b = 0; b < 2; b++) {
      if ((a + b) % 2) continue;
      const q = new T.PlaneGeometry(1, 0.8);
      q.rotateX(-Math.PI / 2);
      q.translate(-ROAD_HALF + 0.5 + a, 0.04, b * 0.8 - 0.4);
      g.push(q);
    }
    const base = new T.PlaneGeometry(12, 1.6); base.rotateX(-Math.PI / 2); base.translate(0, 0.035, 0);
    const white = new T.Mesh(base, toon("paper", { polygonOffset: true }));
    const black = new T.Mesh(mergeGeometries(g), toon("ink", { polygonOffset: true }));
    const line = new T.Group();
    line.add(white, black);
    line.position.set(p.x, 0, p.z);
    line.rotation.y = Math.atan2(p.tx, p.tz) + Math.PI / 2;
    line.traverse((o) => { o.receiveShadow = true; });
    group.add(line);
  }

  // ---- terrain -------------------------------------------------------------
  const coarse = pts.filter((_, i) => i % 3 === 0);
  const trackDist = (x, z) => { let d = Infinity; for (const p of coarse) d = Math.min(d, (p.x - x) ** 2 + (p.z - z) ** 2); return Math.sqrt(d); };
  const PADDOCK = { x0: -48, x1: 40, z0: 8, z1: 44 };
  const inPaddock = (x, z, m = 0) => x > PADDOCK.x0 - m && x < PADDOCK.x1 + m && z > PADDOCK.z0 - m && z < PADDOCK.z1 + m;
  const height = (x, z, d) => {
    if (d < 24) return 0;
    const t = Math.min(1, (d - 24) / 70);
    const rise = t * t * (3 - 2 * t);
    const bigHills = fbm(x / 90 + 3, z / 90 - 7);
    return rise * (4 + 46 * bigHills * bigHills) + (fbm(x / 14, z / 14) - 0.5) * 2.2 * rise;
  };
  {
    const size = 760, seg = 152;
    const g = new T.PlaneGeometry(size, size, seg, seg);
    g.rotateX(-Math.PI / 2);
    g.translate(30, 0, -60);
    const pos = g.attributes.position;
    const col = [];
    const dry = new T.Color(PALETTE_SLOT(look, "world.2")), green = new T.Color(PALETTE_SLOT(look, "world.3")), pine = new T.Color(PALETTE_SLOT(look, "world.4"));
    for (let i = 0; i < pos.count; i++) {
      const x = pos.getX(i), z = pos.getZ(i);
      const d = inPaddock(x, z, 6) ? 0 : trackDist(x, z);
      const y = inPaddock(x, z, 6) ? 0 : height(x, z, d);
      pos.setY(i, y - (d < 24 ? 0.01 : 0));
      const n = fbm(x / 40, z / 40);
      const c = green.clone().lerp(dry, Math.min(1, Math.max(0, (n - 0.35) * 2 + y / 40)));
      if (y > 8 && fbm(x / 20 + 50, z / 20) > 0.62) c.lerp(pine, 0.35);
      col.push(c.r, c.g, c.b);
    }
    g.setAttribute("color", new T.Float32BufferAttribute(col, 3));
    g.computeVertexNormals();
    const terrain = new T.Mesh(g, toon("#ffffff", { vertexColors: true, stripes: true, name: "terrain" }));
    terrain.receiveShadow = true;
    terrain.name = "terrain";
    group.add(terrain);
  }

  // ---- paddock: apron, pit shed, turntable ---------------------------------
  const paddockGroup = new T.Group();
  paddockGroup.name = "paddock";
  {
    const apron = new T.Mesh(new T.BoxGeometry(PADDOCK.x1 - PADDOCK.x0, 0.06, PADDOCK.z1 - PADDOCK.z0), toon("#a6a49a"));
    apron.position.set((PADDOCK.x0 + PADDOCK.x1) / 2, 0.0, (PADDOCK.z0 + PADDOCK.z1) / 2);
    apron.receiveShadow = true;
    paddockGroup.add(apron);
    // Pit lane joining the apron to the track.
    const lane = new T.Mesh(new T.BoxGeometry(60, 0.05, 4), toon("world.0"));
    lane.position.set(-4, 0.0, 7.4);
    lane.receiveShadow = true;
    paddockGroup.add(lane);
  }
  const shed = new T.Group();
  shed.name = "shed";
  {
    const W = 16, D = 9, H = 5.2;
    const wall = toon("#c9c2b1"), roof = toon("world.8"), dark = toon("#3a3633"), rust = toon("world.9");
    const box = (w, h, d, m, x, y, z) => { const b = new T.Mesh(new T.BoxGeometry(w, h, d), m); b.position.set(x, y, z); b.castShadow = true; b.receiveShadow = true; shed.add(b); return b; };
    box(W, H, 0.3, wall, 0, H / 2, D);                 // back wall
    box(0.3, H, D, wall, -W / 2, H / 2, D / 2);        // sides
    box(0.3, H, D, wall, W / 2, H / 2, D / 2);
    box(W - 0.4, 0.02, D - 0.4, dark, 0, 0.04, D / 2); // floor
    // Corrugated roof: ridges as thin boxes, every fourth one rusty.
    for (let i = 0; i < 26; i++) {
      const x = -W / 2 - 0.4 + i * ((W + 0.8) / 25);
      box(0.32, 0.12, D + 1.6, i % 4 === 1 ? rust : roof, x, H + 0.12 + (i % 2) * 0.06, D / 2 - 0.4).rotation.x = -0.06;
    }
    box(W + 0.8, 0.9, 0.12, toon("world.1"), 0, H - 0.85, -0.85);  // fascia for the sign, under the roof's front edge
    // Workbench and tire rack at the back.
    box(5, 0.9, 1, toon("world.9"), -4.5, 0.45, D - 0.8);
    for (let i = 0; i < 5; i++) {
      const t = new T.Mesh(new T.TorusGeometry(0.33, 0.13, 6, 12), toon("ink"));
      t.position.set(4.2 + (i % 3) * 0.9, 0.5 + Math.floor(i / 3) * 0.9, D - 0.5);
      t.castShadow = true;
      shed.add(t);
    }
    // Sign painted on the fascia.
    const canvas = document.createElement("canvas");
    canvas.width = 1536; canvas.height = 64;  // the 15 m x 0.62 m plane's aspect, so letters keep their shape
    const ctx = canvas.getContext("2d");
    const paint = () => {
      ctx.fillStyle = PALETTE_SLOT(look, "world.1");
      ctx.fillRect(0, 0, 1536, 64);
      ctx.fillStyle = PALETTE_SLOT(look, "paper");
      ctx.font = "800 46px 'Barlow Condensed', sans-serif";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("BOTTY SHOP  ·  COACHWORKS TEST LOOP", 768, 34);
    };
    paint();
    const tex = new T.CanvasTexture(canvas);
    // The face may still be loading: paint again once it is in.
    document.fonts?.load("800 46px 'Barlow Condensed'").then(() => { paint(); tex.needsUpdate = true; }, () => {});
    tex.colorSpace = T.SRGBColorSpace;
    tex.anisotropy = 4;
    const signMat = new T.MeshBasicMaterial({ map: tex, toneMapped: false });
    signMat.userData.factory = true;
    signMat.name = "sign/shed";
    look.materials.add(signMat);
    const sign = new T.Mesh(new T.PlaneGeometry(W - 1, 0.62), signMat);
    sign.position.set(0, H - 0.85, -0.92);
    sign.rotation.y = Math.PI;
    shed.add(sign);
    shed.userData.signCanvas = canvas;
    shed.userData.signTexture = tex;
    shed.position.set(-6, 0, 30);
    shed.rotation.y = Math.PI;
    shed.scale.set(1, 1, 1);
  }
  // The shed faces the track (-z): local +z is the back wall.
  shed.rotation.y = 0;
  shed.position.set(-6, 0, 31.5);
  paddockGroup.add(shed);
  physics.wall("shed", -6, 2.6, 31.5 + 9, 8, 2.6, 0.2);
  physics.wall("shed", -6 - 8, 2.6, 31.5 + 4.5, 0.2, 2.6, 4.5);
  physics.wall("shed", -6 + 8, 2.6, 31.5 + 4.5, 0.2, 2.6, 4.5);

  const turntable = new T.Group();
  {
    const disc = new T.Mesh(new T.CylinderGeometry(3.4, 3.4, 0.06, 48), toon("#8f8c84"));
    disc.position.y = 0.03;
    disc.receiveShadow = true;
    const ring = new T.Mesh(new T.TorusGeometry(3.4, 0.035, 4, 64), toon("world.8"));
    ring.rotation.x = Math.PI / 2;
    ring.position.y = 0.06;
    turntable.add(disc, ring);
    turntable.position.set(-6, 0, 24);
  }
  paddockGroup.add(turntable);
  group.add(paddockGroup);

  // ---- barriers: armco rail on posts, with colliders every 3 m -------------
  const railGeoms = [];
  const postMatrices = [];
  for (const side of [-1, 1]) {
    const offs = side > 0 ? offsetR : offsetL;
    const poly = [];
    for (let i = 0; i < N; i += 2) poly.push(at(i, side, offs[i]));
    // rail ribbon
    const pos = [], idx = [];
    poly.forEach(([x, z], j) => {
      pos.push(x, 0.35, z, x, 0.85, z);
      if (j < poly.length) { const a = j * 2, b = ((j + 1) % poly.length) * 2; idx.push(a, b, a + 1, a + 1, b, b + 1); }
    });
    const g = new T.BufferGeometry();
    g.setAttribute("position", new T.Float32BufferAttribute(pos, 3));
    g.setIndex(idx);
    g.computeVertexNormals();
    railGeoms.push(g);
    for (let j = 0; j < poly.length; j++) {
      const [x0, z0] = poly[j], [x1, z1] = poly[(j + 1) % poly.length];
      const len = Math.hypot(x1 - x0, z1 - z0);
      physics.wall("barrier", (x0 + x1) / 2, 0.6, (z0 + z1) / 2, 0.25, 0.6, len / 2 + 0.15, Math.atan2(x1 - x0, z1 - z0));
      if (j % 2 === 0) postMatrices.push(new T.Matrix4().makeTranslation(x0, 0.45, z0));
    }
  }
  const rail = new T.Mesh(mergeGeometries(railGeoms), toon("world.8", { side: T.DoubleSide }));
  rail.castShadow = true; rail.receiveShadow = true;
  group.add(rail);
  const posts = new T.InstancedMesh(new T.BoxGeometry(0.14, 0.9, 0.14), toon("world.1"), postMatrices.length);
  postMatrices.forEach((m, i) => posts.setMatrixAt(i, m));
  posts.castShadow = true;
  group.add(posts);

  // ---- props ----------------------------------------------------------------
  const dynamic = [];
  const instanced = (geometry, material, count, outlined = true) => {
    const mesh = new T.InstancedMesh(geometry, material, count);
    mesh.castShadow = true; mesh.receiveShadow = true;
    mesh.instanceMatrix.setUsage(T.DynamicDrawUsage);
    mesh.frustumCulled = false;
    if (outlined) look.outline(mesh);
    group.add(mesh);
    return mesh;
  };
  const place = (kind, mesh, shape, x, y, z, yaw, mass, extra) => {
    const prop = physics.prop(kind, shape, x, y, z, yaw, mass, extra);
    prop.mesh = mesh; prop.index = mesh.userData.n = (mesh.userData.n ?? -1) + 1;
    dynamic.push(prop);
    return prop;
  };

  // Cones mark the apexes: a row along the inside curb of each tight bend.
  const coneSpots = [];
  for (let i = 0; i < N; i++) {
    const k = pts[i].k;
    const isApex = Math.abs(k) > 1 / 40 && Math.abs(k) >= Math.abs(pts[(i - 1 + N) % N].k) && Math.abs(k) >= Math.abs(pts[(i + 1) % N].k);
    if (isApex) for (const d of [-6, -3, 0, 3, 6]) coneSpots.push(at(i + d, Math.sign(k), ROAD_HALF + 1.7));
  }
  {
    const cone = new T.ConeGeometry(0.2, 0.62, 10);
    cone.translate(0, 0.31, 0);
    const band = new T.CylinderGeometry(0.115, 0.15, 0.1, 10);
    band.translate(0, 0.34, 0);
    const foot = new T.BoxGeometry(0.42, 0.04, 0.42);
    foot.translate(0, 0.02, 0);
    const coneGeo = mergeGeometries([cone.toNonIndexed(), foot.toNonIndexed()]);
    const cones = instanced(coneGeo, toon("world.7"), coneSpots.length);
    const bands = instanced(band, toon("paper"), coneSpots.length, false);
    cones.userData.follow = bands;
    coneSpots.forEach(([x, z]) => place("cone", cones, { cone: [0.31, 0.2] }, x, 0.33, z, 0, 3, { offsetY: 0, restitution: 0.3, angularDamping: 0.3 }));
    for (const p of dynamic) if (p.kind === "cone") p.offset = -0.31;
  }
  // Straw bales two deep on the outside of the hairpins.
  {
    const baleGeo = new T.BoxGeometry(1.3, 0.62, 0.66);
    const bales = [];
    for (let i = 0; i < N; i++) {
      const k = pts[i].k;
      if (Math.abs(k) > 1 / 30 && i % 2 === 0) {
        const side = -Math.sign(k), off = (side > 0 ? offsetR[i] : offsetL[i]) - 0.9;
        const [x, z] = at(i, side, off);
        const p = pts[i];
        bales.push([x, z, Math.atan2(p.tx, p.tz) + Math.PI / 2]);
      }
    }
    const mesh = instanced(baleGeo, toon("world.6"), bales.length);
    bales.forEach(([x, z, yaw]) => place("hay", mesh, { box: [0.65, 0.31, 0.33] }, x, 0.31, z, yaw, 60, { friction: 0.9, restitution: 0.05, linearDamping: 1.2 }));
  }
  // Crates and drums by the shed.
  {
    const crateSpots = [[3.5, 26.5, 0.2], [4.8, 27.6, -0.4], [4.1, 27.0, 0.1, 1.05], [-16.5, 27, 0.3], [-16, 29.6, -0.2]];
    const crates = instanced(new T.BoxGeometry(0.9, 0.9, 0.9), toon("#a77748"), crateSpots.length);
    crateSpots.forEach(([x, z, yaw, y]) => place("crate", crates, { box: [0.45, 0.45, 0.45] }, x, (y ?? 0) + 0.45, z, yaw, 25));
    const drumSpots = [[6.3, 25.2], [7.2, 25.8], [6.6, 26.6], [-18, 24], [-18.8, 24.9]];
    const drums = instanced(new T.CylinderGeometry(0.3, 0.3, 0.9, 14), toon("world.5"), drumSpots.length);
    drumSpots.forEach(([x, z]) => place("drum", drums, { cyl: [0.45, 0.3] }, x, 0.45, z, 0, 18));
  }
  // Tire stacks at corner exits: fixed.
  {
    const spots = [];
    for (let i = 0; i < N; i += 1) {
      const k = pts[i].k, kPrev = pts[(i - 12 + N) % N].k;
      if (Math.abs(kPrev) > 1 / 32 && Math.abs(k) < 1 / 70 && i % 40 === 0) {
        const side = -Math.sign(kPrev);
        spots.push(at(i, side, (side > 0 ? offsetR[i] : offsetL[i]) - 0.8));
      }
    }
    const tireGeo = new T.TorusGeometry(0.42, 0.17, 6, 14);
    tireGeo.rotateX(Math.PI / 2);
    const stack = [];
    for (const [x, z] of spots) {
      for (let h = 0; h < 3; h++) stack.push(new T.Matrix4().makeTranslation(x, 0.17 + h * 0.32, z));
      physics.post("tires", x, z, 0.6, 1.0);
    }
    const mesh = new T.InstancedMesh(tireGeo, toon("ink"), stack.length);
    stack.forEach((m, i) => mesh.setMatrixAt(i, m));
    mesh.castShadow = true;
    group.add(mesh);
  }

  // ---- start gantry and grandstand ------------------------------------------
  {
    const p = pts[0];
    const yaw = Math.atan2(p.tx, p.tz);
    const gantry = new T.Group();
    const steel = toon("world.8"), ink = toon("ink");
    for (const side of [-1, 1]) {
      const post = new T.Mesh(new T.BoxGeometry(0.35, 6, 0.35), steel);
      post.position.set(side * (ROAD_HALF + 1.6), 3, 0);
      post.castShadow = true;
      gantry.add(post);
      const c = physics.post("gantry", p.x + p.rx * side * (ROAD_HALF + 1.6), p.z + p.rz * side * (ROAD_HALF + 1.6), 0.3, 6);
      c.setFriction(0.3);
    }
    const beam = new T.Mesh(new T.BoxGeometry(2 * ROAD_HALF + 3.6, 1.1, 0.4), ink);
    beam.position.y = 6;
    beam.castShadow = true;
    gantry.add(beam);
    // Checker band on the beam.
    for (let a = 0; a < 16; a++) {
      const sq = new T.Mesh(new T.BoxGeometry(0.5, 0.5, 0.42), a % 2 ? toon("paper") : ink);
      sq.position.set(-3.75 + a * 0.5, 6.27, 0);
      gantry.add(sq);
    }
    gantry.position.set(p.x, 0, p.z);
    gantry.rotation.y = yaw + Math.PI / 2;
    gantry.rotation.y = Math.atan2(p.rx, p.rz) + Math.PI / 2;
    gantry.lookAt(p.x + p.tx, 0, p.z + p.tz);
    group.add(gantry);
    // Grandstand in the infield across from the paddock.
    const stand = new T.Group();
    for (let r = 0; r < 5; r++) {
      const step = new T.Mesh(new T.BoxGeometry(34, 0.5, 1.2), toon(r % 2 ? "#c9c2b1" : "#b9b2a1"));
      step.position.set(0, 0.25 + r * 0.5, -r * 1.2);
      step.castShadow = true; step.receiveShadow = true;
      stand.add(step);
    }
    const roofS = new T.Mesh(new T.BoxGeometry(35, 0.2, 7.5), toon("world.5"));
    roofS.position.set(0, 5.6, -2.6);
    roofS.castShadow = true;
    stand.add(roofS);
    for (const x of [-16, 0, 16]) { const c = new T.Mesh(new T.BoxGeometry(0.3, 5.6, 0.3), steel); c.position.set(x, 2.8, -5.6); stand.add(c); }
    stand.position.set(10, 0, -21);
    group.add(stand);
  }

  // ---- trees on the hills ----------------------------------------------------
  {
    const pineGeo = mergeGeometries([
      new T.ConeGeometry(1.7, 4.2, 7).translate(0, 3.6, 0).toNonIndexed(),
      new T.ConeGeometry(1.25, 3.0, 7).translate(0, 5.6, 0).toNonIndexed(),
      new T.CylinderGeometry(0.22, 0.28, 1.8, 5).translate(0, 0.9, 0).toNonIndexed(),
    ]);
    const oakGeo = mergeGeometries([
      new T.IcosahedronGeometry(2.4, 0).translate(0, 4.2, 0).toNonIndexed(),
      new T.IcosahedronGeometry(1.7, 0).translate(1.3, 3.4, 0.6).toNonIndexed(),
      new T.CylinderGeometry(0.25, 0.35, 2.6, 5).translate(0, 1.3, 0).toNonIndexed(),
    ]);
    const pines = [], oaks = [];
    const r = rng;
    for (let tries = 0; tries < 2600 && pines.length + oaks.length < 420; tries++) {
      const x = -300 + r() * 660, z = -400 + r() * 640;
      const d = trackDist(x, z);
      if (d < 22 || inPaddock(x, z, 12)) continue;
      if (fbm(x / 60 + 9, z / 60) < 0.42 && d > 40) continue; // clumps, with clearings
      const y = height(x, z, d) - 0.3;
      const s = 0.75 + r() * 0.6;
      const m = new T.Matrix4().compose(new T.Vector3(x, y, z), new T.Quaternion().setFromAxisAngle(new T.Vector3(0, 1, 0), r() * 6.28), new T.Vector3(s, s * (0.85 + r() * 0.35), s));
      (y > 6 || r() < 0.55 ? pines : oaks).push(m);
      if (d < 30) physics.post("tree", x, z, 0.4 * s, 3);
    }
    const pineMesh = new T.InstancedMesh(pineGeo, toon("world.4"), pines.length);
    pines.forEach((m, i) => pineMesh.setMatrixAt(i, m));
    const oakMesh = new T.InstancedMesh(oakGeo, toon("#6f7f45"), oaks.length);
    oaks.forEach((m, i) => oakMesh.setMatrixAt(i, m));
    for (const m of [pineMesh, oakMesh]) { m.castShadow = true; m.receiveShadow = true; group.add(m); }
  }

  // Marshal posts with flags at the two hairpins.
  look.scene.add(group);

  const tmp = new T.Matrix4(), q = new T.Quaternion(), v = new T.Vector3(), one = new T.Vector3(1, 1, 1);
  function syncProps() {
    const touched = new Set();
    for (const p of dynamic) {
      if (p.body.isSleeping() && p.synced) continue;
      const t = p.body.translation(), r = p.body.rotation();
      q.set(r.x, r.y, r.z, r.w);
      v.set(t.x, t.y, t.z);
      if (p.offset) v.add(new T.Vector3(0, p.offset, 0).applyQuaternion(q));
      tmp.compose(v, q, one);
      p.mesh.setMatrixAt(p.index, tmp);
      if (p.mesh.userData.follow) p.mesh.userData.follow.setMatrixAt(p.index, tmp);
      touched.add(p.mesh);
      p.synced = true;
    }
    for (const m of touched) {
      m.instanceMatrix.needsUpdate = true;
      if (m.userData.follow) m.userData.follow.instanceMatrix.needsUpdate = true;
      m.children.forEach((h) => { if (h.isInstancedMesh) h.instanceMatrix.needsUpdate = true; });
    }
  }
  function resetProps() {
    physics.resetProps();
    for (const p of dynamic) p.synced = false;
    syncProps();
  }
  syncProps();

  // Grid of start: the pole slot sits 8 m behind the line on the right of the road.
  const startPose = (() => {
    const i = N - 10, p = pts[i];
    return { x: p.x + p.rx * 2.5, z: p.z + p.rz * 2.5, yaw: Math.atan2(-p.tx, -p.tz) };
  })();
  // In three.js a yaw of θ about +Y turns local -Z (car forward) to (-sin θ, 0, -cos θ).
  const garagePose = { x: -6, z: 24, yaw: Math.atan2(pts[0].rx, pts[0].rz) };

  return { group, track, pts, length, nearest, syncProps, resetProps, startPose, garagePose, turntable, shed, offsetL, offsetR, dynamic, paddock: PADDOCK };
}

function PALETTE_SLOT(look, slot) {
  return "#" + look.toon(slot).color.getHexString();
}
