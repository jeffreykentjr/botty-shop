import * as T from "three";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";

import {TrackPhysics, course, initPhysics, stepTime} from "./physics.js";
import circuit from "../godot/track/circuit.json" with {type:"json"};
await initPhysics();

const canvas = document.querySelector("canvas");
const status = document.querySelector("#status");
const renderer = new T.WebGLRenderer({ canvas, antialias: true });
renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
renderer.outputColorSpace = T.SRGBColorSpace;
const scene = new T.Scene();
scene.background = new T.Color(0xb8ccd1);
scene.fog = new T.FogExp2(0xb8ccd1, 0.009);
const camera = new T.PerspectiveCamera(52, 1, 0.1, 180);
scene.add(new T.HemisphereLight(0xfff7df, 0x8f9b88, 2.1));
const sun = new T.DirectionalLight(0xffeed2, 2.5);
sun.position.set(-15, 28, 9);
scene.add(sun);
function tile(w, h, d, x, y, z, color) {
  const mesh = new T.Mesh(
    new T.BoxGeometry(w, h, d),
    new T.MeshStandardMaterial({ color }),
  );
  mesh.position.set(x, y, z);
  scene.add(mesh);
  return mesh;
}
tile(145, 0.4, 145, 0, -0.23, 0, 0x899782);
tile(36, 0.08, 82, 0, -0.04, 0, 0x414d50);
for (let z = -40; z <= 40; z += 4) {
  tile(0.13, 0.02, 2, -6, 0.01, z, 0xe6d298);
  for (const x of [-18, 18])
    tile(0.32, 0.12, 4, x, 0.05, z, z % 8 === 0 ? 0xe4cfa1 : 0xb05d41);
}
function surface(w,d,x,z,angle,color,y){
  const mesh=tile(w,.015,d,x,y,z,color);
  mesh.rotation.y=angle;
}
const path=circuit.centerline_xz;
for(let i=1;i<path.length;i++){
  const [x,z]=path[i-1],[nx,nz]=path[i],dx=nx-x,dz=nz-z,L=Math.hypot(dx,dz),angle=Math.atan2(dx,dz);
  surface(circuit.route_width_m,L+2,(x+nx)/2,(z+nz)/2,angle,0x42494b,-.001);
  const blocks=Math.ceil(L/2);
  for(let b=0;b<blocks;b++)for(const side of [-1,1]){
    const f=(b+.5)/blocks,offset=side*circuit.route_width_m/2;
    surface(.30,L/blocks+.03,x+f*dx+dz/L*offset,z+f*dz-dx/L*offset,angle,b%2?0xeee1c6:0xbc604c,.014);
  }
}
const [px,pz]=circuit.paddock_xz;
surface(...circuit.paddock_size_m,px,pz,0,0x697271,-.003);
for(let z=-31;z<39;z+=5)surface(4.8,.11,21.5,z,0,0xefd9a7,.01);
const [fx,fz]=circuit.finish_xz;
for(let i=0;i<8;i++)for(let j=0;j<2;j++)surface(.99,.57,fx+i-3.5,fz+j*.57,0,(i+j)%2?0xece5d4:0x252e32,.028);
const daylight=new T.Color(0xb8ccd1),twilight=new T.Color(0xb69495);
const props = new Map();
for (const item of course) {
  if (item.kind === "car") continue;
  let mesh;
  if (item.kind === "cone") {
    mesh = new T.Mesh(new T.ConeGeometry(item.size[0]/2,item.size[1],12),new T.MeshStandardMaterial({color:0xe0873e}));
    scene.add(mesh);
  } else {
    mesh = tile(...item.size,...item.position,item.kind==="barrier"?0xb34d34:0x687b7e);
  }
  if(item.kind==="building"){
    const [x,y,z]=item.position,[w,h,d]=item.size;
    for(const offset of [-1,1]) {
      tile(.04,h*.58,d*.33,x-w/2-.015,h*.29,z+offset*d*.22,0x425256);
      tile(.045,.17,d*.25,x-w/2-.025,h*.40,z+offset*d*.22,0xa6c3bd);
    }
    tile(.04,.15,d,x-w/2-.025,h-.17,z,0xe2ad70);
  }
  mesh.position.fromArray(item.position);
  props.set(item.id,mesh);
}
let physics, accumulator = 0;
const keys = new Set();
const axleNames = ["WheelFL", "WheelFR", "WheelRL", "WheelRR"];
let car,
  sibling,
  wheels = [],
  paintMaterials = [],
  speed = 0,
  spin = 0,
  selected,
  color = 0,
  loadId = 0;
