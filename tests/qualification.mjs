// Chromium-only probes. Run on a disposable page, never in the distributed app.
import assert from 'node:assert/strict';
import {appendFileSync,writeFileSync,readFileSync,readdirSync} from 'node:fs';
import {createHash} from 'node:crypto';

export function observe(){
  const q=window.q={draws:[0,0,0],late:0,times:null,requests:[],created:0};
  const get=HTMLCanvasElement.prototype.getContext;
  const seen=new WeakSet();
  HTMLCanvasElement.prototype.getContext=function(...args){
    const result=get.apply(this,args);
    if(result && args[0]==='webgl2' && !seen.has(result)){
      seen.add(result);
      q.created++;
    }
    return result;
  };
  const proto=WebGL2RenderingContext.prototype;
  const draw=proto.drawElementsInstanced;
  const pending=new WeakSet();
  proto.drawElementsInstanced=function(...args){
    const value=draw.apply(this,args);
    if(!pending.has(this)){
      pending.add(this);
      queueMicrotask(()=>{
        const t=performance.now();
        pending.delete(this);
        const i=Array.from(document.querySelectorAll('canvas')).indexOf(this.canvas);
        if(i<0){q.late++;return;}
        q.draws[i]++;
        q.times?.[i].push(t);
      });
    }
    return value;
  };
  q.canvases=()=>[...document.querySelectorAll('canvas')];
  q.button=text=>[...document.querySelectorAll('button')].find(b=>b.textContent===text);
  q.frame=()=>new Promise(r=>requestAnimationFrame(r));
  q.until=async test=>{
    const deadline=performance.now()+8000;
    while(!test()){
      if(performance.now()>deadline)throw Error(`timeout ${test}: ${document.querySelector('[role=alert]')?.innerText}`);
      await q.frame();
    }
  };
  q.ready=async before=>{
    await q.until(()=>q.draws.every((n,i)=>n>before[i]) && q.canvases().length===3 &&
      q.canvases().every(c=>c.parentNode.querySelector('[data-handle]')));
    if(q.late || document.querySelector('[role=alert]')) throw Error('late submission or alert');
  };
}

