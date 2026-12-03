import {defaults,numericSetting} from './settings.js';
import {makeWatershed,rideCurrent,waterNames} from './watershed.js';
import {assignRegions,biomeLabel,waterColors} from './regions.js';
import {landscapeArt,paintLandscape} from './landscape-art.js';
import {generateTerrain} from './generator.js';
import {terraceWrap} from './cliff-shapes.js';
import {shelfRoutes} from './shelves.js';
import {checkWalls} from './wall-rules.js';
import {scenes,compile,heightColor} from './geometry.js';
import {assignBorders,bakeBorder} from './borders.js';
import {assignTiles,bakeTile,surfaceOf} from './tileset.js';

const el=id=>document.getElementById(id);
const canvas=el('map'), ctx=canvas.getContext('2d',{alpha:false});
const layouts=['rise','cliff','two-depth','terrace-wrap','generated'];
const generatedIndex=layouts.indexOf('generated');
const catalog=new Map();
const borderCatalog=new Map();
function prepare(scene,catalog,borderCatalog){
  const geometry=compile(scene);
  const tiles=assignTiles(geometry,catalog);
  const maxLevel=tiles.reduce((max,tile)=>Math.max(max,...tile.sectors.map(s=>s.level)),0);
  return {scene,tiles,maxLevel,borders:assignBorders(geometry,tiles,borderCatalog),overrides:new Map()};
}
const maps=[...scenes,terraceWrap].map(scene=>prepare(scene,catalog,borderCatalog));
let generatedSettings;
let model, camera, selected=null;
let width=0,height=0, frame=0;
const pointers=new Map();
let previous=null, press=null;
const textures=new Map();
let size,relief,blend,shelfView,view,ride;
function texture(i){
  const tile=model.tiles[i],border=model.borders[i];
  const mode=model.overrides.get(i)??blend;
  const useBorder=border && !relief && mode!=='off' && view==='Terrain';
  const marked=shelfView && model.shelves.mask[i];
  const art=model.art && ['Terrain','Regions','Rivers'].includes(view)?model.art[i]:null;
  const key=(useBorder?tile.id+'/'+border.id+'/'+mode:String(tile.id))+(marked?'/shelf'+marked:'')+(art?'/land'+art.id:'');
  if(textures.has(key)) return textures.get(key);
  const image=document.createElement('canvas');
  image.width=image.height=size;
  const pixels=bakeTile(tile,size,relief);
  let overlay;
  if(marked){
    for(let p=0;p<pixels.length;p+=4) pixels.set(marked===2?[255,192,71]:[57,177,177],p);
  }else if(useBorder){
    overlay=bakeBorder(tile,border,size,mode);
    for(let p=0;p<pixels.length;p+=4){
      if(overlay[p+3]) pixels.set(overlay.subarray(p,p+3),p);
    }
  }
  if(art) paintLandscape(pixels,size,tile,art,view,overlay);
  image.getContext('2d').putImageData(new ImageData(pixels,size,size),0,0);
  textures.set(key,image);
  return image;
}
function bake(){
  const nextView=el('view').value;
  const nextSize=Number(el('bake').value),nextRelief=['Shelves','Heights'].includes(nextView)?Math.max(3,model.maxLevel):0;
  const nextBlend=el('blend').value;
  if(view!==nextView || size!==nextSize || relief!==nextRelief || blend!==nextBlend) textures.clear();
  view=nextView;ride=null;
  shelfView=view==='Shelves';
  el('gear').hidden=view!=='Rivers';
  if(shelfView){
    model.shelves??=shelfRoutes(model.scene,model.tiles);
    const count=model.shelves.routes.length;
    el('shelf-key').textContent=count+' shelf route'+(count===1?'':'s');
  }
  el('landing-key').hidden=!shelfView;
  el('shelf-key').hidden=!shelfView;
  blend=nextBlend;el('blend').disabled=nextRelief;
  size=nextSize;relief=nextRelief;
  const geographic=view==='Rivers' || view==='Regions';
  for(const key of el('legend').children){
    if(key.dataset.view) key.hidden=key.dataset.view!==view;
    else if(geographic) key.hidden=true;
    else if(!key.id) key.hidden=false;
  }
  el('legend').hidden=!relief && !geographic;
  el('blend').disabled=nextRelief || geographic;
  if(selected) showTile();
  else el('tile').textContent=view==='Rivers'?'Tap water to trace the current':'Tap a tile to inspect it';
  redraw();
}

