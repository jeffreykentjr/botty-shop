import * as THREE from "three";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";
import { RoomEnvironment } from "three/addons/environments/RoomEnvironment.js";

const names = ["street-v1", "rally-v1", "rally-v2", "rally-offset"];
const wheelNames = ["WheelFL", "WheelFR", "WheelRL", "WheelRR"];
const width = 720;
const height = 455;
const round = n => Number(n.toFixed(6));
const vec = v => v.toArray().map(round);
function requireFact(condition, message) {
  if (!condition) throw new Error(message);
}

const renderer = new THREE.WebGLRenderer({ antialias: true, preserveDrawingBuffer: true });
renderer.setSize(width, height, false);
renderer.shadowMap.enabled = true;
renderer.shadowMap.type = THREE.PCFSoftShadowMap;
renderer.toneMapping = THREE.ACESFilmicToneMapping;
renderer.toneMappingExposure = 1.04;
const gl = renderer.getContext();
const driver = gl.getExtension("WEBGL_debug_renderer_info");
const scene = new THREE.Scene();
scene.background = new THREE.Color(0xeae9e3);
scene.fog = new THREE.FogExp2(0xeae9e3, 0.038);
const environment = new RoomEnvironment();
const pmrem = new THREE.PMREMGenerator(renderer);
const filtered = pmrem.fromScene(environment, 0.035);
scene.environment = filtered.texture;
scene.environmentIntensity = 0.85;
pmrem.dispose();
environment.dispose();

const light = new THREE.DirectionalLight(0xfff2d9, 3.1);
light.position.set(-4, 8, -5);
light.castShadow = true;
Object.assign(light.shadow.camera, { left: -5, right: 5, top: 5, bottom: -5, near: 0.1, far: 24 });
light.shadow.camera.updateProjectionMatrix();
light.shadow.mapSize.set(2048, 2048);
light.shadow.bias = -0.0002;
light.shadow.normalBias = 0.012;
scene.add(light, new THREE.HemisphereLight(0xf3f6ff, 0x777875, 1.0));
const floor = new THREE.Mesh(new THREE.PlaneGeometry(140, 140), new THREE.MeshStandardMaterial({
  color: 0xdedbd1, roughness: 0.94
}));
floor.rotation.x = -Math.PI / 2;
floor.receiveShadow = true;
scene.add(floor);
const display = new THREE.Group();
scene.add(display);

function fixedCamera(eye, target, horizontal) {
  const halfHeight = horizontal * height / width / 2;
  const camera = new THREE.OrthographicCamera(-horizontal/2, horizontal/2, halfHeight, -halfHeight, 0.1, 150);
  camera.position.fromArray(eye);
  camera.lookAt(...target);
  camera.updateMatrixWorld(true);
  return camera;
}
const camera = fixedCamera([-5.6, 3.0, -6.7], [0, 0.68, 0], 5.4);
const topCamera = fixedCamera([0, 9, 0], [0, 0, 0], 7.8);
topCamera.up.set(0, 0, -1);
topCamera.lookAt(0, 0, 0);
topCamera.updateMatrixWorld(true);
const models = {};
const loader = new GLTFLoader();
for (const name of names) {
  const { scene: root } = await loader.loadAsync("/" + name + ".glb");
  root.traverse(node => {
    if (!node.isMesh) return;
    node.castShadow = true;
    node.receiveShadow = true;
  });
  models[name] = root;
}

