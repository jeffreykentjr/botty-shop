// Rapier world: static course colliders, dynamic props and the event queue.
import RAPIER from "@dimforge/rapier3d-compat";

export const STEP = 1 / 60;
export { RAPIER };

export async function initPhysics() {
  await RAPIER.init();
}

export class Physics {
  constructor() {
    this.world = new RAPIER.World({ x: 0, y: -9.81, z: 0 });
    this.world.timestep = STEP;
    this.events = new RAPIER.EventQueue(true);
    this.kinds = new Map(); // collider handle -> { kind, prop }
    this.props = [];        // dynamic props: { body, kind, mesh, index, home }
    const ground = RAPIER.ColliderDesc.cuboid(600, 0.5, 600).setTranslation(0, -0.5, 0).setFriction(0.8);
    this.ground = this.world.createCollider(ground);
    this.kinds.set(this.ground.handle, { kind: "ground" });
  }

  /** A fixed box. yaw in radians about +Y. */
  wall(kind, x, y, z, hx, hy, hz, yaw = 0) {
    const q = { x: 0, y: Math.sin(yaw / 2), z: 0, w: Math.cos(yaw / 2) };
    const c = this.world.createCollider(
      RAPIER.ColliderDesc.cuboid(hx, hy, hz).setTranslation(x, y, z).setRotation(q).setFriction(0.35).setRestitution(0.2),
    );
    this.kinds.set(c.handle, { kind });
    return c;
  }

  post(kind, x, z, radius, height) {
    const c = this.world.createCollider(
      RAPIER.ColliderDesc.cylinder(height / 2, radius).setTranslation(x, height / 2, z).setFriction(0.5).setRestitution(0.3),
    );
    this.kinds.set(c.handle, { kind });
    return c;
  }

  /** A dynamic prop that the car can knock about. shape: {box:[hx,hy,hz]} | {cone:[halfHeight,radius]} | {cyl:[halfHeight,radius]} */
  prop(kind, shape, x, y, z, yaw, mass, extra = {}) {
    const q = { x: 0, y: Math.sin(yaw / 2), z: 0, w: Math.cos(yaw / 2) };
    const body = this.world.createRigidBody(
      RAPIER.RigidBodyDesc.dynamic().setTranslation(x, y, z).setRotation(q)
        .setLinearDamping(extra.linearDamping ?? 0.4).setAngularDamping(extra.angularDamping ?? 0.6).setCanSleep(true),
    );
    let desc;
    if (shape.box) desc = RAPIER.ColliderDesc.cuboid(...shape.box);
    else if (shape.cone) desc = RAPIER.ColliderDesc.cone(...shape.cone);
    else desc = RAPIER.ColliderDesc.cylinder(...shape.cyl);
    if (extra.offsetY) desc.setTranslation(0, extra.offsetY, 0);
    desc.setMass(mass).setFriction(extra.friction ?? 0.6).setRestitution(extra.restitution ?? 0.25);
    const collider = this.world.createCollider(desc, body);
    body.sleep();
    const prop = { body, collider, kind, home: { x, y, z, q }, hits: 0 };
    this.kinds.set(collider.handle, { kind, prop });
    this.props.push(prop);
    return prop;
  }

  resetProps() {
    for (const p of this.props) {
      p.body.setTranslation(p.home, true);
      p.body.setRotation(p.home.q, true);
      p.body.setLinvel({ x: 0, y: 0, z: 0 }, true);
      p.body.setAngvel({ x: 0, y: 0, z: 0 }, true);
      p.body.sleep();
    }
  }

  step() {
    this.world.step(this.events);
  }

  /** Collision starts involving the given collider: [{ kind, prop }]. */
  drainStarts(handle) {
    const hits = [];
    this.events.drainCollisionEvents((a, b, started) => {
      if (!started) return;
      const other = a === handle ? b : b === handle ? a : null;
      if (other === null) return;
      const info = this.kinds.get(other);
      if (info && info.kind !== "ground") hits.push(info);
    });
    this.events.drainContactForceEvents(() => {});
    return hits;
  }
}
