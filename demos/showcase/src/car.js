// Assemble a car from released Coachworks parts. Each body's mount frames
// come from its released edition, so a part sits where the release put it.
import * as T from "three";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";

// Released material names to look colors. Paint is per car and replaced by the player's choice.
const MATERIALS = {
  Graphite: "#2a323b", Glass: "#34495a", Alloy: "#c9c4b0", Lens: "#ffd27e", Red: "#cf4d3c",
  Steel: "#5a6676", Rubber: "#22262b", Tread: "#2e3338", Leather: "#8b5a43", Canvas: "#3d5a4c",
  Copper: "#c26a3c", Timber: "#b8875a", Enamel: "#ece0c8",
};
export const WHEELS = ["WheelFL", "WheelFR", "WheelRL", "WheelRR"];
export const SLOTS = ["body", "paint", "rim", "tire", "front", "lamp", "wing", "cargo"];
export const SLOT_TITLES = { body: "Body", paint: "Paint", rim: "Wheels", tire: "Tires", front: "Front", lamp: "Lamps", wing: "Wing", cargo: "Roof" };
const EQUIPMENT = { front: "Front", lamp: "Lamp", wing: "Wing", cargo: "Cargo" };

export function createGarage(look, catalog) {
  const loader = new GLTFLoader();
  const cache = new Map();
  const byId = new Map();
  for (const list of Object.values(catalog.parts)) for (const p of list) byId.set(p.id, p);
  for (const b of catalog.bodies) byId.set(b.id, b);

  /** Load a part's geometry once; return a fresh group with factory materials. */
  function load(file) {
    if (!cache.has(file)) {
      cache.set(file, loader.loadAsync(file).then((gltf) => {
        const meshes = [];
        gltf.scene.updateMatrixWorld(true);
        gltf.scene.traverse((o) => {
          if (!o.isMesh) return;
          const g = o.geometry.clone().applyMatrix4(o.matrixWorld);
          const names = [].concat(o.material).map((m) => m.name);
          for (const m of [].concat(o.material)) { for (const v of Object.values(m)) if (v?.isTexture) v.dispose(); m.dispose(); }
          meshes.push({ geometry: g, names, groups: g.groups.slice() });
        });
        return meshes;
      }));
    }
    return cache.get(file);
  }

  async function instance(file, paint) {
    const meshes = await load(file);
    const group = new T.Group();
    for (const { geometry, names } of meshes) {
      const mats = names.map((n) => (n === "BodyPaint" && paint ? paint : look.toon(MATERIALS[n] ?? "#888888", { name: `car/${n}` })));
      const mesh = new T.Mesh(geometry, mats.length === 1 ? mats[0] : mats);
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      group.add(mesh);
    }
    look.outline(group);
    return group;
  }

  /** Distance straight up from the front-left hub to the body's underside (the arch), in m. */
  function archAbove(bodyGroup, hub) {
    const ray = new T.Raycaster(new T.Vector3(hub[0], hub[1], hub[2]), new T.Vector3(0, 1, 0), 0, 3);
    bodyGroup.updateMatrixWorld(true);
    const meshes = [];
    bodyGroup.traverse((o) => { if (o.isMesh && !o.userData.hull) meshes.push(o); });
    // Use the body's own frame: the group sits at the origin while we measure.
    const saved = bodyGroup.matrixWorld.clone();
    bodyGroup.matrixWorld.identity();
    for (const m of meshes) m.matrixWorld.copy(m.matrix);
    const hits = ray.intersectObjects(meshes, false);
    bodyGroup.matrixWorld.copy(saved);
    bodyGroup.updateMatrixWorld(true);
    return hits.length ? hits[0].distance : Infinity;
  }

  /** Build a car: { root, body, paintMaterial, wheels[], mounts{}, bounds, arch, build }. */
  async function assemble(sel) {
    const body = catalog.bodies.find((b) => b.name === sel.body);
    const paint = look.toonUnique(sel.paint, "car/BodyPaint");
    const parts = {
      rim: byId.get(sel.rim), tire: byId.get(sel.tire), front: byId.get(sel.front), lamp: byId.get(sel.lamp),
      wing: byId.get(sel.wing), cargo: byId.get(sel.cargo), axle: byId.get(body.stock.axle),
    };
    const root = new T.Group();
    root.name = "car";
    const chassis = new T.Group();   // takes the lean and squash; wheels stay on the ground
    chassis.name = "chassis";
    root.add(chassis);
    const [bodyMesh, rim, tire, front, lamp, wing, cargo, axle] = await Promise.all([
      instance(body.file, paint), instance(parts.rim.file), instance(parts.tire.file), instance(parts.front.file),
      instance(parts.lamp.file), instance(parts.wing.file), instance(parts.cargo.file), instance(parts.axle.file),
    ]);
    bodyMesh.name = "Body";
    chassis.add(bodyMesh);
    const mounts = { body: bodyMesh };
    const put = (obj, frame, name) => { obj.position.fromArray(frame); obj.name = name; obj.userData.rest = obj.position.clone(); return obj; };
    chassis.add(put(front, body.frames.Front, "Front")); mounts.front = front;
    chassis.add(put(lamp, body.frames.Lamp, "Lamp")); mounts.lamp = lamp;
    chassis.add(put(wing, body.frames.Wing, "Wing")); mounts.wing = wing;
    chassis.add(put(cargo, body.frames.Cargo, "Cargo")); mounts.cargo = cargo;
    root.add(put(axle, body.frames.FrontAxle, "FrontAxle"));
    root.add(put(axle.clone(), body.frames.RearAxle, "RearAxle"));
    const wheels = WHEELS.map((name, i) => {
      const hub = new T.Group();
      put(hub, body.frames[name], name);
      const spin = new T.Group();
      const r = i === 0 ? rim : rim.clone();
      const t = i === 0 ? tire : tire.clone();
      r.name = "Rim"; t.name = "Tire";
      spin.add(r, t);
      hub.add(spin);
      root.add(hub);
      return { hub, spin, rim: r, tire: t, front: i < 2, side: name.endsWith("L") ? -1 : 1 };
    });
    const arch = archAbove(bodyMesh, body.frames.WheelFL);
    const box = new T.Box3().setFromObject(root, true);
    return { root, chassis, body: bodyMesh, bodySpec: body, paintMaterial: paint, wheels, mounts, box, arch, parts, sel: { ...sel } };
  }

  /** Swap one equipment slot or the tires/rims in place. Returns the new objects for animation. */
  async function swap(car, slot, partId) {
    const part = byId.get(partId);
    if (slot === "rim" || slot === "tire") {
      const fresh = await instance(part.file);
      const made = car.wheels.map((w, i) => {
        const obj = i === 0 ? fresh : fresh.clone();
        const old = slot === "rim" ? w.rim : w.tire;
        obj.name = old.name;
        w.spin.add(obj);
        if (slot === "rim") w.rim = obj; else w.tire = obj;
        return { old, obj, parent: w.spin };
      });
      car.parts[slot] = part;
      car.sel[slot] = partId;
      return made;
    }
    const name = EQUIPMENT[slot];
    const fresh = await instance(part.file);
    const old = car.mounts[slot];
    fresh.position.copy(old.userData.rest);
    fresh.name = name;
    fresh.userData.rest = old.userData.rest.clone();
    car.chassis.add(fresh);
    car.mounts[slot] = fresh;
    car.parts[slot] = part;
    car.sel[slot] = partId;
    return [{ old, obj: fresh, parent: car.chassis }];
  }

  // How far the tire's tread reaches straight above the hub, measured on the mesh the way the
  // arch is: the column over the hub center, so a groove there counts as the groove.
  const tops = new Map();
  const probe = new T.MeshBasicMaterial({ side: T.DoubleSide });
  function tireTop(tire) {
    if (!tops.has(tire.id)) {
      tops.set(tire.id, load(tire.file).then((meshes) => {
        const ray = new T.Raycaster(new T.Vector3(0, 3, 0), new T.Vector3(0, -1, 0), 0, 6);
        const hits = ray.intersectObjects(meshes.map(({ geometry }) => new T.Mesh(geometry, probe)), false);
        return hits.length ? 3 - hits[0].distance : tire.dims[1] / 2;
      }));
    }
    return tops.get(tire.id);
  }

  /** Clearance of a tire under this car's arch, in m (negative: it hits). */
  async function clearance(car, tireId) {
    return car.arch - (await tireTop(byId.get(tireId)));
  }

  function preload(files) { return Promise.all(files.map(load)); }

  return { assemble, swap, clearance, byId, load, preload };
}

export function disposeTree(root) {
  root.traverse((o) => { if (o.isMesh && o.geometry && !o.userData.hull) o.geometry.dispose?.(); });
}
