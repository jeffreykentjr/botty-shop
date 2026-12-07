// three.js adapter. It touches only fields every three.js camera, object and
// material already has, so it imports nothing and works with any three release
// (written against 0.187).

/**
 * Rotation-only camera shake. Call apply() after your camera controller has
 * positioned the camera and restore() after rendering, or use render().
 * The camera position is never touched.
 */
export function createCameraShake(juice, camera) {
  let saved = null;
  function apply() {
    if (saved) restore();
    const { pitch, yaw, roll } = juice.shake3d();
    const r = camera.rotation;
    saved = { x: r.x, y: r.y, z: r.z };
    if (pitch === 0 && yaw === 0 && roll === 0) return;
    r.x += pitch;
    r.y += yaw;
    r.z += roll;
  }
  function restore() {
    if (!saved) return;
    const r = camera.rotation;
    if (r.x !== saved.x) r.x = saved.x;
    if (r.y !== saved.y) r.y = saved.y;
    if (r.z !== saved.z) r.z = saved.z;
    saved = null;
  }
  function render(renderer, scene) {
    apply();
    try {
      renderer.render(scene, camera);
    } finally {
      restore();
    }
  }
  return { apply, restore, render };
}

const lerp = (a, b, t) => a + (b - a) * t;

/**
 * Wrap a material as a flash target for juice.flash(). The flash lerps the
 * material's emissive colour (or its base colour when it has none) toward
 * `color`. Under reduce motion juice calls setOutline instead: pass
 * opts.outline(value) to drive your outline width, or accept the default, a
 * slow tint at `outlineStrength` of the flash colour.
 */
export function flashTarget(material, opts = {}) {
  const channel = material.emissive ?? material.color;
  if (!channel || !Number.isFinite(channel.r)) {
    throw new TypeError("juice-kit: flashTarget needs a material with an emissive or color");
  }
  const color = opts.color ?? { r: 1, g: 1, b: 1 };
  const strength = opts.outlineStrength ?? 0.35;
  let base = null;
  const tint = (value) => {
    if (value > 0 && !base) base = { r: channel.r, g: channel.g, b: channel.b };
    if (!base) return;
    channel.r = lerp(base.r, color.r, value);
    channel.g = lerp(base.g, color.g, value);
    channel.b = lerp(base.b, color.b, value);
    if (value <= 0) base = null;
  };
  return {
    material,
    scale: opts.object?.scale,
    setFlash: tint,
    setOutline: (value) => (opts.outline ? opts.outline(value) : tint(value * strength)),
  };
}

/** Step a Rapier world (or any fixed-step simulation) by hit-pause-scaled time. Returns the steps run. */
export function createSimStepper(stepMs, step) {
  let carry = 0;
  return (simDtMs) => {
    carry += simDtMs;
    let steps = 0;
    while (carry >= stepMs - 1e-9) {
      step(stepMs);
      carry -= stepMs;
      steps += 1;
    }
    return steps;
  };
}
