// A deliberately narrow rigid-car adapter. glTF Transform owns the file format.
import { measure } from "./measure.mjs";
import { createHash } from 'node:crypto';
import { readFile, realpath, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { Document, Logger, NodeIO, PropertyType } from '@gltf-transform/core';
import { ALL_EXTENSIONS } from '@gltf-transform/extensions';
import { copyToDocument, dedup, unpartition } from '@gltf-transform/functions';

import {validateBytes, version as validatorVersion} from 'gltf-validator';

const hash = bytes => createHash('sha256').update(bytes).digest('hex');
const root = await realpath(process.cwd());
class ProjectIO extends NodeIO {
  files = new Map();
  async readURI(uri, type) {
    const file = await realpath(uri);
    const local = path.relative(root, file);
    if (local.startsWith('..' + path.sep) || local === '..' || path.isAbsolute(local))
      throw Error('Asset dependency outside project: ' + uri);
    const bytes = await readFile(file);
    this.files.set(local, hash(bytes));
    return type === 'text' ? bytes.toString('utf8') : bytes;
  }
}
const quiet = new Logger(Logger.Verbosity.SILENT);
const supported = ALL_EXTENSIONS.filter(x => x.EXTENSION_NAME.startsWith('KHR_materials_')
  || x.EXTENSION_NAME === 'KHR_texture_transform');
const allowed = new Set(supported.map(x => x.EXTENSION_NAME));

async function load(file) {
  const io = new ProjectIO().registerExtensions(supported).setLogger(quiet);
  const source = await io.readAsJSON(file);
  for (const ext of source.json.extensionsUsed || [])
    if (!allowed.has(ext)) throw Error('Unsupported extension: ' + ext);
  const doc = await io.readJSON(source);
  const scenes = doc.getRoot().listScenes();
  const scene = doc.getRoot().getDefaultScene() || (scenes.length === 1 && scenes[0]);
  if (!scene) throw Error('Expected an unambiguous default scene: ' + file);
  const nodes = [];
  scene.traverse(node => nodes.push(node));
  const files = Object.fromEntries([...io.files].sort(([a],[b]) => a < b ? -1 : a > b ? 1 : 0));
  return { doc, scene, nodes, files };
}

function rigid(doc, selected) {
  if (doc.getRoot().listAnimations().length) throw Error('Animated source needs a prepared rigid export');
  let meshes = 0;
  selected.traverse(node => {
    if (node.getSkin() || node.getCamera()) throw Error('Expected rigid vehicle geometry');
    const mesh = node.getMesh();
    if (mesh) {
      meshes++;
      if (mesh.listPrimitives().some(p => p.listTargets().length))
        throw Error('Morph targets need a prepared rigid export');
    }
  });
  if (!meshes) throw Error('Selected part has no geometry');
}

async function run(request) {
  if (request.measure) {
    const bytes = await readFile(request.measure);
    const io = new NodeIO().registerExtensions(supported);
    return {sha256:hash(bytes), occurrences:measure(await io.readBinary(bytes))};
  }
  if (request.inspect) {
    const input = await load(request.inspect);
    return { files:input.files, nodes:input.nodes.map(n => n.getName()),
      materials:input.doc.getRoot().listMaterials().map(m => m.getName()) };
  }
  const output = new Document().setLogger(quiet);
  const scene = output.createScene('Botty Shop');
  output.getRoot().setDefaultScene(scene);
  const sources = new Map();
  const partBindings = {};
  for (const [role, use] of Object.entries(request.slots)) {
    const part = use.part;
    if (!sources.has(part.source.file)) sources.set(part.source.file, await load(part.source.file));
    const input = sources.get(part.source.file);
    // Bind a claimed revision to its selected source bytes and dependency closure.
    partBindings[use.id ?? role] = hash(JSON.stringify([
      part.kind, part.forward ?? "-Z", part.source.type, part.source.node ?? null,
      Object.entries(input.files).sort(([a],[b]) => a < b ? -1 : a > b ? 1 : 0),
    ]));
    const matches = part.source.type === 'whole' ? input.scene.listChildren()
      : input.nodes.filter(n => n.getName() === part.source.node);
    if (!matches.length || (part.source.type === 'subtree' && matches.length !== 1))
      throw Error(role + ': unresolved or ambiguous part source');
    const multiple = matches.length > 1;
    const parent = multiple ? output.createNode(role) : scene;
    if (multiple) scene.addChild(parent);
    for (const item of matches) {
      rigid(input.doc, item);
      for (const ext of input.doc.getRoot().listExtensionsUsed()) output.createExtension(ext.constructor);
      const copy = copyToDocument(output, input.doc, [item]).get(item);
      const world = item.getWorldMatrix();
      // Left-multiply by a chassis-space half turn, including the supplier pivot.
      if (part.forward === '+Z') {
        for (const i of [0,2,4,6,8,10,12,14]) world[i] = -world[i];
      }
      copy.setMatrix(world);
      if (copy.getMatrix().some((v,i) => !Number.isFinite(v) || Math.abs(v-world[i]) > 1e-6 * Math.max(1, Math.abs(world[i]))))
        throw Error(role + ': inherited shear cannot be flattened to a rigid mount; bake the transform in the authoring source');
      parent.addChild(copy);
      if (!multiple) copy.setName(role);
    }
    const mount = multiple ? parent : scene.listChildren().at(-1);
    for (const frame of [...(use.frames || [])].reverse()) {
      const parent = output.createNode().setTranslation(frame.translation_m).setRotation(frame.rotation_xyzw);
      scene.addChild(parent);
      parent.addChild(mount);
      const composed = mount.getWorldMatrix();
      scene.addChild(mount);
      mount.setMatrix(composed);
      parent.dispose();
    }
    if (use.mount_m) mount.setTranslation(use.mount_m);
  }
  // Independent named paint roles must survive even if the underlying swatches match.
  await output.transform(
    dedup({propertyTypes:[PropertyType.ACCESSOR, PropertyType.TEXTURE]}),
    dedup({propertyTypes:[PropertyType.MATERIAL], keepUniqueNames:true}),
    dedup({propertyTypes:[PropertyType.MESH, PropertyType.SKIN]}),
    unpartition(),
  );
  if (request.finish?.roles?.length) {
    for (const role of request.finish.roles) {
      const occurrence=scene.listChildren().find(n=>n.getName()===role);
      if (!occurrence) throw Error('Unknown finish occurrence: '+role);
      let found=false;
      occurrence.traverse(node=>{
        const mesh=node.getMesh();
        if(!mesh || !mesh.listPrimitives().some(p=>p.getMaterial()?.getName()===request.finish.material))return;
        const local=output.createMesh(mesh.getName());
        for(const source of mesh.listPrimitives()){
          const primitive=source.clone(), material=source.getMaterial();
          if(material?.getName()===request.finish.material){
            primitive.setMaterial(material.clone().setBaseColorFactor(request.finish.rgba));
            found=true;
          }
          local.addPrimitive(primitive);
        }
        node.setMesh(local);
      });
      if(!found) throw Error('Livery target absent at '+role+': '+request.finish.material);
    }
  } else if (request.finish) {
    const matches = output.getRoot().listMaterials().filter(m => m.getName() === request.finish.material);
    if (!matches.length) throw Error('Livery target absent: ' + request.finish.material);
    for (const material of matches) material.setBaseColorFactor(request.finish.rgba);
  }
  const io = new NodeIO().registerExtensions(supported).setLogger(quiet);
  const bytes = await io.writeBinary(output);
  await io.readBinary(bytes); // A GLB with unresolved external resources fails here.
  const report = await validateBytes(bytes, {format:'glb',writeTimestamp:false});
  if (report.issues.numErrors) {
    const details = report.issues.messages.filter(m => m.severity === 0)
      .map(m => m.pointer + ' ' + m.message).join('; ');
    throw Error('Invalid delivery GLB: ' + details);
  }
  const validation = {tool:'Khronos glTF Validator', version:validatorVersion(),
    errors:report.issues.numErrors, warnings:report.issues.numWarnings};
  await writeFile(process.argv[2], bytes);
  // Compare the actual exported subtree in its local frame. The occurrence transform
  // is a separate dependency, so a hub movement cannot invalidate a local mesh reading.
  const signatures = {};
  for (const node of scene.listChildren()) {
    const isolated = new Document().setLogger(quiet);
    for (const ext of output.getRoot().listExtensionsUsed()) isolated.createExtension(ext.constructor);
    const clone = copyToDocument(isolated, output, [node]).get(node);
    clone.setTranslation([0,0,0]).setRotation([0,0,0,1]).setScale([1,1,1]).setName('Part');
    isolated.createScene('Local').addChild(clone);
    await isolated.transform(unpartition());
    signatures['part:' + node.getName()] = hash(await io.writeBinary(isolated));
    signatures['mount:' + node.getName()] = hash(JSON.stringify(node.getMatrix()));
  }
  signatures.export = hash(bytes);
  const dependencies = Object.assign({}, ...[...sources.values()].map(s => s.files));
  return { sha256:hash(bytes), bytes:bytes.length, validation, dependencies, signatures, part_bindings:partBindings };
}

try {
  const chunks = [];
  for await (const chunk of process.stdin) chunks.push(chunk);
  console.log(JSON.stringify(await run(JSON.parse(Buffer.concat(chunks)))));
} catch (error) {
  console.error(error.message); process.exitCode = 1;
}
