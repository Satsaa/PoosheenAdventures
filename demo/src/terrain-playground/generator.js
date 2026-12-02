// The scalar field is sampled before any outlines or textures exist. Each
// threshold is the union of cells reaching that elevation. Trace its boundary
// with high ground on the right, including around holes and separate islands.
import {hashStr,Rng,valueNoise} from '../core/rng.ts';

function trace(field,cols,rows,level){
  const stride=cols+1;
  const steps=[1,stride,-1,-stride]; // east, south, west, north
  const edges=new Map();
  function add(vertex,dir){
    edges.set(vertex,(edges.get(vertex)??0)|(1<<dir));
  }
  for(let y=0;y<rows;y++) for(let x=0;x<cols;x++){
    const i=y*cols+x,v=y*stride+x;
    if(field[i]<level) continue;
    if(y===0 || field[i-cols]<level) add(v,0);
    if(x===cols-1 || field[i+1]<level) add(v+1,1);
    if(y===rows-1 || field[i+cols]<level) add(v+stride+1,2);
    if(x===0 || field[i-1]<level) add(v+stride,3);
  }
  const loops=[];
  for(const start of edges.keys()){
    for(let first=0;first<4;first++){
      if(!(edges.get(start) & (1<<first))) continue;
      const boundary=[];
      let turns=0;
      let vertex=start,dir=first;
      do{
        boundary.push([vertex,dir]);
        edges.set(vertex,edges.get(vertex)&~(1<<dir));
        vertex+=steps[dir];
        // At a diagonal contact follow the same high cell around the corner.
        const outgoing=edges.get(vertex) | (vertex===start?1<<first:0);
        const next=[(dir+1)%4,dir,(dir+3)%4].find(d=>outgoing & (1<<d));
        if(next===undefined) throw new Error('Open height contour');
        if(next!==dir) turns+=(next-dir+4)%4===1?1:-1;
        dir=next;
      }while(vertex!==start || dir!==first);
      loops.push({boundary,hole:turns<0});
    }
  }
  return loops;
}

const dx=[1,0,-1,0],dy=[0,1,0,-1];
// Connect consecutive edge midpoints to follow the field diagonally. At a
// sharp inner or outer corner, cut back both diagonals and insert a cardinal
// run. That leaves two 45-degree bends with room for the wall faces.
function outline(boundary,cols,pitch,ox,oy,cut){
  const midpoints=boundary.map(([v,d])=>[
    ox+(v%(cols+1)+dx[d]/2)*pitch,
    oy+(Math.floor(v/(cols+1))+dy[d]/2)*pitch
  ]);
  const points=[];
  for(let i=0;i<midpoints.length;i++){
    const [x,y]=midpoints[i];
    const prev=midpoints[(i+midpoints.length-1)%midpoints.length],next=midpoints[(i+1)%midpoints.length];
    const ax=Math.sign(x-prev[0]),ay=Math.sign(y-prev[1]);
    const bx=Math.sign(next[0]-x),by=Math.sign(next[1]-y);
    if(ax===bx && ay===by) continue;
    if(ax*bx+ay*by===0) points.push([x-cut*ax,y-cut*ay],[x+cut*bx,y+cut*by]);
    else points.push([x,y]);
  }
  return points;
}

// Intersect the inward-shifted lines on either side of each corner. Adjacent
// normals differ by 45 degrees, so the determinant is ±1 and every new crest
// lands exactly on a tile corner. A south-facing storey consumes two rows.
function shiftInward(points,storeys,setback=0,dx=0,dy=0){
  const normals=points.map(([x,y],i)=>{
    const [ex,ey]=points[(i+1)%points.length];
    const nx=-Math.sign(ey-y),ny=Math.sign(ex-x);
    return [nx,ny,storeys*(ny<0?2:1)+setback*Math.max(0,nx*dx+ny*dy)];
  });
  return points.map(([x,y],i)=>{
    const [a,b,p]=normals[(i+points.length-1)%points.length];
    const [c,d,q]=normals[i];
    const det=a*d-b*c;
    return [x+(p*d-b*q)/det,y+(a*q-p*c)/det];
  });
}

