export const fronts=['slat-grille','split-grille','waterfall','twin-waterfall','eggcrate','crosshatch','billet','recessed-billet','bumperette','overrider','towel-rail','double-rail','bull-bar','hoop-guard','brush-guard','loop-guard','chin-spoiler','splitter','canard','skid-plate'];
export function front(d,i){
  const bar=(a,b,r=.035,m='Alloy')=>d.rod(m,a,b,r);
  if(i<8){
    d.box('Graphite',[0,.02,0],[1.45,.28,.14]);
    const horizontal=(n,split)=>{for(let k=0;k<n;k++)for(const s of split?[-1,1]:[0])
      d.box('Alloy',[s*.38,-.09+k*.22/Math.max(1,n-1),-.09],[split?.63:1.34,.022,.026]);};
    const vertical=(n,slant)=>{for(let k=0;k<n;k++)d.box('Steel',[-.64+1.28*k/(n-1),.02,-.105],[.028,.22,.035],[0,0,slant*(k<n/2?-1:1)]);};
    if([0,1,4,5,6,7].includes(i))horizontal([4,3,0,0,3,2,7,5][i],[1,7].includes(i));
    if([2,3,4,5].includes(i))vertical([0,0,15,12,9,12][i],i===3||i===5?.30:0);
    if(i===7)d.box('Copper',[0,.02,-.10],[.10,.28,.035]);
  }else if(i<16){
    for(const s of [-1,1]){
      bar([s*.48,-.08,.06],[s*.48,-.08,-.13]);
      if(i<10)d.box('Alloy',[s*.50,.01,-.11],[i===8?.33:.18,i===8?.11:.29,.13]);
      if(i>=12){bar([s*.56,-.09,-.12],[s*.44,.32,-.16]);bar([s*.44,.32,-.16],[0,.32,-.16]);}
      if(i>=14){bar([s*.53,.08,-.13],[s*.77,.08,-.10]);bar([s*.77,.08,-.10],[s*.77,-.08,-.08]);}
      if(i===15)bar([s*.55,-.07,-.12],[0,.32,-.16],.02);
    }
    if(i>=10)bar([-.80,-.09,-.12],[.80,-.09,-.12],.045);
    if(i===11||i===13)bar([-.72,.08,-.13],[.72,.08,-.13]);
  }else{
    d.box('Graphite',[0,-.08,-.06],[1.64,.075,i===17?.42:.23],[i===19?-.27:0,0,0]);
    for(const s of [-1,1]){
      if(i===18)for(let k=0;k<2;k++)d.box('Steel',[s*.74,k*.09,-.11],[.21,.026,.20],[.18,0,s*.16]);
      if(i===17)bar([s*.56,.13,.02],[s*.61,-.07,-.24],.012);
      if(i===16)d.box('Enamel',[s*.72,-.04,0],[.15,.14,.22]);
      if(i===19)d.box('Alloy',[s*.26,-.118,-.10],[.045,.025,.19]);
    }
  }
}
export const lights=['spot-pair','spot-trio','spot-quad','six-spot','square-fogs','square-trio','stacked-fogs','corner-spots','strip','split-strip','twin-strip','stepped-strip','cage-pair','hooded-pair','beacon','twin-beacon'];
export function light(d,i){
  const n=[2,3,4,6,2,3,4,4,1,2,2,3,2,2,1,2][i];
  d.box('Steel',[0,.035,0],[n===1&&i===14?.28:1.13,.07,.14]);
  for(let j=0;j<n;j++){
    let x=n===1?0:(j/(n-1)-.5)*(.98),y=.16;
    if(i===6||i===7){x=(j%2-.5)*.93;y+=.145*Math.floor(j/2);if(i===7)x*=j<2?1:.62;}
    if(i===10){x=0;y+=j*.105;}
    if(i===11)y+=(j===1?.075:0);
    if(i>=14){
      d.rod('Graphite',[x,.06,0],[x,.11,0],.12,12);
      d.rod('Lens',[x,.11,0],[x,.30,0],.108,12,.072);
    }else if(i<4||i===7||i===12||i===13){
      d.rod('Graphite',[x,y,.07],[x,y,-.07],.11,12);
      d.rod('Lens',[x,y,-.07],[x,y,-.085],.089,12);
      if(i===12)for(const offset of [-.04,.04])d.box('Steel',[x+offset,y,-.098],[.015,.17,.015]);
      if(i===13)d.box('Alloy',[x,y+.10,-.058],[.21,.027,.16]);
    }else{
      const w=i<8?.22:i===8||i===10?1.02:i===9?.47:.29,h=i<8?.17:.087;
      if(i===9||i===11)x=(j-(n-1)/2)*(w+.07);
      d.box('Graphite',[x,y,0],[w+.03,h+.03,.13]);
      d.box('Lens',[x,y,-.07],[w,h,.025]);
    }
  }
}
export const aero=['ducktail','stepped-tail','lip','gurney','club-wing','swan-neck','twin-plane','endplate','pedestal','bridge-wing','center-fin','triple-fin','swept-wing','gull-wing','v-tail','split-wing'];
export function wing(d,i){
  if(i<4){
    d.profile('Enamel',[[-.17,0],[.13,0],[.14,.07+i*.023],[-.11,.022]],1.4);
    if(i===1||i===3)d.box('Graphite',[0,.09+i*.018,.12],[i===1?1.03:1.46,.048,.04]);
    return;
  }
  for(const s of [-1,1]){
    const x=s*(i===8?.18:.54), h=i===6?.29:.22;
    d.rod('Steel',[x,0,0],[x,h,i===5?.14:.035],i===8?.065:.031,6);
    if(i===5||i===9)d.rod('Alloy',[x,h,i===5?.14:.035],[x,h,-.11],.029);
    if(i<12)d.profile('Graphite',[[-.16,h],[.16,h+.04],[.14,h+.067],[-.15,h+.027]],.81,s*.405);
    else d.box('Graphite',[s*(i===15?.50:.40),h+(i===14?.14:0),.03],[i===15?.65:.84,.05,.27],[.08,s*(i===12?.30:0),s*(i===13?.14:i===14?.4:0)]);
    if(i===6)d.box('Enamel',[s*.405,.16,.07],[.81,.034,.19]);
    if(i===7||i===6)d.profile('Copper',[[-.17,h-.13],[.15,h-.08],[.2,h+.09],[-.17,h+.09]],.025,s*.80);
  }
  if(i===10||i===11)for(const x of i===10?[0]:[-.48,0,.48])d.profile('Copper',[[-.13,.25],[.16,.25],[.14,.49]],.025,x);
}
export const cargo=['oak-crate','slatted-crate','tool-chest','drawer-chest','steamer-trunk','travel-case','canvas-roll','twin-roll','bedroll-stack','drum','twin-drums','hose-reel','ladder','extension-ladder','ski-pair','board-stack','pallet','double-pallet','open-basket','mesh-basket','expedition-basket','pipe-carrier','timber-bundle','jerry-pair','cooler','picnic-hamper','survey-tripod','spare-wheel'];
export function load(d,i){
  const box=(m,x,y,z,w,h,l)=>d.box(m,[x,y,z],[w,h,l]);
  const rod=(m,a,b,r)=>d.rod(m,a,b,r);
  for(const s of [-1,1])box('Steel',0,.025,s*.28,.98,.05,.07);
  if(i<6||i===24||i===25){
    const w=[.83,.69,.91,.66,.80,.65][i]??.71,h=[.38,.45,.29,.46,.40,.22][i]??.36;
    const m=['Timber','Timber','Steel','Graphite','Leather','Canvas'][i]??(i===24?'Canvas':'Timber');
    box(m,0,h/2+.05,0,w,h,.54);
    if(i===0||i===1||i===25)for(let k=0;k<(i===1?5:3);k++)for(const s of [-1,1])box('Leather',0,.095+k*(i===1?.085:.12),s*.28,w,.035,.02);
    if(i===2||i===3)for(let k=0;k<(i===2?1:3);k++)box('Alloy',0,.14+k*.11,-.28,.19,.018,.03);
    for(const s of [-1,1]){box(i===24?'Enamel':'Graphite',s*w*.31,h+.065,0,.052,.029,.55);if(i===4||i===5)box('Copper',s*w*.31,h*.54,-.276,.051,h,.025);}
    if(i===24)box('Enamel',0,h+.055,0,w+.04,.06,.57);
  }else if(i<=11){
    const n=[1,2,3,1,2,1][i-6],r=n===1?.23:.135;
    for(let j=0;j<n;j++){
      const x=n===1?0:(j%2-.5)*.32,y=.055+r+(j===2?r*1.7:0);
      if(i===9||i===10){rod('Copper',[x,.05,0],[x,.48,0],r);for(const h of [.13,.39])rod('Steel',[x,h,0],[x,h+.025,0],r+.012);}
      else {
        const span=i===11?.275:.35;
        rod(i===11?'Graphite':'Canvas',[x,y,-span],[x,y,span],r);
        for(const z of [-span*.75,span*.75])rod(i===11?'Copper':'Leather',[x,y,z-.024],[x,y,z+.024],r*(i===11?1.28:1.03));
      }
    }
  }else if(i<16){
    for(const s of [-1,1]){
      box(i<14?'Alloy':'Timber',s*.21,.10,0,i<14?.046:.15,.056,1.25);
      if(i===13)box('Steel',s*.14,.16,.13,.042,.045,1.2);
      if(i===15)box('Canvas',s*.18,.17,.05,.21,.042,1.16);
    }
    if(i<14)for(let j=-3;j<=3;j++)box('Steel',0,.10,j*.17,.43,.032,.036);
  }else if(i<=20){
    for(let level=0;level<(i===17?2:1);level++){
      for(let j=-2;j<=2;j++)box(i<=17?'Timber':'Steel',j*.19,.09+level*.12,0,.12,.055,.76);
      for(const s of [-1,1])box('Graphite',0,.06+level*.12,s*.26,.93,.048,.08);
    }
    if(i>=18)for(const s of [-1,1]){
      box('Steel',s*.46,.29,0,.035,.035,.77);box('Steel',0,.29,s*.37,.95,.035,.035);
      for(let j=-2;j<=2;j++)box('Steel',s*.46,.19,j*.18,.035,.22,.032);
      if(i>=19)for(let j=-3;j<=3;j++)box('Steel',j*.13,.19,s*.37,.023,.22,.024);
      if(i===20)box('Canvas',s*.24,.2,0,.40,.20,.53);
    }
  }else if(i===21||i===22){
    for(let j=0;j<(i===21?3:5);j++){
      const x=(j%3-1)*.16,y=.14+Math.floor(j/3)*.15;
      if(i===21)rod('Steel',[x,y,-.62],[x,y,.62],.069);
      else box('Timber',x,y,0,.14,.13,1.06+j*.04);
    }
  }else if(i===23){
    for(const x of [-.18,.18]){
      box('Canvas',x,.26,0,.28,.42,.23);box('Steel',x,.52,0,.17,.041,.065);
      for(const s of [-1,1])rod('Graphite',[x+s*.10,.12,-.12],[x-s*.10,.4,-.12],.014);
    }
  }else if(i===26){
    for(let j=0;j<3;j++)rod('Timber',[.28*Math.cos(j*2.094),.05,.28*Math.sin(j*2.094)],[0,.58,0],.034);
    box('Lens',0,.64,0,.17,.10,.14);
  }else{
    rod('Rubber',[0,.05,0],[0,.21,0],.34);rod('Alloy',[0,.21,0],[0,.22,0],.19);
    rod('Steel',[-.32,.24,0],[.32,.24,0],.024);
  }
}
