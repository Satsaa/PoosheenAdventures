import {shelfRoutes} from './shelves.js';
import {hashStr,Rng,valueNoise} from '../core/rng.ts';

export const WATER={dry:0,ocean:1,pond:2,hole:3,river:4,falls:5,rocks:6,rapids:7};
export const waterNames=['Land','Ocean','Pond','River hole','River','Waterfall','Rocky shallows','Dangerous rapids'];

export function neighbours(i,w,n){
  return [i>=w?i-w:-1,i%w+1<w?i+1:-1,i+w<n?i+w:-1,i%w?i-1:-1];
}

// All edge costs are small positive integers. Buckets give a stable,
// multi-source shortest-path forest, also used to grow connected regions.
export function spread(w,n,seeds,cost){
  const next=new Int32Array(n).fill(-1),root=new Int32Array(n).fill(-1);
  const distance=new Int32Array(n).fill(0x7fffffff),buckets=[[]];
  for(const i of seeds){distance[i]=0;root[i]=i;buckets[0].push(i);}
  for(let d=0;d<buckets.length;d++){
    const bucket=buckets[d];
    if(!bucket) continue;
    for(const i of bucket){
      if(distance[i]!==d) continue;
      const adj=neighbours(i,w,n);
      for(let k=0;k<4;k++){
        const j=adj[k];if(j<0) continue;
        const step=cost(i,j,k);
        if(step<=0 || d+step>=distance[j]) continue;
        next[j]=i;root[j]=root[i];distance[j]=d+step;
        (buckets[d+step]??=[]).push(j);
      }
    }
  }
  return {next,root,distance};
}

const edgePoints=[[.5,0],[1,.5],[.5,1],[0,.5]];
function at(s,x,y){
  return s.kind==='wall'?s.level-1+(s.offset+s.nx*x+s.ny*y)/s.depth:s.level;
}

