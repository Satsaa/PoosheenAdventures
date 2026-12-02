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
function shiftInward(points,storeys){
  const normals=points.map(([x,y],i)=>{
    const [ex,ey]=points[(i+1)%points.length];
    const nx=-Math.sign(ey-y),ny=Math.sign(ex-x);
    return [nx,ny,ny<0?2:1];
  });
  return points.map(([x,y],i)=>{
    const [a,b,p]=normals[(i+points.length-1)%points.length];
    const [c,d,q]=normals[i];
    const det=a*d-b*c;
    return [x+storeys*(p*d-b*q)/det,y+storeys*(a*q-p*c)/det];
  });
}

export function generateTerrain(seed,{relief='varied',north='usual',levels=3}={}){
  const amplitude=({gentle:.58,varied:1,rugged:1.55})[relief]??1;
  const northwardRise=({off:0,usual:1.35,strong:2.4})[north]??1.35;
  const w=104,h=80,hashed=hashStr(String(seed)),rng=new Rng(hashed);
  if(!Number.isSafeInteger(levels) || levels<1) throw new RangeError('Height limit must be a positive integer');
  // The shortest diagonal must survive both corner cuts and all inward
  // shifts. Widen the underlying cells when taller cliffs need more space.
  const cut=Math.ceil((levels+1)/2);
  const pitch=2*(2*cut+levels+1+rng.int(3));
  const ox=-2*pitch+rng.int(pitch),oy=-2*pitch+rng.int(pitch);
  const cols=Math.ceil((w-ox)/pitch)+2,rows=Math.ceil((h-oy)/pitch)+2;
  const field=new Float64Array(cols*rows);
  for(let y=0;y<rows;y++) for(let x=0;x<cols;x++){
    const u=(ox+(x+.5)*pitch)/w,v=(oy+(y+.5)*pitch)/h;
    const broad=valueNoise(hashed,u*3.1+.3,v*3.0+.6);
    const local=valueNoise(hashed^0x650a,5*u+.7,5*v+.4);
    const edge=Math.min(1,Math.abs(2*u-1));
    const elevation=((broad-.5)*3.9+(local-.5)*2.1)*amplitude+(0.5-v)*northwardRise+edge*.25+1.85;
    field[y*cols+x]=Math.max(0,Math.min(levels,Math.floor(elevation*levels/3)));
  }
  const contours=[];
  for(let level=1;level<=levels;level++){
    for(const {boundary,hole} of trace(field,cols,rows,level)){
      const points=outline(boundary,cols,pitch,ox,oy,cut);
      contours.push({level,hole,closed:true,toe:shiftInward(points,level-1),crest:shiftInward(points,level)});
    }
  }
  return {name:'Generated terrain',w,h,low:'grass',contours};
}
