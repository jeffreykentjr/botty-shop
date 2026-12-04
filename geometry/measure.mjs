// Measure each fitted occurrence in chassis coordinates from the delivered GLB.
export function measure(doc) {
  const result = {};
  const scene = doc.getRoot().getDefaultScene() ?? doc.getRoot().listScenes()[0];
  for (const root of scene.listChildren()) {
    const frame = root.getWorldMatrix();
    const pivot = frame.slice(12,15);
    let radius = 0, halfWidth = 0, points = 0;
    const lo = [Infinity,Infinity,Infinity], hi = [-Infinity,-Infinity,-Infinity];
    root.traverse(node=>{
      const m=node.getWorldMatrix();
      for (const prim of node.getMesh()?.listPrimitives() ?? []) {
        const pos=prim.getAttribute("POSITION");
        if (!pos) continue;
        const v=[0,0,0];
        for(let i=0;i<pos.getCount();i++){
          pos.getElement(i,v);
          const xyz=pivot.map((_,k)=>m[k]*v[0]+m[k+4]*v[1]+m[k+8]*v[2]+m[k+12]);
          for(let k=0;k<3;k++){lo[k]=Math.min(lo[k],xyz[k]);hi[k]=Math.max(hi[k],xyz[k]);}
          radius=Math.max(radius,Math.hypot(xyz[1]-pivot[1],xyz[2]-pivot[2]));
          halfWidth=Math.max(halfWidth,Math.abs(xyz[0]-pivot[0]));
          points++;
        }
      }
    });
    if(!points) throw Error("Empty occurrence: "+root.getName());
    const axis=frame.slice(0,3);
    const norm=Math.hypot(...axis);
    result[root.getName()]={pivot_m:pivot,axis:axis.map(x=>x/norm),radius_m:radius,half_width_m:halfWidth,min_m:lo,max_m:hi};
  }
  return result;
}