export async function qualify(page,mode,errors,root){
  const hash=createHash('sha256');
  for(const name of readdirSync(root,{recursive:true}).sort().filter(n=>/\.(html|js|wasm|css)$/.test(n))){
    hash.update(name).update(readFileSync(`${root}/${name}`));
  }
  const identity={schema:5,revision:process.env.REVISION??'development',bundle:hash.digest('hex'),
    browser:page.context().browser().version(),flags:process.env.CHROME_ARGS??'GL defaults'};
  const watchdog=setTimeout(()=>{console.error('qualification timeout');process.exit(2);},
    {smoke:120000,motion:300000,stress:2400000,hour:3900000}[mode]);
  watchdog.unref();
  const full=mode!=='smoke';
  const file=process.env.TRACE;
  assert(file && ['stress','hour','motion','smoke'].includes(mode));
  writeFileSync(file,'',{flag:'wx'});
  const cdp=await page.context().newCDPSession(page);
  const gc=process.env.FORCE_GC!=='0';
  const record=async (phase,n,data={})=>{
    if(gc)await cdp.send('HeapProfiler.collectGarbage');
    const heap=await cdp.send('Runtime.getHeapUsage');
    const dom=await cdp.send('Memory.getDOMCounters');
    const state=await page.evaluate(()=>({time:performance.now(),created:q.created,late:q.late,
      navigation:performance.getEntriesByType('navigation')[0].type,timeOrigin:performance.timeOrigin,
      toolsOpen:!!q.button('Move +1 mm X'),elements:document.getElementsByTagName('*').length,
      draws:q.draws,retainedTimes:probe.draws.length,wasm:probe.memory.buffer.byteLength,uploads:probe.uploads,
      size:q.canvases().map(c=>[c.width,c.height]),dpr:devicePixelRatio,visibility:document.visibilityState,
      adapter:document.querySelector('section small').title}));
    appendFileSync(file,JSON.stringify({...identity,mode,phase,n,gc,heap,dom,...state,...data,errors})+'\n');
    assert.deepEqual(errors,[]);
    assert.equal(state.late,0);
    assert(state.draws.every(n=>n>0));
  };
  await page.evaluate(()=>q.ready([0,0,0]));
  const tools=async open=>page.evaluate(async open=>{
    q.button('View tools').click();
    await q.until(()=>!!q.button('Move +1 mm X')===open);
    await q.frame();await q.frame();
  },open);
  await record('start',0);
  if(mode==='motion'||mode==='smoke'){
    for(const hz of full?[30,60,120,'irregular','stall']: [60]){
      const data=await page.evaluate(async ({hz,count})=>{
        q.button('Fit').click();
        await q.frame();await q.frame();await q.frame();
        const uploads=probe.uploads;
        const baseline=q.draws.slice();
        const c=q.canvases()[0];
        const events=[];
        const delta=hz==='irregular'?[7,31,20,9]:[1000/(hz==='stall'?60:hz)];
        q.times=[[],[],[]];
        let next=performance.now();
        for(let i=0;i<count;i++){
          if(hz==='stall' && i===180)next+=250;
          await new Promise(r=>setTimeout(r,Math.max(0,next-performance.now())));
          events.push(performance.now());
          c.dispatchEvent(new WheelEvent('wheel',{bubbles:true,cancelable:true,deltaY:i%2?12:-12}));
          next+=delta[i%delta.length];
        }
        await q.frame();await q.frame();await q.frame();
        const times=q.times;q.times=null;
        return {hz,events,times,baseline,uploadsBefore:uploads,uploadDelta:probe.uploads-uploads};
      },{hz,count:full?(hz===120?900:500):30});
      await record('wheel',data.events.length,data);
      assert.equal(data.uploadDelta,0);
      const draws=data.times.map(t=>t.length);
      assert.deepEqual(draws.slice(1),[0,0],'secondary views redrew during wheel zoom');
      assert(draws[0]>5,`only ${draws[0]} active view submissions for ${data.events.length} wheel events at ${hz} Hz`);
    }
  }
  if(mode==='hour'){
    const started=Date.now();
    for(let i=0;i<60*4;i++){
      const phase=['moving','idle','churn','idle'][i%4];
      const restore={};
      if(i%4===0){
        await page.evaluate(async ()=>{
          const previous=q.draws.slice();
          const views=document.querySelector('.views');
          views.style.display='none';
          await q.until(()=>q.canvases().every(c=>c.width===1 && c.height===1));
          views.style.display='';
          await q.ready(previous);
          await q.frame();
        });
        if(gc)await cdp.send('HeapProfiler.collectGarbage');
        restore.restoreHeap=await cdp.send('Runtime.getHeapUsage');
      }
      const before=await page.evaluate(()=>q.draws);
      if(phase==='moving')restore.afterRestore=before;
      const activity=await page.evaluate(async phase=>{
        const start=performance.now(),end=start+15000;
        let actions=0,previous=start,lastActionMs=0,maxGapMs=0;
        const churnDeltas=[];
        let lastDraws=q.draws.slice();
        const finishToggle=()=>{
          churnDeltas.push(q.draws.map((v,i)=>v-lastDraws[i]));
          lastDraws=q.draws.slice();
        };
        while(performance.now()<end){
          const now=performance.now();
          maxGapMs=Math.max(maxGapMs,now-previous);
          previous=now;
          if(phase!=='idle'){actions++;lastActionMs=now-start;}
          if(phase==='moving')q.canvases()[0].dispatchEvent(new KeyboardEvent('keydown',{bubbles:true,key:'ArrowRight'}));
          if(phase==='churn'){
            if(actions>1)finishToggle();
            q.button('Edges').click();
          }
          await new Promise(r=>setTimeout(r,phase==='moving'?33:250));
        }
        const stopped=performance.now();
        maxGapMs=Math.max(maxGapMs,stopped-previous);
        await q.frame();await q.frame();
        if(phase==='churn')finishToggle();
        return {actions,lastActionMs,maxGapMs,churnDeltas,activeMs:stopped-start,drainMs:performance.now()-stopped};
      },phase);
      const after=await page.evaluate(()=>q.draws);
      await record(phase,i+1,{elapsed:Date.now()-started,...activity,...restore});
      if(phase==='idle')assert.deepEqual(before,after);
      else assert(after[0]>before[0]);
    }
  }
  if(mode==='stress'||mode==='smoke'){
    for(const [phase,target] of Object.entries({cancel:1000,loss:100,mount:1000,resize:1000,scene:5000,motion:10000})){
      const total=full?target:4;
      if(phase==='scene')await tools(true);
      await record(phase,0);
      for(let n=0;n<total;){
        const count=Math.min(phase==='loss'?10:100,total-n);
        const counts=await page.evaluate(async ({phase,count})=>{
          const before=q.draws.slice(),uploads=probe.uploads;
          const pivot=()=>document.querySelector('#position').textContent;
          const initial=phase==='scene'?pivot():null;
          if(phase==='cancel'){
            // Hold adapter promises while the real Dioxus mount is removed.
            Object.defineProperty(navigator,'gpu',{configurable:true,value:{
              requestAdapter:()=>new Promise(r=>q.requests.push(r))
            }});
            q.button('Remount').click();
            await q.until(()=>q.requests.length===3);
          }
          for(let i=0;i<count;i++){
            const prev=q.draws.slice();
            const old=q.canvases();
            if(phase==='mount'||phase==='cancel'){
              const next=phase==='cancel'?q.requests.splice(0):[];
              q.button('Remount').click();
              if(phase==='cancel'){
                await q.until(()=>q.requests.length===3);
                next.forEach(resolve=>resolve(null));
              }else{
                await q.ready(prev);
                if(old.some(c=>!c.getContext('webgl2').isContextLost()))throw Error('retained context');
              }
              if(old.some(c=>c.isConnected))throw Error('retained canvas');
            }else if(phase==='loss'){
              old[0].getContext('webgl2').getExtension('WEBGL_lose_context').loseContext();
              await q.until(()=>q.button('Retry viewport'));
              q.button('Retry viewport').click();
              await q.until(()=>q.draws[0]>prev[0]);
              if(old[0].isConnected)throw Error('reused lost surface');
            }else if(phase==='resize'){
              document.querySelector('.views').style.width=i%2?'100%':'90%';
              q.button('Studio lighting').click();
              await q.ready(prev);
              await q.until(()=>q.canvases().every(c=>{
                const r=c.getBoundingClientRect();
                return c.width===Math.round(r.width*devicePixelRatio) && c.height===Math.round(r.height*devicePixelRatio);
              }));
            }else if(phase==='scene'){
              q.button(i%2?'Undo move':'Move +1 mm X').click();
              await q.ready(prev);
              if((pivot()===initial)!==Boolean(i%2))throw Error('wrong pivot after placement or undo');
            }else{
              const c=old[0];
              if(i%3)c.dispatchEvent(new KeyboardEvent('keydown',{bubbles:true,key:i%2?'ArrowLeft':'ArrowRight',shiftKey:i%4===0}));
              else c.dispatchEvent(new WheelEvent('wheel',{bubbles:true,cancelable:true,deltaY:i%2?12:-12}));
              await q.until(()=>q.draws[0]>prev[0]);
            }
          }
          if(phase==='cancel'){
            Object.defineProperty(navigator,'gpu',{configurable:true,value:undefined});
            q.requests.splice(0).forEach(resolve=>resolve(null));
            await q.ready(before);
          }
          // A ResizeObserver delivery can schedule a follow-up submission
          // after the appearance change already drew at the new size.
          if(phase==='resize'){await q.frame();await q.frame();}
          if(document.querySelector('[role=alert]'))throw Error('unexpected error');
          return {delta:q.draws.map((v,i)=>v-before[i]),uploadDelta:probe.uploads-uploads};
        },{phase,count});
        n+=count;
        await record(phase,n,counts);
        if(phase==='motion')assert.equal(counts.uploadDelta,0);
        if(phase==='cancel')assert.deepEqual(counts.delta,[1,1,1]);
      }
      if(phase==='scene')await tools(false);
    }
  }
  await record('complete',1);
  clearTimeout(watchdog);
}
