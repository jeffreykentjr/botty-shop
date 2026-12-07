// The look: one renderer, one sun, one sky and one material factory.
// Every material in the scene comes from toon(), outline() or the sky here,
// so the banding, the cool shadow fill and the ink line are the same on the
// track, the props and the released car parts. Tokens mirror DESIGN.md.
import * as T from "three";

export const PALETTE = {
  ink: "#1d2329",
  paper: "#f1ece2",
  accent: "#f2b33d",
  world: [
    "#5d646a", // 0 asphalt, sun-faded
    "#454b51", // 1 tar seam
    "#b9a46a", // 2 dry grass
    "#83924f", // 3 mown grass
    "#3f5a47", // 4 pine
    "#bf4a38", // 5 curb red
    "#dcc07a", // 6 hay
    "#e5782e", // 7 cone orange
    "#9aa4aa", // 8 tin roof
    "#8b4e33", // 9 rust
    "#93bdd6", // 10 sky
    "#efd6b4", // 11 haze
  ],
};
export const color = (slot) => new T.Color(slot.startsWith("#") ? slot : slot in PALETTE ? PALETTE[slot] : PALETTE.world[Number(slot.split(".")[1])]);

// Three bands: shadow, half light, full light. Stops on N.L as in DESIGN.md ramps.
function rampTexture() {
  const data = new Uint8Array([96, 96, 96, 255, 182, 182, 182, 255, 255, 255, 255, 255]);
  const tex = new T.DataTexture(data, 3, 1, T.RGBAFormat);
  tex.minFilter = tex.magFilter = T.NearestFilter;
  tex.generateMipmaps = false;
  tex.needsUpdate = true;
  return tex;
}

