// Fixed cabinet camera. One tile of height projects one tile up on screen.
const V=Math.SQRT1_2;
const metalRim=[255,235,136],coolRim=[83,242,232];
const controls=id=>document.getElementById(id);
const notes={
  lit:'Drag the light across either scene. Toggle bump and specular to compare the same pixels under the same light.',
  albedo:'Base material colors without lighting. The 3D surfaces supply the markings and the silhouette.',
  normal:'Surface direction in world space. Red points east, green south and blue up.',
  height:'Height above ground. Brighter pixels sit higher on the model.',
  mask:'White brass has the strongest reflections. Gray wood has a softer sheen. Black surfaces stay matte.',
  shine:'Only reflected light is visible. Drag the light across the chest lid to follow its reflection.'
};
let view='lit',plain=false,moving=!matchMedia('(prefers-reduced-motion: reduce)').matches;
let phase=0.46, lampX=0.65, lampY=0.25, previous=0;
const layers=[],lightView=()=>view==='lit'||view==='shine';
const clamp=x=>Math.min(1,Math.max(0,x));
const rgb=c=>[c>>16,(c>>8)&255,c&255];
for(const paint of data.paints)paint.colors=paint.ramp.map(rgb);

async function pixels(url,w){
  const img=new Image();
  img.src=url;
  await img.decode();
  const tmp=document.createElement('canvas');
  tmp.width=w;tmp.height=w;
  const ctx=tmp.getContext('2d');
  ctx.drawImage(img,0,0);
  return ctx.getImageData(0,0,w,w).data;
}

async function prepare(pitch,pose,urls){
  const w=pitch*1.5;
  const [normal,height,surface]=await Promise.all(urls.map(url=>pixels(url,w)));
  const canvas=document.createElement('canvas');
  canvas.width=canvas.height=w;
  const ctx=canvas.getContext('2d'),image=ctx.createImageData(w,w);
  const fragments=[];
  let bottom=0;
  for(let i=0;i<w*w;i++){
    const j=i*4;
    if(!surface[j+3])continue;
    bottom=Math.floor(i/w)+1;
    const paint=data.paints[surface[j]];
    const [nx,ny,nz]=[0,1,2].map(k=>normal[j+k]/127.5-1);
    const x=i%w,y=Math.floor(i/w);
    // Keep only exposed, lit portions of the cyan backlight.
    const edge=!surface[j+7]||!surface[j-w*4+3];
    fragments.push({j,x,y,paint,nx,ny,nz,z:height[j]*data.maxHeight/255,
      spec:surface[j+1]/255,power:surface[j+2],edge,
      fixed:paint.name==='Glint'||paint.name==='Ink'||paint.name==='Void'});
    image.data[j+3]=255;
  }
  canvas.setAttribute('aria-label',pose+' at '+pitch+' px per tile');
  return {canvas,ctx,image,w,pitch,fragments,bottom,normal,height,surface};
}

// Screen space height tracing. Stop at the sprite boundary or the lamp.
// Only the frontmost surface is available in this preview.
function visibility(sprite,p,dx,dy,dz,bump){
  const {w,pitch,height}=sprite;
  const sx=dx*pitch,sy=(dy-dz)*pitch;
  const span=Math.max(Math.abs(sx),Math.abs(sy));
  const bias=1.35/pitch;
  for(let d=1.65;d<span;d+=1.25){
    const t=d/span, x=Math.round(p.x+sx*t),y=Math.round(p.y+sy*t);
    if(x<0||y<0||x>=w||y>=w)break;
    const h=height[(x+y*w)*4]*data.maxHeight/255;
    if(h>p.z+dz*t+bias)return 1-0.65*Math.min(1,bump);
  }
  return 1;
}

