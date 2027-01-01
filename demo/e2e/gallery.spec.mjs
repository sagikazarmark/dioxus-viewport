// Exercise the same gallery in development and in the built Workers bundle.
import assert from 'node:assert/strict';
import {test, expect} from '@playwright/test';
import {PNG} from 'pngjs';

const webgpu = process.env.WEBGPU === '1';
const worker = process.env.DEMO_WORKER === '1';

if (worker) {
  test('Workers serves the prepared HTML, headers and CSS licenses', async ({request}) => {
    const home = await request.get('/');
    expect(home.ok()).toBe(true);
    expect(home.headers()['x-content-type-options']).toBe('nosniff');
    expect(await home.text()).toContain('<html lang="en">');
    const notices = await request.get('/css-licenses.txt');
    expect(notices.ok()).toBe(true);
    const text = await notices.text();
    for (const name of ['tailwindcss', 'daisyui']) expect(text).toContain(name);
  });
}

test('gallery navigation, linked renderers and local STL recovery', async ({page, baseURL: origin}) => {
  assert.match(origin,/^http:\/\/127\.0\.0\.1:\d+$/);
  const errors = [];
  page.setDefaultTimeout(15000);
  page.on('pageerror', e=>errors.push(String(e)));
  page.on('console', m=>{ if (m.type()==='error') console.error(m.text()); });
  page.on('response', r=>{ if (!r.ok()) errors.push(`${r.status()} ${r.url()}`); });
  await page.route('**/*', route=>{
    const req = route.request();
    if (new URL(req.url()).origin === origin && req.method()==='GET') return route.continue();
    // dx injects an Inter import for its development overlay.
    if (!worker && req.url()==='https://fonts.googleapis.com/css2?family=Inter:wght@100..900&display=swap') {
      return route.fulfill({contentType:'text/css', body:''});
    }
    errors.push(req.url());
    return route.abort();
  });
  if (!webgpu) await page.addInitScript(()=>Object.defineProperty(navigator,'gpu',{configurable:true,value:undefined}));
  const button = name=>page.getByRole('button',{name,exact:true});
  const ready = async (path, count)=>{
    await page.waitForURL(origin+path);
    await page.waitForFunction(n=>{
      const canvases = [...document.querySelectorAll('canvas')];
      return canvases.length===n && canvases.every(c=>c.width>100 && c.height>100 &&
        c.parentElement.querySelector('line[x1="50"][y1="50"]'));
    },count);
    assert.equal(await page.locator('nav [aria-current=page]').count(),1);
    assert.equal(await page.locator('[role=alert]').count(),0);
    assert(await page.evaluate(()=>document.documentElement.scrollWidth <= innerWidth),`overflow ${path}`);
    assert.deepEqual(errors,[]);
    console.log(path, count, await page.locator('h1').innerText());
  };
  const follow = async (path,n)=>{
    await page.locator(`nav a[href="${path}"]`).click();
    await ready(path,n);
  };
  await page.goto(origin);
  await ready('/',1);
  assert.equal(await page.locator('aside').evaluate(e=>getComputedStyle(e).width),'240px');
  await button('Explode').click();
  const mounted = await page.locator('canvas').elementHandle();
  await button('Source').click();
  await expect(page.getByRole('region',{name:'Example source'})).toContainText('Scene::new');
  await button('Demo').click();
  assert(await mounted.evaluate(canvas=>canvas===document.querySelector('canvas')));
  await button('Assemble').click();
  await page.locator('[data-theme-toggle]').click();
  const theme = await page.locator('html').getAttribute('data-theme');
  await follow('/renderers',2);
  await page.reload();
  await ready('/renderers',2);
  assert.equal(await page.locator('html').getAttribute('data-theme'),theme);
  const titles = await page.locator('.reading span[title]').evaluateAll(nodes=>nodes.map(n=>n.title));
  console.log('Active renderers:',titles);
  assert.match(titles[0],webgpu ? /^WebGPU/ : /^WebGL2 \(Gl\)/);
  assert.match(titles[1],/^WebGL2 \(three-d/);
  const axes = ()=>[...document.querySelectorAll('canvas')].map(c=>
    [...c.parentElement.querySelectorAll('line[x1="50"][y1="50"]')].map(l=>l.outerHTML).join(''));
  const initial = await page.evaluate(axes);
  assert(initial[0] && initial[0]===initial[1]);
  const canvases = page.locator('canvas');
  await canvases.last().press('ArrowRight');
  await page.waitForFunction(before=>{
    const lines = [...document.querySelectorAll('canvas')].map(c=>
      [...c.parentElement.querySelectorAll('line[x1="50"][y1="50"]')].map(l=>l.outerHTML).join(''));
    return lines[0] && lines[0]!==before && lines[0]===lines[1];
  },initial[0]);
  await button('Reset camera').click();
  const pixels = async (canvas, test)=>{
    // Playwright click positions are CSS pixels, even on a HiDPI display.
    const {data,width,height} = PNG.sync.read(await canvas.screenshot({scale:'css'}));
    let count=0, point;
    for (let y=50;y<height-50;y++) for(let x=45;x<width-45;x++){
      const p=4*(y*width+x);
      if (test(data[p],data[p+1],data[p+2])) {
        if (++count===1000) point={x,y};
      }
    }
    return {count,point};
  };
  const blue = (r,g,b)=>b>130 && b-r>55;
  const orange = (r,g,b)=>r>210 && g>80 && b<135;
  const {point} = await pixels(canvases.first(),blue);
  assert(point && (await pixels(canvases.last(),blue)).count>1000);
  await canvases.first().click({position:point});
  await page.waitForFunction(()=>document.querySelector('output').textContent.includes('Face'));
  // The text updates before both renderers have presented the selected face.
  for (const canvas of await canvases.all()) {
    await expect.poll(async ()=>(await pixels(canvas,orange)).count).toBeGreaterThan(50);
  }
  await follow('/triangle',1);
  await expect(page.locator('pre')).toContainText('Mesh::indexed');
  await follow('/linked',3);
  await button('View tools').click();
  await button('Pick at pivot 1').click();
  await button('Set mesh anchor').click();
  await follow('/tools',3);
  await button('Isolate first copy').click();
  await button('Ghost second copy').click();
  await follow('/appearance',2);
  await button('Fast').click();
  await expect(page.locator('.comparison small').last()).toContainText('Fast');
  await follow('/playground',3);
  await page.locator('input[type=file]').setInputFiles({name:'invalid.stl',mimeType:'model/stl',buffer:Buffer.alloc(10)});
  await page.locator('[role=alert]').waitFor();
  await button('Sample').click();
  await page.locator('[role=alert]').waitFor({state:'detached'});
  await page.setViewportSize({width:390,height:844});
  for (const [path,n] of [['/',1],['/renderers',2],['/tools',3],['/appearance',2]]) {
    await follow(path,n);
  }
  assert.deepEqual(errors,[]);
});

test('unknown deep links offer a route back to the gallery', async ({page}) => {
  await page.goto('/missing/example');
  await expect(page.locator('[data-demo-hydrated=true]')).toBeVisible();
  await expect(page.locator('h1')).toHaveText('Page not found');
  await page.getByRole('link', {name:'Back to overview'}).click();
  await expect(page.locator('h1')).toHaveText('Interactive 3D views for Dioxus');
});
