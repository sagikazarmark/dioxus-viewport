import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {createServer} from 'node:http';
import {extname, resolve, sep} from 'node:path';
import {chromium} from 'playwright';
import {PNG} from 'pngjs';
import {instrument, measure} from './measure.mjs';
import {observe,qualify} from './qualification.mjs';

// Chromium can change devicePixelRatio via CDP without notifying
// resolution queries. Re-evaluate the same screen media type and require
// the browser to deliver a real query transition at unchanged CSS size.
async function changeScale(page,cdp,deviceScaleFactor,media){
  await page.evaluate(()=>{
    const query=matchMedia(`(resolution: ${devicePixelRatio}dppx)`);
    if(!query.matches||!matchMedia('screen').matches)throw Error('invalid initial screen media');
    window.scaleEvents=[];
    query.addEventListener('change',e=>scaleEvents.push([e.isTrusted,e.matches,devicePixelRatio]),{once:true});
  });
  await cdp.send('Emulation.setDeviceMetricsOverride',{...page.viewportSize(),mobile:false,deviceScaleFactor});
  await cdp.send('Emulation.setEmulatedMedia',{media});
  await page.waitForFunction(()=>scaleEvents.length);
  assert.deepEqual(await page.evaluate(()=>scaleEvents),[[true,false,deviceScaleFactor]]);
  assert(await page.evaluate(()=>matchMedia('screen').matches));
}

const root = resolve(process.argv[2] ?? 'demo/target/wgpu/public');
const triangle = process.argv[3] === 'triangle';
const backend = process.argv[3] === 'three-d' ? 'three-d' : 'wgpu';
const mime = {'.wasm':'application/wasm', '.js':'text/javascript', '.css':'text/css',
  '.html':'text/html', '.svg':'image/svg+xml', '.ico':'image/x-icon'};
