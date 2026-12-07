// Particles (dust, tire smoke, sparks, grass) in one draw call, and skid
// marks as one ring-buffer ribbon. Randomness comes from the fx stream.
import * as T from "three";
import { color } from "./look.js";

const KINDS = {
  dust: { soft: true, color: "#cdb995", size: 0.6, life: 0.7, drag: 3.2, rise: 0.25, spread: 1.4, alpha: 0.5 },
  smoke: { soft: true, color: "#e7e2da", size: 1.1, life: 1.1, drag: 1.8, rise: 0.7, spread: 0.8, alpha: 0.32 },
  sparks: { color: "#ffc35a", size: 0.18, life: 0.35, drag: 0.6, rise: -6, spread: 7, alpha: 1 },
  grass: { color: "#8b9a52", size: 0.35, life: 0.7, drag: 1.2, rise: -7, spread: 3.5, alpha: 1 },
};

export function createFx(look, rng) {
  const MAX = 900;
  const pos = new Float32Array(MAX * 3), col = new Float32Array(MAX * 3), size = new Float32Array(MAX), alpha = new Float32Array(MAX);
  const vel = new Float32Array(MAX * 3), life = new Float32Array(MAX), age = new Float32Array(MAX), kind = new Array(MAX).fill(null);
  const geo = new T.BufferGeometry();
  geo.setAttribute("position", new T.BufferAttribute(pos, 3).setUsage(T.DynamicDrawUsage));
  geo.setAttribute("color", new T.BufferAttribute(col, 3).setUsage(T.DynamicDrawUsage));
  geo.setAttribute("size", new T.BufferAttribute(size, 1).setUsage(T.DynamicDrawUsage));
  geo.setAttribute("alpha", new T.BufferAttribute(alpha, 1).setUsage(T.DynamicDrawUsage));
  const mat = new T.ShaderMaterial({
    name: "fx/particles",
    transparent: true,
    depthWrite: false,
    uniforms: { uScale: { value: 800 } },
    vertexShader: /* glsl */ `
      attribute float size; attribute float alpha; attribute vec3 color;
      varying float vAlpha; varying vec3 vColor;
      uniform float uScale;
      void main() {
        vec4 mv = modelViewMatrix * vec4(position, 1.0);
        // A sprite is drawn at one depth; pull it toward the camera by its radius so the
        // ground in front does not slice its lower half off.
        vec4 near = mv; near.z += min(size * 0.5, max(-mv.z - 0.5, 0.0));
        gl_Position = projectionMatrix * near;
        // Clamp below every GPU's point-size limit and fade what is right at the lens,
        // so nothing turns into a screen-filling square.
        gl_PointSize = min(size * uScale / max(-mv.z, 0.1), 96.0);
        vAlpha = alpha * smoothstep(2.0, 5.5, -mv.z);  // sign kept: see the fragment shader
        vColor = color;
      }`,
    fragmentShader: /* glsl */ `
      varying float vAlpha; varying vec3 vColor;
      void main() {
        vec2 d = gl_PointCoord - 0.5;
        float r = dot(d, d);
        if (r > 0.25) discard;
        float edge = vAlpha > 0.0 ? smoothstep(0.25, 0.0, r) : smoothstep(0.25, 0.16, r);
        gl_FragColor = vec4(vColor, abs(vAlpha) * edge);
        #include <colorspace_fragment>
      }`,
  });
  mat.userData.factory = true;
  look.materials.add(mat);
  const points = new T.Points(geo, mat);
  points.frustumCulled = false;
  points.renderOrder = 5;
  look.scene.add(points);
  let next = 0;

  function emit(name, at, count = 8, opts = {}) {
    const k = KINDS[name];
    if (!k) return;
    const c = color(opts.color ?? k.color);
    for (let n = 0; n < count; n++) {
      const i = next; next = (next + 1) % MAX;
      pos[i * 3] = at.x + (rng() - 0.5) * 0.4; pos[i * 3 + 1] = (at.y ?? 0.2) + rng() * 0.2; pos[i * 3 + 2] = at.z + (rng() - 0.5) * 0.4;
      const a = rng() * Math.PI * 2, sp = k.spread * (0.3 + rng() * 0.7);
      vel[i * 3] = Math.cos(a) * sp + (opts.vx ?? 0); vel[i * 3 + 1] = Math.abs(k.rise) * (0.5 + rng()) * (k.rise < 0 ? 1.2 : 0.6); vel[i * 3 + 2] = Math.sin(a) * sp + (opts.vz ?? 0);
      col[i * 3] = c.r; col[i * 3 + 1] = c.g; col[i * 3 + 2] = c.b;
      life[i] = k.life * (0.7 + rng() * 0.6); age[i] = 0; kind[i] = k;
      size[i] = k.size * (opts.scale ?? 1) * (0.7 + rng() * 0.6);
    }
  }

  // Skid marks: quads laid behind the rear tires while they slide.
  const SEG = 1400;
  const sPos = new Float32Array(SEG * 4 * 3), sAlpha = new Float32Array(SEG * 4);
  const sIdx = new Uint32Array(SEG * 6);
  for (let i = 0; i < SEG; i++) sIdx.set([i * 4, i * 4 + 2, i * 4 + 1, i * 4 + 1, i * 4 + 2, i * 4 + 3], i * 6);
  const sGeo = new T.BufferGeometry();
  sGeo.setAttribute("position", new T.BufferAttribute(sPos, 3).setUsage(T.DynamicDrawUsage));
  sGeo.setAttribute("alpha", new T.BufferAttribute(sAlpha, 1).setUsage(T.DynamicDrawUsage));
  sGeo.setIndex(new T.BufferAttribute(sIdx, 1));
  const sMat = new T.ShaderMaterial({
    name: "fx/skid",
    transparent: true, depthWrite: false, side: T.DoubleSide, polygonOffset: true, polygonOffsetFactor: -4, polygonOffsetUnits: -4,
    uniforms: { uColor: { value: color("#262a2e") } },
    vertexShader: /* glsl */ `attribute float alpha; varying float vA; void main() { vA = alpha; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }`,
    fragmentShader: /* glsl */ `uniform vec3 uColor; varying float vA; void main() { gl_FragColor = vec4(uColor, vA * 0.55);
#include <colorspace_fragment>
}`,
  });
  sMat.userData.factory = true;
  look.materials.add(sMat);
  const skids = new T.Mesh(sGeo, sMat);
  skids.frustumCulled = false;
  look.scene.add(skids);
  let sNext = 0;
  const lastMark = [null, null];

  /** Lay a mark from each rear tire's last point to now. strength 0..1; null breaks the trail. */
  function skid(wheel, p, right, strength) {
    if (strength <= 0.05) { lastMark[wheel] = null; return; }
    const prev = lastMark[wheel];
    const w = 0.13;
    const cur = { l: [p.x - right.x * w, 0.045, p.z - right.z * w], r: [p.x + right.x * w, 0.045, p.z + right.z * w], a: Math.min(1, strength) };
    if (prev && Math.hypot(p.x - prev.x, p.z - prev.z) < 0.25) return;
    if (prev) {
      const i = sNext; sNext = (sNext + 1) % SEG;
      sPos.set([...prev.l, ...prev.r, ...cur.l, ...cur.r], i * 12);
      sAlpha.set([prev.a, prev.a, cur.a, cur.a], i * 4);
      sGeo.attributes.position.needsUpdate = true;
      sGeo.attributes.alpha.needsUpdate = true;
    }
    lastMark[wheel] = { x: p.x, z: p.z, ...cur };
  }
  function clearSkids() { sPos.fill(0); sAlpha.fill(0); sGeo.attributes.position.needsUpdate = sGeo.attributes.alpha.needsUpdate = true; lastMark[0] = lastMark[1] = null; }

  function update(dt, viewportHeight) {
    mat.uniforms.uScale.value = viewportHeight * 0.9;
    for (let i = 0; i < MAX; i++) {
      const k = kind[i];
      if (!k) continue;
      age[i] += dt;
      if (age[i] >= life[i]) { kind[i] = null; alpha[i] = 0; continue; }
      const damp = Math.exp(-k.drag * dt);
      vel[i * 3] *= damp; vel[i * 3 + 2] *= damp;
      vel[i * 3 + 1] = k.rise < 0 ? vel[i * 3 + 1] + k.rise * dt : vel[i * 3 + 1] * damp;
      pos[i * 3] += vel[i * 3] * dt; pos[i * 3 + 1] = Math.max(0.03, pos[i * 3 + 1] + vel[i * 3 + 1] * dt); pos[i * 3 + 2] += vel[i * 3 + 2] * dt;
      const t = age[i] / life[i];
      // The sign carries the edge: positive soft (smoke, dust), negative hard (sparks, grass).
      alpha[i] = (k.soft ? 1 : -1) * k.alpha * (1 - t) * Math.min(1, t * 8);
      if (k !== KINDS.sparks && k !== KINDS.grass) size[i] *= 1 + dt * 0.6;
    }
    for (const a of ["position", "alpha", "size", "color"]) geo.attributes[a].needsUpdate = true;
  }
  return { emit, skid, clearSkids, update, points, skids };
}