function reset() {
  if (!car) return;
  physics.reset();
  accumulator=0;
  car.position.set(0, 0, 23);
  car.rotation.set(0, 0, 0);
  speed = spin = 0;
}
function paint() {
  for (const mat of paintMaterials)
    mat.color.setHex([0xf7bc69, 0x77bdc2, 0xbb6882][color % 3]);
  color++;
}
document.querySelector("#paint").onclick = paint;
document.querySelector("#reset").onclick = reset;
window.addEventListener("keydown", (e) => {
  if (e.target.tagName === "SELECT") return;
  keys.add(e.code);
  if (!e.repeat && e.code === "KeyP") paint();
  if (e.code === "KeyR") reset();
});
window.addEventListener("keyup", (e) => keys.delete(e.code));
window.addEventListener("blur", () => keys.clear());
for (const b of document.querySelectorAll("[data-key]")) {
  b.onpointerdown = (e) => {
    b.setPointerCapture(e.pointerId);
    keys.add(b.dataset.key);
  };
  b.onlostpointercapture = () => keys.delete(b.dataset.key);
}
function releaseModels(...models) {
  const geometries = new Set(),
    materials = new Set(),
    textures = new Set();
  for (const model of models) {
    model.traverse((n) => {
      if (!n.isMesh) return;
      geometries.add(n.geometry);
      for (const m of [].concat(n.material)) {
        materials.add(m);
        for (const value of Object.values(m))
          if (value?.isTexture) textures.add(value);
      }
    });
  }
  for (const resource of [...textures, ...materials, ...geometries])
    resource.dispose();
}
async function loadEdition(name) {
  const id = ++loadId;
  const asset = await new GLTFLoader().loadAsync(
    "/car/" + encodeURIComponent(name),
  );
  if (id !== loadId) {
    releaseModels(asset.scene);
    return;
  }
  if (car) {
    scene.remove(car, sibling);
    releaseModels(car, sibling);
  }
  car = asset.scene;
  sibling = car.clone(true);
  scene.add(sibling, car);
  props.set("parked",sibling);
  const box=new T.Box3().setFromObject(car,true);
  const center=box.getCenter(new T.Vector3()),size=box.getSize(new T.Vector3());
  physics?.free();
  physics=new TrackPhysics({half:size.multiplyScalar(.5).toArray(),center:center.toArray()});
  wheels = axleNames.map((n) => {
    let hub = car.getObjectByName(n);
    if (!hub) {
      const rim = car.getObjectByName(n+"__Rim"), tire = car.getObjectByName(n+"__Tire");
      if (rim && tire) {
        hub = new T.Group();
        car.add(hub);
        hub.name = n;
        hub.position.copy(rim.position);
        hub.attach(rim);
        hub.attach(tire);
      }
    }
    if (!hub) throw Error("Missing wheel " + n);
    return { hub, base: hub.quaternion.clone() };
  });
  const materials = new Map();
  car.getObjectByName("Body").traverse((node) => {
    if (!node.isMesh) return;
    function local(m) {
      if (!["BodyPaint", "colormap"].includes(m.name)) return m;
      if (!materials.has(m)) materials.set(m, m.clone());
      return materials.get(m);
    }
    node.material = Array.isArray(node.material)
      ? node.material.map(local)
      : local(node.material);
  });
  paintMaterials = [...materials.values()];
  selected = name;
  document.querySelector("#garage").href = "/garage?" + new URLSearchParams({edition:name});
  reset();
  status.textContent = name;
}
const select = document.querySelector("#edition");
const inventory = await (await fetch("/editions")).json();
for (const name of inventory) select.add(new Option(name, name));
const requested = new URLSearchParams(location.search).get("edition");
if (inventory.includes(requested)) select.value = requested;
select.onchange = () =>
  loadEdition(select.value).catch((e) => (status.textContent = e.message));
await loadEdition(select.value);
const yaw = new T.Quaternion(),
  turn = new T.Quaternion(),
  roll = new T.Quaternion();
const up = new T.Vector3(0, 1, 0),
  right = new T.Vector3(1, 0, 0);
let then = performance.now();
renderer.setAnimationLoop((now) => {
  const dt = Math.min((now - then) / 1000, 0.05);
  then = now;
  const throttle =
    Number(keys.has("KeyW") || keys.has("ArrowUp")) -
    Number(keys.has("KeyS") || keys.has("ArrowDown"));
  const steer =
    Number(keys.has("KeyA") || keys.has("ArrowLeft")) -
    Number(keys.has("KeyD") || keys.has("ArrowRight"));
  accumulator += dt;
  while (accumulator >= stepTime) {
    speed = physics.step(throttle,steer);
    spin -= speed*stepTime/.35;
    accumulator -= stepTime;
  }
  car.position.copy(physics.player.translation());
  car.quaternion.copy(physics.player.rotation());
  for(const [id,body] of physics.props) {
    const mesh=props.get(id);
    mesh.position.copy(body.translation());
    mesh.quaternion.copy(body.rotation());
  }
  if (Math.abs(car.position.z) > 62 || Math.abs(car.position.x) > 62) reset();
  wheels.forEach(({ hub, base }, i) =>
    hub.quaternion
      .copy(turn.setFromAxisAngle(up, i < 2 ? steer * 0.36 : 0))
      .multiply(base)
      .multiply(roll.setFromAxisAngle(right, spin)),
  );
  const dusk=T.MathUtils.smoothstep(-car.position.x,24,41);
  scene.background.copy(daylight).lerp(twilight,dusk);
  scene.fog.color.copy(scene.background);sun.intensity=2.5-dusk*1.35;
  camera.position.copy(
    new T.Vector3(2.7, 3.3, 6.4)
      .applyQuaternion(yaw.setFromAxisAngle(up, car.rotation.y))
      .add(car.position),
  );
  camera.lookAt(
    car.position.clone().add(new T.Vector3(0, 0.7, -1).applyQuaternion(yaw)),
  );
  const w = canvas.clientWidth,
    h = canvas.clientHeight;
  if (
    canvas.width !== Math.floor(w * renderer.getPixelRatio()) ||
    canvas.height !== Math.floor(h * renderer.getPixelRatio())
  ) {
    renderer.setSize(w, h, false);
    camera.aspect = w / h;
    camera.updateProjectionMatrix();
  }
  renderer.render(scene, camera);
  status.textContent =
    selected + " · " + Math.round(Math.abs(speed) * 3.6) + " km/h";
  canvas.dataset.distance = String(
    car.position.distanceTo(new T.Vector3(0, 0, 23)),
  );
  canvas.dataset.spin = String(spin);
  canvas.dataset.paint = String(color);
});
