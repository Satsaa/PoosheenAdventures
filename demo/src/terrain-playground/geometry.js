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
  const layers=[scene,...(scene.peaks??[])].map((contour,index)=>({
    ...contour, level:index===0?1:2,
    high:contour.closed ? contour.crest : [...contour.crest,[scene.w+2,25],[scene.w+2,-3]]
  }));
  const edges=[];
  for(const layer of layers) addContour(layer);
  // A shared straight edge has no exposed toe or crest at the middle storey.
  // Limit its through-rock artwork to the actual overlapping interval.
  for(const base of edges.filter(e=>e.level===1)){
    for(const peak of edges.filter(e=>e.level===2)){
      const [,,c,d]=base.quad, [p,q]=peak.quad;
      if(base.facing!==peak.facing) continue;
      const axis=c[0]===d[0] ? 1 : 0, fixed=1-axis;
      if(c[fixed]!==d[fixed] || p[fixed]!==c[fixed] || q[fixed]!==c[fixed]) continue;
      const lo=Math.max(Math.min(c[axis],d[axis]), Math.min(p[axis],q[axis]));
      const hi=Math.min(Math.max(c[axis],d[axis]), Math.max(p[axis],q[axis]));
      if(lo>=hi) continue;
      const seam={axis,lo,hi};base.seams.push(seam);peak.seams.push(seam);
    }
  }
  return {scene,layers,cells};

  function addContour({toe,crest,closed,level}) {
    const n=toe.length;
    for (let i=0;i<(closed?n:n-1);i++) {
      const j=(i+1)%n, a=toe[i], b=toe[j], c=crest[j], d=crest[i];
      const quad=[a,b,c,d];
      const dx=(a[0]+b[0]-c[0]-d[0])/2, dy=(a[1]+b[1]-c[1]-d[1])/2;
      // A side-to-south join shifts its endpoints along the tangent too.
      // Only the normal to the tile edge determines the wall's facing.
      const tangentX=b[0]-a[0] || d[0]-c[0], tangentY=b[1]-a[1] || d[1]-c[1];
      const facing=(tangentX?(dy<0?'N':'S'):'')+(tangentY?(dx<0?'W':'E'):'');
      const strip={quad,facing,level,seams:[],bands:Array.from({length:16},(_,k)=>section(a,b,c,d,(k+1)/16))};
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
  for(let i=layers.length-1;i>=0;i--){
    if(contains(layers[i].high,x,y)) return {kind:'upper',level:layers[i].level};
  }
  return {kind:'lower',level:0};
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

export function texel(tile,point,x,y,rx,ry,relief) {
  if(relief) {
    if(point.kind==='wall'){
      const lift=point.level===2?38:0;
      return [110+3*point.band+lift,82+3*point.band+lift,62+2*point.band+lift];
    }
    if(point.level===2) return [247,231,190];
    return point.kind==='upper'?[218,198,150]:[82,126,94];
  }
  const grain=noise(rx+37*tile.variant,ry+67*tile.variant);
  // Periodic edge profiles carry the bedding across cardinal and diagonal tiles.
  const turn=2*Math.PI;
  const broad=Math.sin(turn*x+Math.sin(turn*y))+Math.cos(turn*(x+y));
  if(point.kind==='wall'){
    const wave=Math.sin(turn*(x+y)+0.65*Math.sin(turn*(x-y)));
    const k=Math.max(0,Math.min(15,Math.round(point.band+wave*0.75)));
    const light=(grain-.5)*8 + broad*1.6;
    // Continue a middle stone bed across the shared edge, at native scale.
    let shade=stone[k];
    if(point.joined && point.level===1 && k>=11) shade=[5,4,3,3,3][k-11];
    if(point.joined && point.level===2 && k<=4) shade=[3,3,2,2,3][k];
    return bands[shade].map(c=>c+light);
  }
  const grass=point.kind==='lower' && tile.low==='grass';
  const base=grass?[91,137,71]:[185,159,107];
  const fleck=grain>.962 ? (grass?11:16) : grain<.035 ? -13 : 0;
  return base.map(c=>c+(grain-.5)*9+broad*2.2+fleck);
}