// A bend shares its radius across thresholds. Each end of a lattice edge
// gets a share of the available run, reserving room for stacked south walls.
function makeAxis(rng,end,minimum,variation){
  const coords=[-4*minimum-rng.int(3*minimum)],before=[minimum],after=[];
  const spread=variation==='broken'?4:2;
  while(coords.at(-1)<end+5*minimum){
    const length=3*minimum+rng.range(1,spread*minimum);
    const spare=length-2*minimum,share=rng.range(Math.floor(spare*.28),Math.ceil(spare*.72));
    after.push(minimum+share);
    before.push(minimum+spare-share);
    coords.push(coords.at(-1)+length);
  }
  after.push(minimum);
  return {coords,before,after};
}

// A staircase of alternating turns can become one long diagonal. Let the
// cuts at its two ends meet. Across all storeys, shorten shared cuts where
// the remaining straight would collapse or turn a corner into a sharp tip.
function roundedContours(loops,cols,xAxis,yAxis,minimum){
  const shared=new Map();
  const paths=loops.map(({boundary})=>{
    const corners=[];
    for(let i=0;i<boundary.length;i++){
      const [v,outgoing]=boundary[i],incoming=boundary[(i+boundary.length-1)%boundary.length][1];
      if(incoming===outgoing) continue;
      const back=(incoming+2)%4,key=v*16+Math.min(back,outgoing)*4+Math.max(back,outgoing);
      if(!shared.has(key)){
        const col=v%(cols+1),row=Math.floor(v/(cols+1));
        const reach=[xAxis.after[col],yAxis.after[row],xAxis.before[col],yAxis.before[row]];
        shared.set(key,{x:xAxis.coords[col],y:yAxis.coords[row],r:Math.min(reach[back],reach[outgoing])});
      }
      corners.push({corner:shared.get(key),incoming,outgoing});
    }
    return corners;
  });
  let changed;
  do{
    changed=false;
    for(const path of paths) for(let i=0;i<path.length;i++){
      const a=path[i],b=path[(i+1)%path.length];
      const length=Math.abs(a.corner.x-b.corner.x)+Math.abs(a.corner.y-b.corner.y);
      const gap=length-a.corner.r-b.corner.r;
      if(gap>=minimum || (gap===0 && a.incoming===b.outgoing)) continue;
      const adjustment=minimum-gap;
      const fromA=Math.min(a.corner.r-minimum,Math.ceil(adjustment/2));
      const fromB=Math.min(b.corner.r-minimum,adjustment-fromA);
      a.corner.r-=adjustment-fromB;
      b.corner.r-=fromB;
      changed=true;
    }
  }while(changed);
  return paths.map(path=>{
    const points=[];
    for(const {corner:{x,y,r},incoming,outgoing} of path){
      points.push([x-r*dx[incoming],y-r*dy[incoming]],[x+r*dx[outgoing],y+r*dy[outgoing]]);
    }
    // A zero-length straight joins two collinear diagonals at one point.
    // Drop both copies of that point before intersecting the offset lines.
    return points.filter(([x,y],i)=>{
      const neighbour=points[(i+points.length+(i%2?1:-1))%points.length];
      return x!==neighbour[0] || y!==neighbour[1];
    });
  });
}

