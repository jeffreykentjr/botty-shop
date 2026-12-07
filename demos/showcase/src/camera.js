// Two cameras in one: a slow orbit round the turntable in the garage, and a
// chase camera on the course, with a blended move between them.
import * as T from "three";

const halfLife = (dt, h) => 1 - Math.pow(0.5, dt / h);
const inOutCubic = (t) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2);

export function createCamera(canvas) {
  const camera = new T.PerspectiveCamera(42, 1, 0.1, 1200);
  const rig = {
    mode: "garage",
    orbit: 0.45,          // radians round the turntable
    orbitVel: 0,
    drag: null,
    blend: 1,             // 0..1 progress of a mode change
    from: null,
    chase: { pos: new T.Vector3(), look: new T.Vector3(), yaw: 0, ready: false },
    reduceMotion: false,
  };
  const garagePos = new T.Vector3(), garageLook = new T.Vector3();
  const v = new T.Vector3(), w = new T.Vector3();

  canvas.addEventListener("pointerdown", (e) => { if (rig.mode === "garage") { rig.drag = { x: e.clientX, o: rig.orbit }; canvas.setPointerCapture(e.pointerId); } });
  canvas.addEventListener("pointermove", (e) => { if (rig.drag) { rig.orbit = rig.drag.o - (e.clientX - rig.drag.x) * 0.006; rig.orbitVel = 0; } });
  canvas.addEventListener("pointerup", () => { rig.drag = null; });

  function garageView(center, dt, idle) {
    if (!rig.drag && idle) rig.orbit += dt * 0.12;
    // Portrait screens put the part list under the car: back off and aim low so the car sits up top.
    const portrait = camera.aspect < 1;
    const r = portrait ? 14 : 9.6, h = portrait ? 3.4 : 2.6;
    garagePos.set(center.x + Math.sin(rig.orbit) * r, h, center.z - Math.cos(rig.orbit) * r);
    // Look a little left of the car so it sits right of the part list.
    const right = w.set(Math.cos(rig.orbit), 0, Math.sin(rig.orbit));
    garageLook.set(center.x, portrait ? -1.7 : 0.75, center.z).addScaledVector(right, portrait ? 0 : 2.2); // (cos, 0, sin) is screen-left here
    return { pos: garagePos, look: garageLook, fov: 40 };
  }

  function chaseView(car, dt) {
    const c = rig.chase;
    const speed = car.speed;
    // Heading the camera follows: the car's nose, leaning toward its travel when sliding.
    let yaw = car.yaw;
    if (Math.abs(car.vel.x) + Math.abs(car.vel.z) > 3) {
      const travel = Math.atan2(-car.vel.x, -car.vel.z);
      let d = travel - yaw; d = Math.atan2(Math.sin(d), Math.cos(d));
      if (speed > 0) yaw += d * 0.75; // mostly follow travel, so a slide shows the car side-on
    }
    if (!c.ready) { c.yaw = yaw; }
    let dy = yaw - c.yaw; dy = Math.atan2(Math.sin(dy), Math.cos(dy));
    c.yaw += dy * halfLife(dt, 0.16);
    const frac = Math.min(1, Math.abs(speed) / 35);
    const dist = 6.3 + frac * 1.6, height = 2.35 + frac * 0.35;
    v.set(car.x + Math.sin(c.yaw) * dist, height, car.z + Math.cos(c.yaw) * dist);
    const lead = 3 + frac * 6;
    w.set(car.x - Math.sin(c.yaw) * lead, 0.9, car.z - Math.cos(c.yaw) * lead);
    if (!c.ready) { c.pos.copy(v); c.look.copy(w); c.ready = true; }
    c.pos.lerp(v, halfLife(dt, 0.09));
    c.look.lerp(w, halfLife(dt, 0.06));
    return { pos: c.pos, look: c.look, fov: 56 + frac * 12 };
  }

  /** Switch mode with a 1.1 s move from wherever the camera is now. */
  function go(mode) {
    rig.from = { pos: camera.position.clone(), look: camera.userData.look?.clone() ?? new T.Vector3(), fov: camera.fov };
    rig.mode = mode;
    rig.blend = rig.reduceMotion ? 1 : 0;
    rig.chase.ready = false;
  }

  function update(dt, { center, car, idle }) {
    const view = rig.mode === "garage" ? garageView(center, dt, idle) : chaseView(car, dt);
    rig.blend = Math.min(1, rig.blend + dt / 1.1);
    const e = inOutCubic(rig.blend);
    const pos = rig.from && e < 1 ? rig.from.pos.clone().lerp(view.pos, e) : view.pos;
    const look = rig.from && e < 1 ? rig.from.look.clone().lerp(view.look, e) : view.look;
    const fov = rig.from && e < 1 ? rig.from.fov + (view.fov - rig.from.fov) * e : view.fov;
    camera.position.copy(pos);
    camera.lookAt(look);
    camera.userData.look = look.clone();
    if (Math.abs(camera.fov - fov) > 0.01) { camera.fov = fov; camera.updateProjectionMatrix(); }
  }

  return { camera, rig, go, update, get moving() { return rig.blend < 1; } };
}