function node(root, name) {
  const result = root.getObjectByName(name);
  requireFact(result, "Missing node: " + name);
  return result;
}
function worldCenter(n) { return n.getWorldPosition(new THREE.Vector3()); }
function bounds(n) {
  n.updateWorldMatrix(true, true);
  return new THREE.Box3().setFromObject(n, true);
}
function materials(root) {
  const all = [];
  root.traverse(o => { if (o.isMesh) all.push(...[].concat(o.material)); });
  return all;
}
function bodyGeometry(root) {
  const geometry = [];
  node(root, "Body").traverse(o => { if (o.isMesh) geometry.push(o.geometry); });
  return geometry;
}
function getPaint(root) {
  const paints = [...new Set(materials(root).filter(m => m.name === "BodyPaint"))];
  requireFact(paints.length === 1, "Expected one shared BodyPaint material");
  return paints[0];
}
function setDisplay(root) {
  display.clear();
  display.add(root);
  scene.updateMatrixWorld(true);
}
function draw(root, selectedCamera = camera) {
  setDisplay(root);
  renderer.render(scene, selectedCamera);
}
function screenshot(root, selectedCamera) {
  draw(root, selectedCamera);
  return renderer.domElement.toDataURL();
}
function pixels(root) {
  draw(root);
  const buffer = new Uint8Array(width * height * 4);
  gl.readPixels(0, 0, width, height, gl.RGBA, gl.UNSIGNED_BYTE, buffer);
  return buffer;
}
function differentPixels(a, b) {
  let changed = 0;
  for (let i = 0; i < a.length; i += 4) {
    if (Math.max(Math.abs(a[i]-b[i]), Math.abs(a[i+1]-b[i+1]), Math.abs(a[i+2]-b[i+2])) > 2) changed++;
  }
  return changed;
}
function measure(root) {
  setDisplay(root);
  const box = bounds(root);
  const centers = {};
  const centerErrors = {};
  for (const name of wheelNames) {
    const wheel = node(root, name);
    const center = worldCenter(wheel);
    centers[name] = vec(center);
    centerErrors[name] = round(bounds(wheel).getCenter(new THREE.Vector3()).distanceTo(center));
  }
  requireFact(centers.WheelFL[0] < centers.WheelFR[0], "Left/right wheels reversed");
  requireFact(centers.WheelFL[2] < centers.WheelRL[2], "Front axle must precede rear on -Z");
  const children = root.children.map(o=>o.name);
  requireFact(children.length === 6 && ["Body","Front",...wheelNames].every(n => children.includes(n)), "Unexpected rigid hierarchy");
  requireFact(Object.values(centerErrors).every(v => v < 0.0001), "A wheel mesh is off its local spin center");
  requireFact(bounds(node(root,"Front")).getCenter(new THREE.Vector3()).z < bounds(node(root,"Body")).getCenter(new THREE.Vector3()).z, "Front part is not at nose");
  return {
    sceneChildren: children,
    bodyPaintSRGB: "#" + getPaint(root).color.getHexString(),
    aabbMin: vec(box.min), aabbMax: vec(box.max), dimensionsXYZ: vec(box.getSize(new THREE.Vector3())),
    wheelCenters: centers, wheelBoundsCenterToPivotMetres: centerErrors,
    frontPartWorldCenter: vec(bounds(node(root,"Front")).getCenter(new THREE.Vector3())),
    bodyPartWorldCenter: vec(bounds(node(root,"Body")).getCenter(new THREE.Vector3()))
  };
}

const measurements = {};
for (const name of names) measurements[name] = measure(models[name]);
floor.position.y = Math.min(...names.map(name => measurements[name].aabbMin[1])) - 0.012;

// A normal scene clone shares materials. Isolate ONE paint material for this instance;
// retaining the other references also retains the per-part authored trim.
const source = models["street-v1"];
const edited = source.clone(true), sibling = source.clone(true);
const shared = getPaint(source);
requireFact(getPaint(edited) === shared && getPaint(sibling) === shared, "Clone/material sharing changed");
const previous = pixels(edited), siblingBefore = pixels(sibling);
const localPaint = shared.clone();
localPaint.color.set("#dd347f");
const uneditedMeshMaterials = materials(edited).filter(m => m !== shared);
edited.traverse(m => {
  if (!m.isMesh) return;
  if (Array.isArray(m.material)) m.material = m.material.map(v => v === shared ? localPaint : v);
  else if (m.material === shared) m.material = localPaint;
});
const editedBodyGeometry = bodyGeometry(edited), siblingBodyGeometry = bodyGeometry(sibling);
const paintProbe = {
  instanceBefore: "#" + shared.color.getHexString(), instanceAfter: "#" + getPaint(edited).color.getHexString(),
  siblingAfter: "#" + getPaint(sibling).color.getHexString(),
  sharedBodyPrimitives: editedBodyGeometry.length,
  sharesGeometry: editedBodyGeometry.length > 0 && editedBodyGeometry.length === siblingBodyGeometry.length &&
    editedBodyGeometry.every((g,i) => siblingBodyGeometry[i] === g),
  otherMaterialsPreserved: uneditedMeshMaterials.every(m => materials(edited).includes(m)),
  editedChangedPixels: differentPixels(previous, pixels(edited)),
  siblingChangedPixels: differentPixels(siblingBefore, pixels(sibling))
};
requireFact(paintProbe.editedChangedPixels > 50 && paintProbe.siblingChangedPixels === 0 &&
  getPaint(sibling) === shared && paintProbe.sharesGeometry && paintProbe.otherMaterialsPreserved, "Instance paint isolation failed");

