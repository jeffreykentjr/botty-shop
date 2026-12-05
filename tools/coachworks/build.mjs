// Rebuild optional assets with the locked geometry and browser dependencies.
import {mkdir,writeFile} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import {Drawing} from './mesh.mjs';
import {rim,rims,tire,tires,axle,axles} from './wheels.mjs';
import {front,fronts,light,lights,wing,aero,load,cargo} from './fittings.mjs';
const dest=fileURLToPath(new URL('../../kits/coachworks/',import.meta.url));
await mkdir(dest+'parts',{recursive:true});
const parts={};
async function save(kind,name,d){
  const file='parts/'+kind+'-'+name+'.glb';
  parts[kind+'.'+name+'@1']={name,kind,file,...await d.write(name,dest+file)};
}
for(const [kind,names,draw] of [
  ['rim',rims,rim],['tire',tires,tire],['axle',axles,axle],['front',fronts,front],
  ['lamp',lights,light],['wing',aero,wing],['cargo',cargo,load],
])for(const [i,name] of names.entries()){const d=new Drawing();draw(d,i);await save(kind,name,d);}

// Cabin elevation gives the roof rail positions. Wheel arches follow the same hub datums
// used by the catalog assemblies, with 65 mm static radial clearance.
const cars=[
  ['town-three','Compacts',1.00,1.48,-.89,-.56,.38,.84,1.50],
  ['parcel-mini','Compacts',.96,1.41,-1.08,-.92,.73,.81,1.76],
  ['city-coupe','Compacts',1.06,1.56,-.74,-.37,.23,.83,1.34],
  ['touring-estate','Saloons',1.24,1.85,-.92,-.50,1.20,1.45,1.53],
  ['club-saloon','Saloons',1.25,1.87,-.93,-.46,.55,1.03,1.45],
  ['longroof','Saloons',1.36,2.02,-.99,-.52,1.42,1.58,1.47],
  ['coast-gt','Competition',1.16,1.82,-.70,-.29,.38,1.38,1.30],
  ['panel-van','Utility',1.27,1.92,-1.32,-1.00,1.39,1.51,1.98],
  ['trail-pickup','Off-road',1.31,1.97,-.98,-.64,.19,.36,1.63],
];
const designs={};
for(const [i,[name,family,base,end,wind,fore,aft,tail,roof]] of cars.entries()){
  const d=new Drawing(),deck=.91,w=.87;
  d.paint=[0x548f7c,0xe3b45a,0xc65b49,0x62899f,0x865451,0xc1ab82,0x456775,0xacae91,0xc37c52][i];
  d.box('Graphite',[0,.52,0],[1.19,.23,2*end-.24]);
  const side=[[-end,.42],[-end,.82],[-end+.23,deck],[end-.17,deck],[end,.80],[end,.42]];
  for(const hub of [base,-base])for(let j=0;j<=12;j++){
    const a=j*Math.PI/12;side.push([hub+.474*Math.cos(a),.42+.474*Math.sin(a)]);
  }
  for(const s of [-1,1])d.profile('BodyPaint',side,.18,s*(w-.09));
  d.box('BodyPaint',[0,.881,0],[1.58,.057,2*end-.40]);
  const cabin=[[wind,deck],[fore,roof],[aft,roof],[tail,deck]];
  d.profile('BodyPaint',cabin,1.50);
  const glass=[[wind+.048,deck+.045],[fore+.038,roof-.055],[aft-.055,roof-.055],[tail-.067,deck+.045]];
  for(const s of [-1,1]){
    d.profile('Glass',glass,.018,s*.754);
    const posts=i===1||i===7?[fore+.56]:[fore+.40,...(aft-fore>1?[aft-.36]:[])];
    for(const z of posts)d.box('Graphite',[s*.77,(roof+deck)/2,z],[.025,roof-deck-.04,.046]);
    if(i===1||i===7)d.box('BodyPaint',[s*.773,(roof+deck)/2,(aft+fore+.56)/2],[.024,roof-deck-.07,aft-fore-.56]);
    d.box('Alloy',[s*.782,deck-.055,fore+.32],[.018,.024,.13]);
    for(const z of [-end+.06,end-.06])d.box(z<0?'Lens':'Red',[s*.65,.72,z],[.26,.11,.095]);
  }
  // Front and rear glass lie on the sloped cabin surfaces.
  for(const [z0,z1] of [[wind,fore],[tail,aft]]){
    const dz=z1-z0,dy=roof-deck;
    d.box('Glass',[0,(roof+deck)/2,(z0+z1)/2+(dz>0?-.012:.012)],[1.37,Math.hypot(dz,dy)*.82,.026],[Math.atan2(dz,dy),0,0]);
  }
  // A rear hatch, a pickup bed, and a touring boot each get different rear fittings.
  if([1,3,5,7].includes(i)){
    d.box('Steel',[0,1.01,tail+.012],[.26,.034,.036]);
    for(const x of [-.60,.60])d.box('Red',[x,.79,end-.035],[.12,.23,.075]);
  }
  if(i===2||i===6){
    for(const x of [-.33,.33])for(let j=0;j<4;j++)
      d.box('Graphite',[x,.917,-end+.37+j*.063],[.30,.014,.019]);
  }
  if(i===8)d.box('Timber',[0,.922,1.05],[1.30,.021,1.16]);
  if(i===8)for(const s of [-1,1])d.box('Graphite',[s*.70,deck+.10,1.05],[.09,.20,1.14]);
  await save('body',name,d);
  designs[name]={family,wheelbase_m:base*2,front_z_m:-end,rear_z_m:end,cargo_y_m:roof,cargo_z_m:(fore+aft)/2};
}
// A narrow single-seater's cargo plate sits behind the seat. Both GT shells
// carry the same bolted plate on the rear deck, leaving the glazing unobstructed.
for(const [name,family,half,end,paint] of [
  ['paddock-sprint','Karts',1.12,1.67,0xbf7456],
  ['endurance-gt','Competition',1.30,1.94,0x577d98],
  ['barchetta','Competition',1.22,1.81,0xc8a24c],
]){
  const d=new Drawing();d.paint=paint;
  const sprint=name==='paddock-sprint',closed=name==='endurance-gt';
  d.box('Graphite',[0,.43,0],[sprint?.62:1.10,.17,2*end-.26]);
  d.profile('BodyPaint',[[-end,.42],[-end+.08,.57],[-.43,.83],[.02,.84],[.15,.65],[end-.12,.74],[end,.60],[end,.43]],sprint?.53:1.12);
  // Bodywork surrounds the seat and leaves a clear space above it.
  for(const sign of [-1,1]){
    const x=sign*(sprint?.31:.64);
    d.profile('BodyPaint',[[-.57,.42],[-.57,.66],[-.39,.76],[.46,.80],[.58,.71],[.73,.57],[.73,.42]],sprint?.12:.21,x);
    d.rod('Alloy',[x,.63,.45],[x,1.05,.48],.026);
    if(!sprint){
      for(const z of [-half,half]){
        const arch=[];
        for(let i=0;i<=14;i++)arch.push([z+.48*Math.cos(i*Math.PI/14),.42+.48*Math.sin(i*Math.PI/14)]);
        for(let i=14;i>=0;i--)arch.push([z+.56*Math.cos(i*Math.PI/14),.42+.56*Math.sin(i*Math.PI/14)]);
        d.profile('BodyPaint',arch,.26,sign*.86);
      }
      d.box('Lens',[sign*.49,.59,-end+.045],[.15,.07,.09]);
    }
  }
  d.box('Leather',[0,.73,.19],[.43,.09,.38]);
  d.box('Leather',[0,.85,.36],[.43,.26,.08],[-.19,0,0]);
  d.rod('Alloy',[-.30,1.05,.48],[.30,1.05,.48],.03);
  if(closed){
    d.profile('Glass',[[-.49,.82],[-.18,1.16],[.34,1.17],[.70,.79]],.90);
    d.box('BodyPaint',[0,1.18,.09],[.90,.035,.54]);
  }else{
    d.box('Glass',[0,.87,-.28],[sprint?.44:.86,.20,.02],[-.47,0,0]);
  }
  d.box('Graphite',[0,.752,1.01],[.95,.048,.74]);
  for(const z of [-end+.29,end-.24]){
    for(const x of [-.22,.22])d.rod('Alloy',[x,.54,z],[x,.895,z],.023);
    d.box('Graphite',[0,.893,z],[1.08,.034,.13]);
  }
  await save('body',name,d);
  designs[name]={family,wheelbase_m:half*2,front_z_m:-end,rear_z_m:end,cargo_y_m:.776,cargo_z_m:1.01};
}
// A supplier's larger sizes of the herringbone: the same bead and width with a taller
// sidewall. They are not on the shelf; prepared projects offer them for trial fits.
await mkdir(dest+'supplier',{recursive:true});
const supplier={};
for(const [name,extension] of [['plus-size',.053],['oversize',.138]]){
  const d=new Drawing(),file='supplier/tire-'+name+'.glb';
  tire(d,tires.indexOf('herringbone'),extension);
  supplier['tire.'+name+'@1']={name,kind:'tire',file,derived_from:'tire.herringbone@1',
    sidewall_extension_m:extension,...await d.write(name,dest+file)};
}
await writeFile(dest+'library.json',JSON.stringify({license:'MIT',frame:{units:'meter',up:'+Y',forward:'-Z'},designs,parts,supplier},null,2)+'\n');
