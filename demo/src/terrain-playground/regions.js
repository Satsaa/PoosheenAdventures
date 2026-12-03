import {BIOMES} from '../content/biomes.ts';
import {hashStr,Rng,valueNoise} from '../core/rng.ts';
import {neighbours,WATER,waterNames} from './watershed.js';

import {landRegionLabels} from './land-regions.js';

export const biomeColors=Object.fromEntries(BIOMES.map(b=>[b.id,b.color]));
export const waterColors=['','#316f9d','#4c98a9','#253a54','#4294b9','#589fb6','#647e88','#376e95'];
export const biomeLabel=id=>id==='lake'?'Marsh':id[0].toUpperCase()+id.slice(1);

function distances(w,n,sources){
  const dist=new Uint16Array(n).fill(255),queue=sources.slice();
  for(const i of queue) dist[i]=0;
  for(let p=0;p<queue.length;p++) for(const j of neighbours(queue[p],w,n)){
    if(j>=0 && dist[j]>dist[queue[p]]+1){dist[j]=dist[queue[p]]+1;queue.push(j);}
  }
  return dist;
}

export function assignRegions(map,seed,{regions=18,beachWeight=2,marshWeight=.5}={}){
  const {w,h,water,bed}=map,n=w*h,hash=hashStr(String(seed)),rng=new Rng(hashStr('regions',hash));
  const salt=[],fresh=[],land=[];
  for(let i=0;i<n;i++){
    if(!water[i]) land.push(i);
    else if(water[i]===WATER.ocean) salt.push(i);
    else fresh.push(i);
  }
  const coast=distances(w,n,salt),stream=distances(w,n,fresh),rough=new Float32Array(n);
  for(const i of land){
    const x=i%w,y=Math.floor(i/w);
    let hi=bed[i],lo=bed[i];
    for(const dy of [-4,0,4]) for(const dx of [-4,0,4]){
      const z=bed[Math.min(h-1,Math.max(0,y+dy))*w+Math.min(w-1,Math.max(0,x+dx))];
      hi=Math.max(z,hi);lo=Math.min(z,lo);
    }
    rough[i]=hi-lo;
  }
  // An island always gets a region. Each distinct standing-water body and
  // connected river network also has a footprint of its own.
  const id=new Int32Array(n).fill(-1),list=[],seen=new Uint8Array(n);
  let islands=0;
  const waterClass=i=>water[i]>=WATER.river?WATER.river:water[i];
  for(let i=0;i<n;i++){
    if(seen[i]) continue;
    const type=waterClass(i),cells=[i];seen[i]=1;
    for(let k=0;k<cells.length;k++) for(const j of neighbours(cells[k],w,n)){
      if(j>=0 && !seen[j] && waterClass(j)===type){seen[j]=1;cells.push(j);}
    }
    if(!type){islands++;continue;}
    const r=list.length;
    list.push({name:waterNames[type],color:waterColors[type],size:cells.length,water:type});
    for(const j of cells) id[j]=r;
  }
  const target=Math.min(land.length,Math.max(islands,regions));
  const root=landRegionLabels(map,land,target,hash,coast);
  const groups=new Map();
  for(const i of land){
    const key=root[i];
    if(!groups.has(key)) groups.set(key,[]);
    groups.get(key).push(i);
  }
  for(const cells of groups.values()){
    let z=0,grade=0,saline=0,humid=0,north=0;
    for(const i of cells){
      z+=bed[i];grade+=rough[i];saline+=Math.exp(-coast[i]/7);humid+=Math.exp(-stream[i]/8);
      north+=1-Math.floor(i/w)/Math.max(1,h-1);
    }
    const size=cells.length;
    z/=size;grade/=size;saline/=size;humid/=size;north/=size;
    const climate=valueNoise(hash^238,cells[0]%w/30,Math.floor(cells[0]/w)/30);
    const fit={
      plains:1.75/(1+.85*grade),forest:.65+1.6*humid+climate,
      desert:(.55+1.65*(1-climate))*(1-humid)*(1-.55*north)/(1+grade*.4),
      snow:.08+.36*z*north*north, mountain:.13+.29*z+.54*grade,
      badlands:.12+.76*grade*(1-humid)*(1.3-climate),
      beach:saline>.065?beachWeight*6*saline/(1+.8*grade):0,
      lake:humid>.12?marshWeight*7*humid/(1+2*grade+Math.max(0,z-1)):0
    };
    const weights=BIOMES.map(b=>{
      const gap=Math.min(...b.elev.map(e=>Math.abs(e-Math.max(1,z))));
      return fit[b.id]*Math.exp(-.65*gap*gap);
    });
    // The same random draw per biome keeps an increase in its frequency
    // monotone when comparing settings on the same geography.
    const rolls=weights.map(weight=>-Math.log(Math.max(1e-12,rng.next()))/weight);
    const b=BIOMES[rolls.indexOf(Math.min(...rolls))],r=list.length;
    list.push({biome:b.id,name:b.name[rng.int(b.name.length)],color:b.color,size,water:0});
    for(const i of cells) id[i]=r;
  }
  return {id,list};
}
