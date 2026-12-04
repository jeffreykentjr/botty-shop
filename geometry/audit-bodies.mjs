// Confirm that the representative shapes in different body design groups differ.
// Paint, vertex ordering, mirroring and whole-car translation do not affect the fingerprint.
import {NodeIO} from '@gltf-transform/core';
import {ALL_EXTENSIONS} from '@gltf-transform/extensions';
import {readFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
const root=new URL('../',import.meta.url),groups=JSON.parse(await readFile(new URL('kits/body-families.json',root)));
const io=new NodeIO().registerExtensions(ALL_EXTENSIONS),seen=new Map();
async function shape(edition){
  const paths=['evidence/cars/','kits/coachworks/editions/','kits/fleet/editions/'];
  let bytes;
  for(const base of paths){
    try{bytes=await readFile(new URL(base+edition+'.glb',root));break;}catch(e){if(e.code!=='ENOENT')throw e;}
  }
  const doc=await io.readBinary(bytes);
  const body=doc.getRoot().listNodes().find(n=>n.getName()==='Body'),points=[];
  body.traverse(node=>{
    const m=node.getWorldMatrix();
    for(const prim of node.getMesh()?.listPrimitives()||[]){
      const pos=prim.getAttribute('POSITION');
      for(let i=0;i<pos.getCount();i++){
        const [x,y,z]=pos.getElement(i,[]);
        points.push([0,1,2].map(k=>Math.round(1e4*(m[k]*x+m[k+4]*y+m[k+8]*z+m[k+12]))));
      }
    }
  });
  const signature=sign=>{
    const p=points.map(([x,y,z])=>[sign*x,y,z]),lo=[0,1,2].map(k=>Math.min(...p.map(v=>v[k])));
    return [...new Set(p.map(v=>v.map((x,k)=>x-lo[k]).join(',')))].sort().join('|');
  };
  return createHash('sha256').update([signature(1),signature(-1)].sort()[0]).digest('hex');
}
for(const [family,designs] of Object.entries(groups)){
  for(const [name,editions] of Object.entries(designs)){
    const hash=await shape(editions[0]);
    if(seen.has(hash))throw Error('Duplicated body geometry: '+name+' / '+seen.get(hash));
    seen.set(hash,name);
  }
  console.log(family,Object.keys(designs).length);
}
console.log(seen.size+' distinct representative body geometries.');
