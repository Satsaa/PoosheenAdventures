import {biomeColors,waterColors} from './regions.js';
import {surfaceOf} from './tileset.js';
import {neighbours,WATER} from './watershed.js';

const biomes=Object.keys(biomeColors),landStart=waterColors.length;
const palette=[...waterColors,...Object.values(biomeColors)].map(hex=>
  hex?hex.slice(1).match(/../g).map(s=>parseInt(s,16)):[0,0,0]);
const offsets=[[-1,-1],[0,-1],[1,-1],[-1,0],[0,0],[1,0],[-1,1],[0,1],[1,1]];
const wet=c=>c>0 && c<landStart;
const blend=(a,b,t)=>a+(b-a)*t;

// A wide sheet can lose a lane where a bank juts out. Follow the elevation lost by the
// connected sheet to orient all its ribbons, including the lane whose last step is sideways.
function waterfallSheets({w,water,flow,flat,bed}){
  const n=water.length,dirs=new Uint8Array(n),impact=new Uint8Array(n),checked=new Uint8Array(n);
  for(let start=0;start<n;start++){
    if(water[start]!==WATER.falls || dirs[start]) continue;
    const sheet=[start],exits=[];
    dirs[start]=255;
    let dx=0,dy=0,crest=bed[start],foot=Infinity;
    for(const i of sheet){
      for(const j of neighbours(i,w,n)){
        if(j<0) continue;
        if(flow[j]===i) crest=Math.max(crest,bed[j]);
        if(water[j]===WATER.falls && !dirs[j]){dirs[j]=255;sheet.push(j);}
      }
      const j=flow[i];
      if(j<0) continue;
      const drop=Math.max(0,bed[i]-bed[j]);
      dx+=(j%w-i%w)*drop;dy+=(Math.floor(j/w)-Math.floor(i/w))*drop;
      if(water[j] && flat[j]){
        foot=Math.min(foot,bed[j]);exits.push([i,j]);
      }
    }
    const dir=Math.abs(dx)>Math.abs(dy)?(dx>0?1:3):(dy<0?4:2);
    for(const i of sheet) dirs[i]=dir;
    if(crest-foot<1) continue;
    for(const [i,j] of exits){
      if(bed[j]!==foot) continue;
      const side=neighbours(j,w,n).indexOf(i);
      if(side<0) continue;
      // Extend the receiving edge across adjacent wetted lanes, even if they drain into
      // their neighbour. A brief shelf between two drops is still part of the cascade.
      for(const turn of [-1,1]){
        for(let landing=j;landing>=0;landing=neighbours(landing,w,n)[(side+turn+4)%4]){
          const upstream=neighbours(landing,w,n)[side];
          if(upstream<0 || dirs[upstream]!==dir || !flat[landing] || !water[landing] || bed[landing]!==foot) break;
          if(landing!==j && checked[landing] & 1<<side) break;
          checked[landing]|=1<<side;
          const next=flow[landing],after=next>=0?flow[next]:-1;
          if((next<0 || water[next]!==WATER.falls) && (after<0 || water[after]!==WATER.falls))
            impact[landing]|=1<<side;
        }
      }
    }
  }
  return {dirs,impact};
}

export function landscapeArt(map,regions){
  const {w,h,water}=map,recipes=[],catalog=new Map();
  const materials=Uint8Array.from(water,(v,i)=>v || landStart+biomes.indexOf(regions.list[regions.id[i]].biome));
  const sheets=waterfallSheets(map);
  for(let i=0;i<water.length;i++){
    const x=i%w,y=Math.floor(i/w),near=offsets.map(([dx,dy])=>
      Math.max(0,Math.min(h-1,y+dy))*w+Math.max(0,Math.min(w-1,x+dx)));
    const edges=near.map(j=>materials[j]),firstLand=edges.find(m=>!wet(m));
    const landLevels=near.some(j=>!map.flat[j]) && edges.some(m=>!wet(m) && m!==firstLand)
      ?near.map(j=>map.flat[j] && !wet(materials[j])?map.bed[j]:-1):null;
    const center=edges[4],boundary=[1,5,7,3].reduce((mask,k,d)=>{
      const [dx,dy]=offsets[k],j=i+dy*w+dx;
      return x+dx>=0 && x+dx<w && y+dy>=0 && y+dy<h && regions.id[i]!==regions.id[j]?mask|1<<d:mask;
    },0);
    const nearby=!wet(center) && edges.includes(WATER.falls) && offsets.map(([dx,dy])=>
      sheets.dirs[Math.max(0,Math.min(h-1,y+dy))*w+Math.max(0,Math.min(w-1,x+dx))]).find(Boolean);
    const delta=map.flow[i]-i,dir=nearby || sheets.dirs[i] || (map.flow[i]<0?0:delta===w?2:delta===-w?4:delta===1?1:3);
    const adj=neighbours(i,w,water.length);
    // Flat sectors of a diagonal toe belong to the lake at that elevation.
    // The other sectors keep their exposed rock face.
    const basinLevels=adj.reduce((bits,j)=>j>=0 && map.basinFloor[j]?bits|1<<map.bed[j]:bits,
      map.basinFloor[i]?1<<map.bed[i]:0);
    const pool=map.basinFloor[i] || !map.flat[i]?basinLevels:0;
    const impact=sheets.impact[i];
    // Neighboring named regions can share a biome. A small tint difference
    // keeps them visible on the whole-map Regions view at low zoom.
    const tint=wet(center)?0:((regions.id[i]*7)%11-5)*.014;
    const varied=edges.includes(WATER.rocks) || (wet(center) && edges.some(m=>wet(m) && m!==center && m!==WATER.falls));
    const pattern=varied?(x&15)|((y&15)<<4):0;
    const key=edges.join('.')+'/'+boundary+'/'+(wet(center)||edges.includes(WATER.falls)?dir:0)+'/'+pool+'/'+impact+'/'+tint+'/'+pattern+'/'+(landLevels?.join('.')??'');
    if(!catalog.has(key)) catalog.set(key,{id:catalog.size,edges,landLevels,center,boundary,dir,pool,impact,tint,pattern,
      bank:edges.find(c=>!wet(c))??landStart,hasWater:edges.some(wet)});
    recipes.push(catalog.get(key));
  }
  return recipes;
}

