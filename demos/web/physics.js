import RAPIER from "@dimforge/rapier3d-compat";
import course from "../godot/track/course.json" with {type:"json"};

export {course};
export const stepTime = 1 / 60;
export async function initPhysics() { await RAPIER.init(); }

const identity = {x:0,y:0,z:0,w:1};
const zero = {x:0,y:0,z:0};
function setPose(body, position) {
  body.setTranslation(position,true);
  body.setRotation(identity,true);
  body.setLinvel(zero,true);
  body.setAngvel(zero,true);
}

export class TrackPhysics {
  constructor(bounds) {
    this.world=new RAPIER.World({x:0,y:-9.81,z:0});
    this.world.timestep=stepTime;
    this.props=new Map();
    const floor=RAPIER.ColliderDesc.cuboid(73,.1,73).setTranslation(0,-.1,0);
    this.world.createCollider(floor);
    const chassis = (name, position) => {
      const body=this.world.createRigidBody(RAPIER.RigidBodyDesc.dynamic()
        .enabledTranslations(true,false,true).enabledRotations(false,true,false)
        .setTranslation(...position).setCcdEnabled(true).setLinearDamping(.18).setAngularDamping(2));
      const collider=this.world.createCollider(RAPIER.ColliderDesc.cuboid(...bounds.half)
        .setTranslation(...bounds.center).setMass(650).setFriction(.55),body);
      body.userData=name;
      return {body,collider};
    };
    const active=chassis("player",[0,0,23]);
    this.player=active.body;
    this.collider=active.collider;
    this.contacts=new Set();
    for(const item of course) {
      let body;
      if(item.kind==="car") body=chassis(item.id,item.position).body;
      else {
        const cone=item.kind==="cone";
        const desc=cone?RAPIER.RigidBodyDesc.dynamic():RAPIER.RigidBodyDesc.fixed();
        body=this.world.createRigidBody(desc.setTranslation(...item.position));
        const [w,h,d]=item.size;
        const shape=cone?RAPIER.ColliderDesc.cone(h/2,w/2).setMass(1.5):RAPIER.ColliderDesc.cuboid(w/2,h/2,d/2);
        this.world.createCollider(shape,body);
        body.userData=item.id;
      }
      this.props.set(item.id,body);
    }
  }
  reset() {
    setPose(this.player,{x:0,y:0,z:23});
    this.contacts.clear();
    for(const item of course) {
      const body=this.props.get(item.id);
      if(body.isDynamic()) {
        const [x,y,z]=item.position;
        setPose(body,{x,y,z});
      }
    }
  }
  step(throttle,steer) {
    const body=this.player, q=body.rotation(), v=body.linvel();
    const fx=-2*q.y*q.w, fz=2*q.y*q.y-1;
    const speed=v.x*fx+v.z*fz;
    const lateral=v.x*(-fz)+v.z*fx;
    const drive=Math.max(-5,Math.min(15,speed+throttle*8*stepTime))*(throttle?1:Math.exp(-stepTime));
    const grip=lateral*Math.exp(-10*stepTime);
    body.setLinvel({x:drive*fx-grip*fz,y:0,z:drive*fz+grip*fx},true);
    body.setAngvel({x:0,y:steer*speed*.14,z:0},true);
    this.world.step();
    this.world.contactPairsWith(this.collider, other=>{
      this.world.contactPair(this.collider,other,m=>{
        if(m.numSolverContacts()>0 && other.parent()?.userData) this.contacts.add(other.parent().userData);
      });
    });
    const velocity=body.linvel();
    return velocity.x*fx+velocity.z*fz;
  }
  free() { this.world.free(); }
}
