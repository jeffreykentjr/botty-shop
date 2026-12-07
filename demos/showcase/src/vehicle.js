// Arcade car on a Rapier body: the body moves in the ground plane and turns
// about +Y; Rapier resolves every contact. Each step this model reads the
// velocity Rapier left (so a wall really stops you), then applies drive,
// brakes, lateral grip and yaw as velocity changes.
import { RAPIER, STEP } from "./physics.js";

const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
const approach = (v, target, rate) => v + (target - v) * (1 - Math.exp(-rate * STEP));

/** Handling from the parts: tire tread, body weight, wing. */
export function handling(build) {
  const tire = build.tire?.name ?? "slick";
  const tread = {
    slick: 1.08, "three-rib": 1.04, "center-rib": 1.03, "grooved-road": 1.04, chevron: 1.0, herringbone: 1.0,
    "stagger-block": 0.98, diamond: 0.98, "block-trial": 0.95, studded: 0.95, paddle: 0.93, "shoulder-lug": 0.96,
    "plus-size": 0.97,
  }[tire] ?? 1;
  const family = build.body?.family;
  const mass = { Compacts: 950, Saloons: 1250, Competition: 1050, Utility: 1500, "Off-road": 1450, Karts: 700 }[family] ?? 1200;
  const wing = build.wing ? 1.03 : 1;
  const heavyFront = /guard|bull-bar|double-rail/.test(build.front?.name ?? "") ? 40 : 0;
  const m = mass + heavyFront;
  return {
    mass: m,
    accel: 10.5 * Math.sqrt(1150 / m),
    vmax: 36 - (m - 1000) / 160,
    grip: 15.5 * tread * wing,
    brake: 20,
    tread, family,
  };
}

export class Vehicle {
  constructor(physics, bounds, stats) {
    this.physics = physics;
    this.stats = stats;
    this.half = bounds.half;
    this.wheelbase = bounds.wheelbase;
    const desc = RAPIER.RigidBodyDesc.dynamic()
      .enabledTranslations(true, false, true).enabledRotations(false, true, false)
      .setTranslation(0, 0, 0).setCcdEnabled(true).setLinearDamping(0).setAngularDamping(0);
    this.body = physics.world.createRigidBody(desc);
    const [hx, hy, hz] = bounds.half;
    const round = Math.min(0.25, hx * 0.3);
    this.collider = physics.world.createCollider(
      RAPIER.ColliderDesc.roundCuboid(hx - round, hy - round, hz - round, round)
        .setTranslation(0, bounds.centerY, bounds.centerZ)
        .setMass(stats.mass).setFriction(0.25).setRestitution(0.15)
        .setActiveEvents(RAPIER.ActiveEvents.COLLISION_EVENTS),
      this.body,
    );
    physics.kinds.set(this.collider.handle, { kind: "car" });
    this.steer = 0;
    this.drift = 0;      // 0 gripping, 1 fully sliding
    this.slip = 0;       // slip angle, radians
    this.speed = 0;      // forward speed m/s
    this.lateral = 0;
    this.yawRate = 0;
    this.impact = 0;     // speed lost to contacts this step, m/s
    this.surface = 1;    // 1 on asphalt, 0 on grass
    this.expected = { x: 0, z: 0 };
  }

  pose() {
    const t = this.body.translation(), r = this.body.rotation();
    return { x: t.x, z: t.z, yaw: 2 * Math.atan2(r.y, r.w) };
  }

  place(x, z, yaw) {
    this.body.setTranslation({ x, y: 0, z }, true);
    this.body.setRotation({ x: 0, y: Math.sin(yaw / 2), z: 0, w: Math.cos(yaw / 2) }, true);
    this.body.setLinvel({ x: 0, y: 0, z: 0 }, true);
    this.body.setAngvel({ x: 0, y: 0, z: 0 }, true);
    this.steer = this.drift = this.slip = this.speed = this.lateral = this.yawRate = 0;
    this.expected = { x: 0, z: 0 };
  }

