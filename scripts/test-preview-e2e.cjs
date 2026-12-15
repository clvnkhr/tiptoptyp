// Opt-in test against the real pinned frontend. No production browser dependency.
// TIPTOPTYP_PLAYWRIGHT=/path/to/playwright TIPTOPTYP_TEST_TINYMIST=/path/to/tinymist
const { spawn } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
if (process.argv.includes('--large')) {
  require('./test-preview-partial-e2e.cjs').run().catch(error => { console.error(error); process.exitCode = 1; });
} else (async () => {
  const { chromium } = require(process.env.TIPTOPTYP_PLAYWRIGHT || 'playwright');
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'ttt-preview-e2e-'));
  const file = path.join(directory, 'main.typ');
  const source = '= First\n#link(<second>)[Continue] #link("https://example.invalid/long-destination")[Website]\n#pagebreak()\n= Second <second>\nSecond page.\n#pagebreak()\n= Third\nLast page.';
  fs.writeFileSync(file, source);
  const adapter = fs.readFileSync(path.join(__dirname, '../src/preview_navigation.js'), 'utf8');
  const partial=process.argv.includes('--partial');
  const executable = process.env.TIPTOPTYP_TEST_TINYMIST;
  assert.ok(executable, 'Set TIPTOPTYP_TEST_TINYMIST to the pinned binary');
  const server = spawn(executable, ['preview','--no-open',...(partial?['--partial-rendering=true']:[]),'--root',directory,'--host','127.0.0.1:0','--data-plane-host','127.0.0.1:0','--control-plane-host','127.0.0.1:0','--invert-colors','never',file]);
  let log = '';
  let browser;
  const watchdog = setTimeout(() => { server.kill(); process.exitCode = 1; browser?.close(); }, 60000);
  try {
    await new Promise((resolve,reject) => {
      const read = chunk => { log += chunk; if (/Static file server listening on: ([\d.:]+)/.test(log) && /Control panel server listening on: ([\d.:]+)/.test(log)) resolve(); };
      server.stdout.on('data',read); server.stderr.on('data',read);
      server.on('exit',code=>reject(Error(`Tinymist exited ${code}: ${log}`)));
      setTimeout(()=>reject(Error(`Preview startup timed out: ${log}`)),10000).unref();
    });
    const url = `http://${log.match(/Static file server listening on: ([\d.:]+)/)[1]}`;
    const control = `ws://${log.match(/Control panel server listening on: ([\d.:]+)/)[1]}`;
    browser = await chromium.launch({ headless:true, ...(process.env.TIPTOPTYP_TEST_CHROME ? {executablePath:process.env.TIPTOPTYP_TEST_CHROME}: {}) });
    const page = await browser.newPage({viewport:{width:800,height:600}});
    const errors = [], frontend = []; page.on('pageerror',e=>errors.push(e.message));
    page.on('console',message=>{const text=message.text();if(/^(recv|batch|cursor)/.test(text)){frontend.push(text);if(frontend.length>48)frontend.shift();}});
    await page.addInitScript(() => {
      window.messages = [];
      window.ipc = { postMessage: message => window.messages.push(JSON.parse(message)) };
    });
    await page.addInitScript(adapter);
    await page.addInitScript(fs.readFileSync(path.join(__dirname, '../src/preview_snapshot_buffer.js'), 'utf8'));
    await page.goto(url);
    await page.waitForFunction(()=>document.getElementById('typst-container')?.documents?.[0]?.impl?.moduleInitialized);
    assert.equal(await page.evaluate(()=>document.getElementById('typst-container').documents[0].impl.partialRendering),partial,'verify actual frontend mode');
    await page.evaluate(async control=> {
      window.control = new WebSocket(control);
      window.control.onmessage=e=>{ const message=JSON.parse(e.data); if(message.event==='outline') window.outline=message.items; };
      await new Promise(resolve=>window.control.onopen=resolve);
    },control);
    fs.appendFileSync(file,'\n');
    await page.waitForFunction(()=>window.outline?.length===3);
    await page.waitForTimeout(1500);
    // The idle buffer preserves real page backgrounds, glyph dependencies and
    // an entire viewport above/below. No change to the live SVG or scroll offset.
    const buffered = await page.evaluate(() => {
      const doc=document.getElementById('typst-container').documents[0].impl;
      const svg=doc.hookedElem.firstElementChild, scroll=doc.hookedElem.parentElement;
      const before=[svg.outerHTML,scroll.scrollLeft,scroll.scrollTop];
      const buffer=window.tiptoptypSnapshotBuffer({svg,width:innerWidth,height:innerHeight,background:[255,255,255]});
      const parsed=new DOMParser().parseFromString(buffer.html,'text/html');
      const refs=[...parsed.querySelectorAll('use')].map(n=>n.getAttribute('href')||n.getAttribute('xlink:href')).filter(h=>h?.startsWith('#'));
      return {buffer,paper:svg.getBoundingClientRect().toJSON(),beforeSame:before[0]===svg.outerHTML&&before[1]===scroll.scrollLeft&&before[2]===scroll.scrollTop,
        empty:[...parsed.querySelectorAll('g.typst-page')].filter(n=>n.getAttribute('data-dummy')==='1'||!n.querySelector('use,path,text')).length,
        ink:parsed.querySelectorAll('g.typst-page').length,papers:parsed.querySelectorAll('.typst-page-inner').length,
        dependencies:refs.every(h=>!document.getElementById(h.slice(1))||parsed.getElementById(h.slice(1))),scripts:parsed.querySelectorAll('script').length};
    });
    assert.equal(buffered.beforeSame,true);assert.equal(buffered.dependencies,true);assert.equal(buffered.scripts,0);
    assert.equal(buffered.buffer.width,1600);assert.equal(buffered.buffer.height,1800);
    assert.equal(buffered.buffer.x,-400);assert.equal(buffered.buffer.y,-600);
    assert.equal(buffered.empty,0,'buffer contains an unrendered page');
    assert.ok(buffered.ink>0&&buffered.ink<3);assert.equal(buffered.ink,buffered.papers);
    const raster=await browser.newPage({viewport:{width:1600,height:1800}});
    await raster.setContent(buffered.buffer.html);
    await raster.waitForTimeout(100);
    const painted=await raster.evaluate(()=>({paper:getComputedStyle(document.querySelector('.typst-page-inner')).fill,
      bounds:document.querySelector('svg').getBoundingClientRect().toJSON(),width:document.body.scrollWidth,height:document.body.scrollHeight}));
    assert.equal(painted.paper,'rgb(255, 255, 255)');assert.ok(Math.abs(painted.bounds.left-buffered.paper.left-400)<.02);assert.ok(Math.abs(painted.bounds.top-buffered.paper.top-600)<.02);
    const bufferSnapshot=path.join(__dirname,'../.tiptoptyp/screenshots/agent-review/zoom-buffer');
    fs.mkdirSync(bufferSnapshot,{recursive:true});
    await raster.screenshot({path:path.join(bufferSnapshot,`browser-buffer-${Date.now()}.png`)});
    await raster.close();
    // Check rendered pixels, not merely CSS attributes: both paper and ink
    // must respond to appearance changes without rebuilding the document.
    const assertPalette = async (bg,fg) => {
      await page.evaluate(([bg,fg]) => window.tiptoptypSetPalette(bg,fg,'1px solid transparent','1px solid transparent',[79,140,255]),[bg,fg]);
      const placement = await page.evaluate(() => ({
        host: getComputedStyle(document.getElementById('typst-container')).filter,
        page: getComputedStyle(document.querySelector('#typst-container g[data-page-width]')).filter,
        paper: getComputedStyle(document.querySelector('#typst-container .typst-page-inner')).fill
      }));
      assert.equal(placement.host, 'none', 'never filter the HTML host: WKWebView snapshots hide its compositor failure');
      const identity = bg.every(value => value === 255) && fg.every(value => value === 0);
      assert.ok(identity ? placement.page === 'none' : placement.page.includes('#tiptoptyp-palette'), JSON.stringify(placement));
      assert.equal(placement.paper, `rgb(${bg.join(', ')})`);
      const buffer=await page.evaluate(bg=>{
        const svg=document.getElementById('typst-container').documents[0].impl.hookedElem.firstElementChild;
        return window.tiptoptypSnapshotBuffer({svg,width:innerWidth,height:innerHeight,background:bg});
      },bg);
      const mirror=await browser.newPage({viewport:{width:buffer.width,height:buffer.height}});
      await mirror.setContent(buffer.html);
      const copied=await mirror.evaluate(()=>({paper:getComputedStyle(document.querySelector('.typst-page-inner')).fill,
        filter:getComputedStyle(document.querySelector('g.typst-page')).filter,
        background:getComputedStyle(document.body).backgroundColor}));
      assert.equal(copied.paper,placement.paper);
      assert.equal(copied.filter,placement.page);
      assert.equal(copied.background,`rgb(${buffer.paperBackground.slice(0,3).join(', ')})`,'buffer retains the actual live gutter backdrop');
      await mirror.close();
      const png = await page.screenshot();
      const counts = await page.evaluate(async ({png,bg,fg}) => {
        const bitmap = await createImageBitmap(await (await fetch(`data:image/png;base64,${png}`)).blob());
        const canvas = document.createElement('canvas'); canvas.width=bitmap.width; canvas.height=bitmap.height;
        const ctx=canvas.getContext('2d'); ctx.drawImage(bitmap,0,0); bitmap.close();
        const pixels=ctx.getImageData(0,0,canvas.width,canvas.height).data;
        let paper=0,ink=0;
        for(let i=0;i<pixels.length;i+=4) {
          const matches=color=>color.every((c,j)=>Math.abs(pixels[i+j]-c)<=3);
          if(matches(bg)) paper++; if(matches(fg)) ink++;
        }
        return {paper,ink};
      },{png:png.toString('base64'),bg,fg});
      assert.ok(counts.paper>300000,`paper palette ${bg}: ${JSON.stringify(counts)}`);
      assert.ok(counts.ink>10,`text palette ${fg}: ${JSON.stringify(counts)}`);
    };
    for (const [bg,fg] of [[[0,0,0],[255,255,255]],[[24,31,42],[200,210,220]],[[245,239,228],[42,35,26]],[[255,255,255],[0,0,0]]]) {
      await assertPalette(bg,fg);
    }
    // Exercise the actual pinned location handler, including its smooth scroll,
    // page transform and legacy ripple. Freeze only WebAnimations for pixels;
    // production arrival/expiry and source coordinates remain untouched.
    const revealTarget=await page.evaluate(()=>{
      const doc=document.getElementById('typst-container').documents[0].impl;
      const target=window.outline[1].position;
      window.tiptoptypPreviewRevealIntent(true);
      doc.windowElem.handleTypstLocation(doc.hookedElem.firstElementChild,target.page_no,target.x,target.y);
      return {page:target.page_no-1,x:target.x,y:target.y,legacy:[...document.querySelectorAll('.typst-jump-ripple')].map(node=>getComputedStyle(node).visibility)};
    });
    await page.waitForFunction(target=>{
      const state=window.tiptoptypPreviewRevealState();
      return state.active&&!state.pending&&state.page===target.page&&state.elapsed_ms>=250;
    },revealTarget);
    const revealProbe=await page.evaluate(target=>{
      const state=window.tiptoptypPreviewRevealState();
      const doc=document.getElementById('typst-container').documents[0].impl;
      const node=[...doc.hookedElem.firstElementChild.children].find(node=>node.classList.contains('typst-page')&&Number(node.getAttribute('data-page-number'))===target.page);
      const matrix=node.getScreenCTM();
      const projected=[matrix.a*target.x+matrix.c*target.y+matrix.e,matrix.b*target.x+matrix.d*target.y+matrix.f];
      const beacon=document.querySelector('.tiptoptyp-reveal-beacon');
      const bounds=beacon.getBoundingClientRect();
      const animations=beacon.getAnimations({subtree:true});
      animations.forEach(animation=>{animation.pause();animation.currentTime=300;});
      const initialColor=getComputedStyle(beacon).color;
      window.tiptoptypSetPalette([255,255,255],[0,0,0],'1px solid transparent','1px solid transparent',[166,218,149]);
      const sameAnimations=beacon.getAnimations({subtree:true}).every((animation,index)=>animation===animations[index]&&animation.currentTime===300);
      const accent=getComputedStyle(beacon).color;
      const strokes=[...beacon.children].map(child=>{
        const style=getComputedStyle(child);
        return [style.borderTopColor, style.boxShadow, style.backgroundColor];
      });
      const legacy=[...document.querySelectorAll('.typst-jump-ripple')].map(node=>getComputedStyle(node).visibility);
      return {state,projected,center:[bounds.x,bounds.y],animations:animations.length,legacy,initialColor,accent,strokes,sameAnimations,
        pointerEvents:getComputedStyle(beacon).pointerEvents,pageDummy:node.getAttribute('data-dummy'),ink:!!node.querySelector('use,path,text')};
    },revealTarget);
    assert.equal(revealProbe.state.page,revealTarget.page);
    assert.equal(revealProbe.state.pending,false);
    assert.notEqual(revealProbe.pageDummy,'1','revealed destination must not be a placeholder');
    assert.equal(revealProbe.ink,true,'revealed destination must have live SVG ink');
    assert.ok(revealTarget.legacy.length>0,'actual pinned location handler must create its legacy ripple');
    assert.ok(revealTarget.legacy.every(visibility=>visibility==='hidden'),'legacy cue must be hidden from creation');
    assert.equal(revealProbe.pointerEvents,'none');
    assert.equal(revealProbe.animations,2,'only the two expanding ripples');
    assert.equal(revealProbe.initialColor,'rgb(79, 140, 255)');
    assert.equal(revealProbe.accent,'rgb(166, 218, 149)');
    assert.deepEqual(revealProbe.strokes,
      Array(2).fill([revealProbe.accent,'none','rgba(0, 0, 0, 0)']));
    assert.equal(revealProbe.sameAnimations,true,'theme changes must not restart the active cue');
    for(let axis=0;axis<2;axis++) {
      assert.ok(Math.abs(revealProbe.state.center[axis]-revealProbe.projected[axis])<1,JSON.stringify(revealProbe));
      assert.ok(Math.abs(revealProbe.center[axis]-revealProbe.projected[axis])<1,JSON.stringify(revealProbe));
      assert.ok(revealProbe.center[axis]>=0&&revealProbe.center[axis]<=revealProbe.state.viewport[axis+2],JSON.stringify(revealProbe));
    }
    assert.ok(revealProbe.legacy.every(visibility=>visibility==='hidden'),'old teal cue must never paint');
    const revealDirectory=path.join(__dirname,'../.tiptoptyp/screenshots/agent-review/reveal');
    fs.mkdirSync(revealDirectory,{recursive:true});
    const revealScreenshot=path.join(revealDirectory,`tinymist-${partial?'partial':'full'}-${Date.now()}.png`);
    await page.screenshot({path:revealScreenshot});
    await page.waitForFunction(()=>!window.tiptoptypPreviewRevealActive());
    await page.waitForFunction(()=>!document.querySelector('.tiptoptyp-reveal-beacon'),null,{timeout:3000});
    assert.equal(await page.locator('.tiptoptyp-reveal-beacon').count(),0,'cue must retire even with its WebAnimations paused');
    // The app's LSP scrollPreview forwards this same panelScrollTo event. Its
    // real data-plane response must preserve intent through cursor/patch work.
    await page.evaluate(file=>{
      window.tiptoptypPreviewRevealIntent(true);
      window.control.send(JSON.stringify({event:'panelScrollTo',filepath:file,line:6,character:3}));
    },file);
    await page.waitForFunction(()=>{
      const reveal=window.tiptoptypPreviewRevealState();
      return reveal.active&&!reveal.pending&&reveal.page===2;
    },null,{timeout:3000}).catch(async error=>{throw Error(`${error.message}\n${JSON.stringify({reveal:await page.evaluate(()=>window.tiptoptypPreviewRevealState()),frontend,log:log.slice(-2000)})}`);});
    const sourceScrollReveal=await page.evaluate(()=>window.tiptoptypPreviewRevealState());
    await page.waitForFunction(()=>!window.tiptoptypPreviewRevealActive());
    await page.evaluate(()=>{
      const doc=document.getElementById('typst-container').documents[0].impl,target=window.outline[2].position;
      window.tiptoptypPreviewRevealIntent(false);
      doc.windowElem.handleTypstLocation(doc.hookedElem.firstElementChild,target.page_no,target.x,target.y);
    });
    await page.waitForFunction(()=>window.messages.at(-1)?.page===2);
    assert.equal(await page.evaluate(()=>window.tiptoptypPreviewRevealActive()),false,'automatic follow must not flash');
    assert.equal(await page.locator('.tiptoptyp-reveal-beacon').count(),0);
    await page.evaluate(()=>window.tiptoptypPreviewAction({action:'page',value:0}));
    await page.waitForFunction(()=>window.messages.at(-1)?.page===0);
    await page.waitForTimeout(500);
    const requested = [];
    page.on('request',request=>{ if (request.url().includes('example.invalid')) requested.push(request.url()); });
    await page.evaluate(()=>window.tiptoptypSetNavigation('Click',25));
    const web=page.locator('svg a[target="_blank"]').first();
    await web.hover();
    const popup=page.locator('.tiptoptyp-link-preview');
    await popup.waitFor({timeout:2000});
    assert.equal(await popup.textContent(), 'https://example.invalid/long-destination');
    assert.equal(await popup.locator('*').count(),0);
    assert.deepEqual(requested,[]);
    await page.mouse.move(1,1);
    await popup.waitFor({state:'detached',timeout:2000});
    await page.locator('svg a').first().hover();
    await popup.waitFor({timeout:2000});
    assert.match(await popup.textContent(), /Second|Page 2/);
    assert.ok(await popup.locator('svg use').count()>0);
    const mini=popup.locator('svg');
    const geometry=()=>mini.evaluate(svg=>{
      const v=svg.viewBox.baseVal;
      return [v.x,v.y,v.width,v.height];
    });
    const [pageWidth,pageHeight]=await page.evaluate(()=>{
      const page=document.querySelectorAll('#typst-container g[data-page-width]')[1];
      return ['width','height'].map(n=>Number(page.getAttribute('data-page-'+n)));
    });
    const before=await geometry();
    assert.equal(before[0],0);
    assert.ok(Math.abs(before[2]-pageWidth)<0.01,'the whole page must fit horizontally');
    const bounds=await mini.boundingBox(), cx=bounds.x+bounds.width/2, cy=bounds.y+bounds.height/2;
    await page.mouse.move(cx,cy,{steps:8});
    await page.mouse.wheel(0,-140);
    await page.waitForFunction(width=>document.querySelector('.tiptoptyp-link-preview svg')?.viewBox.baseVal.width<width, before[2],{timeout:1500});
    const zoomed=await geometry();
    assert.ok(Math.abs(zoomed[0]+zoomed[2]/2-pageWidth/2)<0.1,'zoom anchors at pointer');
    await page.mouse.down();
    await page.mouse.move(cx-40,cy-45,{steps:6});
    await page.mouse.up();
    const dragged=await geometry();
    assert.ok(dragged[0]>zoomed[0] && dragged[1]>zoomed[1]);
    assert.ok(dragged[0]+dragged[2]<=pageWidth+0.01 && dragged[1]+dragged[3]<=pageHeight+0.01);
    await page.mouse.wheel(0,1200);
    await page.waitForFunction(width=>Math.abs(document.querySelector('.tiptoptyp-link-preview svg')?.viewBox.baseVal.width-width)<0.01,pageWidth,{timeout:1500});
    await page.evaluate(()=>window.tiptoptypSetPalette([243,247,240],[22,28,25],'1px solid transparent','1px solid transparent',[50,120,85]));
    assert.match(await mini.evaluate(el=>getComputedStyle(el).filter),/tiptoptyp-palette/);
    assert.equal(await popup.evaluate(el=>getComputedStyle(el).backgroundColor),'rgb(243, 247, 240)');
    await page.mouse.dblclick(cx,cy);
    assert.deepEqual(await geometry(),before);
    await popup.screenshot({path:path.join(revealDirectory,'link-'+(partial?'partial':'full')+'-'+Date.now()+'.png')});
    await page.evaluate(()=>window.tiptoptypSetPalette([255,255,255],[0,0,0],'1px solid transparent','1px solid transparent',[166,218,149]));
    assert.equal(await page.evaluate(()=>!!document.querySelector('.tiptoptyp-reveal-center')),false);
    await page.evaluate(()=>{
      const hook=document.getElementById('typst-container').documents[0].impl.hookedElem;
      const handler=hook.sourceMappingHandler;
      hook.sourceMappingHandler=event=>{
        window.cardSourcePage=event.target.getAttribute('data-page-number');
        hook.sourceMappingHandler=handler;
      };
    });
    await popup.locator('button').click({timeout:2000});
    assert.equal(await page.evaluate(()=>window.cardSourcePage),'1');
    await popup.waitFor({state:'detached',timeout:2000});
    assert.equal(await page.evaluate(()=>document.getElementById('typst-container').documents[0].impl.hookedElem.parentElement.scrollTop),0);
    await page.mouse.move(1,1);
    // Actual document clicks exercise the capture handler and the pinned
    // frontend together; directly invoking our location action cannot do that.
    await page.locator('svg a').first().click();
    await page.waitForFunction(() => window.messages.at(-1)?.page === 1 && window.messages.at(-1)?.back);
    await page.evaluate(() => window.tiptoptypPreviewAction({action:'back'}));
    await page.waitForFunction(() => window.messages.at(-1)?.page === 0 && window.messages.at(-1)?.forward);
    await page.evaluate(() => window.tiptoptypPreviewAction({action:'forward'}));
    await page.waitForFunction(() => window.messages.at(-1)?.page === 1);
    // A page button after an internal link must retire that link's resize
    // anchor. Otherwise the next layout can pull us back to the old link.
    await page.evaluate(() => window.tiptoptypPreviewAction({action:'page',value:2}));
    await page.waitForFunction(() => window.messages.at(-1)?.page === 2);
    await page.setViewportSize({width:760,height:600});
    await page.waitForTimeout(500);
    assert.equal(await page.evaluate(() => window.messages.at(-1)?.page), 2, 'resizing must retain page-button navigation');
    await page.setViewportSize({width:800,height:600});
    await page.waitForTimeout(500);
    await page.evaluate(() => window.tiptoptypPreviewAction({action:'page',value:0}));
    await page.waitForFunction(() => window.messages.at(-1)?.page === 0);
    const result = await page.evaluate(async () => {
      const doc = document.getElementById('typst-container').documents[0].impl;
      const scroll = doc.hookedElem.parentElement;
      const settle = () => new Promise(resolve=>setTimeout(resolve,1000));
      const before = scroll.scrollTop;
      const target = window.outline[1].position;
      window.tiptoptypPreviewAction({action:'location',value:{page:target.page_no-1,x:target.x,y:target.y}});
      await settle();
      const jumped = scroll.scrollTop;
      window.tiptoptypPreviewAction({action:'back'}); await settle(); const back = scroll.scrollTop;
      window.tiptoptypPreviewAction({action:'forward'}); await settle(); const forward = scroll.scrollTop;
      let rerenders=0; const original=doc.r.rerender; doc.r.rerender=(...args)=>{rerenders++;return original.apply(doc.r,args);};
      const start=performance.now();
      for(let i=0;i<50;i++) window.tiptoptypSetPalette(i%2?[255,255,255]:[24,31,42],i%2?[0,0,0]:[200,210,220],'1px solid transparent','1px solid transparent',[79,140,255]);
      const paletteMs=performance.now()-start;
      const nodesBefore=doc.hookedElem.childElementCount;
      await settle();
      const idleRerenders=rerenders;
      window.tiptoptypPreviewAction({action:'zoom-in'}); await settle(); const zoom=doc.currentScaleRatio;
      window.tiptoptypPreviewAction({action:'fit'}); await settle(); const fit=doc.currentScaleRatio;
      const field=document.createElement('input'); field.id='test-query'; document.body.append(field); field.focus();
      const inputBefore=scroll.scrollTop; field.dispatchEvent(new KeyboardEvent('keydown',{key:'j',bubbles:true})); await settle();
      return {before,jumped,back,forward,zoom,fit,paletteMs,idleRerenders,nodesBefore,nodesAfter:doc.hookedElem.childElementCount,inputBefore,inputAfter:scroll.scrollTop,htmlControls:document.getElementById('tiptoptyp-preview-controls')!==null};
    });
    assert.ok(result.jumped>result.before+100,JSON.stringify(result));
    assert.ok(Math.abs(result.back-result.before)<2,JSON.stringify(result));
    assert.ok(Math.abs(result.forward-result.jumped)<2,JSON.stringify(result));
    assert.ok(result.zoom>1); assert.equal(result.fit,1);
    assert.equal(result.idleRerenders,0); assert.equal(result.nodesBefore,result.nodesAfter);
    assert.equal(result.inputBefore,result.inputAfter); assert.equal(result.htmlControls,false);
    const field = page.locator('#test-query');
    await field.fill('before');
    await field.press(process.platform === 'darwin' ? 'Meta+A' : 'Control+A');
    await field.pressSequentially('tjk');
    assert.equal(await field.inputValue(), 'tjk', 'viewer shortcuts must not consume text edits');
    assert.equal(await page.evaluate(() => window.messages.filter(m=>m.type==='invert-preview').length), 0);
    await field.blur();
    await page.keyboard.press('t');
    await page.waitForFunction(() => window.messages.some(m=>m.type==='invert-preview'));
    // The standalone control connection, like an editor, supplies unsaved text.
    // CLI disk watching is not the update path under test.
    await page.evaluate(({file, source}) => window.control.send(JSON.stringify({
      event:'updateMemoryFiles', files:{[file]:source}
    })), {file, source:source+'\n#pagebreak()\n= Fourth\nUpdated preview.'});
    await page.waitForFunction(()=>window.outline?.length===4 && window.messages.some(m=>m.type==='preview-state' && m.count===4)).catch(async error => {
      throw Error(`${error.message}\n${JSON.stringify({errors,state:await page.evaluate(()=>({outline:window.outline,messages:window.messages.slice(-8)})),log:log.slice(-2000)})}`);
    });
    await page.evaluate(() => {
      const position = window.outline[3].position;
      window.tiptoptypPreviewAction({action:'location',value:{page:position.page_no-1,x:position.x,y:position.y}});
    });
    await page.waitForFunction(() => window.messages.at(-1)?.page === 3);
    await assertPalette([24,31,42],[200,210,220]);
    assert.deepEqual(errors,[]);
    console.log(JSON.stringify({browser:await browser.version(),platform:process.platform,arch:process.arch,partial,viewport:[800,600],adapterSha256:crypto.createHash('sha256').update(adapter).digest('hex'),scenarios:['internal link/back/forward','page navigation across resize','compiled outline','zoom/fit','rendered light/dark palette without rerender','text editing and viewer shortcuts','live source update','explicit reveal CTM beacon, finite expiry and silent automatic follow'],reveal:{target:revealTarget,probe:revealProbe,sourceScroll:sourceScrollReveal,screenshot:revealScreenshot},result},null,2));
  } finally {
    clearTimeout(watchdog); await browser?.close(); server.kill(); fs.rmSync(directory,{recursive:true,force:true});
  }
})().catch(error=>{console.error(error);process.exitCode=1;});