const fitScale=()=>Math.min((width-12)/model.scene.w,(height-12)/model.scene.h);
function fit(){
  camera={x:model.scene.w/2,y:model.scene.h/2,s:fitScale()};
  redraw();
}
function resize(){
  const {width:w,height:h}=canvas.getBoundingClientRect();
  if(w<=0||h<=0) return;
  const fitted=!camera || Math.abs(camera.s-fitScale())<.01;
  width=w;height=h;
  const dpr=window.devicePixelRatio || 1;
  canvas.width=Math.round(width*dpr);canvas.height=Math.round(height*dpr);
  if(fitted) fit(); else redraw();
}
function redraw(){
  if(!frame) frame=requestAnimationFrame(draw);
}
function draw(){
  frame=0;
  if(!camera || !model) return;
  ctx.setTransform(canvas.width/width,0,0,canvas.height/height,0,0);
  ctx.fillStyle='#19221d';ctx.fillRect(0,0,width,height);
  const {s}=camera, left=width/2-camera.x*s, top=height/2-camera.y*s;
  const w=model.scene.w*s,h=model.scene.h*s;
  ctx.imageSmoothingEnabled=false;
  // Snap shared destination edges to the same device pixel at fractional zoom.
  const dprX=canvas.width/width, dprY=canvas.height/height;
  const edgeX=x=>Math.round((left+x*s)*dprX)/dprX;
  const edgeY=y=>Math.round((top+y*s)*dprY)/dprY;
  const x0=Math.max(0,Math.floor(-left/s)), x1=Math.min(model.scene.w,Math.ceil((width-left)/s));
  const y0=Math.max(0,Math.floor(-top/s)), y1=Math.min(model.scene.h,Math.ceil((height-top)/s));
  for(let y=y0;y<y1;y++) for(let x=x0;x<x1;x++){
    const i=y*model.scene.w+x;
    ctx.drawImage(texture(i),edgeX(x),edgeY(y),edgeX(x+1)-edgeX(x),edgeY(y+1)-edgeY(y));
  }
  const grid=el('grid').value;
  if(grid==='On' || (grid==='Auto' && s>=28)){
    ctx.save();ctx.beginPath();ctx.rect(left,top,w,h);ctx.clip();
    ctx.strokeStyle='rgba(23,28,21,.58)';ctx.lineWidth=1;
    ctx.beginPath();
    for(let x=0;x<=model.scene.w;x++){
      const px=left+x*s;ctx.moveTo(px,top);ctx.lineTo(px,top+h);
    }
    for(let y=0;y<=model.scene.h;y++){
      const py=top+y*s;ctx.moveTo(left,py);ctx.lineTo(left+w,py);
    }
    ctx.stroke();ctx.restore();
  }
  if(ride && ride.path.length){
    const point=i=>[left+(i%model.scene.w+.5)*s,top+(Math.floor(i/model.scene.w)+.5)*s];
    ctx.beginPath();ride.path.forEach((i,j)=>{const [x,y]=point(i);if(j) ctx.lineTo(x,y);else ctx.moveTo(x,y);});
    ctx.strokeStyle='#ffdc76';ctx.lineWidth=Math.max(1.5,s*.16);ctx.stroke();
    const [ex,ey]=point(ride.end);ctx.beginPath();ctx.arc(ex,ey,Math.max(3,s*.28),0,2*Math.PI);
    ctx.fillStyle='#ffbb48';ctx.fill();
  }
  if(selected){
    ctx.strokeStyle='#fff3c1';ctx.lineWidth=2;
    ctx.strokeRect(left+selected.x*s+1,top+selected.y*s+1,s-2,s-2);
  }
  el('scale').textContent=Math.round(s)+' px/tile';
}
function useScene(index){
  const generated=index===generatedIndex;
  el('generator').hidden=!generated;
  if(generated && !maps[index]){
    if(!generate()) return;
  }
  if(model!==maps[index]) textures.clear();
  for(const option of el('view').options) if(['Regions','Rivers'].includes(option.value)) option.disabled=!generated;
  if(!generated && ['Regions','Rivers'].includes(el('view').value)) el('view').value='Terrain';
  model=maps[index];selected=null;el('inspection').hidden=true;el('tile-save').hidden=true;
  el('tile').textContent='Tap a tile to inspect it';
  layouts.forEach((id,i)=>el(id).setAttribute('aria-pressed',String(index===i)));
  const legend=el('legend');
  legend.replaceChildren();
  for(let level=0;level<=model.maxLevel;level++){
    const key=document.createElement('span');
    key.style.setProperty('--sw','rgb('+heightColor(level,model.maxLevel).join(',')+')');
    key.textContent='Level '+level;
    legend.append(key);
  }
  const wallKey=document.createElement('span');
  wallKey.style.setProperty('--sw','#99795b');wallKey.textContent='Wall';legend.append(wallKey);
  const shelfKey=document.createElement('span');
  shelfKey.id='shelf-key';shelfKey.style.setProperty('--sw','#39b1b1');shelfKey.textContent='Walkable shelf';
  const landingKey=document.createElement('span');
  landingKey.id='landing-key';landingKey.style.setProperty('--sw','#ffc047');landingKey.textContent='Open landing';
  legend.append(shelfKey,landingKey);
  function addKey(label,color,mode){
    const key=document.createElement('span');key.dataset.view=mode;key.textContent=label;
    key.style.setProperty('--sw',color);legend.append(key);
  }
  if(generated){
    const used=new Set();
    for(const region of model.regions.list){
      const label=region.water?region.name:biomeLabel(region.biome);
      if(!used.has(label)){addKey(label,region.color,'Regions');used.add(label);}
    }
    const waters=new Set(model.hydro.water);
    for(let i=1;i<waterNames.length;i++) if(waters.has(i)) addKey(waterNames[i],waterColors[i],'Rivers');
  }
  const hash=layouts[index]+(generated?'?'+new URLSearchParams(generatedSettings):'');
  history.replaceState(null,'','#'+hash);
  if(!width) resize(); else fit();
  bake();
}
function worldAt(px,py){
  return [camera.x+(px-width/2)/camera.s,camera.y+(py-height/2)/camera.s];
}
function zoomAt(px,py,factor){
  const [x,y]=worldAt(px,py);
  camera.s=Math.max(Math.min(fitScale(),5),Math.min(Math.max(320,fitScale()*2),camera.s*factor));
  camera.x=x-(px-width/2)/camera.s;camera.y=y-(py-height/2)/camera.s;
  redraw();
}
function inspect(px,py){
  const [wx,wy]=worldAt(px,py),x=Math.floor(wx),y=Math.floor(wy);
  if(x<0||y<0||x>=model.scene.w||y>=model.scene.h) return;
  selected={x,y};
  showTile();
  redraw();
}
function showTile(){
  const {x,y}=selected;
  const tile=model.tiles[y*model.scene.w+x];
  const i=y*model.scene.w+x;
  const image=texture(i);
  const preview=el('tile-preview');
  preview.width=preview.height=size;
  preview.getContext('2d').drawImage(image,0,0);
  const link=el('tile-save');
  el('inspection').hidden=false;
  el('tile-blend').value=model.overrides.get(i)??'inherit';
  el('tile-blend').disabled=relief || view==='Regions' || view==='Rivers' || !model.borders[i];
  link.hidden=false;
  link.href=image.toDataURL('image/png');
  const border=model.borders[i];
  const mode=model.overrides.get(i)??blend;
  const suffix=view==='Regions' || view==='Rivers'?'-'+view.toLowerCase():shelfView && model.shelves.mask[i]?'-shelf':relief?'-height':border && mode!=='off'?'-edge'+border.id+'-'+mode:'';
  link.download='poosheen-tile-'+tile.id+'-'+size+suffix+'.png';
  const regions=new Set();
  for(let v=0;v<8;v++) for(let u=0;u<8;u++){
    const p=surfaceOf(tile,(u+.5)/8,(v+.5)/8);
    if(p.kind==='wall') regions.add('Wall '+p.facing+' ('+(p.level-1)+' → '+p.level+')');
    else regions.add(p.kind==='upper'?'Upper ground · level '+p.level:'Lower ground · level 0');
  }
  if(shelfView && model.shelves.mask[i]) regions.add(model.shelves.mask[i]===2?'Open landing':'Shelf route');
  if(model.regions){
    const r=model.regions.list[model.regions.id[i]];
    regions.add(r.water?waterNames[model.hydro.water[i]]:biomeLabel(r.biome)+' · '+r.name);
    if(view==='Rivers'){
      ride=rideCurrent(model.hydro,i,el('flippers').checked);
      regions.add(ride.status);
    }
  }
  el('tile').textContent='Tile ('+x+', '+y+') · Texture #'+tile.id+' · '+[...regions].join(' / ');
}
const terrainOptions=['shelves','relief','north','levels','ridges','ridgeWidth','variation','detail','cliffRuns','terraces','placement','size','riverWeight','seaWeight','regions','beachWeight','marshWeight'];
function generate(){
  const seed=el('seed').value;
  const settings={seed};
  for(const id of terrainOptions) settings[id]=el(id).type==='number'?el(id).valueAsNumber:el(id).value;
  settings.levels=Number(settings.levels);
  if(legacyGrid && settings.shelves===0) settings.legacyGrid=true;
  const scene=generateTerrain(seed,settings);
  const next=prepare(scene,new Map(),new Map());
  const issues=checkWalls(scene.w,scene.h,next.tiles);
  if(issues.length){
    const first=issues[0];
    el('validation').textContent=issues.length+' wall violations · '+first.rule+' at ('+first.x+', '+first.y+')';
    return false;
  }
  next.hydro=makeWatershed(scene,next.tiles,seed,settings);
  next.shelves=next.hydro.shelves;
  next.regions=assignRegions(next.hydro,seed,settings);
  next.art=landscapeArt(next.hydro,next.regions);
  generatedSettings=settings;
  maps[generatedIndex]=next;
  el('validation').textContent=scene.w+' × '+scene.h+' tiles · '+next.hydro.sources.length+' sources · '+next.regions.list.filter(r=>!r.water).length+' land regions · Wall checks passed';
  return true;
}
el('generator').onsubmit=e=>{
  e.preventDefault();
  if(generate()) useScene(generatedIndex);
};
el('random-seed').onclick=()=>{
  el('seed').value=crypto.getRandomValues(new Uint32Array(1))[0].toString(36);
  el('generator').requestSubmit();
};
layouts.forEach((id,index)=>{el(id).onclick=()=>useScene(index);});
el('tile-blend').onchange=()=>{
  const i=selected.y*model.scene.w+selected.x, mode=el('tile-blend').value;
  if(mode==='inherit') model.overrides.delete(i);
  else model.overrides.set(i,mode);
  showTile();redraw();
};
el('flippers').onchange=()=>{if(selected) showTile();redraw();};
el('blend').onchange=bake;el('view').onchange=bake;el('bake').onchange=bake;el('grid').onchange=redraw;
el('fit').onclick=fit;el('in').onclick=()=>zoomAt(width/2,height/2,1.4);el('out').onclick=()=>zoomAt(width/2,height/2,1/1.4);