function sheetBanks(edges,dir){
  if(!dir || !edges.includes(WATER.falls)) return null;
  const vertical=dir===2 || dir===4, along=vertical?3:1, across=vertical?1:3;
  const row=r=>{
    const at=4+(r-1)*along, cells=[-1,0,1].map(d=>edges[at+d*across]);
    const first=cells.indexOf(WATER.falls),last=cells.lastIndexOf(WATER.falls);
    if(first<0 || (first===0 && last===2 && !wet(cells[1]))) return null;
    return [first===0 || wet(cells[first-1])?-1:first-1,last===2 || wet(cells[last+1])?2:last];
  };
  const mid=row(1);
  if(!mid) return null;
  const rows=[row(0)??mid,mid,row(2)??mid];
  return (u,v,travel,height)=>{
    const side=vertical?u:v,at=vertical?v:u,lo=at<.5?0:1,frac=at<.5?at+.5:at-.5;
    const a=rows[lo],b=rows[lo+1];
    const edge=Math.min(side-blend(a[0],b[0],frac),blend(a[1],b[1],frac)-side);
    if(edge>.25) return edge;
    const tau=2*Math.PI;
    return edge-(.057+.033*Math.sin(tau*travel+4.3*height)+.018*Math.cos(2*tau*travel-2.7*height));
  };
}

function scatterRocks(edges,pattern){
  const rocks=[];
  for(const [k,[ox,oy]] of offsets.entries()){
    if(edges[k]!==WATER.rocks) continue;
    const x=((pattern&15)+ox)&15,y=((pattern>>4)+oy)&15;
    let state=Math.imul(x+16*y+1,0x9e3779b9);
    const unit=()=>{state^=state<<13;state^=state>>>17;state^=state<<5;return (state>>>8)/16777216;};
    const count=Math.floor(unit()*2.7);
    for(let i=0;i<count;i++){
      const cx=ox+unit(),cy=oy+unit(),rx=.08+.16*unit(),ry=rx*(.48+.38*unit()),slant=(unit()-.5)*.6;
      if(cx+1.4*rx>=0 && cx-1.4*rx<=1 && cy+ry>=0 && cy-ry<=1) rocks.push({cx,cy,rx,ry,slant});
    }
  }
  return rocks;
}

function rockTone(rocks,u,v){
  for(const s of rocks){
    const dy=(v-s.cy)/s.ry,dx=(u-s.cx)/s.rx+dy*s.slant;
    if(dx*dx+dy*dy+.16*Math.abs(dx)<1) return dy+.24*dx<-.22?43:dx-dy>.37?-21:-43;
  }
}

function waterMaterial(edges,pattern,u,v,noise){
  const tau=Math.PI*2,x=(pattern&15)+u,y=(pattern>>4)+v;
  const a=u-.5+.16*Math.sin(tau*y/4)+.045*noise,b=v-.5+.14*Math.sin(tau*x/4)-.036*noise;
  const ix=a<0?-1:1,iy=b<0?-3:3,dx=Math.abs(a),dy=Math.abs(b),weights=[0,0,0,0,0,0,0,0];
  let total=0,best=0;
  for(const [i,t] of [[4,(1-dx)*(1-dy)],[4+ix,dx*(1-dy)],[4+iy,(1-dx)*dy],[4+ix+iy,dx*dy]]){
    const m=edges[i];
    if(wet(m) && m!==WATER.falls){weights[m]+=t;total+=t;}
  }
  for(let m=1;m<8;m++) if(weights[m]>weights[best]) best=m;
  return [best,weights[WATER.ocean]>0 && Math.abs(2*weights[WATER.ocean]-total)<.085*total];
}

