import assert from "node:assert/strict";
import {TrackPhysics, initPhysics} from "./physics.js";
import runs from "../godot/track/courses.json" with {type:"json"};
await initPhysics();
// Exact bounding box from the independent Rally v2 delivery measurement.
const track = new TrackPhysics({half:[2.269011/2,1.998511/2,4.307969/2],center:[0,1,0]});
for(const run of runs) {
  track.reset();
  const [x,y,z]=run.start, a=run.yaw;
  track.player.setTranslation({x,y,z},true);
  track.player.setRotation({x:0,y:Math.sin(a/2),z:0,w:Math.cos(a/2)},true);
  track.player.setLinvel({x:-Math.sin(a)*run.speed,y:0,z:-Math.cos(a)*run.speed},true);
  const prop=track.props.get(run.contact), initial=prop?.translation();
  for(let i=0;i<run.steps;i++) track.step(1,0);
  const p=track.player.translation(), v=track.player.linvel();
  if(run.contact) assert(track.contacts.has(run.contact),run.name+" missing "+run.contact);
  else assert.equal(track.contacts.size,0,run.name);
  if(run.push) {
    const q=prop.translation();
    assert(Math.hypot(q.x-initial.x,q.z-initial.z)>run.push,run.name);
  }
  if(run.min_z) assert(p.z>=run.min_z,run.name+" penetrated barrier: "+p.z);
  if(run.min_x) assert(p.x>=run.min_x,run.name+" lost lateral motion");
  if(run.reverse) {
    for(let i=0;i<100;i++)track.step(-1,0);
    assert(track.player.translation().z>p.z+2,run.name+" failed to reverse");
  }
  console.log(JSON.stringify({course:run.name,contacts:[...track.contacts],initialSpeed:run.speed,velocity:v,position:p}));
}
track.free();

// Measure the released meshes independently; the same gate must pass one car and stop the other.
const {execFileSync}=await import("node:child_process");
const {fileURLToPath}=await import("node:url");
const root=fileURLToPath(new URL("../../",import.meta.url));
const {default:circuit}=await import("../godot/track/circuit.json",{with:{type:"json"}});
for(const [file,expectedPass] of [["kits/fleet/editions/kart-oobi.glb",true],["kits/coachworks/editions/panel-van.glb",false]]){
  const measured=JSON.parse(execFileSync("node",["geometry/worker.mjs"],{cwd:root,input:JSON.stringify({measure:file})}));
  const parts=Object.values(measured.occurrences),axes=[0,1,2];
  const lo=axes.map(i=>Math.min(...parts.map(p=>p.min_m[i]))),hi=axes.map(i=>Math.max(...parts.map(p=>p.max_m[i])));
  const width=hi[0]-lo[0];assert.equal(width<circuit.gap_m,expectedPass);
  const fixture=new TrackPhysics({half:axes.map(i=>(hi[i]-lo[i])/2),center:axes.map(i=>(hi[i]+lo[i])/2)});
  const [x,z]=circuit.gap_xz;
  fixture.player.setTranslation({x,y:0,z:z+6},true);fixture.player.setLinvel({x:0,y:0,z:-7},true);
  for(let i=0;i<105;i++)fixture.step(1,0);
  assert.equal(fixture.contacts.has("gate-left")||fixture.contacts.has("gate-right"),!expectedPass);
  assert.equal(fixture.player.translation().z<z-2,expectedPass);
  console.log(JSON.stringify({file,width,gap:circuit.gap_m,contacts:[...fixture.contacts],passed:expectedPass}));
  fixture.free();
}
