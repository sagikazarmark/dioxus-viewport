import assert from 'node:assert/strict';
import {readFile, readdir} from 'node:fs/promises';
import {gzipSync} from 'node:zlib';

// Installed only for `just compare`. Measure CPU submission, not presentation.
export function instrument() {
  const probe = window.probe = {draws:[], clicks:[], uploads:0};
  for (const name of ['instantiateStreaming','instantiate']) {
    const original = WebAssembly[name];
    WebAssembly[name] = async (...args) => {
      const result = await original(...args);
      probe.memory = (result.instance ?? result).exports.memory;
      return result;
    };
  }
  const gl = WebGL2RenderingContext.prototype;
  const seen = new WeakSet();
  let views = 0, release;
  addEventListener('pointerup', e=>{
    if (e.target === document.querySelector('canvas')) release = performance.now();
  },true);
  for (const name of ['bufferData','bufferSubData','drawElements','drawElementsInstanced']) {
    const original = gl[name];
    gl[name] = function(...args) {
      const result = original.apply(this,args);
      if (name.startsWith('buffer')) {
        if (args[0]===this.ARRAY_BUFFER || args[0]===this.ELEMENT_ARRAY_BUFFER) probe.uploads++;
      } else {
        const now = performance.now();
        if (args[1] > 100000) probe.grid = true;
        if (!seen.has(this)) {
          seen.add(this);
          if (++views===3) probe.startup = now;
        }
        if (this.canvas === document.querySelector('canvas') && !probe.inDraw) {
          probe.inDraw = true;
          // Both instances are issued synchronously within one animation callback.
          queueMicrotask(()=>{
            const end = performance.now();
            if(window.q) probe.draws[0]=end;
            else probe.draws.push(end);
            if (release !== undefined) probe.clicks.push(end-release);
            release = undefined;
            probe.inDraw = false;
          });
        }
      }
      return result;
    };
  }
}

function grid(n) {
  const data = Buffer.alloc(84+100*n*n);
  data.writeUInt32LE(2*n*n,80);
  let offset = 84;
  for (let x=0;x<n;x++) for (let y=0;y<n;y++) {
    for (const tri of [[x,y,x+1,y,x+1,y+1],[x,y,x+1,y+1,x,y+1]]) {
      for (let i=0;i<6;i++) data.writeFloatLE(tri[i],offset+12+4*(i+Math.floor(i/2)));
      offset += 50;
    }
  }
  return data;
}

function stats(values) {
  const sorted = values.toSorted((a,b)=>a-b);
  const at = p=>Number(sorted[Math.ceil(sorted.length*p)-1].toFixed(2));
  assert(sorted.length>0 && sorted.every(Number.isFinite));
  const median=(sorted[(sorted.length-1)>>1]+sorted[sorted.length>>1])/2;
  return {n:values.length,median,p95:at(.95),p99:at(.99),worst:sorted.at(-1),raw:values};
}