// A range is a finite chain of overlapping uplifts. Sampling distance to
// each segment gives a continuous crest. Width, curvature and end taper
// vary along it, so a range can run out into a saddle or a broad shoulder.
function ridgeChains(rng,w,h,count,width){
  const chains=[];
  const scale=Math.min(w,h),heading=rng.next()*Math.PI;
  const side=rng.chance(.5)?1:-1;
  for(let i=0;i<count;i++){
    const angle=heading+rng.next()*1.1-.55;
    const vx=Math.cos(angle),vy=Math.sin(angle);
    const spacing=(i===0?0:i===1?side:-side)*.43;
    const offset=scale*(spacing+.16*(rng.next()-.5)),alongCentre=scale*.46*(rng.next()-.5);
    const cx=w/2+vx*alongCentre-vy*offset,cy=h/2+vy*alongCentre+vx*offset;
    const length=scale*(.8+.65*rng.next());
    const radius=scale*width*(.85+.35*rng.next());
    const phase=rng.next()*2*Math.PI,bend=.06+.09*rng.next();
    const points=[];
    for(let j=0;j<=8;j++){
      const t=j/8,along=(t-.5)*length;
      const across=scale*bend*(Math.sin(phase+t*5)-Math.sin(phase+2.5));
      points.push({x:cx+vx*along-vy*across,y:cy+vy*along+vx*across,
        width:radius*(1+.2*Math.cos(t*7+phase)),lift:Math.min(1,j/2,(8-j)/2)*(.87+.13*Math.cos(phase+t*9))});
    }
    chains.push(points);
  }
  return chains;
}

function ridgeHeight(chains,x,y){
  let crest=0,flank=0;
  for(const path of chains){
    let distance=Infinity,lift=0;
    for(let i=1;i<path.length;i++){
      const a=path[i-1],b=path[i],vx=b.x-a.x,vy=b.y-a.y;
      const t=Math.max(0,Math.min(1,((x-a.x)*vx+(y-a.y)*vy)/(vx*vx+vy*vy)));
      const width=a.width+(b.width-a.width)*t;
      const d=Math.hypot(x-a.x-t*vx,y-a.y-t*vy)/width;
      if(d<distance){
        distance=d;
        lift=a.lift+(b.lift-a.lift)*t;
      }
    }
    const crown=Math.max(0,1-distance*distance);
    crest=Math.max(crest,crown*crown*lift);
    flank=Math.max(flank,Math.max(0,1-Math.abs(distance-1.08)/.65)*lift);
  }
  return 2.65*crest-.88*flank*(1-crest);
}

// Choose a flank with visible cliff runs. A one-sided setback leaves room
// around bends, narrows on diagonals and ends on the opposite flank.
function shelfDirection(loops,paths,level,w,h,rng){
  const directions=[[1,0],[-1,0],[0,1],[0,-1]];
  const scores=directions.map(()=>0);
  for(let i=0;i<loops.length;i++){
    if(loops[i].level!==level+1) continue;
    const points=paths[i];
    for(let j=0;j<points.length;j++){
      const a=points[j],b=points[(j+1)%points.length];
      const tx=b[0]-a[0],ty=b[1]-a[1];
      // Count visible unit segments, including cliffs clipped by the map.
      const length=Math.max(Math.abs(tx),Math.abs(ty));
      for(let k=0;k<length;k++){
        const t=(k+.5)/length,x=a[0]+tx*t,y=a[1]+ty*t;
        if(x<0 || y<0 || x>w || y>h) continue;
        directions.forEach(([dx,dy],d)=>{if(tx*dy-ty*dx>0) scores[d]++;});
      }
    }
  }
  const weights=scores.map(n=>n*(.6+rng.next()));
  return directions[weights.indexOf(Math.max(...weights))];
}

