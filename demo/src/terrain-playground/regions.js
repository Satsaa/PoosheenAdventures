import {BIOMES} from '../content/biomes.ts';
import {hashStr,Rng,valueNoise} from '../core/rng.ts';
import {neighbours,spread,WATER,waterNames} from './watershed.js';

export const biomeColors=Object.fromEntries(BIOMES.map(b=>[b.id,b.color]));
export const waterColors=['','#316f9d','#4c98a9','#253a54','#4294b9','#99d4df','#647e88','#376e95'];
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
  const id=new Int32Array(n).fill(-1),list=[],seen=new Uint8Array(n),sites=[];
  const waterClass=i=>water[i]>=WATER.river?WATER.river:water[i];
  for(let i=0;i<n;i++){
    if(seen[i]) continue;
    const type=waterClass(i),cells=[i];seen[i]=1;
    for(let k=0;k<cells.length;k++) for(const j of neighbours(cells[k],w,n)){
      if(j>=0 && !seen[j] && waterClass(j)===type){seen[j]=1;cells.push(j);}
    }
    if(!type){sites.push(cells[rng.int(cells.length)]);continue;}
    const r=list.length;
    list.push({name:waterNames[type],color:waterColors[type],size:cells.length,water:type});
    for(const j of cells) id[j]=r;
  }
  // Distribute additional sites over large landmasses, including the thin
  // coastal and riparian habitats that uniform spacing tends to miss.
  const shore=land.filter(i=>coast[i]<=5 && rough[i]<=1);
  const wet=land.filter(i=>stream[i]<=5 && rough[i]<=1);
  const siteSet=new Set(sites);
  const target=Math.min(land.length,Math.max(sites.length,regions));
  while(sites.length<target){
    const pool=sites.length%5===1 && shore.length?shore:sites.length%5===2 && wet.length?wet:land;
    let best=-1,score=-1;
    for(let k=0;k<48;k++){
      const i=pool[rng.int(pool.length)];
      if(siteSet.has(i)) continue;
      let nearest=Infinity;
      for(const j of sites){
        const dx=i%w-j%w,dy=Math.floor(i/w)-Math.floor(j/w);
        nearest=Math.min(nearest,dx*dx+dy*dy+8*Math.abs(bed[i]-bed[j]));
      }
      if(nearest>score){best=i;score=nearest;}
    }
    if(best<0) best=land.find(i=>!siteSet.has(i));
    sites.push(best);siteSet.add(best);
  }
  const coastBand=i=>Math.min(coast[i],10),wetBand=i=>Math.min(stream[i],8);
  const terrainCost=new Uint8Array(n);
  for(const i of land) terrainCost[i]=3+Math.floor(10*valueNoise(hash^153,i%w/10,Math.floor(i/w)/10));
  const {root}=spread(w,n,sites,(i,j)=>water[j]?0:terrainCost[j]+Math.round(20*Math.abs(bed[i]-bed[j])+
    4*Math.abs(coastBand(i)-coastBand(j))+3*Math.abs(wetBand(i)-wetBand(j))+2*Math.abs(rough[i]-rough[j])));
  const groups=new Map();
  for(const i of land){
    const key=root[i];
    if(!groups.has(key)) groups.set(key,[]);
    groups.get(key).push(i);
  }
  for(const [site,cells] of groups){
    let z=0,grade=0,saline=0,humid=0,north=0;
    for(const i of cells){
      z+=bed[i];grade+=rough[i];saline+=Math.exp(-coast[i]/7);humid+=Math.exp(-stream[i]/8);
      north+=1-Math.floor(i/w)/Math.max(1,h-1);
    }
    const size=cells.length;
    z/=size;grade/=size;saline/=size;humid/=size;north/=size;
    const climate=valueNoise(hash^238,site%w/30,Math.floor(site/w)/30);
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
