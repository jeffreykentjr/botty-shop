// Measure each fitted occurrence in chassis coordinates from the delivered GLB.
export function measure(doc) {
  const result = {};
  const surfaces = {};
  const scene = doc.getRoot().getDefaultScene() ?? doc.getRoot().listScenes()[0];
  for (const root of scene.listChildren()) {
    const frame = root.getWorldMatrix();
    const pivot = frame.slice(12,15);
    let radius = 0, halfWidth = 0, points = 0;
    const lo = [Infinity,Infinity,Infinity], hi = [-Infinity,-Infinity,-Infinity];
    const triangles = [];
    root.traverse(node=>{
      const m=node.getWorldMatrix();
      for (const prim of node.getMesh()?.listPrimitives() ?? []) {
        const pos=prim.getAttribute("POSITION");
        if (!pos) continue;
        const v=[0,0,0], world=[];
        for(let i=0;i<pos.getCount();i++){
          pos.getElement(i,v);
          const xyz=pivot.map((_,k)=>m[k]*v[0]+m[k+4]*v[1]+m[k+8]*v[2]+m[k+12]);
          for(let k=0;k<3;k++){lo[k]=Math.min(lo[k],xyz[k]);hi[k]=Math.max(hi[k],xyz[k]);}
          radius=Math.max(radius,Math.hypot(xyz[1]-pivot[1],xyz[2]-pivot[2]));
          halfWidth=Math.max(halfWidth,Math.abs(xyz[0]-pivot[0]));
          world.push(xyz);
          points++;
        }
        triangles.push(...faces(prim, world));
      }
    });
    if(!points) throw Error("Empty occurrence: "+root.getName());
    const axis=frame.slice(0,3);
    const norm=Math.hypot(...axis);
    result[root.getName()]={pivot_m:pivot,axis:axis.map(x=>x/norm),radius_m:radius,half_width_m:halfWidth,min_m:lo,max_m:hi};
    surfaces[root.getName()]=triangles;
  }
  // Section each occurrence in its center plane, the plane through its pivot normal to its
  // axis: the radius its surface sweeps about the axis there, and the lowest surface of each
  // other occurrence directly above the pivot. A rotating tire's top is the hub height plus
  // that radius, whatever the tread's phase.
  for (const [name, entry] of Object.entries(result)) {
    const [x, y, z] = entry.pivot_m;
    entry.swept_m = swept(surfaces[name], entry.pivot_m, entry.axis);
    entry.overhead_m = {};
    for (const [other, triangles] of Object.entries(surfaces)) {
      if (other === name) continue;
      let lowest = null;
      for (const tri of triangles) {
        const h = height(tri, x, z);
        if (h !== null && h > y && (lowest === null || h < lowest)) lowest = h;
      }
      if (lowest !== null) entry.overhead_m[other] = lowest;
    }
  }
  return result;
}

// Triangles of one primitive as world-space vertex triples. Points and lines have no surface.
function faces(prim, world) {
  const mode = prim.getMode();
  if (mode < 4) return [];
  const indices = prim.getIndices();
  const order = indices ? Array.from({length:indices.getCount()}, (_,i)=>indices.getScalar(i))
    : world.map((_,i)=>i);
  const out = [];
  for (let i = 2; i < order.length; i += mode === 4 ? 3 : 1) {
    const [a, b, c] = mode === 4 ? [order[i-2], order[i-1], order[i]]
      : mode === 5 ? (i % 2 ? [order[i-1], order[i-2], order[i]] : [order[i-2], order[i-1], order[i]])
      : [order[0], order[i-1], order[i]];
    out.push([world[a], world[b], world[c]]);
  }
  return out;
}

// Largest distance from the axis of the surface in the center plane. Distance from a line is
// convex along a segment, so the edge crossings of the plane bound it exactly.
function swept(triangles, p, a) {
  let out = null;
  const along = v => (v[0]-p[0])*a[0] + (v[1]-p[1])*a[1] + (v[2]-p[2])*a[2];
  for (const tri of triangles) {
    const t = tri.map(along);
    for (const [i, j] of [[0,1],[1,2],[2,0]]) {
      if (t[i] * t[j] > 0) continue;
      const f = t[j] === t[i] ? 0 : -t[i] / (t[j] - t[i]);
      const d = [0,1,2].map(k => tri[i][k] + f*(tri[j][k] - tri[i][k]) - p[k]);
      const u = d[0]*a[0] + d[1]*a[1] + d[2]*a[2];
      const r = Math.hypot(d[0]-u*a[0], d[1]-u*a[1], d[2]-u*a[2]);
      if (out === null || r > out) out = r;
    }
  }
  return out;
}

// Height at which the vertical line through (x, z) meets a triangle, if it does.
function height([a, b, c], x, z) {
  const det = (b[2]-c[2])*(a[0]-c[0]) + (c[0]-b[0])*(a[2]-c[2]);
  if (Math.abs(det) < 1e-12) return null;
  const u = ((b[2]-c[2])*(x-c[0]) + (c[0]-b[0])*(z-c[2])) / det;
  const v = ((c[2]-a[2])*(x-c[0]) + (a[0]-c[0])*(z-c[2])) / det;
  const w = 1 - u - v;
  if (u < -1e-9 || v < -1e-9 || w < -1e-9) return null;
  return u*a[1] + v*b[1] + w*c[1];
}