export function makeWatershed(scene,tiles,seed,{riverWeight=1,seaWeight=1}={}){
  const {w,h}=scene;
  const n=w*h,hash=hashStr(String(seed)),rng=new Rng(hashStr('drainage',hash));
  const bed=new Float32Array(n),flat=new Uint8Array(n),edges=new Float32Array(n*4);
  const shelves=shelfRoutes(scene,tiles);
  const protectedFloor=shelves.mask.slice();
  for(const {path} of shelves.routes) for(const end of [path[0],path.at(-1)])
    for(let dy=-2;dy<=2;dy++) for(let dx=-2;dx<=2;dx++) protectedFloor[end+w*dy+dx]=1;
  const cost=new Uint8Array(n),coast=new Float32Array(n),boundary=[];
  for(let i=0;i<n;i++){
    const x=i%w,y=Math.floor(i/w),s=tiles[i].sectors;
    bed[i]=at(s[0],.5,.5);flat[i]=Number(s.every(p=>p.kind!=='wall' && p.level===bed[i]));
    for(let k=0;k<4;k++) edges[i*4+k]=at(s[k],...edgePoints[k]);
    const v=y/Math.max(1,h-1),side=Math.min(x,w-1-x)/w;
    coast[i]=Math.min(1-v,.29+side,.72+v)+.42*valueNoise(hash^137,x/27,y/27);
    cost[i]=4+Math.floor(31*valueNoise(hash^149,x/12,y/12)+11*valueNoise(hash^337,x/4,y/4));
    if(flat[i] && !protectedFloor[i] && (x===0 || y===0 || x===w-1 || y===h-1)) boundary.push(i);
  }
  // Descend both halves of a tile crossing, including a waterfall's face.
  const allowed=(i,j,k)=>!protectedFloor[i] && !protectedFloor[j] && bed[i]>=edges[4*i+k] && edges[4*i+k]>=bed[j] &&
    (flat[i] && flat[j] || bed[i]>bed[j]);
  const water=new Uint8Array(n),terminals=[];
  const low=boundary.reduce((p,i)=>p<0 || bed[i]+coast[i]<bed[p]+coast[p]?i:p,-1);
  if(low>=0 && seaWeight>0){
    const limit=coast[low]+.25*seaWeight;
    const queue=boundary.filter(i=>bed[i]===bed[low] && coast[i]<=limit);
    for(const i of queue) water[i]=WATER.ocean;
    for(let a=0;a<queue.length;a++){
      const i=queue[a];terminals.push(i);
      for(const j of neighbours(i,w,n)) if(j>=0 && !water[j] && !protectedFloor[j] && flat[j] && bed[j]===bed[low] && coast[j]<=limit){
        water[j]=WATER.ocean;queue.push(j);
      }
    }
  }
  // Route the seeded springs to their initial pools and subsurface outlets.
  // Once their inflows are known, pond water occupies the enclosed floor.
  const basins=[];
  const seen=new Uint8Array(n);
  for(let i=0;i<n;i++){
    if(!flat[i] || protectedFloor[i] || seen[i]) continue;
    const plateau=[i];seen[i]=1;
    let drains=false,enclosed=true;
    for(let a=0;a<plateau.length;a++){
      const j=plateau[a];if(water[j]) drains=true;
      for(const [k,to] of neighbours(j,w,n).entries()){
        if(to<0){enclosed=false;continue;}
        if(protectedFloor[to] && bed[to]<=bed[i]) enclosed=false;
        if(!allowed(j,to,k)) continue;
        if(!flat[to] || bed[to]<bed[i]){drains=true;continue;}
        if(!seen[to]){seen[to]=1;plateau.push(to);}
      }
    }
    if(drains) continue;
    const sink=plateau[rng.int(plateau.length)],pond=plateau.length>=25 && rng.chance(.8);
    water[sink]=pond?WATER.pond:WATER.hole;terminals.push(sink);
    if(enclosed) basins.push({sink,plateau});
    if(!pond) continue;
    const radius=2+rng.next()*Math.pow(plateau.length,.27),queue=[sink];
    for(let a=0;a<queue.length;a++) for(const j of neighbours(queue[a],w,n)){
      if(j<0 || water[j] || protectedFloor[j] || !flat[j] || bed[j]!==bed[sink]) continue;
      const x=j%w,y=Math.floor(j/w),r=radius*(.68+.65*valueNoise(hash^17,x/5,y/5));
      if(Math.hypot(x-sink%w,y-Math.floor(sink/w))>r) continue;
      water[j]=WATER.pond;terminals.push(j);queue.push(j);
    }
  }
  const drainage=spread(w,n,terminals,(i,j,k)=>allowed(j,i,(k+2)%4)?cost[j]:0);
  const marine=spread(w,n,terminals.filter(i=>water[i]===WATER.ocean),(i,j,k)=>
    !water[j] && allowed(j,i,(k+2)%4)?cost[j]:0);
  const flow=new Int32Array(n).fill(-1),load=new Float32Array(n),sources=[];
  const candidates=[],coastal=[];
  for(let i=0;i<n;i++) if(flat[i] && !water[i] && drainage.root[i]>=0){
    const x=i%w,y=Math.floor(i/w),margin=Math.min(x,w-1-x,y,h-1-y);
    if(margin<3) continue;
    const spring=(.52+.8*valueNoise(hash^449,x/8,y/8)+.22*rng.next())*
      (.8+.22*bed[i])*Math.min(1,.48+margin/22);
    if(drainage.distance[i]>140) candidates.push([i,spring*Math.sqrt(drainage.distance[i])]);
    if(marine.root[i]>=0 && marine.distance[i]>140) coastal.push([i,spring*Math.sqrt(marine.distance[i])]);
  }
  const count=Math.round(n*riverWeight/3100);
  const spacing=Math.max(5,Math.sqrt(n/Math.max(1,count))*.49);
  function addSprings(pool,forest,limit){
    pool.sort((a,b)=>b[1]-a[1]);
    for(const [i] of pool){
      if(sources.length>=limit) break;
      if(flow[i]>=0 || sources.some(j=>Math.hypot(i%w-j%w,Math.floor(i/w)-Math.floor(j/w))<spacing)) continue;
      const branch=[];
      for(let j=i;!water[j];j=forest.next[j]) branch.push(j);
      if(branch.length<7) continue;
      sources.push(i);
      for(const j of branch){flow[j]=forest.next[j];water[j]=flat[j]?WATER.river:WATER.falls;}
      let steps=0;
      for(let j=i;flow[j]>=0;j=flow[j]) load[j]+=1+.035*steps++;
    }
  }
  addSprings(coastal,marine,Math.ceil(count*.4));
  addSprings(candidates,drainage,count);
  const outlets=new Set();
  for(const j of flow) if(j>=0 && water[j]===WATER.hole) outlets.add(j);
  for(const i of terminals) if(water[i]===WATER.hole && !outlets.has(i)) water[i]=WATER.dry;
  const basinFloor=new Uint8Array(n);
  for(const {sink,plateau} of basins){
    if(water[sink]!==WATER.pond && !(outlets.has(sink) && plateau.length>=16)) continue;
    for(const i of plateau){water[i]=WATER.pond;flow[i]=-1;basinFloor[i]=1;}
  }
  // Grow real channel cells from the trunk. Every added bank cell points to
  // an already connected wet tile at its own elevation. Discharge at a
  // confluence can keep growing without a prescribed maximum river width.
  const channelRadius=i=>Math.floor(.87*Math.sqrt(load[i])+valueNoise(hash^51,i%w/9,Math.floor(i/w)/9)*.7);
  const queue=[],surfaceCurrent=new Uint8Array(n);
  for(let i=0;i<n;i++) if(water[i]===WATER.river){
    const j=flow[i];
    if(j>=0){
      const k=flow[j]>=0?flow[j]:j,dx=Math.sign(k%w-i%w),dy=Math.sign(Math.floor(k/w)-Math.floor(i/w));
      surfaceCurrent[i]=[8,1,5,4,0,2,7,3,6][(dy+1)*3+dx+1];
    }
    const radius=channelRadius(i);
    queue.push([i,radius]);
    const patch=valueNoise(hash^0x718,i%w/9,Math.floor(i/w)/9);
    if(patch>.81) water[i]=WATER.rocks;
    else if(patch<.17 && load[i]>1.2) water[i]=WATER.rapids;
  }
  for(let a=0;a<queue.length;a++){
    const [i,left]=queue[a];if(!left) continue;
    for(const j of neighbours(i,w,n)){
      if(j<0 || water[j] || protectedFloor[j] || !flat[j] || bed[i]!==bed[j]) continue;
      flow[j]=i;water[j]=water[i];surfaceCurrent[j]=surfaceCurrent[i];queue.push([j,left-1]);
    }
  }
  // Project the same discharge width over the cliff. Work uphill from wet
  // receiving tiles to find outlets, then open lanes from the wetted lip.
  // This keeps the sheet continuous across stacked faces and lets a narrow
  // opening or a bend in the actual rock constrain it.
  const face=new Set();
  for(let i=0;i<n;i++) if(water[i]===WATER.falls){
    const r=channelRadius(i),x=i%w,y=Math.floor(i/w);
    for(let v=Math.max(0,y-r);v<=Math.min(h-1,y+r);v++){
      for(let u=Math.max(0,x-r);u<=Math.min(w-1,x+r);u++){
        const j=v*w+u;
        if(!flat[j]) face.add(j);
      }
    }
  }
  const exit=new Int32Array(n).fill(-1);
  // A wall crossing strictly loses height, so every possible receiver has
  // already been considered when we reach the upstream cell.
  const ascending=[...face].sort((a,b)=>bed[a]-bed[b]);
  for(const i of ascending){
    if(water[i]===WATER.falls){exit[i]=flow[i];continue;}
    for(const [k,j] of neighbours(i,w,n).entries()){
      if(j<0 || !allowed(i,j,k) || !(flat[j] && water[j] || exit[j]>=0)) continue;
      if(exit[i]<0 || bed[j]<bed[exit[i]]) exit[i]=j;
    }
  }
  for(const i of ascending){
    if(exit[i]<0 || water[i]===WATER.falls) continue;
    for(const [k,lip] of neighbours(i,w,n).entries()){
      if(lip<0 || !flat[lip] || water[lip]<WATER.river || !allowed(lip,i,(k+2)%4)) continue;
      // Preserve the main channel and give each bank tile one outlet.
      if(load[lip] || bed[flow[lip]]<bed[lip]) continue;
      flow[lip]=i;
      for(let j=i;!water[j];j=exit[j]){water[j]=WATER.falls;flow[j]=exit[j];}
    }
  }
  return {w,h,bed,flat,water,flow,surfaceCurrent,basinFloor,sources:sources.filter(i=>flow[i]>=0),shelves};
}

export function rideCurrent(map,entry,flippers=true){
  const path=[];
  if(!map.water[entry]) return {path,end:entry,status:'Choose a water tile'};
  if(!flippers) return {path,end:entry,status:'Flippers required'};
  for(let i=entry;i>=0;i=map.flow[i]){
    path.push(i);
    if(map.water[i]===WATER.rapids) return {path,end:entry,status:'Rapids returned you to entry'};
    if(map.water[i]===WATER.rocks) return {path,end:path.at(-2)??entry,status:'Blocked by rocks'};
    if(map.flow[i]<0) return {path,end:i,status:'Reached '+waterNames[map.water[i]].toLowerCase()};
  }
}
