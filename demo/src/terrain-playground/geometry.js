// Vertices are tile corners. Corresponding toe/crest pairs describe one cross
// section. Repeated vertices allow a triangular join on the inside of a turn.
const riseToe = [[2,0],[3,0],[5,2],[5,4],[3,6],[2,6],[0,4],[0,2]];
const riseCrest = [[2,1],[3,1],[4,2],[4,3],[3,4],[2,4],[1,3],[1,2]];
const shift = points => points.map(([x,y]) => [x+3,y+1]);
const cliffToe = [[6,-3],[6,1],[8,3],[10,3],[12,5],[12,6],[12,6],[10,6],[9,7],[8,7],[7,6],[5,6],[3,8],[3,12],[5,14],[7,14],[8,15],[12,15],[13,16],[13,25]];
const cliffCrest = [[7,-3],[7,0],[8,1],[10,1],[13,4],[13,6],[12,7],[10,7],[9,8],[8,8],[7,7],[5,7],[4,8],[4,11],[5,12],[7,12],[8,13],[12,13],[14,15],[14,25]];

const move = (path,dx,dy) => path.map(([x,y])=>[x+dx,y+dy]);
// The level-one mountain has four straight crest edges. Each smaller rise
// shares one of those edges; the level-one summit stays open between them.
const mountainToe = [[7,2],[16,2],[21,7],[21,17],[16,22],[7,22],[2,17],[2,7]];
const mountainCrest = [[7,3],[16,3],[20,7],[20,16],[16,20],[7,20],[3,16],[3,7]];
const peaks = [[9,3],[15,9],[9,14],[3,9]].map(([x,y])=>({
  toe:move(riseToe,x,y), crest:move(riseCrest,x,y), closed:true
}));

export const scenes = [
  {name:'Isolated rise', w:11, h:9, toe:shift(riseToe), crest:shift(riseCrest), closed:true, low:'grass'},
  {name:'Winding cliff', w:15, h:22, toe:cliffToe, crest:cliffCrest, closed:false, low:'sand'},
  {name:'Two-depth mountain', w:23, h:24, toe:mountainToe, crest:mountainCrest, closed:true, low:'grass', peaks}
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
  const layers=scene.contours ?? [scene,...(scene.peaks??[])].map((contour,index)=>({
    ...contour, level:index===0?1:2,
    high:contour.closed ? contour.crest : [...contour.crest,[scene.w+2,25],[scene.w+2,-3]]
  }));
  // Index polygons by row once. Local rises and hollows cover only a small
  // fraction of the map, while tile assignment samples every cell four times.
  const rowLayers=Array.from({length:scene.h},()=>[]);
  for(const layer of layers){
    const path=layer.high??layer.crest,xs=path.map(p=>p[0]),ys=path.map(p=>p[1]);
    const entry={...layer,minX:Math.min(...xs),maxX:Math.max(...xs)};
    for(let y=Math.max(0,Math.min(...ys));y<Math.min(scene.h,Math.max(...ys));y++) rowLayers[y].push(entry);
  }
  const edges=[], contacts=[];
  for(const layer of layers) addContour(layer);
  // A shared straight edge has no exposed toe or crest at the middle storey.
  // Limit its through-rock artwork to the actual overlapping interval.
  for(const base of edges){
    for(const peak of edges){
      if(peak.level!==base.level+1) continue;
      const [,,c,d]=base.quad, [p,q]=peak.quad;
      if(base.facing!==peak.facing) continue;
      const axis=c[0]===d[0] ? 1 : 0, fixed=1-axis;
      if(c[axis]===d[axis]) continue;
      const slope=(d[fixed]-c[fixed])/(d[axis]-c[axis]);
      const line=c[fixed]-slope*c[axis];
      if(p[fixed]-p[axis]*slope!==line || q[fixed]-q[axis]*slope!==line) continue;
      const lo=Math.max(Math.min(c[axis],d[axis]), Math.min(p[axis],q[axis]));
      const hi=Math.min(Math.max(c[axis],d[axis]), Math.max(p[axis],q[axis]));
      if(lo>=hi) continue;
      const seam={axis,lo,hi,slope,line,level:base.level};
      base.seams.push(seam);peak.seams.push(seam);contacts.push(seam);
    }
  }
  return {scene,layers,rowLayers,cells,contacts};

  function addContour({toe,crest,closed,level}) {
    const n=toe.length;
    for (let i=0;i<(closed?n:n-1);i++) {
      const j=(i+1)%n, a=toe[i], b=toe[j], c=crest[j], d=crest[i];
      const quad=[a,b,c,d];
      // The inward normal is perpendicular to the toe (or the crest for
      // a triangular join). A slant in the endpoint connector is tangential.
      const tip=a[0]===b[0] && a[1]===b[1];
      let nx=Math.sign(tip ? c[1]-d[1] : b[1]-a[1]);
      let ny=-Math.sign(tip ? c[0]-d[0] : b[0]-a[0]);
      let depth=nx*(d[0]-a[0])+ny*(d[1]-a[1]);
      if(depth<0){nx=-nx;ny=-ny;depth=-depth;}
      const facing=(ny>0?'N':ny<0?'S':'')+(nx>0?'W':nx<0?'E':'');
      const strip={quad,facing,nx,ny,depth,level,seams:[],bands:Array.from({length:16},(_,k)=>section(a,b,c,d,(k+1)/16))};
      edges.push(strip);
      const xs=quad.map(p=>p[0]), ys=quad.map(p=>p[1]);
      for(let y=Math.max(0,Math.min(...ys));y<Math.min(scene.h,Math.max(...ys));y++){
        for(let x=Math.max(0,Math.min(...xs));x<Math.min(scene.w,Math.max(...xs));x++){
          cells[y*scene.w+x].push(strip);
        }
      }
    }
  }
}