function local(e){
  const r=canvas.getBoundingClientRect();return [e.clientX-r.left,e.clientY-r.top];
}
canvas.addEventListener('wheel',e=>{
  e.preventDefault();
  const amount=e.deltaY*(e.deltaMode===1?16:e.deltaMode===2?height:1);
  zoomAt(...local(e),Math.exp(-Math.max(-600,Math.min(600,amount))*.002));
},{passive:false});
function gesture(){
  const [a,b]=pointers.values();
  if(!a) return null;
  if(!b) return {x:a[0],y:a[1],distance:0};
  return {x:(a[0]+b[0])/2,y:(a[1]+b[1])/2,distance:Math.hypot(a[0]-b[0],a[1]-b[1])};
}
canvas.onpointerdown=e=>{
  if(e.button!==0) return;
  canvas.setPointerCapture(e.pointerId);pointers.set(e.pointerId,local(e));
  previous=gesture();press=pointers.size===1?local(e):null;
};
canvas.onpointermove=e=>{
  if(!pointers.has(e.pointerId)) return;
  const p=local(e);pointers.set(e.pointerId,p);
  if(press && Math.hypot(press[0]-p[0],press[1]-p[1])>4) press=null;
  const now=gesture();
  if(previous.distance && now.distance) zoomAt(previous.x,previous.y,now.distance/previous.distance);
  camera.x-=(now.x-previous.x)/camera.s;camera.y-=(now.y-previous.y)/camera.s;
  previous=now;redraw();
};
function release(e){
  if(!pointers.has(e.pointerId)) return;
  if(e.type==='pointerup' && press) inspect(...local(e));
  pointers.delete(e.pointerId);previous=gesture();press=null;
}
canvas.onpointerup=release;canvas.onpointercancel=release;canvas.onlostpointercapture=release;
canvas.onkeydown=e=>{
  if(['+','=','-'].includes(e.key)) zoomAt(width/2,height/2,e.key==='-'?1/1.4:1.4);
  else if(e.key==='Home') fit();
  else if(e.key.startsWith('Arrow')){
    camera.x+=(e.key==='ArrowRight')-(e.key==='ArrowLeft');camera.y+=(e.key==='ArrowDown')-(e.key==='ArrowUp');redraw();
  } else return;
  e.preventDefault();
};
const [layout,query]=location.hash.slice(1).split('?');
const params=new URLSearchParams(query);
const legacyGrid=layout==='generated' && params.has('seed') && (!params.has('shelves') || params.get('legacyGrid')==='true');
const saved=layout==='generated' && params.has('seed');
const initial={...defaults};
if(saved){
  Object.assign(initial,{levels:3,north:1.35,shelves:1,detail:1});
  if(legacyGrid) initial.shelves=0;
  if(!params.has('detail')) initial.detail=0;
  for(const [id,value] of Object.entries({cliffRuns:'long',terraces:'flanks',placement:'scattered'})){
    if(!params.has(id)) initial[id]=value;
  }
  if(!['variation','ridges','size'].some(id=>params.has(id))) Object.assign(initial,{variation:0,ridges:0,size:'compact'});
}
el('seed').value=params.get('seed')||defaults.seed;
for(const id of terrainOptions){
  const input=el(id),raw=params.get(id)??initial[id];
  if(input.type==='number'){
    input.value=String(numericSetting(id,raw,el('seed').value));
    if(!input.value || !input.validity.valid) input.value=String(initial[id]);
  }else if([...input.options].some(option=>option.value===raw)) input.value=raw;
}
function updateRidgeControls(){el('ridgeWidth').disabled=el('ridges').valueAsNumber===0;}
el('ridges').oninput=updateRidgeControls;
updateRidgeControls();
useScene(layouts.includes(layout)?layouts.indexOf(layout):generatedIndex);
new ResizeObserver(resize).observe(canvas);