function relight(sprite,originX,originY,lightX,lightV,bump,specular){
  const {ctx,image,pitch,fragments,normal,height}=sprite;
  const out=image.data;
  const flat=!lightView();
  for(const p of fragments){
    const {j,paint}=p;
    if(flat){
      if(view==='albedo')out.set(paint.colors[2],j);
      else if(view==='mask')out[j]=out[j+1]=out[j+2]=Math.round(255*p.spec);
      else out.set((view==='normal'?normal:height).subarray(j,j+3),j);
      continue;
    }
    // Scale slopes relative to a flat sprite facing the camera. Preserve
    // the original position and coverage, including at zero relief.
    let nx=p.nx*bump,ny=V+(p.ny-V)*bump,nz=V+(p.nz-V)*bump;
    const invN=1/Math.sqrt(nx*nx+ny*ny+nz*nz);
    nx*=invN;ny*=invN;nz*=invN;
    const dx=lightX-(originX+p.x+0.5)/pitch;
    const dz=1.22-(0.42+(p.z-0.42)*Math.min(1,bump)),dy=lightV-(originY+p.y+0.5)/pitch+dz;
    const d2=dx*dx+dy*dy+dz*dz;
    const invD=1/Math.sqrt(d2);
    const lx=dx*invD,ly=dy*invD,lz=dz*invD;
    const facing=nx*lx+ny*ly+nz*lz;
    const energy=facing>0&&d2<16 ? visibility(sprite,p,dx,dy,dz,bump)*clamp(1-d2/16)*1.62/(1+0.48*d2) : 0;
    const direct=Math.max(0,facing)*energy;
    const fill=clamp(0.82*nz-0.54*nx+0.18*ny);
    const band=Math.min(4,Math.floor(0.59+2.01*fill+3.45*direct));
    const base=paint.colors[band];
    // Warm direct illumination and a cool, narrow silhouette accent. The
    // diffuse bands remain independent of specular reflection strength.
    const rim=p.edge&&!p.fixed?clamp((nx*0.86-ny*0.42+nz*0.32-0.14)*1.65)*Math.min(bump,1):0;
    let shine=0;
    if(p.spec && specular && energy){
      const hv=clamp((facing+V*(ny+nz))/Math.sqrt(2+2*V*(ly+lz)));
      shine=specular*p.spec*energy*Math.pow(hv,p.power);
    }
    const warm=1+0.18*direct;
    const isMetal=p.spec>0.5;
    const accent=isMetal?metalRim:coolRim;
    for(let k=0;k<3;k++){
      const diffuse=view==='shine'?0:base[k]*(k===0?warm:1)*(1-rim)+accent[k]*rim;
      out[j+k]=diffuse+shine*(k===2&&isMetal?185:305);
    }
  }
  ctx.putImageData(image,0,0);
}

function strength(toggle,slider){
  return controls(toggle).checked?Number(controls(slider).value)/100:0;
}
function draw(){
  const bump=strength('bump','relief'), spec=strength('spec','gloss');
  for(const {canvas,scene,ctx,actors,pitch} of layers){
    const W=canvas.width,H=canvas.height;
    const px=lampX*W,py=lampY*H;
    const staged=view==='lit'&&!plain;
    ctx.fillStyle='#242038';ctx.fillRect(0,0,W,H);
    if(staged){
      ctx.drawImage(scene,0,0,W,H);
      // The torch glow is behind the sprites. It never alters their masks.
      const light=ctx.createRadialGradient(px,py,0,px,py,1.8*pitch);
      light.addColorStop(0,'#ffb54477');
      light.addColorStop(0.35,'#eb703342');
      light.addColorStop(1,'#ff573300');
      ctx.fillStyle=light;
      ctx.fillRect(0,0,W,H);
    }
    actors.forEach((s,i)=>{
      const x=Math.round((i+0.5)*W/4-s.w/2);
      const y=Math.round(H*53/60)-s.bottom;
      relight(s,x,y,px/pitch,py/pitch,bump,spec);
      ctx.drawImage(s.canvas,x,y);
    });
    if(lightView()){
      ctx.fillStyle='#ffac55';ctx.fillRect(Math.round(px)-1,0,3,1);
    }
  }
}