export function generateTerrain(seed,{relief='varied',north='usual',levels=3,ridges='off',shelves='varied',
  ridgeWidth='medium',variation='natural',size='standard',legacyGrid=false}={}){
  const amplitude=({gentle:.58,varied:1,rugged:1.55})[relief]??1;
  const northwardRise=({off:0,usual:1.35,strong:2.4})[north]??1.35;
  const [w,h]=({compact:[104,80],standard:[176,132],large:[224,168]})[size]??[176,132];
  const hashed=hashStr(String(seed)),rng=new Rng(hashed);
  if(!Number.isSafeInteger(levels) || levels<1) throw new RangeError('Height limit must be a positive integer');
  const shelfRng=new Rng(hashStr('walkable shelves',hashed));
  const shelfLevel=levels>1?shelfRng.range(1,levels-1):0;
  const shelfWidth=shelves==='off' || !shelfLevel?0:shelves==='frequent'?4:3;
  // All shelf settings sample the same field, with space for the widest ledge.
  const margin=levels===1 || (legacyGrid && !shelfWidth)?0:2;
  const cut=Math.ceil((levels+1+margin)/2);
  const pitch=2*(2*cut+levels+margin+1+rng.int(3));
  const ox=-2*pitch+rng.int(pitch),oy=-2*pitch+rng.int(pitch);
  const regular=variation==='regular';
  // Project from the middle storey in the variable grid. Both the lowest
  // toe and the highest crest fit without reserving the full height twice.
  const anchor=regular?0:Math.floor(levels/2);
  const clearance=Math.max(levels-anchor+1,Math.ceil((3*anchor+2)/2))+margin;
  const xAxis=makeAxis(rng,w,clearance,variation),yAxis=makeAxis(rng,h,clearance,variation);
  const cols=regular?Math.ceil((w-ox)/pitch)+2:xAxis.coords.length-1;
  const rows=regular?Math.ceil((h-oy)/pitch)+2:yAxis.coords.length-1;
  const chainRng=new Rng(hashStr('ridges',hashed));
  const rangeCount=2+chainRng.int(2);
  const count=ridges==='off'?0:ridges==='one'?1:rangeCount;
  const width=({narrow:.10,medium:.15,broad:.23})[ridgeWidth]??.15;
  const chains=ridgeChains(chainRng,w,h,count,width);
  const warp=({regular:0,natural:.10,broken:.21})[variation]??.10;
  const field=new Float64Array(cols*rows);
  for(let y=0;y<rows;y++) for(let x=0;x<cols;x++){
    const px=regular?ox+(x+.5)*pitch:(xAxis.coords[x]+xAxis.coords[x+1])/2;
    const py=regular?oy+(y+.5)*pitch:(yAxis.coords[y]+yAxis.coords[y+1])/2;
    const u=px/w,v=py/h;
    const a=u+warp*(valueNoise(hashed^0x5821,3*u,3*v)-.5);
    const b=v+warp*(valueNoise(hashed^0x9217,3*u,3*v)-.5);
    const broad=valueNoise(hashed,a*3.1+.3,b*3+.6);
    const local=regular?valueNoise(hashed^0x650a,5*a+.7,5*b+.4):
      valueNoise(hashed^0x650a,5.3*a+3*b+.7,5.3*b-3*a+.4);
    const ground=(broad-.5)*3.9+(local-.5)*2.1;
    const edge=Math.min(1,Math.abs(2*u-1));
    const elevation=(ground+ridgeHeight(chains,px,py))*amplitude+(0.5-v)*northwardRise+edge*.25+1.85;
    const raw=elevation*levels/3;
    let z=Math.max(0,Math.min(levels,Math.floor(raw)));
    // Bring a pair of height transitions together in patches before laying
    // out their walls. Elsewhere the original broad intermediate floor stays.
    if(shelfWidth && z===shelfLevel){
      const patch=valueNoise(hashed^0x741d,2.4*u+.6,2.4*v+.3);
      if(patch>(shelves==='frequent'?.18:.38)) z+=raw-z<.5?-1:1;
    }
    field[y*cols+x]=z;
  }
  const loops=[];
  for(let level=1;level<=levels;level++){
    for(const loop of trace(field,cols,rows,level)) loops.push({...loop,level});
  }
  const paths=regular?loops.map(loop=>outline(loop.boundary,cols,pitch,ox,oy,cut)):
    roundedContours(loops,cols,xAxis,yAxis,clearance);
  const [dx,dy]=shelfWidth?shelfDirection(loops,paths,shelfLevel,w,h,shelfRng):[0,0];
  const contours=loops.map(({level,hole},i)=>{
    const setback=level>shelfLevel?Math.ceil(shelfWidth/2):-Math.floor(shelfWidth/2);
    return {level,hole,closed:true,toe:shiftInward(paths[i],level-anchor-1,setback,dx,dy),
      crest:shiftInward(paths[i],level-anchor,setback,dx,dy)};
  });
  return {name:'Generated terrain',w,h,low:'grass',contours};
}
