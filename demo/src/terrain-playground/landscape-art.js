import {biomeColors,waterColors} from './regions.js';
import {surfaceOf} from './tileset.js';
import {neighbours,WATER} from './watershed.js';

const biomes=Object.keys(biomeColors),landStart=waterColors.length;
const palette=[...waterColors,...Object.values(biomeColors)].map(hex=>
  hex?hex.slice(1).match(/../g).map(s=>parseInt(s,16)):[0,0,0]);
const offsets=[[-1,-1],[0,-1],[1,-1],[-1,0],[0,0],[1,0],[-1,1],[0,1],[1,1]];
const wet=c=>c>0 && c<landStart;
const blend=(a,b,t)=>a+(b-a)*t;

export function landscapeArt(map,regions){
  const {w,h,water}=map,recipes=[],catalog=new Map();
  const materials=Uint8Array.from(water,(v,i)=>v || landStart+biomes.indexOf(regions.list[regions.id[i]].biome));
  for(let i=0;i<water.length;i++){
    const x=i%w,y=Math.floor(i/w),edges=offsets.map(([dx,dy])=>
      materials[Math.max(0,Math.min(h-1,y+dy))*w+Math.max(0,Math.min(w-1,x+dx))]);
    const center=edges[4],boundary=[1,5,7,3].reduce((mask,k,d)=>{
      const [dx,dy]=offsets[k],j=i+dy*w+dx;
      return x+dx>=0 && x+dx<w && y+dy>=0 && y+dy<h && regions.id[i]!==regions.id[j]?mask|1<<d:mask;
    },0);
    const delta=map.flow[i]-i,dir=map.flow[i]<0?0:delta===1?1:delta===w?2:delta===-1?3:4;
    const adj=neighbours(i,w,water.length);
    // Flat sectors of a diagonal toe belong to the lake at that elevation.
    // The other sectors keep their exposed rock face.
    const basinLevels=adj.reduce((bits,j)=>j>=0 && map.basinFloor[j]?bits|1<<map.bed[j]:bits,
      map.basinFloor[i]?1<<map.bed[i]:0);
    const pool=map.basinFloor[i] || !map.flat[i]?basinLevels:0;
    const splash=adj.reduce((bits,j,k)=>j>=0 && water[j]===WATER.falls && map.flow[j]===i?bits|1<<k:bits,0);
    const impact=center===WATER.falls?0:splash;
    // Neighboring named regions can share a biome. A small tint difference
    // keeps them visible on the whole-map Regions view at low zoom.
    const tint=wet(center)?0:((regions.id[i]*7)%11-5)*.014;
    const key=edges.join('.')+'/'+boundary+'/'+(wet(center)?dir:0)+'/'+pool+'/'+impact+'/'+tint;
    if(!catalog.has(key)) catalog.set(key,{id:catalog.size,edges,center,boundary,dir,pool,impact,tint,
      bank:edges.find(c=>!wet(c))??landStart,hasWater:edges.some(wet)});
    recipes.push(catalog.get(key));
  }
  return recipes;
}

