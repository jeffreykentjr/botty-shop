import {tau} from './mesh.mjs';
export const rims=['tri-star','clover','pentagon','touring-six','twin-fork','split-eight','mesh-cross','basket','turbine','fan-disc','sunburst','rally-slot'];
export function rim(d,i){
  const spokes=[3,4,5,6,5,8,7,10,9,6,12,4][i];
  d.ring('Alloy',[[-.10,.225],[-.10,.25],[-.075,.26],[.075,.26],[.10,.25],[.10,.225]]);
  d.rod('Steel',[-.10,0,0],[.10,0,0],.083,12);
  for(const side of [-1,1]){
    const point=(a,r,depth)=>[side*depth,r*Math.cos(a),r*Math.sin(a)];
    for(let k=0;k<spokes;k++){
      const a=tau*k/spokes;
      const offsets=i>=4&&i<=7?[-1,1]:[1];
      for(const sign of offsets){
        const sweep=(i<4?0:i<6?.18:i<8?.45:.27)*sign;
        const middle=point(a+sweep*.32,.144,.064);
        d.rod(i===8?'Copper':'Alloy',point(a,.054,.09),middle,i===9?.058:.024, i%3+4);
        d.rod('Alloy',middle,point(a+sweep,.239,.073),i>=8?.036:.018, i%3+4,i===9?.058:.024);
      }
    }
    if(i===11)d.ring('Steel',[[side*.064,.137],[side*.075,.137],[side*.075,.158],[side*.064,.158]]);
  }
}
export const tires=['slick','three-rib','center-rib','grooved-road','block-trial','stagger-block','chevron','herringbone','diamond','studded','paddle','shoulder-lug'];
export function tire(d,i,sidewallExtension=0){
  // A sidewall extension keeps the bead and width and carries the tread outward with it.
  const r=.398+sidewallExtension,w=.132,shoulder=.355+sidewallExtension,tread=.40+sidewallExtension;
  d.ring('Rubber',[[-w,.253],[-w,shoulder],[-.114,r],[-.084,r+.008],[.084,r+.008],[.114,r],[w,shoulder],[w,.253]]);
  if(i<=3){
    const rows=[[],[-.076,0,.076],[0],[-.09,-.035,.035,.09]][i];
    for(const x of rows)d.ring('Tread',[[x-.009,r],[x-.009,r+.016],[x+.009,r+.016],[x+.009,r]]);
    return;
  }
  const rows=i===10?[0]:i===11?[-.105,.105]:[-.071,.071];
  const count=[0,0,0,0,16,21,15,22,18,24,12,14][i];
  for(const [row,x] of rows.entries())for(let k=0;k<count;k++){
    const a=tau*(k+(row&&[5,7,9,11].includes(i)?.5:0))/count;
    const bias=([6,7,8,10,11].includes(i)?(row?-1:1):0)*(i===8?.78:.44);
    if(i===9){
      d.rod('Alloy',[x,tread*Math.cos(a),tread*Math.sin(a)],[x,(tread+.015)*Math.cos(a),(tread+.015)*Math.sin(a)],.014,6);
    }else{
      // Rotate the tread around its radial normal, then carry it around the tire.
      const c=Math.cos(a),s=Math.sin(a);
      const along=.5*(i===10?.23:i===11?.065:.116);
      const skew=along*Math.sin(bias);
      d.rod('Tread',[x-along*Math.cos(bias),tread*c-skew*s,tread*s+skew*c],
        [x+along*Math.cos(bias),tread*c+skew*s,tread*s-skew*c],i===8?.027:.022,i===4?4:6);
    }
  }
}
export const axles=['beam','trussed-beam','portal','boxed-portal','wishbone','twin-wishbone','trailing-arm','semi-trailing','swing-axle','split-swing','de-dion','braced-de-dion','four-link','triangulated','leaf-spring','double-leaf'];
export function axle(d,i){
  const rise=[0,.08,.15,.15,.09,.12,-.08,-.08,.12,.17,.08,.12,.08,.12,.08,.1][i];
  for(const s of [-1,1]){
    const outer=[s*.83,0,0], inner=[s*.16,rise,0];
    d.rod('Steel',inner,outer,.05,8);
    d.rod('Alloy',[s*.78,0,0],outer,.095,10);
    if(i<4&&i%2){d.rod('Copper',[0,rise+.14,0],outer,.025);d.rod('Steel',[0,rise+.14,0],[0,0,0],.03);}
    if(i>=2&&i<4)d.box('Graphite',[s*.71,.062,0],[.13,.2,.12]);
    if(i>=4&&i<10){
      const levels=(i===5||i===9)?[0,.15]:[0];
      for(const h of levels)for(const z of (i<6?[-.22,.22]:[i<8?.34:.10])){
        d.rod('Copper',[s*(i===7?.28:.46),h+.04,z],[s*.76,h,0],.029);
      }
    }
    if(i>=10&&i<14){
      d.rod('Alloy',[s*.78,0,0],[s*.62,.07,.30],.035);
      d.rod('Alloy',[s*.62,.07,.30],[0,.07,.30],.035);
      if(i>=12)d.rod('Copper',[s*(i===13?.10:.57),.12,-.32],[s*.69,0,.08],.029);
      if(i===11)d.rod('Copper',[0,.07,.30],outer,.026);
    }
    if(i>=14)for(let level=0;level<(i===15?3:1);level++)for(const z of [-1,1]){
      d.rod('Alloy',[s*.57,.04+level*.024,0],[s*.57,.14+level*.016,z*(.36-level*.07)],.027,4);
    }
  }
  d.rod('Graphite',[-.19,rise,0],[.19,rise,0],.09,8);
}
