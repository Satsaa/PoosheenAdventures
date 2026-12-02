// Vertices are tile corners. Corresponding toe/crest pairs describe one cross
// section. Repeated vertices allow a triangular join on the inside of a turn.
const riseToe = [[2,0],[3,0],[5,2],[5,4],[3,6],[2,6],[0,4],[0,2]];
const riseCrest = [[2,1],[3,1],[4,2],[4,3],[3,4],[2,4],[1,3],[1,2]];
const shift = points => points.map(([x,y]) => [x+3,y+1]);
const cliffToe = [[6,-3],[6,1],[8,3],[10,3],[12,5],[12,6],[12,6],[10,6],[9,7],[8,7],[7,6],[5,6],[3,8],[3,12],[5,14],[7,14],[8,15],[12,15],[13,16],[13,25]];
const cliffCrest = [[7,-3],[7,0],[8,1],[10,1],[13,4],[13,6],[12,7],[10,7],[9,8],[8,8],[7,7],[5,7],[4,8],[4,11],[5,12],[7,12],[8,13],[12,13],[14,15],[14,25]];

export const scenes = [
  {name:'Isolated rise', w:11, h:9, toe:shift(riseToe), crest:shift(riseCrest), closed:true, low:'grass'},
  {name:'Winding cliff', w:15, h:22, toe:cliffToe, crest:cliffCrest, closed:false, low:'sand'}
];

export function contains(path,x,y) {
  let inside = false;
  for (let i=0, j=path.length-1;i<path.length;j=i++) {
    const [ax,ay]=path[j], [bx,by]=path[i];
    if ((ay>y)!==(by>y) && x < ax+(y-ay)*(bx-ax)/(by-ay)) inside=!inside;
  }
  return inside;
}

function section(a,b,c,d,t) {
  const mix=(p,q)=>[p[0]+(q[0]-p[0])*t,p[1]+(q[1]-p[1])*t];
  return [a,b,mix(b,c),mix(a,d)];
}

export function compile(scene) {
  const cells=Array.from({length:scene.w*scene.h},()=>[]);
  const high=scene.closed ? scene.crest : [...scene.crest,[scene.w+2,25],[scene.w+2,-3]];
  const n=scene.toe.length;
  for (let i=0;i<(scene.closed?n:n-1);i++) {
    const j=(i+1)%n, a=scene.toe[i], b=scene.toe[j], c=scene.crest[j], d=scene.crest[i];
    const quad=[a,b,c,d];
    const dx=(a[0]+b[0]-c[0]-d[0])/2, dy=(a[1]+b[1]-c[1]-d[1])/2;
    const facing=(dy<0?'N':dy>0?'S':'')+(dx<0?'W':dx>0?'E':'');
    const strip={quad,facing,bands:Array.from({length:16},(_,k)=>section(a,b,c,d,(k+1)/16))};
    const xs=quad.map(p=>p[0]), ys=quad.map(p=>p[1]);
    for(let y=Math.max(0,Math.min(...ys));y<Math.min(scene.h,Math.max(...ys));y++){
      for(let x=Math.max(0,Math.min(...xs));x<Math.min(scene.w,Math.max(...xs));x++){
        cells[y*scene.w+x].push(strip);
      }
    }
  }
  return {scene,high,cells};
}

export function sample(model,x,y) {
  const {scene,high,cells}=model;
  const nearby=cells[Math.floor(y)*scene.w+Math.floor(x)];
  for(const s of nearby ?? []) {
    if(!contains(s.quad,x,y)) continue;
    let lo=0,hi=15;
    while(lo<hi){
      const k=(lo+hi)>>1;
      if(contains(s.bands[k],x,y)) hi=k;
      else lo=k+1;
    }
    return {kind:'wall',facing:s.facing,band:lo};
  }
  return {kind:contains(high,x,y)?'upper':'lower'};
}

const rock=['#3c3028','#58412e','#725239','#886944','#715338','#a18053','#b89766','#816849'];
const rgb=hex=>[1,3,5].map(i=>parseInt(hex.slice(i,i+2),16));
const bands=rock.map(rgb);
const stone=[0,1,1,2,2,3,2,2,4,4,5,5,3,5,6,7];
function noise(x,y) {
  let z=Math.imul(x^1479,1597334677)^Math.imul(y^829,3812015801);
  z=Math.imul(z^(z>>>16),2246822507);
  return ((z^(z>>>13))>>>0)/4294967296;
}

export function texel(scene,point,x,y,rx,ry,relief) {
  if(relief) {
    if(point.kind==='wall') return [110+3*point.band,82+3*point.band,62+2*point.band];
    return point.kind==='upper'?[218,198,150]:[82,126,94];
  }
  const grain=noise(rx,ry);
  const broad=Math.sin(x*5.2+Math.sin(y*3.1))+Math.cos(y*4.4+x*2.7);
  if(point.kind==='wall'){
    const wave=Math.sin(x*6.28+y*6.28+0.65*Math.sin(x*3-y*2));
    const k=Math.max(0,Math.min(15,Math.round(point.band+wave*0.75)));
    const light=(grain-.5)*8 + broad*1.6;
    return bands[stone[k]].map(c=>c+light);
  }
  const grass=point.kind==='lower' && scene.low==='grass';
  const base=grass?[91,137,71]:[185,159,107];
  const fleck=grain>.962 ? (grass?11:16) : grain<.035 ? -13 : 0;
  return base.map(c=>c+(grain-.5)*9+broad*2.2+fleck);
}
