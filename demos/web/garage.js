import * as T from "three";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";

const $ = id => document.getElementById(id);
const catalog = await (await fetch("/catalog")).json();
const editions = Object.keys(catalog);
const params = new URLSearchParams(location.search);
const canvas = document.querySelector("canvas");
const renderer = new T.WebGLRenderer({canvas, antialias:true});
renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
const camera = new T.PerspectiveCamera(36, 1, 0.01, 150);
const orbit = new OrbitControls(camera, canvas);
orbit.enablePan = false;
orbit.minDistance = 1; orbit.maxDistance = 24;
const scene = new T.Scene();
scene.background = new T.Color(0xeae7dc);
const light = new T.DirectionalLight(0xffefdc, 2.6);
light.position.set(-4, 8, -5);
scene.add(new T.HemisphereLight(0xffffff, 0xa8a396, 2), light);
const loader = new GLTFLoader();
const models = new T.Group();
scene.add(models);
let generation = 0;
let trial=params.get("trial");
const library=await (await fetch("/library")).json();
function explode() {
  const amount=Number($("spread").value)/100;
  for(const model of models.children)for(const child of model.children){
    if(!child.userData.rest)continue;
    child.position.copy(child.userData.rest).addScaledVector(child.userData.direction,amount*1.1);
  }
}
$("spread").oninput=explode;