function update(){
  document.querySelectorAll('[data-view]').forEach(b=>b.setAttribute('aria-pressed',String(b.dataset.view===view)));
  controls('sweep').textContent=moving?'Pause light':'Move light';
  controls('sweep').disabled=!lightView();
  controls('backdrop').disabled=view!=='lit';
  controls('backdrop').textContent=plain?'Scene backdrop':'Plain backdrop';
  controls('note').textContent=notes[view];
  for(const [toggle,slider] of [['bump','relief'],['spec','gloss']]){
    document.querySelector('output[for='+slider+']').textContent=Math.round(100*strength(toggle,slider))+'%';
    controls(toggle).disabled=controls(slider).disabled=!lightView();
  }
  draw();
}
function sweepPosition(angle){
  lampX=0.5+0.456*Math.sin(angle);
  lampY=0.30+0.19*Math.sin(angle*2-0.8);
}
function tick(t){
  if(moving&&lightView()&&!document.hidden){
    phase+=Math.min(50,t-previous)*0.00072;
    sweepPosition(phase);
    draw();
  }
  previous=t;
  requestAnimationFrame(tick);
}
function interact(stage){
  function position(e){
    if(!lightView())return;
    const rect=stage.getBoundingClientRect();
    moving=false;
    lampX=clamp((e.clientX-rect.left)/rect.width);
    lampY=clamp((e.clientY-rect.top)/rect.height);
    phase=Math.asin(clamp((lampX-0.044)/0.912)*2-1);
    update();
  }
  stage.onpointerdown=e=>{
    stage.setPointerCapture(e.pointerId);
    position(e);
  };
  stage.onpointermove=e=>{if(stage.hasPointerCapture(e.pointerId))position(e)};
  stage.onkeydown=e=>{
    if(!lightView()||!e.key.startsWith('Arrow'))return;
    e.preventDefault();moving=false;
    lampX=clamp(lampX+0.02*((e.key==='ArrowRight')-(e.key==='ArrowLeft')));
    lampY=clamp(lampY+0.05*((e.key==='ArrowDown')-(e.key==='ArrowUp')));
    update();
  };
}
async function start(){
  const scene=document.createElement('canvas');
  arcade(scene);
  for(const pitch of [16,32]){
    const actors=await Promise.all(Object.entries(data.maps[pitch]).map(([pose,src])=>prepare(pitch,pose,src)));
    const row=document.createElement('section');
    row.innerHTML='<aside><h2>'+pitch+' px per tile</h2><span>Native size below</span></aside><canvas class="stage" tabindex="0" aria-label="Drag or use arrow keys to move the light"></canvas><div class="strip"></div>';
    const canvas=row.querySelector('canvas');
    canvas.width=pitch*7.5;canvas.height=canvas.width/4;
    const ctx=canvas.getContext('2d');
    ctx.imageSmoothingEnabled=false;
    actors.forEach(s=>row.querySelector('.strip').append(s.canvas));
    layers.push({canvas,scene,ctx,actors,pitch});
    controls('rows').append(row);
    interact(canvas);
  }
  for(const [toggle,slider] of [['bump','relief'],['spec','gloss']]){
    controls(toggle).onchange=()=>{
      if(controls(toggle).checked&&Number(controls(slider).value)===0)controls(slider).value=100;
      update();
    };
    controls(slider).oninput=()=>{
      controls(toggle).checked=Number(controls(slider).value)>0;
      update();
    };
  }
  controls('backdrop').onclick=()=>{plain=!plain;update()};
  controls('sweep').onclick=()=>{moving=!moving;update()};
  document.querySelectorAll('[data-view]').forEach(b=>b.onclick=()=>{view=b.dataset.view;update()});
  update();
  requestAnimationFrame(tick);
}
start().catch(e=>{controls('note').textContent=e.message;throw e;});