function steerAndSpin(root) {
  const car = root.clone(true);
  const initialPixels = pixels(car);
  const fl = node(car, "WheelFL"), rear = node(car, "WheelRL");
  const beforePivot = worldCenter(fl), beforeRearAxle = new THREE.Vector3(1,0,0).transformDirection(rear.matrixWorld);
  const beforeAxle = new THREE.Vector3(1,0,0).transformDirection(fl.matrixWorld);
  const rearRadialBefore = new THREE.Vector3(0,1,0).transformDirection(rear.matrixWorld);
  // Follow an actual outer tire vertex for a world-space movement witness.
  let maxRadius = -1, trackedPoint;
  fl.traverse(o => {
    if (!o.isMesh) return;
    const positions = o.geometry.getAttribute("position");
    for (let i=0; i<positions.count; i++) {
      const local = fl.worldToLocal(o.localToWorld(new THREE.Vector3().fromBufferAttribute(positions,i)));
      const r = local.y**2 + local.z**2;
      if (r>maxRadius) { maxRadius=r; trackedPoint=local.clone(); }
    }
  });
  requireFact(trackedPoint, "Wheel has no mesh vertices");
  const pointBefore = fl.localToWorld(trackedPoint.clone());
  const steer = new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0,1,0), THREE.MathUtils.degToRad(23));
  const spin = new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(1,0,0), THREE.MathUtils.degToRad(55));
  for (const name of wheelNames) {
    const wheel = node(car, name);
    wheel.quaternion.multiply(spin);
    if (name === "WheelFL" || name === "WheelFR") wheel.quaternion.premultiply(steer);
  }
  car.updateWorldMatrix(true,true);
  const afterAxle = new THREE.Vector3(1,0,0).transformDirection(fl.matrixWorld);
  const angle = (a,b) => round(THREE.MathUtils.radToDeg(a.angleTo(b)));
  const result = {
    appliedSpinDeg: 55, intendedFrontSteerDeg: 23,
    measuredFrontAxleTurnDeg: angle(beforeAxle, afterAxle),
    measuredRearSpinDeg: angle(rearRadialBefore, new THREE.Vector3(0,1,0).transformDirection(rear.matrixWorld)),
    measuredRearAxleTurnDeg: angle(beforeRearAxle, new THREE.Vector3(1,0,0).transformDirection(rear.matrixWorld)),
    frontPivotDriftMetres: round(worldCenter(fl).distanceTo(beforePivot)),
    witnessLocal: vec(trackedPoint), witnessWorldBefore: vec(pointBefore),
    witnessWorldAfter: vec(fl.localToWorld(trackedPoint.clone())),
    witnessTravelMetres: round(fl.localToWorld(trackedPoint.clone()).distanceTo(pointBefore)),
    changedPixels: differentPixels(initialPixels,pixels(car))
  };
  requireFact(Math.abs(result.measuredFrontAxleTurnDeg-23)<0.001 && result.measuredRearAxleTurnDeg<0.001 &&
    Math.abs(result.measuredRearSpinDeg-55)<0.001 && result.frontPivotDriftMetres<0.00001 && result.witnessTravelMetres>0.05 && result.changedPixels>50, "Wheel probe failed");
  return result;
}
const wheelProbes = Object.fromEntries(names.map(name => [name,steerAndSpin(models[name])]));
const base = measurements["rally-v2"], moved = measurements["rally-offset"];
const frontLeftDelta = base.wheelCenters.WheelFL.map((v,i) => round(moved.wheelCenters.WheelFL[i] - v));
requireFact(Math.abs(frontLeftDelta[0]+0.55)<0.0001 && !frontLeftDelta[1] && !frontLeftDelta[2], "Expected 0.55 m FL displacement");

window.report = {
  threeRevision: THREE.REVISION, glVersion: gl.getParameter(gl.VERSION),
  graphics: driver ? gl.getParameter(driver.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER),
  units: "metres", axes: "+Y up, -Z forward, -X left", camera: { eye: vec(camera.position), target: [0,.68,0], horizontal: 5.4 },
  viewport: [width,height], measurements, paintProbe, wheelProbes, frontLeftDelta,
  renderChangedPixels: {
    streetVsRallyV1: differentPixels(pixels(models["street-v1"]),pixels(models["rally-v1"])),
    rallyV1VsV2: differentPixels(pixels(models["rally-v1"]),pixels(models["rally-v2"])),
    rallyV2VsOffset: differentPixels(pixels(models["rally-v2"]),pixels(models["rally-offset"]))
  }
};
window.plate = async (left,right,view) => {
  const inputs = [left,right];
  const figures = document.querySelectorAll("figure");
  for (const [i,item] of inputs.entries()) {
    const figure = figures[i];
    const img = figure.querySelector("img");
    img.src = screenshot(item.id === "isolated" ? edited : models[item.id], view === "top" ? topCamera : camera);
    await img.decode();
    figure.querySelector("h2").textContent = item.name;
    figure.querySelector("p").textContent = item.caption;
  }
};