export function floorAt(layers,x,y){
  let level=0;
  for(const layer of layers){
    if(x<layer.minX || x>=layer.maxX) continue;
    if(contains(layer.high??layer.crest,x,y)) level+=layer.hole?-1:1;
  }
  return {kind:level?'upper':'lower',level};
}

export function sample(model,x,y) {
  const {scene,layers,cells}=model;
  const nearby=cells[Math.floor(y)*scene.w+Math.floor(x)];
  for(const s of nearby ?? []) {
    if(!contains(s.quad,x,y)) continue;
    let lo=0,hi=15;
    while(lo<hi){
      const k=(lo+hi)>>1;
      if(contains(s.bands[k],x,y)) hi=k;
      else lo=k+1;
    }
    const joined=s.seams.some(({axis,lo,hi})=>{
      const along=axis===0?x:y;
      return along>=lo && along<hi;
    });
    return {kind:'wall',facing:s.facing,band:lo,level:s.level,joined};
  }
  return floorAt(layers,x,y);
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

// Four shared corner samples give straight runs different bed profiles while
// matching the stone and the ground contact across each tile edge.
export function edgeVariation(tile,u,v){
  const flags=tile.corners??0;
  const x=u*u*(3-2*u), y=v*v*(3-2*v);
  const a=(flags&1)*(1-x)+((flags>>1)&1)*x;
  const b=((flags>>2)&1)*(1-x)+((flags>>3)&1)*x;
  return 2*(a+(b-a)*y)-1;
}

export const JOIN_REACH=1.15;
export function jointWeight(tile,u,v,level){
  let distance=JOIN_REACH;
  for(const join of tile.contacts??[]){
    if(level!==undefined && join.level!==level) continue;
    const along=join.axis===0?u:v, across=join.axis===0?v:u;
    const slope=join.slope;
    const projection=(along+slope*(across-join.line))/(1+slope*slope);
    const nearest=Math.max(join.lo,Math.min(join.hi,projection));
    distance=Math.min(distance,Math.hypot(along-nearest,across-join.line-slope*nearest));
  }
  const t=distance/JOIN_REACH;
  return 1-t*t*(3-2*t);
}

// A complete two-storey face, sampled in uninterrupted tile units across its
// middle. Only its exposed bottom and top have a foot shadow or crown.
const tallStone=[...stone.slice(0,10),3,5,5,4,3,3,3,2,2,4,3,5,...stone.slice(6)];
const tones=[0,2,4,1,7,3,5,6]; // rock palette sorted from recess to highlight
function jointShade(upperHalf,height,wave,weight){
  const step=Math.round(16*height-.5+wave+1.6*weight);
  const local=stone[Math.max(0,Math.min(15,step))];
  if(!weight) return local;
  const full=tallStone[Math.max(0,Math.min(31,upperHalf*16+step))];
  // Quantize the terminating ledge to the same stone palette as the facing.
  return tones[Math.round(tones.indexOf(local)*(1-weight)+tones.indexOf(full)*weight)];
}

const heightColors=[[82,126,94],[218,198,150],[247,231,190],[251,248,232]];
export function heightColor(level,maxLevel=3){
  const n=3*level/Math.max(3,maxLevel),index=Math.floor(n);
  const base=heightColors[index],next=heightColors[Math.min(3,index+1)];
  return base.map((channel,k)=>Math.round(channel+(next[k]-channel)*(n-index)));
}

export function texel(tile,point,x,y,rx,ry,relief) {
  if(relief) {
    if(point.kind==='wall'){
      const lift=(point.level-1)*38*3/Math.max(3,relief);
      return [110+3*point.band+lift,82+3*point.band+lift,62+2*point.band+lift];
    }
    return heightColor(point.level,Math.max(point.level,relief));
  }
  const grain=noise(rx+37*tile.variant,ry+67*tile.variant);
  // Periodic edge profiles carry the bedding across cardinal and diagonal tiles.
  const turn=2*Math.PI;
  const broad=Math.sin(turn*x+Math.sin(turn*y))+Math.cos(turn*(x+y));
  if(point.kind==='wall'){
    const wave=Math.sin(turn*(x+y)+0.65*Math.sin(turn*(x-y)));
    const height=(point.offset+point.nx*x+point.ny*y)/point.depth;
    const top=jointWeight(tile,x,y,point.level),bottom=jointWeight(tile,x,y,point.level-1);
    const upperHalf=bottom>top || (bottom===top && height<.5);
    // Pin the bedding to its toe and crest as it turns. A dislocated first or last
    // stratum otherwise leaves isolated dark pixels on the adjoining straight tile.
    const inset=Math.min(1,Math.max(0,4*Math.min(height,1-height)));
    const shade=jointShade(upperHalf,height,(wave*.75+edgeVariation(tile,x,y)*.72)*inset,Math.max(top,bottom));
    const light=(grain-.5)*8 + broad*1.6;
    return bands[shade].map(c=>c+light);
  }
  const grass=point.kind==='lower' && tile.low==='grass';
  const base=grass?[91,137,71]:[185,159,107];
  const fleck=grain>.962 ? (grass?11:16) : grain<.035 ? -13 : 0;
  return base.map(c=>c+(grain-.5)*9+broad*2.2+fleck);
}