  /** input: { throttle -1..1, steer -1..1 (+ right), handbrake 0..1 }; surface 0 grass .. 1 asphalt. */
  update(input, surface) {
    const s = this.stats;
    const { yaw } = this.pose();
    const fx = -Math.sin(yaw), fz = -Math.cos(yaw);     // forward
    const rx = Math.cos(yaw), rz = -Math.sin(yaw);      // right
    const v = this.body.linvel();
    // What the contacts took away since our last command: an impact.
    this.impact = Math.hypot(v.x - this.expected.x, v.z - this.expected.z);
    let vf = v.x * fx + v.z * fz;
    let vr = v.x * rx + v.z * rz;
    this.surface = surface;
    const grass = 1 - surface;

    // Steering: rate-limited, and less lock as speed rises.
    const speedAbs = Math.abs(vf);
    const lock = 0.58 - 0.36 * clamp(speedAbs / 32, 0, 1);
    const target = clamp(input.steer, -1, 1) * lock;
    this.steer = approach(this.steer, target, Math.abs(target) < Math.abs(this.steer) ? 14 : 7);

    // Drive and brakes.
    const throttle = clamp(input.throttle, -1, 1);
    const vmax = s.vmax * (1 - 0.35 * grass);
    let a = 0;
    if (throttle > 0) {
      if (vf < -0.5) a = s.brake * throttle;
      else a = s.accel * throttle * Math.max(0, 1 - (vf / vmax) ** 2) * (1 - 0.25 * grass);
    } else if (throttle < 0) {
      if (vf > 0.5) a = -s.brake * -throttle;
      else a = vf > -9 ? s.accel * 0.6 * throttle : 0;
    }
    const drag = 0.9 + 0.0012 * vf * vf + 3.2 * grass;  // rolling, air, grass
    a -= Math.sign(vf) * Math.min(Math.abs(vf) / STEP, drag);
    if (input.handbrake > 0) a -= Math.sign(vf) * Math.min(Math.abs(vf) / STEP, 7 * input.handbrake);
    vf += a * STEP;
    if (Math.abs(vf) > vmax) vf = approach(vf, Math.sign(vf) * vmax, 2);

    // Slide state: the handbrake or a big slip angle at speed breaks traction;
    // straightening up and steering into it brings it back.
    this.slip = speedAbs > 2 ? Math.atan2(vr, Math.abs(vf)) : 0;
    const breaking = input.handbrake > 0.5 && speedAbs > 6 ? 1 : Math.abs(this.slip) > 0.3 && speedAbs > 10 ? 0.4 : 0;
    this.drift = approach(this.drift, breaking, breaking > this.drift ? 9 : 2.6);

    // Lateral grip: kill sideways speed, limited by the friction the tires have.
    const grip = s.grip * (1 - 0.45 * grass) * (1 - 0.72 * this.drift);
    const rate = 14 * (1 - 0.9 * this.drift);
    const want = vr * (1 - Math.exp(-rate * STEP));
    vr -= clamp(want, -grip * STEP, grip * STEP);

    // Yaw: bicycle model while gripping; steering sets the slide angle while drifting.
    const grippy = vf * Math.tan(this.steer) / this.wheelbase;
    const limit = (grip * 1.15) / Math.max(speedAbs, 4);
    let yawTarget = clamp(grippy, -limit, limit);
    if (this.drift > 0.05) {
      // Full lock asks for about 2.5 rad/s of rotation whatever the speed; the slip angle pulls it back.
      const slideYaw = Math.sign(vf || 1) * (this.steer / lock) * 2.5 - this.slip * 1.1;
      yawTarget = yawTarget * (1 - this.drift) + slideYaw * this.drift;
    }
    const av = this.body.angvel();
    // Steering right (+) turns clockwise seen from above: negative yaw rate about +Y.
    this.yawRate = approach(av.y, -yawTarget, this.drift > 0.05 ? 6 : 10);

    const nx = vf * fx + vr * rx, nz = vf * fz + vr * rz;
    this.body.setLinvel({ x: nx, y: 0, z: nz }, true);
    this.body.setAngvel({ x: 0, y: this.yawRate, z: 0 }, true);
    this.expected = { x: nx, z: nz };
    this.speed = vf;
    this.lateral = vr;
  }

  free() {
    this.physics.world.removeRigidBody(this.body);
  }
}