const server = createServer(async (req,res) => {
  try {
    const url = new URL(req.url,'http://localhost');
    const file = resolve(root,'.' + (url.pathname === '/' ? '/index.html' : url.pathname));
    if (!file.startsWith(root+sep) || req.method !== 'GET') throw Error();
    const bytes = await readFile(file);
    res.writeHead(200, {'Content-Type':mime[extname(file)] ?? 'application/octet-stream'});
    res.end(bytes);
  } catch { res.writeHead(404); res.end(); }
});
await new Promise(r=>server.listen(0,'127.0.0.1',r));
const origin = `http://127.0.0.1:${server.address().port}`;
let browser;
try {
  const gpu=process.env.WEBGPU==='1';
  const headed=process.env.HEADED==='1';
  // Use Playwright's matching Chromium and SwiftShader for WebGPU. Keep
  // the pinned system Chromium for the WebGL renderer comparisons.
  const executablePath = process.env.CHROME ?? (gpu ? undefined : process.env.VIEWPORT_WEBGL_CHROME);
  browser = await chromium.launch({executablePath,headless:!headed,
    args:process.env.CHROME_ARGS?.split(' ') ?? [
      '--enable-unsafe-swiftshader','--use-angle=swiftshader',
      ...(gpu ? ['--enable-unsafe-webgpu','--use-webgpu-adapter=swiftshader'] : []),
    ]});
  const dpr=Number(process.env.DPR??1);
  const page = await browser.newPage({viewport:{width:1280,height:840},deviceScaleFactor:dpr});
  const errors = [];
  page.setDefaultTimeout(10000);
  if (process.env.SNAPSHOT) page.on('console',msg=>console.log(msg.text()));
  let wasm = 0;
  page.on('pageerror', e=>errors.push(String(e)));
  page.on('worker', ()=>errors.push('unexpected worker'));
  await page.route('**/*', route=>{
    const req = route.request();
    if (new URL(req.url()).origin !== origin || req.method() !== 'GET') {
      errors.push(req.url());
      return route.abort();
    }
    return route.continue();
  });
  page.on('response', r=>{
    if (r.status() !== 200) errors.push(`${r.status()} ${r.url()}`);
    if (r.url().endsWith('.wasm')) {
      assert.equal(r.headers()['content-type'],'application/wasm');
      wasm++;
    }
  });
  if (!gpu) await page.addInitScript(()=>Object.defineProperty(navigator,'gpu',{configurable:true,value:undefined}));
  const benchmark = process.argv[4] === 'measure';
  if (benchmark || process.env.QUALIFY) await page.addInitScript(instrument);
  if(process.env.QUALIFY)await page.addInitScript(observe);
  const canvas = page.locator('canvas');
  const button = name=>page.getByRole('button',{name,exact:true});
  async function ready(expectWebGPU = gpu) {
    await page.waitForFunction(count=>document.querySelector('[role=alert]') || (document.querySelectorAll('canvas').length===count &&
      [...document.querySelectorAll('canvas')].every(c=>c.width>300 && c.height>150 &&
        c.parentElement.querySelector('svg') && (count===1 || c.parentElement.querySelector('[data-handle]')))),
        triangle?1:3);
    assert.deepEqual(await page.locator('[role=alert]').allTextContents(),[]);
    if (!triangle) {
      const titles = await page.locator('section small').evaluateAll(nodes=>nodes.map(n=>n.title));
      assert.equal(titles.length,3);
      for (const title of titles) {
        assert.match(title,expectWebGPU?/^WebGPU/:/^WebGL2/);
        assert.equal(title.includes('three-d'),backend==='three-d',title);
      }
    }
  }
  await page.goto(origin);
  await ready();
  if(headed){
    await page.bringToFront();
    assert(await page.evaluate(()=>document.visibilityState==='visible'&&document.hasFocus()));
    console.log('headed Chromium',browser.version(),'DPR',await page.evaluate(()=>devicePixelRatio));
  }
  if(!triangle) console.log(await page.locator('section small').first().getAttribute('title'));
  // Keep the reload tour; isolate the first navigation in qualification.
  const reload=!process.env.QUALIFY||process.env.QUALIFY_RELOAD==='1';
  if(reload){
    if (!triangle && backend==='wgpu' && !benchmark && !process.env.QUALIFY && [1,2].includes(dpr)) {
      // Reproduce the receding roof crease on the cyan sample. At this angle
      // partial depth rejection used to leave a light gap every ~13 columns.
      await page.addStyleTag({content:`
        .views section:first-child { position:fixed; left:0; top:0; width:802px; height:452px; z-index:5 }
        .views svg { visibility:hidden }
      `});
      const orbit=canvas.first();
      await page.waitForFunction(()=>document.querySelector('canvas').width===800*devicePixelRatio);
      for (const [key,count] of [['ArrowRight',3],['ArrowUp',2],['=',4]]) {
        for (let i=0;i<count;i++) await orbit.press(key);
      }
      const {data,width}=PNG.sync.read(await orbit.screenshot());
      assert.equal(width,800*dpr);
      // Follow the interior of the diagonal from (340,191) to (398,137).
      // Allow subpixel placement, but require a continuous core of dark ink.
      for (let x=345*dpr;x<392*dpr;x++) {
        const y=Math.round(191*dpr-(x-339.5*dpr)*107/116);
        const green=[-3,-2,-1,0,1,2,3].map(dy=>data[4*((y+dy)*width+x)+1]);
        assert(Math.min(...green)<(dpr===2?70:130),`gap in roof edge at column ${x}: ${green}`);
      }
    }
    await page.reload();
    await ready();
  }
  assert.equal(wasm,reload?2:1);
  if(process.env.QUALIFY){
    await qualify(page,process.env.QUALIFY,errors,root);
  }else{
  if (benchmark) await measure(page,ready,root,backend);
  // Sample a solid interior pixel away from text, axes and handles.
  if (process.env.SNAPSHOT) await page.screenshot({path:process.env.SNAPSHOT});
  const solidPoint=async()=>{
    const image = PNG.sync.read(await canvas.first().screenshot({scale:'css'}));
    for (let y=65;y<image.height-65;y+=4) {
      for (let x=60;x<image.width-60;x+=4) {
        if ([-5,0,5].every(dx=>[-5,0,5].every(dy=>{
          const p=4*((y+dy)*image.width+x+dx);
          return image.data[p+1]-image.data[p]>55 && image.data[p+2]>120;
        }))) {
          if(await canvas.first().evaluate((c,[x,y])=>{
            const b=c.getBoundingClientRect();
            return document.elementFromPoint(b.x+x,b.y+y)===c;
          },[x,y]))return {x,y};
        }
      }
    }
    assert.fail('missing shaded geometry');
  };
  const point=await solidPoint();
  await canvas.first().click({position:point,force:true});
  if (!triangle) {
    await page.waitForFunction(()=>document.querySelector('output').textContent.includes('Face'));
    const selected=await page.locator('output').innerText();
    const first=canvas.first();
    const box=await first.boundingBox();
    await page.mouse.move(box.x+point.x,box.y+point.y);
    await page.mouse.down();
    await first.evaluate(c=>c.parentNode.style.transform='translateX(110%)');
    await page.mouse.up();
    await first.evaluate(c=>c.parentNode.style.transform='');
    assert.equal(await page.locator('output').innerText(),selected);
    await first.evaluate(c=>Object.assign(c.parentNode.style,{transformOrigin:'0 0',transform:'scaleX(0.1)'}));
    await page.mouse.move(box.x+point.x/10,box.y+point.y);
    await page.mouse.down();
    await first.evaluate(c=>Object.assign(c.parentNode.style,{transformOrigin:'',transform:''}));
    await page.mouse.up();
    assert.equal(await page.locator('output').innerText(),selected,'scaled press picked a different target');
    await first.click({button:'right',position:{x:6,y:6},force:true});
    await first.click({modifiers:['Shift'],position:{x:6,y:6},force:true});
    assert.equal(await page.locator('output').innerText(),selected);
    await first.focus();
    const original=await first.screenshot();
    await page.keyboard.press('ArrowLeft');
    assert(!original.equals(await first.screenshot()));
    await page.keyboard.press('Home');
    // Ordering regression: a producer can request the next tick as soon as
    // dispatch returns. A burst must draw once before that tick, then go idle.
    // Check state transitions here; the long orbit measures wall-clock p95.
    if(!gpu){
      const start={x:Math.round(box.x+30),y:Math.round(box.y+30)};
      await page.mouse.move(start.x,start.y);
      await page.mouse.down();
      const cadence=await first.evaluate(async(c,start)=>{
        const tick=()=>new Promise(requestAnimationFrame);
        for(let i=0;i<4;i++)await tick();
        const proto=WebGL2RenderingContext.prototype;
        const originals=['drawElements','drawElementsInstanced'].map(k=>[k,proto[k]]);
        const rect=c.getBoundingClientRect();
        const checkPose=distance=>{
          const axes=[...c.parentElement.querySelectorAll('line[x1="50"][y1="50"]')];
          const yaw=Math.PI/4-4*distance/rect.height;
          if(axes.length!==3||![Math.cos(yaw),Math.sin(yaw)].every((v,i)=>
            Math.abs(+axes[i].getAttribute('x2')-50-v*32)<.001))throw Error('wrong pose at '+distance);
        };
        checkPose(0);
        let draws=0,inside=false;
        const frames=[];
        for(const [name,draw] of originals)proto[name]=function(...args){
          if(this.canvas===c&&!inside){
            inside=true;
            draws++;
            queueMicrotask(()=>inside=false);
          }
          return draw.apply(this,args);
        };
        try{
          for(let i=0;i<12;i++){
            if(!c.hasPointerCapture(1))throw Error('missing orbit capture');
            for(let j=1;j<=3;j++){
              c.dispatchEvent(new PointerEvent('pointermove',{bubbles:true,pointerType:'mouse',
                pointerId:1,buttons:1,clientX:start.x+6*i+2*j,clientY:start.y}));
            }
            if(draws!==i)throw Error('synchronous or missed draw at burst '+i);
            await tick();
            frames.push(draws);
            checkPose(6*(i+1));
          }
          await tick();await tick();
          checkPose(72);
          if(!c.hasPointerCapture(1))throw Error('lost capture during drain');
          return {frames,draws};
        }finally{
          for(const [name,draw] of originals)proto[name]=draw;
        }
      },start);
      await page.mouse.up();
      assert.deepEqual(cadence,{frames:Array.from({length:12},(_,i)=>i+1),draws:12},
        'frame-paced camera bursts should draw once each without trailing work');
      assert(!original.equals(await first.screenshot()),'camera did not orbit');
      await page.keyboard.press('Home');
    }
    const highlighted = async (index=0) => {
      const {data} = PNG.sync.read(await canvas.nth(index).screenshot());
      let pixels = 0;
      for (let i=0;i<data.length;i+=4) {
        if (data[i]>245 && Math.abs(data[i+1]-202)<5 && Math.abs(data[i+2]-105)<5) pixels++;
      }
      return pixels;
    };
    const face = await highlighted();
    assert(face>100,'face highlight missing');
    await button('Whole copy').click();
    assert(await highlighted()>face,'whole-copy highlight did not expand');
    for (const i of [1,2]) assert(await highlighted(i)>100,'missing linked highlight');
    await button('Top').click();
    const withEdges = await canvas.first().screenshot();
    await button('Edges').click();
    assert(!withEdges.equals(await canvas.first().screenshot()),'edge toggle left canvas unchanged');
    await button('Fit').click();
    const main = page.locator('section').first();
    await main.locator('[data-handle=tz]').waitFor({state:'detached'});
    await button('Isometric').click();
    await main.locator('[data-handle=tz]').waitFor();
    const pivot = page.locator('#position');
    const initial = await pivot.innerText();
    const z=main.locator('[data-handle=tz]');
    await z.hover();
    await page.mouse.down();
    await page.waitForFunction(()=>document.querySelector('nav button').disabled);
    await main.evaluate(el=>el.style.transform='translateY(-30px)');
    await page.mouse.up();
    await page.waitForFunction(()=>!document.querySelector('nav button').disabled);
    await main.evaluate(el=>el.style.transform='');
    assert.equal(await pivot.innerText(),initial,'layout shift committed a placement');
    for (const cancel of [true,false]) {
      const grip = main.locator('[data-handle=tx]');
      await grip.hover();
      await page.mouse.down();
      await page.waitForFunction(()=>document.querySelector('nav button').disabled);
      const b = await grip.boundingBox();
      await page.mouse.move(b.x+60,b.y+35,{steps:6});
      await page.waitForFunction(s=>document.querySelector('#position').textContent!==s,initial);
      if (cancel) await page.keyboard.press('Escape');
      await page.mouse.up();
      await page.waitForFunction(()=>!document.querySelector('nav button').disabled);
      assert.equal((await pivot.innerText())===initial,cancel);
    }
    const ring=main.locator('[data-handle=rz]');
    await ring.hover();
    const beforeTurn=await canvas.first().screenshot();
    const r=await ring.boundingBox();
    await page.mouse.down();
    await page.waitForFunction(()=>document.querySelector('nav button').disabled);
    await page.mouse.move(r.x+27,r.y+25,{steps:8});
    await page.mouse.up();
    await page.waitForFunction(()=>!document.querySelector('nav button').disabled);
    assert(!beforeTurn.equals(await canvas.first().screenshot()),'rotation left canvas unchanged');
    const open = buffer=>page.locator('input').setInputFiles({
      name:'local.stl', mimeType:'application/octet-stream',buffer
    });
    const facet = Buffer.alloc(134);
    facet.writeUInt32LE(1,80);
    facet.writeFloatLE(70,108);
    facet.writeFloatLE(30,124);
    await open(facet);
    await page.waitForFunction(()=>document.querySelector('output').textContent.includes('Select'));
    const valid = await pivot.innerText();
    for (const bytes of [Buffer.alloc(10),Buffer.alloc(4194305)]) {
      await open(bytes);
      await page.getByRole('alert').filter({hasText:bytes.length===10 ? /invalid/ : /exceeds/}).waitFor();
      assert.equal(await pivot.innerText(),valid);
    }
    await button('Sample').click();
    await button('View tools').click();
    const hoverLabel=page.getByText(/^Hover: copy/);
    const settleHover=()=>first.evaluate(async()=>{
      for(let i=0;i<4;i++)await new Promise(requestAnimationFrame);
    });
    const acquireHover=async(sample=point)=>{
      await settleHover();
      assert.equal(await hoverLabel.count(),0,'stale hover before acquisition');
      const before=await first.boundingBox();
      // The component intentionally skips moves during pending frames.
      // Retry only acquisition; no pointerleave or moves during invalidation.
      for(let attempt=0;attempt<4;attempt++){
        await first.evaluate((c,p)=>{
          const rect=c.getBoundingClientRect();
          c.dispatchEvent(new PointerEvent('pointermove',{bubbles:true,pointerType:'mouse',
            clientX:rect.x+p.x,clientY:rect.y+p.y}));
        },sample);
        await settleHover();
        if(await hoverLabel.count()){
          assert.deepEqual(await first.boundingBox(),before,'hover moved its own target');
          return;
        }
      }
      assert.fail('no fresh hover on sample');
    };
    const activate=name=>button(name).evaluate(b=>{
      if(b.disabled)throw Error('disabled '+b.textContent);
      b.click();
    });
    await first.focus();
    await acquireHover();
    assert.equal(await hoverLabel.innerText(),`Hover: ${selected.toLowerCase()}`);
    for(const i of [1,2]){
      const axes=()=>page.locator('section').nth(i).locator('line[x1="50"][y1="50"]')
        .evaluateAll(lines=>lines.map(l=>[l.getAttribute('x2'),l.getAttribute('y2')]));
      const originalAxes=await axes();
      assert.equal(originalAxes.length,3);
      await canvas.nth(i).press('ArrowRight');
      await settleHover();
      assert.notDeepEqual(await axes(),originalAxes);
      assert.equal(await hoverLabel.count(),1,'another camera cleared an unrelated hover');
      await canvas.nth(i).press('Home');
      await settleHover();
      assert.deepEqual(await axes(),originalAxes,'Home changed the view preset');
      assert.equal(await hoverLabel.count(),1,'unrelated Home cleared hover');
    }
    await first.focus();
    await page.keyboard.press('Shift+ArrowLeft');
    await hoverLabel.waitFor({state:'detached'});
    await page.keyboard.press('Home');
    await acquireHover();
    await activate('View tools');
    await hoverLabel.waitFor({state:'detached'});
    await activate('View tools');
    await acquireHover();
    for(const action of ['Move +1 mm X','Undo move']){
      await activate(action);
      await hoverLabel.waitFor({state:'detached'});
      await acquireHover();
    }
    const fullWidth=await first.evaluate(c=>c.width);
    await first.evaluate(c=>c.closest('.views').style.width='75%');
    await hoverLabel.waitFor({state:'detached'});
    await page.waitForFunction(w=>document.querySelector('canvas').width<w*.9,fullWidth);
    await acquireHover(await solidPoint());
    await first.evaluate(c=>c.closest('.views').style.width='');
    await page.waitForFunction(w=>document.querySelector('canvas').width===w,fullWidth);
    await hoverLabel.waitFor({state:'detached'});
    await acquireHover();
    if(!gpu&&backend==='wgpu'){
      const move=async(hold,sample)=>first.evaluate(async(c,{hold,sample})=>{
        const raf=window.requestAnimationFrame.bind(window);
        const queue=[];
        const proto=WebGL2RenderingContext.prototype;
        const originals=['drawElements','drawElementsInstanced'].map(name=>[name,proto[name]]);
        let draws=0;
        for(const [name,draw] of originals)proto[name]=function(...args){
          if(this.canvas===c)draws++;
          return draw.apply(this,args);
        };
        try{
          if(hold){
            window.requestAnimationFrame=f=>queue.push(f);
            [...document.querySelectorAll('button')].find(b=>b.textContent==='Edges').click();
            for(let i=0;i<6&&queue.length<3;i++)await new Promise(raf);
            if(queue.length<3||draws)throw Error('failed to hold linked edge draws');
          }
          const b=c.getBoundingClientRect();
          c.dispatchEvent(new PointerEvent('pointermove',{bubbles:true,pointerType:'mouse',
            clientX:b.left+sample.x,clientY:b.top+sample.y}));
          window.requestAnimationFrame=raf;
          queue.forEach(f=>raf(f));
          for(let i=0;i<5;i++)await new Promise(raf);
          if(hold&&!draws)throw Error('missing Orbit submission on release');
        }finally{
          window.requestAnimationFrame=raf;
          for(const [name,draw] of originals)proto[name]=draw;
        }
      },{hold,sample});
      const miss={x:4,y:4};
      for(const [hold,sample] of [[false,miss],[true,miss],[true,point]]){
        const label=await hoverLabel.innerText();
        await move(hold,sample);
        assert.equal(await hoverLabel.count(),0,`hover at ${JSON.stringify(sample)}, pending=${hold}`);
        await acquireHover();
        assert.equal(await hoverLabel.innerText(),label);
      }
      const cdp=await page.context().newCDPSession(page);
      const framing=()=>first.evaluate(c=>{
        const b=c.getBoundingClientRect();
        return {css:[b.width,b.height],w:c.width,h:c.height,dpr:devicePixelRatio};
      });
      const initial=await framing();
      for(const deviceScaleFactor of [initial.dpr===1.75?1:1.75,initial.dpr]){
        const before=await framing();
        await changeScale(page,cdp,deviceScaleFactor,deviceScaleFactor===initial.dpr?'':'screen');
        await page.waitForFunction(w=>document.querySelector('canvas').width!==w,before.w);
        await settleHover();
        const after=await framing();
        assert.deepEqual(before.css,after.css);
        assert.equal(after.dpr,deviceScaleFactor);
        assert.notEqual(before.w*after.h,after.w*before.h);
        assert.equal(await hoverLabel.count(),0,'stale hover after display scale change');
        await acquireHover();
      }
      // Keep this session until browser.close(). Detaching here resets
      // the emulated DPR to 1 until Playwright takes its next screenshot.
      assert.equal((await framing()).dpr,dpr);
    }
    // A real captured move below the 4 px dead zone leaves the pose alone.
    // Clear on capture even if moving one pixel would pick the same face.
    await first.scrollIntoViewIfNeeded();
    const position=await first.boundingBox();
    const x=position.x+point.x,y=position.y+point.y;
    await page.mouse.move(x,y);
    await settleHover();
    assert.equal(await hoverLabel.count(),1);
    await page.mouse.down();
    assert(await first.evaluate(c=>c.hasPointerCapture(1)));
    await page.mouse.move(x+1,y);
    await settleHover();
    assert.equal(await hoverLabel.count(),0,'hover while captured');
    await page.mouse.up();
    await settleHover();
    assert.equal(await hoverLabel.count(),0,'stale hover after release');
    await page.mouse.move(1,1);
    const directions=page.getByRole('combobox');
    for(let i=0;i<26;i++){
      await directions.selectOption(String(i));
      await page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r()))));
      assert.equal(await directions.inputValue(),String(i));
    }
    await button('Grid XY').click();
    await main.getByText(/^XY ·/).waitFor();
    await button('Perspective').click();
    await button('Isolate first copy').click();
    await button('Ghost second copy').click();
    await main.getByText('X-ray context',{exact:true}).waitFor();
    assert(await main.locator('path[stroke-dasharray="5 4"]').evaluate(p=>p.getTotalLength()>0));
    await button('Isolate first copy').click();
    await button('Perspective').click();
    await button('Isometric').click();
    await button('Pick at pivot 1').click();
    await button('Set mesh anchor').click();
    await button('Pick at pivot 2').click();
    await main.getByText(/mm \(mesh\)/).waitFor();
    // The host returns the pivot readout to copy 1 on selection reset.
    await button('Pick at pivot 1').click();
    const beforeMove=await pivot.innerText();
    await button('Move +1 mm X').click();
    await page.waitForFunction(value=>document.querySelector('#position').textContent!==value,beforeMove);
    await page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r()))));
    await main.locator('[data-handle=tx]').hover();
    await page.mouse.down();
    await page.waitForFunction(()=>document.querySelector('nav button').disabled);
    await page.mouse.up();
    await page.waitForFunction(()=>!document.querySelector('nav button').disabled);
    const startEdit=async()=>{
      const baseline=await pivot.innerText();
      const grip=main.locator('[data-handle=tx]');
      await grip.hover();
      const b=await grip.boundingBox();
      await page.mouse.down();
      await page.waitForFunction(()=>document.querySelector('nav button').disabled);
      await page.mouse.move(b.x+60,b.y+35,{steps:6});
      await page.waitForFunction(p=>document.querySelector('#position').textContent!==p,baseline);
      return baseline;
    };
    const committed=await startEdit();
    await first.evaluate(c=>c.closest('.views').style.width='85%');
    await page.waitForFunction(()=>!document.querySelector('nav button').disabled);
    assert.equal(await pivot.innerText(),committed,'resize failed to roll back');
    await page.mouse.up();
    await first.evaluate(c=>c.closest('.views').style.width='');
    await settleHover();
    assert.equal(await pivot.innerText(),committed,'release recommitted after resize');
    await button('Undo move').click();
    await page.waitForFunction(value=>document.querySelector('#position').textContent===value,beforeMove);
    await button('View tools').click();
    await button('Sample').click();
    await main.evaluate(s=>s.style.display='none');
    await page.waitForFunction(()=>document.querySelector('canvas').width===1);
    await main.evaluate(s=>s.style.display='');
    await ready();
    // A real loss on a live surface must reach the shared host. Remount all
    // views and verify that the two remaining live contexts are freed too.
    const lose=()=>canvas.first().evaluate((c,gpu)=>gpu?
      c.getContext('webgpu').getConfiguration().device.destroy():
      c.getContext('webgl2').getExtension('WEBGL_lose_context').loseContext(),gpu);
    const lost=page.getByRole('alert').filter({hasText:/(context|device) lost/i});
    const previous=await canvas.first().elementHandle();
    await activate('View tools');
    await acquireHover();
    await lose();
    await lost.waitFor();
    await hoverLabel.waitFor({state:'detached'});
    await activate('Retry viewport');
    await previous.waitForElementState('hidden');
    await previous.dispose();
    await ready();
    await acquireHover();
    await activate('Remount');
    await hoverLabel.waitFor({state:'detached'});
    await ready();
    await acquireHover();
    await button('View tools').click();
    await settleHover();
    const oldPivot=await startEdit();
    await lose();
    await lost.waitFor();
    await page.mouse.up();
    await page.waitForFunction(()=>!document.querySelector('nav button').disabled);
    assert.equal(await pivot.innerText(),oldPivot);
    await button('Retry at half resolution without AA or shadows').click();
    await page.waitForFunction(()=>!document.querySelector('[role=alert]') &&
        document.querySelector('canvas').width===Math.round(document.querySelector('canvas').getBoundingClientRect().width*devicePixelRatio/2));
    for (let n=0;n<6;n++) {
      const old = await canvas.elementHandles();
      await button('Remount').click();
      for (const handle of old) {
        await handle.waitForElementState('hidden');
        if(!gpu) await page.waitForFunction(c=>c.getContext('webgl2').isContextLost(),handle);
        await handle.dispose();
      }
      await ready();
    }
    if (backend==='wgpu') {
      await button('Compare').click();
      await page.locator('section small').filter({hasText:'CPU submit'}).nth(1).waitFor();
      await page.addStyleTag({content:'section small{visibility:hidden}'});
      assert.equal(await canvas.count(),2);
      // At fractional DPR the same backing pixels can land at different
      // subpixel offsets. Adjust only the gap for these test screenshots.
      // Four CSS pixels are whole device pixels at every tested quarter step.
      if(!Number.isInteger(dpr))await canvas.first().evaluate(c=>{
        const panel=c.closest('section'),grid=panel.parentElement;
        const w=panel.getBoundingClientRect().width;
        const gap=parseFloat(getComputedStyle(grid).columnGap);
        const before=c.getBoundingClientRect();
        grid.style.gridTemplateColumns=`repeat(2,${w}px)`;
        grid.style.columnGap=`${Math.floor((w+gap)/4)*4-w}px`;
        const [a,b]=[...grid.querySelectorAll('canvas')].map(view=>view.getBoundingClientRect());
        if(a.width!==before.width||a.height!==before.height||
            a.width!==b.width||a.height!==b.height||a.top!==b.top||
            !Number.isInteger(b.left-a.left)||!Number.isInteger((b.left-a.left)*devicePixelRatio))
          throw Error('unaligned comparison crops');
      });
      // Input and a producer RAF are registered in the same task. The next
      // input must not split two views sharing a camera across different poses.
      await button('Legacy').click();
      await page.evaluate(async()=>{
        const tick=()=>new Promise(requestAnimationFrame);
        for(let i=0;i<4;i++)await tick();
        const views=[...document.querySelectorAll('canvas')];
        const check=step=>{
          for(const [i,c] of views.entries()){
            const axes=[...c.parentElement.querySelectorAll('line[x1="50"][y1="50"]')];
            const yaw=Math.PI/4-step*.16;
            if(axes.length!==3||![Math.cos(yaw),Math.sin(yaw)].every((v,j)=>
              Math.abs(+axes[j].getAttribute('x2')-50-32*v)<.001))
              throw Error(`linked camera ${i} disagrees at step ${step}`);
          }
        };
        check(0);
        for(let i=0;i<12;i++){
          views[i%2].dispatchEvent(new KeyboardEvent('keydown',{bubbles:true,key:'ArrowRight'}));
          await tick();
          check(i+1);
        }
        await tick();await tick();
        check(12);
      });
      const crops=new Map();
      const counter=page.locator('section small').last();
      for (const [name,scale,samples,shadow] of [
        ['Legacy',1,1],['Light only',1,1],['Key shadows',1,1,true],
        ['Scale only',1.25,1],['AA only',1,4],['Wide edges',1,1],['Fast',.65,1],['High',1.25,4]
      ]) {
        const before=Number(await counter.getAttribute('data-submissions'));
        assert(before>0);
        // The linked-camera test already selected Legacy. Resetting the
        // two rotated views must produce the new Legacy submission.
        await button(name==='Legacy'?'Reset cameras':name).click();
        await page.waitForFunction(n=>Number(document.querySelectorAll('section small')[1].dataset.submissions)>n,before);
        assert.equal(await page.evaluate(()=>devicePixelRatio),dpr);
        const {width,height}=await canvas.last().boundingBox();
        const w=Math.round(width*dpr*scale),h=Math.round(height*dpr*scale);
        const bytes=w*h*(samples===4?36:8)+(shadow?4194304:0);
        const expected=`${w}×${h} · ${samples}× AA · ${(bytes/1048576).toFixed(1)} MiB`;
        assert((await counter.textContent()).includes(expected),`${name}: expected ${expected}`);
        assert.deepEqual(await canvas.evaluateAll(cs=>cs.map(c=>c.getAttribute('aria-label').split('.')[0])),
          ['Classic view',`Comparison: ${name}`]);
        const [left,right]=await Promise.all([0,1].map(i=>canvas.nth(i).screenshot(
          process.env.CROPS?{path:`${process.env.CROPS}/${name}-${i}.png`}:{})));
        assert.equal(left.equals(right),name==='Legacy',name);
        for(const [prior,image] of crops)assert(!image.equals(right),`${name} matched ${prior}`);
        crops.set(name,right);
      }
      const before=await canvas.last().screenshot();
      await canvas.first().hover(); await page.mouse.down();
      await page.mouse.move(119,260,{steps:10});await page.mouse.up();
      assert(!before.equals(await canvas.last().screenshot()));
      await button('Reset cameras').click();
      if(gpu){
        // A failed request must leave each canvas available for WebGL2.
        for (const stage of ['adapter', 'device']) {
          const failure = await page.addInitScript(stage => {
            if (stage === 'adapter') {
              GPU.prototype.requestAdapter = async () => null;
            } else {
              GPUAdapter.prototype.requestDevice = async () => { throw new Error('device unavailable'); };
            }
          }, stage);
          await page.reload();
          await failure.dispose();
          await ready(false);
          for (const title of await page.locator('section small').evaluateAll(nodes => nodes.map(n => n.title))) {
            assert(title.includes(`fallback after WebGPU: ${stage}:`), title);
          }
          await solidPoint();
        }
        await page.addInitScript(()=>Object.defineProperty(GPUCanvasContext.prototype,'getConfiguration',{value:undefined}));
        await page.reload();
        await page.getByRole('alert').filter({hasText:/monitoring unavailable/}).nth(2).waitFor();
      }
    }
  }
  }
  assert.deepEqual(errors,[]);
  console.log(browser.version(), triangle?'triangle':`demo ${backend}`,gpu?'WebGPU':'WebGL2',
    reload?'reload and local-only checks passed':'initial navigation and local-only checks passed');
} finally {
  await browser?.close();
  server.close();
}
