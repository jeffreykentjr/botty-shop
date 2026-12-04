const library=await(await fetch('/library')).json(), editions=await(await fetch('/catalog')).json();
const $=id=>document.getElementById(id),params=new URLSearchParams(location.search);
const labels={rim:'Rims',tire:'Tires',axle:'Axles & suspension',front:'Bumpers & grilles',lamp:'Lighting',wing:'Aero',cargo:'Racks & cargo'};
const title=s=>s.replaceAll('-',' ').replace(/\b\w/g,c=>c.toUpperCase());
for(const n of Object.keys(library.designs).filter(n=>editions[n]))$('car').add(new Option(title(n),n));
$('kind').add(new Option('All components',''));
for(const [kind,label] of Object.entries(labels))$('kind').add(new Option(label,kind));
if(library.designs[params.get('car')])$('car').value=params.get('car');
if(labels[params.get('kind')])$('kind').value=params.get('kind');
$('query').value=params.get('q')||'';
function show(){
  const car=$('car').value,kind=$('kind').value,q=$('query').value.trim().toLowerCase();
  const url=new URLSearchParams();if(car)url.set('car',car);if(kind)url.set('kind',kind);if(q)url.set('q',q);
  history.replaceState(null,'','/shelf?'+url);
  const cards=[];
  for(const [type,label] of Object.entries(labels)){
    const items=Object.entries(library.parts).filter(([,p])=>p.kind===type);
    for(const [i,[id,p]] of items.entries()){
      if((kind&&kind!==type)||!title(p.name).toLowerCase().includes(q))continue;
      const a=document.createElement(car?'a':'article');a.className='card';
      if(car)a.href='/garage?'+new URLSearchParams({edition:car,trial:id});
      a.setAttribute('aria-label',title(p.name)+' · '+label);
      const art=document.createElement('div');art.className='art';
      const rows=Math.ceil(items.length/4);
      art.style.backgroundImage='url(/plate/'+type+')';art.style.backgroundSize='400% '+rows*100+'%';
      art.style.backgroundPosition=(i%4)*100/3+'% '+(Math.floor(i/4)*100/(rows-1))+'%';
      const meta=document.createElement('div');meta.className='meta';meta.textContent=label+' · '+Math.round(1000*Math.max(...p.dimensions_m))+' mm overall';
      a.append(art,meta);cards.push(a);
    }
  }
  document.querySelector('.cards').replaceChildren(...cards);
  $('count').textContent=cards.length+' designs'+(car?' · '+title(car):' · Open the built-in fleet for mounted previews');
}
$('kind').onchange=$('car').onchange=$('query').oninput=show;show();