export async function measure(page,ready,root,backend) {
  const files = (await readdir(`${root}/assets`)).filter(f=>/\.(js|wasm|css)$/.test(f));
  assert.equal(files.length,3,'stale demo assets');
  let raw = 0, gzip = 0;
  for (const file of ['index.html',...files.map(f=>`assets/${f}`)]) {
    const data = await readFile(`${root}/${file}`);
    raw += data.length;
    gzip += gzipSync(data,{level:9}).length;
  }
  const starts = [];
  for (let i=0;i<5;i++) {
    await page.reload();
    await ready();
    starts.push(await page.evaluate(()=>probe.startup));
  }
  const canvas = page.locator('canvas').first();
  await page.locator('input').setInputFiles({
    name:'grid.stl', mimeType:'application/octet-stream',buffer:grid(168)
  });
  await page.waitForFunction(()=>probe.grid);
  await page.getByRole('button',{name:'Top',exact:true}).click();
  const settle = ()=>page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r()))));
  await settle();
  const box = await canvas.boundingBox();
  const uploads = await page.evaluate(()=>probe.uploads);
  for (let i=0;i<21;i++) {
    const x = box.x+box.width*(i%2 ? .70 : .30);
    await page.mouse.click(x,box.y+box.height*.42);
    await page.waitForFunction(i=>probe.clicks.length===i+1 &&
      document.querySelector('output').textContent.startsWith(`Copy ${1+i%2} · Face`),i);
  }
  await settle();
  const clicks = await page.evaluate(()=>probe.clicks.slice(1));
  assert.equal(clicks.length,20);
  await page.mouse.move(box.x+30,box.y+30);
  await page.mouse.down();
  const result = await page.evaluate(async ()=>{
    probe.draws = [];
    const c = document.querySelector('canvas');
    const {x,y} = c.getBoundingClientRect();
    // Repeat the original path in both directions. Keep one continuous
    // capture; never include release or another gesture in its intervals.
    const inputs=[];
    let captured=true;
    const losses=[];
    const lost=e=>{if(e.pointerId===1)losses.push(performance.now());};
    c.addEventListener('lostpointercapture',lost);
    for (let i=1;i<=720;i++) {
      await new Promise(requestAnimationFrame);
      captured &&= c.hasPointerCapture(1);
      const step=90-Math.abs(90-i%180);
      inputs.push(performance.now());
      c.dispatchEvent(new PointerEvent('pointermove',{bubbles:true,pointerId:1,buttons:1,
        clientX:x+30+step*3,clientY:y+30+step}));
    }
    await new Promise(requestAnimationFrame);
    await new Promise(requestAnimationFrame);
    c.removeEventListener('lostpointercapture',lost);
    captured &&= c.hasPointerCapture(1)&&losses.length===0;
    const gl=c.getContext('webgl2');
    const ext=gl.getExtension('WEBGL_debug_renderer_info');
    const adapter=gl.getParameter(ext?.UNMASKED_RENDERER_WEBGL??gl.RENDERER);
    return {wasmBytes:probe.memory.buffer.byteLength,captured,losses,inputs,submits:probe.draws.slice(),
      adapter,dpr:devicePixelRatio,visible:document.visibilityState==='visible',focused:document.hasFocus(),
      uploads:probe.uploads};
  });
  await page.mouse.up();
  await settle();
  const intervals=times=>times.slice(1).map((t,i)=>t-times[i]);
  const orbitMs=stats(intervals(result.submits));
  const active=intervals(result.submits.filter(t=>t<=result.inputs.at(-1)));
  const p95=active.toSorted((a,b)=>a-b)[Math.ceil(.95*active.length)-1];
  console.log(JSON.stringify({backend,raw,gzip,wasmBytes:result.wasmBytes,captured:result.captured,
    losses:result.losses,uploadDelta:result.uploads-uploads,adapter:result.adapter,dpr:result.dpr,
    visible:result.visible,focused:result.focused,headed:process.env.HEADED==='1',
    activeIntervals:active.length,activeP95:p95,
    startupMs:stats(starts),selectionMs:stats(clicks),orbitMs,
    orbitInputMs:stats(intervals(result.inputs)),inputs:result.inputs,submits:result.submits}));
  assert.equal(result.uploads,uploads,'geometry uploads during selection or orbit');
  assert(result.visible&&result.focused,'obscured or unfocused orbit');
  assert(result.captured,'lost orbit pointer capture');
  assert(active.length>=300,'insufficient active submissions');
  assert(result.submits[0]>=result.inputs[0] && result.submits.at(-1)>=result.inputs.at(-1),
    'orbit missing first or last response');
  assert(result.submits[0]-result.inputs[0]<150 && result.submits.at(-1)-result.inputs.at(-1)<150,
    'delayed orbit response');
  if(p95>33 || orbitMs.worst>150){
    console.error('HOLD: inspect sustained orbit timing',backend,p95,orbitMs.worst);
    process.exitCode=1;
  }
  await page.reload();
  await ready();
}
