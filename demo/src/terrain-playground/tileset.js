// The layouts use tile edges and 45-degree cuts. The four sectors of a square
// therefore each contain one surface. Classify these once when assigning tile
// IDs. Everything the baker reads afterwards is in coordinates of ONE tile.
import {contains, JOIN_REACH, texel} from './geometry.js';

const centers=[[.5,.2],[.8,.5],[.5,.8],[.2,.5]]; // north, east, south, west

function sectorAt(model,tx,ty,u,v){
  const x=tx+u,y=ty+v;
  for(const strip of model.cells[ty*model.scene.w+tx]){
    if(!contains(strip.quad,x,y)) continue;
    const [a,b,c,d]=strip.quad;
    // Signed perpendicular distance from the toe, measured in tile units.
    // A triangular join may have a zero-length toe; its crest gives the tangent.
    const tip=a[0]===b[0] && a[1]===b[1];
    let nx=Math.sign(tip ? c[1]-d[1] : b[1]-a[1]);
    let ny=-Math.sign(tip ? c[0]-d[0] : b[0]-a[0]);
    let depth=nx*(d[0]-a[0])+ny*(d[1]-a[1]);
    if(depth<0){nx=-nx;ny=-ny;depth=-depth;}
    if(!depth) throw new Error('Wall has no depth at '+tx+', '+ty);
    const offset=nx*(tx-a[0])+ny*(ty-a[1]);
    const joined=strip.seams.some(s=>{
      const along=s.axis===0?x:y;
      return along>=s.lo && along<s.hi;
    });
    return {kind:'wall',level:strip.level,facing:strip.facing,joined,nx,ny,depth,offset};
  }
  for(const layer of model.layers){
    if(layer.level===2 && contains(layer.high,x,y)) return {kind:'upper',level:2};
  }
  return contains(model.layers[0].high,x,y)?{kind:'upper',level:1}:{kind:'lower',level:0};
}

function cornerBit(x,y){
  let h=Math.imul(x+181,1597334677)^Math.imul(y+271,3812015801);
  h=Math.imul(h^(h>>>16),2246822507);
  return h>>>31;
}

function localContacts(model,x,y){
  const result=[];
  for(const contact of model.contacts){
    const along=contact.axis===0?x:y, across=contact.axis===0?y:x;
    const line=contact.line-across, lo=contact.lo-along, hi=contact.hi-along;
    const gap=Math.max(0,lo-1,-hi), side=Math.max(0,line-1,-line);
    if(Math.hypot(gap,side)>=JOIN_REACH) continue;
    result.push({axis:contact.axis,line,lo:Math.max(-2,lo),hi:Math.min(3,hi)});
  }
  return result;
}

export function assignTiles(model,catalog){
  const grid=[];
  for(let y=0;y<model.scene.h;y++) for(let x=0;x<model.scene.w;x++){
    const sectors=centers.map(([u,v])=>sectorAt(model,x,y,u,v));
    const low=sectors.some(s=>s.kind==='lower') ? model.scene.low : 'sand';
    let variant=0;
    if(sectors.every(s=>s.kind!=='wall')){
      const hash=Math.imul(x+13,73856093)^Math.imul(y+17,19349663);
      variant=(hash^(hash>>>6))&3;
    }
    const recipe={low,variant,sectors};
    if(sectors.some(s=>s.kind==='wall')){
      recipe.corners=cornerBit(x,y) | cornerBit(x+1,y)<<1 | cornerBit(x,y+1)<<2 | cornerBit(x+1,y+1)<<3;
      recipe.contacts=localContacts(model,x,y);
    }
    const key=JSON.stringify(recipe);
    if(!catalog.has(key)) catalog.set(key,{...recipe,id:catalog.size+1});
    grid.push(catalog.get(key));
  }
  return grid;
}

export function surfaceOf(tile,u,v){
  const sector=u>=v ? (u+v>=1?1:0) : (u+v>=1?2:3);
  const s=tile.sectors[sector];
  if(s.kind!=='wall') return s;
  const z=(s.offset+s.nx*u+s.ny*v)*16/s.depth;
  // Match the half-open polygon convention on an exact band boundary.
  const band=s.nx<0 || (s.nx===0 && s.ny<0) ? Math.ceil(z)-1 : Math.floor(z);
  return {...s,band:Math.max(0,Math.min(15,band))};
}

export function bakeTile(tile,size,relief){
  const pixels=new Uint8ClampedArray(size*size*4);
  for(let y=0;y<size;y++) for(let x=0;x<size;x++){
    const u=(x+.5)/size,v=(y+.5)/size;
    const point=surfaceOf(tile,u,v);
    const color=texel(tile,point,u,v,x,y,relief);
    const i=4*(y*size+x);
    pixels[i]=color[0]; pixels[i+1]=color[1]; pixels[i+2]=color[2]; pixels[i+3]=255;
  }
  return pixels;
}
