window.tttNativeErrors=[];
for(const type of ['error','unhandledrejection'])window.addEventListener(type,event=> {
  const value=type==='error'?event.error:event.reason;
  const knownNames=new Set(['Error','TypeError','RangeError','ReferenceError','SyntaxError','URIError','EvalError']);
  const name=knownNames.has(value?.name)?value.name:'unknown';
  if(window.tttNativeErrors.length<32)window.tttNativeErrors.push(`${type}:${name}`);
});
window.tttNativeCounters=()=>({active:true,rescale:0,rerender:0,viewport:0,rescaleSyncMs:0,rerenderSyncMs:0});
window.tttNativeStopSample=(stats=window.tttNativeProbe)=> {
  if(!stats)return;
  stats.active=false;
  if(stats.frame)cancelAnimationFrame(stats.frame);
  stats.frame=0;
};
window.tttNativeStartSample=phaseDiagnostics=> {
  window.tttNativeStopSample();
  const stats=window.tttNativeProbe={...window.tttNativeCounters(),frameGaps:[],frameSamplesDropped:0,
    started:performance.now(),startState:window.tttNativeObserve(),phaseDiagnostics};
  if(stats.phaseDiagnostics) { stats.phases=[];window.tttNativeMarkPhase('resize'); }
  let previous=null;
  stats.frame=requestAnimationFrame(function frame(now) {
    // A callback already dispatched when stopped must not revive after
    // a later sample or idle check switches the active counter object.
    if(!stats.active || window.tttNativeProbe!==stats)return;
    if(previous!==null) {
      if(stats.frameGaps.length<2048)stats.frameGaps.push(now-previous);else stats.frameSamplesDropped++;
    }
    previous=now;stats.frame=requestAnimationFrame(frame);
  });
  return stats;
};
window.tttNativeStartIdle=()=> {
  window.tttNativeStopSample();
  // Idle counts renderer work without starting or reactivating a sampler.
  return window.tttNativeProbe=window.tttNativeCounters();
};
window.tttNativeFinishIdle=()=> {
  const stats=window.tttNativeProbe;
  window.tttNativeStopSample(stats);
  return {rescale:stats.rescale,rerender:stats.rerender,viewport:stats.viewport,
    quiet:stats.rescale===0 && stats.rerender===0 && stats.viewport===0};
};
// Phase summaries reuse the one bounded sample RAF buffer. A gap belongs
// to the phase active when its ending callback arrives; no second sampler.
window.tttNativeClosePhase=()=> {
  const stats=window.tttNativeProbe,phase=stats?.phase;
  if(!stats?.phaseDiagnostics || !phase)return;
  const finished=performance.now();
  const frames=stats.frameGaps.slice(phase.frameOffset).sort((a,b)=>a-b);
  stats.phases.push({phase:phase.name,durationMs:finished-phase.started,
    rescale:stats.rescale-phase.rescale,rerender:stats.rerender-phase.rerender,
    viewport:stats.viewport-phase.viewport,rescaleSyncMs:stats.rescaleSyncMs-phase.rescaleSyncMs,
    rerenderSyncMs:stats.rerenderSyncMs-phase.rerenderSyncMs,
    frameCount:frames.length,frameGapP95Ms:frames[Math.floor(frames.length*.95)]??0,
    frameGapMaxMs:frames.at(-1)??0,frameSamplesDropped:stats.frameSamplesDropped-phase.droppedOffset});
  stats.phase=null;
};
window.tttNativeMarkPhase=name=> {
  const stats=window.tttNativeProbe;
  if(!stats?.phaseDiagnostics)return;
  window.tttNativeClosePhase();
  const order=['resize','scroll','zoom','drain'];
  if(stats.phases.length>=4 || name!==order[stats.phases.length])throw Error('Invalid bounded native phase order');
  stats.phase={name,started:performance.now(),frameOffset:stats.frameGaps.length,droppedOffset:stats.frameSamplesDropped,
    rescale:stats.rescale,rerender:stats.rerender,viewport:stats.viewport,
    rescaleSyncMs:stats.rescaleSyncMs,rerenderSyncMs:stats.rerenderSyncMs};
};
window.tttNativeObserve=()=> {
  const doc=document.getElementById('typst-container')?.documents?.[0]?.impl;
  const svg=doc?.hookedElem?.firstElementChild,scroll=doc?.hookedElem?.parentElement;
  if(!svg || !scroll || svg.tagName.toLowerCase()!=='svg')return {};
  const viewport=scroll.getBoundingClientRect();
  const pages=[...svg.children].filter(node=>node.matches('g.typst-page'));
  const visible=[];let populated=0,dominant=null;
  pages.forEach((group,index)=> {
    const dummy=group.getAttribute('data-dummy')==='1';if(!dummy)populated++;
    const matrix=group.getScreenCTM(),width=Number(group.getAttribute('data-page-width')),height=Number(group.getAttribute('data-page-height'));
    if(matrix && Math.min(matrix.f+height*matrix.d,viewport.bottom)-Math.max(matrix.f,viewport.top)>8 &&
       Math.min(matrix.e+width*matrix.a,viewport.right)-Math.max(matrix.e,viewport.left)>8) {
      const overlap=Math.min(matrix.f+height*matrix.d,viewport.bottom)-Math.max(matrix.f,viewport.top);
      const page={index,dummy,inkNodes:group.querySelectorAll('use,path,text,rect:not(.typst-page-inner)').length};
      visible.push(page);
      if(!dominant || overlap>dominant.overlap)dominant={index,overlap,fraction:(viewport.top-matrix.f)/(height*matrix.d)};
    }
  });
  return {pages:pages.length,populated,visible,nodes:svg.querySelectorAll('*').length,
    canvases:svg.querySelectorAll('canvas').length,canvasMixins:svg.querySelectorAll('[data-mixin-canvas]').length,
    zoomSnapshot:window.tiptoptypZoomSnapshot?.inspect(),partial:doc.partialRendering,scale:doc.currentScaleRatio,scrollTop:scroll.scrollTop,
    page:dominant?.index??-1,pageFraction:dominant?.fraction??null,
    viewport:[scroll.clientWidth,scroll.clientHeight]};
};
