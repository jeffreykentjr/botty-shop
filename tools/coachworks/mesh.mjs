// Build rigid, metre-scale interchange geometry from the workshop drawings.
import * as T from '../../demos/web/node_modules/three/build/three.module.js';
import {Document,NodeIO} from '../../geometry/node_modules/@gltf-transform/core/dist/index.js';
import {createHash} from 'node:crypto';
export const tau = 2*Math.PI;
export const palette = {
  Graphite:0x26303b, Rubber:0x202327, Tread:0x35393d, Alloy:0xc7c5b5,
  Steel:0x576474, Copper:0xcd794e, Lens:0xffcf7d, Glass:0x324d60,
  Canvas:0x517568, Leather:0x8b5a43, Timber:0xc59863, Enamel:0xf3dcc0,
  Red:0xdb5846, BodyPaint:0x488477,
};
export class Drawing {
  constructor(){this.surfaces=new Map();}
  put(material,geom,pos=[0,0,0],rot=[0,0,0]){
    geom.rotateX(rot[0]);geom.rotateY(rot[1]);geom.rotateZ(rot[2]);geom.translate(...pos);
    if(geom.index)geom=geom.toNonIndexed();
    if(!this.surfaces.has(material))this.surfaces.set(material, {positions:[],normals:[]});
    const out=this.surfaces.get(material);
    out.positions.push(...geom.attributes.position.array);
    out.normals.push(...geom.attributes.normal.array);
  }
  box(m, p, size, rot){this.put(m,new T.BoxGeometry(...size),p,rot);}
  rod(m,a,b,r,steps=8,r2=r){
    const start=new T.Vector3(...a),end=new T.Vector3(...b),d=end.clone().sub(start);
    const geo=new T.CylinderGeometry(r2,r,d.length(),steps,1);
    geo.applyQuaternion(new T.Quaternion().setFromUnitVectors(new T.Vector3(0,1,0),d.normalize()));
    this.put(m,geo,start.add(end).multiplyScalar(.5).toArray());
  }
  // Surface of revolution around the wheel axis. Each profile entry is [axial distance, radius].
  ring(m,profile,count=32){
    const vertices=[];
    const point=([x,r],i)=>[x,r*Math.cos(tau*i/count),r*Math.sin(tau*i/count)];
    for(let j=0;j<profile.length;j++)for(let i=0;i<count;i++){
      const k=(j+1)%profile.length,a=point(profile[j],i),b=point(profile[j],i+1),c=point(profile[k],i+1),d=point(profile[k],i);
      vertices.push(...a,...b,...c,...a,...c,...d);
    }
    const geo=new T.BufferGeometry();
    geo.setAttribute('position',new T.Float32BufferAttribute(vertices,3));geo.computeVertexNormals();this.put(m,geo);
  }
  // Side elevation drawn in [longitudinal z, vertical y], extruded across width.
  profile(m,outline,width,x=0){
    const shape=new T.Shape(outline.map(([z,y])=>new T.Vector2(-z,y)));
    const geo=new T.ExtrudeGeometry(shape,{depth:width,bevelEnabled:false});
    geo.translate(0,0,-width/2);geo.rotateY(Math.PI/2);this.put(m,geo,[x,0,0]);
  }
  async write(id,path){
    const doc=new Document(),buf=doc.createBuffer(),mesh=doc.createMesh(id),box=new T.Box3();
    doc.createScene('Workshop').addChild(doc.createNode(id).setMesh(mesh));
    for(const [name,s] of this.surfaces){
      const color=new T.Color(name==='BodyPaint' && this.paint ? this.paint : palette[name]);
      const material=doc.createMaterial(name).setBaseColorFactor([...color.toArray(),1])
        .setRoughnessFactor(name==='Glass'?.18:.7).setMetallicFactor(['Alloy','Steel','Copper'].includes(name)?.55:0);
      const attr=array=>doc.createAccessor().setType('VEC3').setArray(new Float32Array(array)).setBuffer(buf);
      // Index complete position/normal pairs to keep the optional kit compact.
      const coords=[],normals=[],index=[],seen=new Map();
      for(let i=0;i<s.positions.length;i+=3){
        const p=s.positions.slice(i,i+3),n=s.normals.slice(i,i+3),k=[...p,...n].join(',');
        if(!seen.has(k)){seen.set(k,coords.length/3);coords.push(...p);normals.push(...n);box.expandByPoint(new T.Vector3(...p));}
        index.push(seen.get(k));
      }
      mesh.addPrimitive(doc.createPrimitive().setMaterial(material).setAttribute('POSITION',attr(coords)).setAttribute('NORMAL',attr(normals))
        .setIndices(doc.createAccessor().setType('SCALAR').setArray(Uint16Array.from(index)).setBuffer(buf)));
    }
    const io=new NodeIO(),bytes=await io.writeBinary(doc);
    const {writeFile}=await import('node:fs/promises');await writeFile(path,bytes);
    return {sha256:createHash('sha256').update(bytes).digest('hex'),dimensions_m:box.getSize(new T.Vector3()).toArray().map(n=>+n.toFixed(5))};
  }
}
