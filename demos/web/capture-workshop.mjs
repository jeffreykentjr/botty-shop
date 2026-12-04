// Capture the actual workshop and track; assemble the plates and short film offline.
import fs from 'node:fs/promises';
import {spawn,execFileSync} from 'node:child_process';
import {once} from 'node:events';
import {createInterface} from 'node:readline';
import {fileURLToPath} from 'node:url';
import {chromium} from 'playwright';
const root=fileURLToPath(new URL('../../',import.meta.url)),dir=root+'target/workshop-captures/';
await fs.mkdir(dir,{recursive:true});
const server=spawn('python3',['tools/drive.py','--port','0'],{cwd:root,stdio:['ignore','pipe','inherit']});
let browser;
try{
  const [line]=await once(createInterface({input:server.stdout}),'line'),url=line.split(' ')[1];
  browser=await chromium.launch({executablePath:process.env.CHROMIUM_PATH||'chromium-browser',args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
  const page=await browser.newPage({viewport:{width:1000,height:600}});
  const frame=async()=>page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
  const gallery=async(query,w,h)=>{
    await page.goto(new URL('/garage?'+query,url).href);
    await page.addStyleTag({content:`header,aside,#caption,#trial{display:none!important}main.garage{display:block}canvas{width:${w}px;height:${h}px}`});
    await page.waitForFunction(()=>document.querySelector('canvas').dataset.digest);
    await frame();
  };
  const photo=async(path)=>page.locator('canvas').screenshot({path});
  const catalog=await(await fetch(new URL('/catalog',url))).json();
  const names=Object.keys(catalog);
  await gallery('edition='+names[0],320,190);
  for(const name of names){
    await page.locator('#edition').evaluate((s,n)=>{s.value=n;s.dispatchEvent(new Event('change'));},name);
    await page.waitForFunction(n=>document.querySelector('canvas').dataset.edition===n,name);
    await frame();await photo(dir+name+'.png');
  }
  await fs.writeFile(dir+'fleet.json',JSON.stringify(catalog));
  await gallery('edition=rally-v1&compare=rally-v2&part=Front',860,380);
  await photo(dir+'front-pair.png');
  const shots=[];
  for(const [name,caption] of [['rally-v1','Rally v1  /  stock nose'],['rally-v2','Rally v2  /  sport nose']]){
    await gallery('edition='+name,720,400);
    for(let i=0;i<12;i++){
      await page.locator('#spread').evaluate((e,v)=>{e.value=v;e.dispatchEvent(new Event('input'));},String(Math.round(50*(1-Math.cos(i*Math.PI/11))/2)));
      await frame();const file=dir+'shot-'+shots.length+'.png';await photo(file);shots.push({file,caption});
      if(i===0)await fs.copyFile(file,dir+name+'-mounted.png');
    }
  }
  await page.setViewportSize({width:720,height:400});
  await page.goto(new URL('/?edition=rally-v2',url).href);
  await page.waitForFunction(()=>document.querySelector('#status').textContent.startsWith('rally-v2 ·'));
  await page.addStyleTag({content:'header,footer{display:none!important}'});
  await page.keyboard.down('KeyW');
  for(let i=0;i<22;i++){
    await frame();const file=dir+'shot-'+shots.length+'.png';await photo(file);shots.push({file,caption:'Test drive  /  released Rally v2'});
  }
  await page.keyboard.up('KeyW');
  await fs.writeFile(dir+'shots.json',JSON.stringify(shots));
  execFileSync('python3',['tools/workshop_plates.py'],{cwd:root,stdio:'inherit'});
}finally{await browser?.close();server.kill();}