// Bake the intersecting shore into the same square as its terrain. Corners
// use the four incident tile centers, so both sides agree on the waterline.
export function paintLandscape(pixels,size,tile,art,mode,overlay){
  const {center,edges,dir}=art;
  const banks=!wet(center)||center===WATER.falls?sheetBanks(edges,dir):null;
  const rocks=scatterRocks(edges,art.pattern??0);
  const transitions=wet(center) && center!==WATER.falls && edges.some(m=>wet(m) && m!==center && m!==WATER.falls);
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
    const along=dir===2?v:dir===3?1-u:dir===4?1-v:u;
    const height=wall?s.level-1+Math.max(0,Math.min(1,(s.offset+s.nx*u+s.ny*v)/s.depth)):s.level;
    const bank=banks?banks(u,v,along,height):-1;
    const sheet=banks && bank>=0 && (center===WATER.falls || wall);
    const surface=center!==WATER.falls && shore>=line && !wall;
    if(pooled || sheet || surface){
      const [m,surf]=transitions?waterMaterial(edges,art.pattern??0,u,v,noise):[center,false];
      const water=pooled?WATER.pond:sheet?WATER.falls:wet(m)?m:[horiz,vert,corner].find(wet);
      // Terrain has one blue albedo. The current, swell and lighting run across it in world space.
      // Inspection views retain separate colours for the hydrological classes.
      let tone=surf && !terrain?21:0;
      if(water===WATER.falls){
        // The lip the water pours over, where it leaves level water.
        const above=edges[[4,3,1,5,7][dir]];
        if(wet(above) && above!==WATER.falls){
          const fromLip=along-.026*noise;
          if(terrain) tone=14*Math.max(0,1-Math.max(0,fromLip)/.16);
          else tone=fromLip<.085?36:fromLip<.17?-18:fromLip<.23?-8:0;
        }
        if(bank<.11) tone-=bank<.045?28:12;
      }
      if(!pooled && water!==WATER.falls && shore<line+.075) tone+=31;
      if(art.impact){
        // Foam where a fall lands: a band along the edge it lands at, breaking up outwards.
        const reach=.28+.035*Math.sin(tau*(u+v))+.025*noise;
        let from=Infinity;
        if(art.impact&1) from=Math.min(from,v);
        if(art.impact&2) from=Math.min(from,1-u);
        if(art.impact&4) from=Math.min(from,1-v);
        if(art.impact&8) from=Math.min(from,u);
        if(from<reach) tone+=terrain?26*(1-from/reach):from<reach*.45?74:48;
      }
      if(rocks.length && water!==WATER.falls && !pooled) tone=rockTone(rocks,u,v)??tone;
      if(water===WATER.hole) tone-=24*Math.max(0,1-2*Math.hypot(u-.5,v-.5));
      // Rivers inspection colours blend near a change of water kind.
      if(terrain || pooled || (horiz===center && vert===center && corner===center)){
        const base=palette[terrain?WATER.ocean:water];
        for(let c=0;c<3;c++) pixels[p+c]=base[c]+tone;
      }else{
        const of=m=>palette[wet(m)?m:water];
        const step=t=>Math.min(4,Math.max(0,Math.floor((t+.03*noise)*8+.5)))/8;
        const mx=step(dx),my=step(dy),c0=of(center),c1=of(horiz),c2=of(vert),c3=of(corner);
        for(let c=0;c<3;c++) pixels[p+c]=blend(blend(c0[c],c1[c],mx),blend(c2[c],c3[c],mx),my)+tone;
      }
    }else if(terrain && ((!wall && !contact) || floorOnWall)){
      let material=wet(center)?art.bank:center;
      const level=wall && s.band<8?s.level-1:s.level,levels=art.landLevels;
      if(levels && levels[4]!==level){
        let best=Infinity;
        for(let k=0;k<9;k++){
          if(levels[k]!==level) continue;
          const [ox,oy]=offsets[k],x=u-.5-ox,y=v-.5-oy,dist=x*x+y*y;
          if(dist<best){best=dist;material=edges[k];}
        }
      }
      const fringe=.09+.055*noise;
      if((!levels || levels[4+ix]===level) && !wet(horiz) && horiz>material && .5-dx<fringe) material=horiz;
      if((!levels || levels[4+iy]===level) && !wet(vert) && vert>material && .5-dy<fringe) material=vert;
      for(let c=0;c<3;c++) pixels[p+c]=palette[material][c]+grain*.8+(shore>line-.04?-9:0);
    }else if(!terrain){
      const z=wall?s.level-.7:s.level;
      pixels[p]=102+z*13;pixels[p+1]=111+z*13;pixels[p+2]=92+z*13;
    }
  }
}