export function createLook(canvas) {
  const renderer = new T.WebGLRenderer({ canvas, antialias: true, powerPreference: "high-performance" });
  renderer.setPixelRatio(Math.min(globalThis.devicePixelRatio || 1, 1.75));
  renderer.outputColorSpace = T.SRGBColorSpace;
  renderer.toneMapping = T.NeutralToneMapping;
  renderer.toneMappingExposure = 1.0;
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = T.PCFShadowMap;

  const scene = new T.Scene();
  const haze = color("world.11");
  scene.fog = new T.Fog(haze, 90, 420);
  scene.background = haze.clone();

  // Low afternoon sun from the west; cool sky fill so shadows lean blue-violet.
  const sun = new T.DirectionalLight(0xffdcb0, 2.6);
  sun.position.set(-60, 46, 30);
  sun.castShadow = true;
  sun.shadow.mapSize.set(2048, 2048);
  const sc = sun.shadow.camera;
  sc.left = -42; sc.right = 42; sc.top = 42; sc.bottom = -42; sc.near = 1; sc.far = 220;
  sun.shadow.bias = -0.0006;
  sun.shadow.normalBias = 0.03;
  scene.add(sun, sun.target);
  const sunDir = sun.position.clone().normalize();
  const fill = new T.HemisphereLight(0xa9b8e6, 0x8a7a6c, 1.35);
  scene.add(fill);

  const ramp = rampTexture();
  const cache = new Map();
  const materials = new Set();

  /** The factory. color is a palette slot or hex; opts: flat, stripes, vertexColors, side, transparent, opacity. */
  function toon(c, opts = {}) {
    const hex = color(c).getHexString();
    const key = JSON.stringify([hex, opts]);
    if (cache.has(key)) return cache.get(key);
    const m = new T.MeshToonMaterial({
      color: opts.vertexColors ? 0xffffff : color(c),
      gradientMap: ramp,
      vertexColors: !!opts.vertexColors,
      side: opts.side ?? T.FrontSide,
      transparent: !!opts.transparent,
      opacity: opts.opacity ?? 1,
      depthWrite: opts.depthWrite ?? true,
    });
    if (opts.polygonOffset) { m.polygonOffset = true; m.polygonOffsetFactor = -2; m.polygonOffsetUnits = -2; }
    if (opts.stripes) {
      // Mowing stripes in world space: a 6 m band of slightly lighter grass.
      m.onBeforeCompile = (shader) => {
        shader.vertexShader = shader.vertexShader
          .replace("#include <common>", "#include <common>\nvarying vec3 vWorld;")
          .replace("#include <worldpos_vertex>", "#include <worldpos_vertex>\nvWorld = (modelMatrix * vec4(transformed, 1.0)).xyz;");
        shader.fragmentShader = shader.fragmentShader
          .replace("#include <common>", "#include <common>\nvarying vec3 vWorld;")
          .replace("#include <color_fragment>", "#include <color_fragment>\nfloat band = step(0.5, fract((vWorld.x * 0.8 + vWorld.z * 0.6) / 12.0));\ndiffuseColor.rgb *= 0.94 + 0.08 * band;");
      };
      m.customProgramCacheKey = () => "stripes";
    }
    m.name = opts.name ?? `toon/${hex}`;
    m.userData.factory = true;
    cache.set(key, m);
    materials.add(m);
    return m;
  }

  /** A fresh, unshared toon material (car paint that the player recolors). */
  function toonUnique(c, name) {
    const m = new T.MeshToonMaterial({ color: color(c), gradientMap: ramp });
    m.name = name;
    m.userData.factory = true;
    materials.add(m);
    return m;
  }

  // Constant-width hull outline: back faces pushed out along smoothed normals in clip space.
  const outlineUniforms = { uPx: { value: 2.0 }, uRes: { value: new T.Vector2(1280, 800) }, uColor: { value: color("ink") } };
  const outlineMat = new T.ShaderMaterial({
    name: "ink/hull",
    uniforms: outlineUniforms,
    side: T.BackSide,
    fog: false,
    vertexShader: /* glsl */ `
      attribute vec3 smoothNormal;
      uniform float uPx;
      uniform vec2 uRes;
      void main() {
        vec4 clip = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
        vec3 n = normalize(normalMatrix * smoothNormal);
        vec2 dir = normalize((projectionMatrix * vec4(n, 0.0)).xy + vec2(1e-5));
        float scale = uRes.y / 800.0;
        clip.xy += dir * uPx * scale * 2.0 / uRes * clip.w;
        gl_Position = clip;
      }`,
    fragmentShader: /* glsl */ `
      uniform vec3 uColor;
      void main() { gl_FragColor = vec4(uColor, 1.0); }`,
  });
  outlineMat.userData.factory = true;
  materials.add(outlineMat);

  function smoothNormals(geometry) {
    if (geometry.userData.smooth) return geometry;
    const pos = geometry.attributes.position;
    const index = geometry.index ? geometry.index.array : null;
    const keyOf = (i) => `${Math.round(pos.getX(i) * 1e4)},${Math.round(pos.getY(i) * 1e4)},${Math.round(pos.getZ(i) * 1e4)}`;
    const sums = new Map();
    const a = new T.Vector3(), b = new T.Vector3(), c = new T.Vector3(), n = new T.Vector3();
    const tri = (i0, i1, i2) => {
      a.fromBufferAttribute(pos, i0); b.fromBufferAttribute(pos, i1); c.fromBufferAttribute(pos, i2);
      n.subVectors(c, b).cross(a.clone().sub(b));
      for (const i of [i0, i1, i2]) {
        const k = keyOf(i);
        const s = sums.get(k) ?? sums.set(k, new T.Vector3()).get(k);
        s.add(n);
      }
    };
    const count = index ? index.length : pos.count;
    for (let i = 0; i < count; i += 3) index ? tri(index[i], index[i + 1], index[i + 2]) : tri(i, i + 1, i + 2);
    const out = new Float32Array(pos.count * 3);
    for (let i = 0; i < pos.count; i++) {
      const s = sums.get(keyOf(i)) ?? n.set(0, 1, 0);
      const v = s.clone().normalize();
      out.set([v.x, v.y, v.z], i * 3);
    }
    geometry.setAttribute("smoothNormal", new T.BufferAttribute(out, 3));
    geometry.userData.smooth = true;
    return geometry;
  }

  /** Add an ink hull to every mesh under root. */
  function outline(root) {
    const meshes = [];
    root.traverse((o) => { if (o.isMesh && !o.userData.hull && !o.userData.noOutline) meshes.push(o); });
    for (const mesh of meshes) {
      smoothNormals(mesh.geometry);
      const hull = mesh.isInstancedMesh
        ? new T.InstancedMesh(mesh.geometry, outlineMat, mesh.count)
        : new T.Mesh(mesh.geometry, outlineMat);
      if (mesh.isInstancedMesh) { hull.instanceMatrix = mesh.instanceMatrix; hull.frustumCulled = false; }
      hull.userData.hull = true;
      hull.castShadow = false;
      hull.receiveShadow = false;
      hull.renderOrder = -1;
      mesh.add(hull);
    }
  }

  // Sky dome: zenith to warm horizon, with a soft glow round the sun. Unlit, no fog.
  const skyMat = new T.ShaderMaterial({
    name: "sky/dome",
    side: T.BackSide,
    depthWrite: false,
    fog: false,
    uniforms: {
      uZenith: { value: new T.Color("#6f9fc8") },
      uMid: { value: color("world.10") },
      uHorizon: { value: color("world.11") },
      uSun: { value: sunDir },
    },
    vertexShader: /* glsl */ `
      varying vec3 vDir;
      void main() {
        vDir = normalize(position);
        vec4 p = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
        gl_Position = p.xyww;
      }`,
    fragmentShader: /* glsl */ `
      uniform vec3 uZenith; uniform vec3 uMid; uniform vec3 uHorizon; uniform vec3 uSun;
      varying vec3 vDir;
      void main() {
        float h = clamp(vDir.y, 0.0, 1.0);
        vec3 c = mix(uHorizon, uMid, smoothstep(0.0, 0.18, h));
        c = mix(c, uZenith, smoothstep(0.18, 0.75, h));
        float s = max(dot(normalize(vDir), normalize(uSun)), 0.0);
        c = mix(c, vec3(1.0, 0.93, 0.80), pow(s, 64.0) * 0.55 + pow(s, 900.0) * 0.6);
        if (vDir.y < 0.0) c = uHorizon;
        gl_FragColor = vec4(c, 1.0);
        #include <colorspace_fragment>
      }`,
  });
  skyMat.userData.factory = true;
  materials.add(skyMat);
  const sky = new T.Mesh(new T.SphereGeometry(900, 32, 16), skyMat);
  sky.frustumCulled = false;
  sky.renderOrder = -10;
  scene.add(sky);

  function resize(camera) {
    const w = canvas.clientWidth || 1280, h = canvas.clientHeight || 800;
    const pr = renderer.getPixelRatio();
    if (canvas.width !== Math.floor(w * pr) || canvas.height !== Math.floor(h * pr)) {
      renderer.setSize(w, h, false);
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
    }
    outlineUniforms.uRes.value.set(w, h);
  }

  /** Keep the shadow frustum on what the camera looks at. */
  function followSun(target) {
    const snap = 0.5;
    const x = Math.round(target.x / snap) * snap, z = Math.round(target.z / snap) * snap;
    sun.target.position.set(x, 0, z);
    sun.position.set(x, 0, z).addScaledVector(sunDir, 110);
    sky.position.set(target.x, 0, target.z);
  }

  return { renderer, scene, sun, sunDir, fill, toon, toonUnique, outline, smoothNormals, resize, followSun, materials, outlineUniforms, sky };
}