function options(id, entries, selected) {
  $(id).replaceChildren(...entries.map(([value,label]) => new Option(label, value)));
  if (entries.some(([value]) => value === selected)) $(id).value = selected;
}
function title(value) {
  return value.split("-").map(s => s[0].toUpperCase()+s.slice(1)).join(" ");
}
function dispose(model) {
  const resources = new Set();
  model.traverse(n => {
    if (!n.isMesh) return;
    resources.add(n.geometry);
    for (const m of [].concat(n.material)) {
      resources.add(m);
      for (const value of Object.values(m)) if(value?.isTexture) resources.add(value);
    }
  });
  resources.forEach(r=>r.dispose());
}
function href(edition, part, compare) {
  const q = new URLSearchParams({edition});
  if (part) q.set("part",part);
  if (compare) q.set("compare",compare);
  return "/garage?"+q;
}
async function show() {
  const current = ++generation;
  const ed = $("edition").value, part = $("part").value, compare = $("compare").value;
  if(!library.designs[ed] || !library.parts[trial] || library.parts[trial].kind==="body") trial=null;
  history.replaceState(null,"",href(ed,part,compare)+(trial?"&trial="+encodeURIComponent(trial):""));
  $("drive").href = "/?"+new URLSearchParams({edition:ed});
  const partId = catalog[ed].parts[part];
  $("uses").replaceChildren();
  for (const e of Object.values(catalog)) {
    for (const [role,id] of Object.entries(e.parts)) {
      if (!partId || id !== partId) continue;
      const li = document.createElement("li"), a = document.createElement("a");
      a.href = href(e.edition,role,""); a.textContent = title(e.edition)+" · "+role;
      li.append(a); $("uses").append(li);
    }
  }
  if (!part) $("uses").textContent = "Select a fitted part to see its other installations.";
  const names = compare ? [ed,compare] : [ed];
  const [cars,sample] = await Promise.all([
    Promise.all(names.map(n=>loader.loadAsync("/car/"+encodeURIComponent(n)))),
    trial?loader.loadAsync("/part/"+encodeURIComponent(trial)):null,
  ]);
  if(current!==generation) {cars.forEach(a=>dispose(a.scene));if(sample)dispose(sample.scene);return;}
  models.children.slice().forEach(c=>{models.remove(c);dispose(c);});
  for(const [i,asset] of cars.entries()){
    const model=asset.scene;
    const swaps=[];
    for(const child of [...model.children]){
      const selected=catalog[names[i]].parts[child.name],kind=library.parts[selected]?.kind;
      let mounted=child;
      if(i===0 && sample && kind===library.parts[trial].kind){
        mounted=sample.scene.clone(true);mounted.name=child.name;
        mounted.position.copy(child.position);mounted.quaternion.copy(child.quaternion);mounted.scale.copy(child.scale);
        model.remove(child);dispose(child);model.add(mounted);swaps.push(child.name);
      }
      mounted.userData.rest=mounted.position.clone();
      const center=new T.Box3().setFromObject(mounted).getCenter(new T.Vector3());
      mounted.userData.direction=mounted.name==="Body"?new T.Vector3():center.sub(new T.Vector3(0,.58,0)).normalize();
    }
    if(i===0){
      $("trial").hidden=!trial;
      $("drive").textContent=trial?"Drive released edition":"Test drive";
      $("trial").textContent=trial?"Trial fitting · "+trial+" · To build this selection: "+swaps.map(r=>"--set "+r+"="+trial).join(" "):"";
    }
    if(part) {
      for (const child of model.children) child.visible=child.name===part;
    }
    model.position.x = compare ? (i===0?1.8:-1.8) : 0;
    models.add(model);
  }
  $("caption").textContent = names.map(n=>title(n)+(part?" · "+(catalog[n].parts[part]??"position absent"):"")).join("   /   ");
  explode();
  models.updateMatrixWorld(true);
  const bounds=new T.Box3().makeEmpty();
  for(const car of models.children)for(const child of car.children)if(child.visible)bounds.expandByObject(child,true);
  const center=bounds.getCenter(new T.Vector3());
  const view=new T.Vector3(compare?.28:.72,.52,-1).normalize();
  const horizontal=new T.Vector3().crossVectors(camera.up,view).normalize();
  const vertical=new T.Vector3().crossVectors(view,horizontal);
  const tangent=Math.tan(T.MathUtils.degToRad(camera.fov/2));
  const aspect=canvas.clientWidth/Math.max(canvas.clientHeight,1);
  let distance=1.1;
  for(const x of [bounds.min.x,bounds.max.x])for(const y of [bounds.min.y,bounds.max.y])for(const z of [bounds.min.z,bounds.max.z]){
    const offset=new T.Vector3(x,y,z).sub(center);
    const projected=Math.max(Math.abs(offset.dot(horizontal))/aspect,Math.abs(offset.dot(vertical)));
    distance=Math.max(distance,offset.dot(view)+projected/tangent*1.12);
  }
  camera.position.copy(center).addScaledVector(view,distance);
  orbit.target.copy(center);orbit.update();
  canvas.dataset.edition=ed;
  canvas.dataset.digest=catalog[ed].digest;
}
function updateParts(selected) {
  const e=$("edition").value;
  options("compare",[["","Single edition"],...editions.filter(n=>n!==e).map(n=>[n,title(n)])],$("compare").value||params.get("compare"));
  options("part",[["","Complete car"],...Object.entries(catalog[e].parts).map(([r,id])=>[r,r+" · "+id])],selected);
  show().catch(err=>{$("caption").textContent=err.message;});
}
function updateEditions(selected) {
  options("edition",editions.filter(n=>!$("family").value||catalog[n].family===$("family").value).map(n=>[n,title(n)]),selected);
  updateParts(params.get("part"));
}
options("family",[["","All families"],...[...new Set(Object.values(catalog).map(e=>e.family))].sort().map(f=>[f,f])],"");
$("family").onchange=()=>updateEditions($("edition").value);
$("edition").onchange=()=>updateParts($("part").value);
$("part").onchange=$("compare").onchange=()=>show().catch(err=>{$("caption").textContent=err.message;});
updateEditions(params.get("edition")||"rally-v2");
new ResizeObserver(()=>{const w=canvas.clientWidth,h=canvas.clientHeight;renderer.setSize(w,h,false);camera.aspect=w/h;camera.updateProjectionMatrix();}).observe(canvas);
renderer.setAnimationLoop(()=>renderer.render(scene,camera));
