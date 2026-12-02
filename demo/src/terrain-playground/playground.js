import {scenes,compile,sample,texel} from './geometry.js';

const el=id=>document.getElementById(id);
const canvas=el('map'), ctx=canvas.getContext('2d',{alpha:false});
const layouts=['rise','cliff','two-depth'];
let model, baked, camera, selected=null;
let width=0,height=0, frame=0;
const pointers=new Map();
let previous=null, press=null;

function bake(){
  const {scene}=model, size=Number(el('bake').value), relief=el('view').value==='Heights';
  baked=document.createElement('canvas');
  baked.width=scene.w*size; baked.height=scene.h*size;
  const target=baked.getContext('2d'), tile=target.createImageData(size,size);
  for(let ty=0;ty<scene.h;ty++) for(let tx=0;tx<scene.w;tx++){
    for(let v=0;v<size;v++) for(let u=0;u<size;u++){
      const rx=tx*size+u, ry=ty*size+v;
      const x=(rx+.5)/size, y=(ry+.5)/size;
      const color=texel(scene,sample(model,x,y),x,y,rx,ry,relief);
      const i=4*(v*size+u);
      tile.data[i]=color[0];tile.data[i+1]=color[1];tile.data[i+2]=color[2];tile.data[i+3]=255;
    }
    target.putImageData(tile,tx*size,ty*size);
  }
  el('legend').hidden=!relief;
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
  if(!camera || !baked) return;
  ctx.setTransform(canvas.width/width,0,0,canvas.height/height,0,0);
  ctx.fillStyle='#19221d';ctx.fillRect(0,0,width,height);
  const {s}=camera, left=width/2-camera.x*s, top=height/2-camera.y*s;
  const w=model.scene.w*s,h=model.scene.h*s;
  ctx.imageSmoothingEnabled=false;
  ctx.drawImage(baked,left,top,w,h);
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
  if(selected){
    ctx.strokeStyle='#fff3c1';ctx.lineWidth=2;
    ctx.strokeRect(left+selected.x*s+1,top+selected.y*s+1,s-2,s-2);
  }
  el('scale').textContent=Math.round(s)+' px/tile';
}
function useScene(index){
  model=compile(scenes[index]);selected=null;
  el('tile').textContent='Tap a tile to inspect it';
  layouts.forEach((id,i)=>el(id).setAttribute('aria-pressed',String(index===i)));
  el('summit-key').hidden=!model.scene.peaks;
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
  const regions=new Set();
  for(let v=0;v<8;v++) for(let u=0;u<8;u++){
    const p=sample(model,x+(u+.5)/8,y+(v+.5)/8);
    if(p.kind==='wall') regions.add('Wall '+p.facing+' ('+(p.level-1)+' → '+p.level+')');
    else regions.add(p.kind==='upper'?'Upper ground · level '+p.level:'Lower ground · level 0');
  }
  el('tile').textContent='Tile ('+x+', '+y+') · '+[...regions].join(' / ');
  redraw();
}
layouts.forEach((id,index)=>{el(id).onclick=()=>useScene(index);});
el('view').onchange=bake;el('bake').onchange=bake;el('grid').onchange=redraw;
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
useScene(Math.max(0,layouts.indexOf(location.hash.slice(1))));
new ResizeObserver(resize).observe(canvas);