// Bake the intersecting shore into the same square as its terrain. Corners
// use the four incident tile centers, so both sides agree on the waterline.
export function paintLandscape(pixels,size,tile,art,mode,overlay){
  const {center,edges,dir}=art;
  const terrain=mode==='Terrain',regions=mode==='Regions',tau=Math.PI*2;
  for(let y=0;y<size;y++) for(let x=0;x<size;x++){
    const u=(x+.5)/size,v=(y+.5)/size,p=4*(y*size+x);
    const s=surfaceOf(tile,u,v),wall=s.kind==='wall';
    const original=pixels[p],contact=overlay?.[p+3];
    // The existing border bake carries either rock onto the landing or
    // adjoining floor onto the cliff. Recolor only the floor material.
    const floorOnWall=wall && contact;
    const grassy=floorOnWall?pixels[p+1]>original:s.kind==='lower' && tile.low==='grass';
    const grain=original-(grassy?91:185);
    if(regions){
      const onEdge=(art.boundary&1 && y===0)||(art.boundary&2 && x===size-1)||
        (art.boundary&4 && y===size-1)||(art.boundary&8 && x===0);
      const base=palette[center];
      const shade=(onEdge?.67:wall?.85+s.band*.008:1)+art.tint;
      for(let c=0;c<3;c++) pixels[p+c]=base[c]*shade;
      continue;
    }
    const ix=u<.5?-1:1,iy=v<.5?-3:3,dx=Math.abs(u-.5),dy=Math.abs(v-.5);
    const horiz=edges[4+ix],vert=edges[4+iy],corner=edges[4+ix+iy];
    const noise=.52*Math.sin(tau*(2*u+.18*Math.sin(tau*v)))+.48*Math.cos(tau*(3*v+u));
    const shore=art.hasWater?blend(blend(+wet(center),+wet(horiz),dx),blend(+wet(vert),+wet(corner),dx),dy):0;
    const line=.495+.045*noise;
    const pooled=wall
      ?floorOnWall && s.band<8 && (art.pool & 1<<(s.level-1))
      :art.pool & 1<<s.level;
    if(pooled || shore>=line && (!wall || center===WATER.falls)){
      const water=pooled?WATER.pond:wet(center)?center:[horiz,vert,corner].find(wet);
      // Water bakes flat, in its colour: the game draws its swell, ripples and
      // current where it lights the scene, so they run on from tile to tile
      // whichever way each tile's water flows. A fall keeps its strands.
      let tone=0;
      if(water===WATER.falls){
        const along=dir===2?v:dir===3?1-u:dir===4?1-v:u,across=dir===2 || dir===4?u:v;
        const strand=Math.cos(tau*(3*across+.15*Math.sin(tau*(along+across))));
        // The lip the water pours over, where it leaves level water.
        const above=edges[[4,3,1,5,7][dir]];
        tone=wet(above) && above!==WATER.falls && along<.1+.03*noise?39:strand>.80?39:strand<-.45?-23:0;
      }
      if(!pooled && water!==WATER.falls && shore<line+.075) tone+=31;
      if(art.impact){
        // Foam where a fall lands: a band along the edge it lands at, breaking up outwards.
        const reach=.17+.08*Math.sin(tau*(u+v))+.03*noise;
        let from=Infinity;
        if(art.impact&1) from=Math.min(from,v);
        if(art.impact&2) from=Math.min(from,1-u);
        if(art.impact&4) from=Math.min(from,1-v);
        if(art.impact&8) from=Math.min(from,u);
        if(from<reach) tone+=58;
        else if(from<reach+.14 && (Math.floor(u*16)*5+Math.floor(v*16)*3)%7===0) tone+=30;
      }
      // White water flecks mark rapids, whichever way they run.
      if(water===WATER.rapids && (Math.floor(u*16)*7+Math.floor(v*16)*5)%41<2) tone+=45;
      if(water===WATER.rocks && (u-.48)**2/.052+(v-.57)**2/.027<1) tone=v<.53?43:-39;
      if(water===WATER.hole) tone-=24*Math.max(0,1-2*Math.hypot(u-.5,v-.5));
      // Waters of different kinds run into one another over the tile's half beside
      // each, in steps, so a pond, its outflow and a fall are one body.
      if(pooled || (horiz===center && vert===center && corner===center)){
        for(let c=0;c<3;c++) pixels[p+c]=palette[water][c]+tone;
      }else{
        const of=m=>palette[wet(m)?m:water];
        const step=t=>Math.min(4,Math.max(0,Math.floor((t+.03*noise)*8+.5)))/8;
        const mx=step(dx),my=step(dy),c0=of(center),c1=of(horiz),c2=of(vert),c3=of(corner);
        for(let c=0;c<3;c++) pixels[p+c]=blend(blend(c0[c],c1[c],mx),blend(c2[c],c3[c],mx),my)+tone;
      }
    }else if(terrain && ((!wall && !contact) || floorOnWall)){
      let material=wet(center)?art.bank:center;
      const fringe=.09+.055*noise;
      if(!wet(horiz) && horiz>material && .5-dx<fringe) material=horiz;
      if(!wet(vert) && vert>material && .5-dy<fringe) material=vert;
      for(let c=0;c<3;c++) pixels[p+c]=palette[material][c]+grain*.8+(shore>line-.04?-9:0);
    }else if(!terrain){
      const z=wall?s.level-.7:s.level;
      pixels[p]=102+z*13;pixels[p+1]=111+z*13;pixels[p+2]=92+z*13;
    }
  }
}
