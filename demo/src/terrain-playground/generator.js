// The scalar field is sampled before any outlines or textures exist. Each
// threshold is the union of cells reaching that elevation. Trace its boundary
// with high ground on the right, including around holes and separate islands.
import {hashStr,Rng,valueNoise} from '../core/rng.ts';
import {defaults,numericSetting} from './settings.js';
import {floorAt} from './geometry.js';
import {shiftInward,crossesBox,shapeCliffRuns,openTerraces,terraceContours,validWall,verifyTerraces} from './cliff-shapes.js';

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

// A bend shares its radius across thresholds. Each end of a lattice edge
// gets a share of the available run, reserving room for stacked south walls.
function makeAxis(rng,end,minimum,variation){
  const coords=[-4*minimum-rng.int(3*minimum)],before=[minimum],after=[];
  const spread=Math.round(2+2*Math.max(0,variation-.1)/.11);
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

// Keep broad ground at both ends of a stacked cliff. The recessed upper
// face then opens directly onto two intermediate-height patches.
function planShelf(field,cols,rows,level,center,w,h,rng){
  const sites=[];
  for(let y=1;y<rows-1;y++) for(let x=1;x<cols-1;x++){
    for(const [nx,ny] of [[0,1],[0,-1],[1,0],[-1,0]]){
      const tx=ny,ty=-nx;
      const at=(along,across)=> (y+ty*along+ny*across)*cols+x+tx*along+nx*across;
      if(field[at(0,0)]>=level || field[at(0,1)]<=level) continue;
      const ends=[-1,1].map(t=>[x+tx*t,y+ty*t]);
      if(ends.some(([cx,cy])=>{
        const [px,py]=center(cx,cy);
        return px<3 || py<3 || px>=w-3 || py>=h-3;
      })) continue;
      const landings=[at(-1,0),at(1,0)];
      if(landings.some(i=>field[i]>level)) continue;
      const existing=landings.filter(i=>field[i]===level).length;
      sites.push({landings,normal:[nx,ny],score:existing+rng.next()});
    }
  }
  if(!sites.length) return;
  const best=sites.reduce((a,b)=>a.score>b.score?a:b);
  for(const i of best.landings) field[i]=level;
  return best.normal;
}

function octagon(x,y,w,h,cuts){
  const [nw,ne,se,sw]=cuts;
  return [[x+nw,y],[x+w-ne,y],[x+w,y+ne],[x+w,y+h-se],
    [x+w-se,y+h],[x+sw,y+h],[x,y+h-sw],[x,y+nw]];
}

// Offset the far half of an outline with two 45° turns. Both long flanks
// bend at the same stations, so a gap between a rise and a hollow bends too.
function bend(path,start,delta){
  const end=start+Math.abs(delta),result=[];
  for(let i=0;i<path.length;i++){
    const [x,y]=path[i],[nx,ny]=path[(i+1)%path.length];
    result.push([x,y+(x>=end?delta:0)]);
    if(y!==ny || Math.min(x,nx)>=start || Math.max(x,nx)<=end) continue;
    const turn=[[start,y],[end,y+delta]];
    result.push(...(nx>x?turn:turn.reverse()));
  }
  return result;
}

function localLandforms(scene,rng,levels,detail,shelves,terraces,placement,recesses){
  const {w,h,contours}=scene;
  let reserved;
  const wraps=[];
  function blocksRoute(x,y,width,height){
    if(!reserved) return false;
    for(let v=y;v<y+height;v++) for(let u=x;u<x+width;u++) if(reserved[v*w+u]) return true;
    return false;
  }
  function site(width,height,accept){
    for(let n=0;n<75;n++){
      const x=rng.range(4,w-width-4),y=rng.range(4,h-height-4);
      if(blocksRoute(x,y,width,height)) continue;
      if(contours.some(c=>[c.crest,c.toe].some(path=>crossesBox(path,x-3,y-3,width+6,height+6)))) continue;
      const z=floorAt(contours,x,y).level;
      if(accept(z)) return {x,y,z};
    }
  }
  function cuts(width,height){
    const limit=Math.max(2,Math.min(8,Math.floor((Math.min(width,height)-3)/2)));
    return Array.from({length:4},()=>rng.range(2,limit));
  }
  // Try a ledge already present in the large terrain. Share its crest with
  // a rise, or its toe with a hollow, leaving the rest of the cliff exposed.
  const faces=[],originalCliffs=contours.slice();
  const placements=new Map();
  function cliffSite(along,across,gate=false,orient=false){
    const ordered=rng.shuffle(faces);
    if(gate) ordered.sort((a,b)=>Number(placements.has(b.layer.toe[b.i]))-Number(placements.has(a.layer.toe[a.i])));
    for(const {layer,i,hole,x,y,a,b,nx,ny} of ordered){
      const width=orient && nx?across:along,height=orient && nx?along:across;
      const vertical=x===a,span=vertical?height:width;
      const lo=Math.max(3,Math.min(vertical?y:x,vertical?b:a)+3);
      const hi=Math.min((vertical?h:w)-span-3,Math.max(vertical?y:x,vertical?b:a)-span-3);
      if(hi<lo) continue;
      const key=layer.toe[i],previous=placements.get(key);
      const near=previous?previous.end+rng.range(2,3):Infinity;
      const start=gate && near>=lo && near<=hi?near:rng.range(lo,hi);
      const px=vertical?x-(nx<0?width:0):start,py=vertical?start:y-(ny<0?height:0);
      if(px<3 || py<3 || px+width>w-3 || py+height>h-3) continue;
      if(blocksRoute(px,py,width,height)) continue;
      // A stacked face can continue immediately behind the attachment.
      // Check clearance on the floor side, including both ends and the mouth.
      const inset=placement==='attached'?2.01:0;
      const bx=px-2+(nx>0?inset:0),by=py-2+(ny>0?inset:0);
      if(contours.some(c=>[c.crest,c.toe].some(p=>crossesBox(p,bx,by,
        width+4-Math.abs(nx)*inset,height+4-Math.abs(ny)*inset,c===layer?i:-1)))) continue;
      const z=hole?layer.level-1:layer.level;
      if(floorAt(contours,px+width/2,py+height/2).level===z){
        if(gate) placements.set(key,{end:start+span});
        return {x:px,y:py,z,hole,nx,ny};
      }
    }
  }
  // Leave the original plain running between a hollow and a rise. It opens
  // back onto the surrounding terrain at both ends and cuts across the flank.
  const area=w*h;
  const pairs=levels<2?0:Math.ceil(area*(Math.min(1,shelves)/16000+Math.max(0,shelves-1)*(1/6800-1/16000)));
  if(terraces==='local'){
    for(let i=0;i<pairs;i++){
      const width=rng.range(32,40),corner=rng.range(5,8),height=corner+rng.range(15,20);
      const rotate=rng.chance(.5),mirror=rng.chance(.5);
      const pos=site((rotate?height:width)+8,(rotate?width:height)+8,z=>z>=2 || z+2<=levels);
      if(!pos) continue;
      const {x,y,z}=pos,basin=z+2>levels || (z>=2 && rng.chance(.45));
      const available=basin?z:levels-z;
      const wrap=terraceContours({width,height,corner,rotate,mirror,basin,floor:z,x:x+4,y:y+4,
        storeys:available>=3 && rng.chance(.55)?2:1,landing:rng.range(6,8),gap:rng.range(2,3)});
      if(wrap.every(validWall)){contours.push(...wrap);wraps.push(wrap);}
    }
  }
  for(let k=0;k<(terraces==='flanks'?pairs:0);k++){
    const length=rng.range(25,36),near=rng.range(9,14),far=rng.range(9,15);
    const gap=rng.range(3,4),width=near+far+gap,offset=rng.range(0,3);
    const alongX=rng.chance(.5),holeFirst=rng.chance(.5);
    const delta=rng.range(3,6)*(rng.chance(.5)?1:-1),height=width+Math.abs(delta);
    const shorten=rng.range(0,3);
    const pos=site(alongX?length+offset:height,alongX?height:length+offset,z=>z>0 && z<levels);
    if(!pos) continue;
    const {x,y,z}=pos;
    const shapes=[octagon(0,-Math.min(0,delta),length,near,cuts(length,near)),
      octagon(offset,near+gap-Math.min(0,delta),length-shorten,far,cuts(length-shorten,far))];
    // Both flanks of both shapes must finish their bevel before the bend
    // starts, and retain a straight run before the next bevel begins.
    const first=Math.max(...shapes.flatMap(p=>[p[0][0],p[5][0]]))+3;
    const last=Math.min(...shapes.flatMap(p=>[p[1][0],p[4][0]]))-3;
    const turn=Math.sign(delta)*Math.min(Math.abs(delta),last-first);
    if(Math.abs(turn)<2 || first>=last) continue;
    const station=Math.max(first,Math.min(last-Math.abs(turn),Math.floor(length*.42)));
    for(const [index,shape] of shapes.entries()){
      const hole=index===0?holeFirst:!holeFirst;
      const path=bend(shape,station,turn).map(([u,v])=>alongX?[x+u,y+v]:[x+v,y+u]);
      if(!alongX) path.reverse();
      if(hole) path.reverse();
      const inner=shiftInward(path,hole?-1:1);
      contours.push({level:hole?z:z+1,hole,closed:true,toe:hole?inner:path,crest:hole?path:inner});
    }
  }
  if(terraces==='local') reserved=verifyTerraces(scene,recesses,wraps);
  for(const layer of placement==='scattered'?originalCliffs:contours) for(const hole of [false,true]){
    if(hole?layer.level<=1:layer.level>=levels) continue;
    const path=hole?layer.toe:layer.crest;
    for(let i=0;i<path.length;i++){
      const [x,y]=path[i],[a,b]=path[(i+1)%path.length];
      if(x!==a && y!==b) continue;
      const sign=hole?-1:1;
      faces.push({layer,i,hole,x,y,a,b,nx:-Math.sign(b-y)*sign,ny:Math.sign(a-x)*sign});
    }
  }
  const count=Math.round(area*(Math.min(1,detail)/1650+Math.max(0,detail-1)*(1/950-1/1650)));
  for(let k=0;k<count;k++){
    const small=k%3!==0;
    let width=rng.range(small?8:15,small?12:25),height=rng.range(small?8:10,small?12:17);
    if(rng.chance(.5)) [width,height]=[height,width];
    if(placement==='attached' && k%4===0){
      const pier=rng.range(5,6),flare=rng.range(2,3),gate=rng.range(2,3);
      const room=gate+2*flare,along=2*pier+room,back=rng.range(6,8),depth=back+flare+4;
      const pos=cliffSite(along,depth,false,true);
      if(pos){
        const {x,y,z,hole,nx,ny}=pos;
        const side=[[2,0],[pier-2,0],[pier,2],[pier,back],[pier+flare,back+flare],
          [pier+flare,depth-2],[pier+flare-2,depth],[2,depth],[0,depth-2],[0,2]];
        const walls=[false,true].map(mirror=>{
          const outline=side.map(([u,v])=>{
            if(mirror) u=along-u;
            return nx?[x+(nx>0?v:depth-v),y+u]:[x+u,y+(ny>0?v:depth-v)];
          });
          if((mirror!==hole)!==((nx?-nx:ny)<0)) outline.reverse();
          const inner=shiftInward(outline,hole?-1:1);
          return {level:hole?z:z+1,hole,closed:true,toe:hole?inner:outline,crest:hole?outline:inner};
        });
        if(walls.every(validWall)){
          contours.push(...walls);
          // Keep the chamber and its narrow entrance open for later placements.
          reserved??=new Uint8Array(w*h);
          for(let u=pier;u<pier+room;u++) for(let v=0;v<=depth;v++){
            const px=nx?x+(nx>0?v:depth-1-v):x+u,py=nx?y+u:y+(ny>0?v:depth-1-v);
            reserved[py*w+px]=1;
          }
          continue;
        }
      }
    }
    let pos,mesa=false;
    if(placement==='attached'){
      width=rng.range(6,small?11:17);height=rng.range(5,small?7:10);
      if(rng.chance(.5)) [width,height]=[height,width];
      pos=cliffSite(width,height,true);
      if(!pos && k%5===0){
        // A compact free-standing landmark, with a walkable cap and stacked
        // south face where the local elevation has two storeys available.
        width=rng.range(10,12);height=rng.range(11,13);mesa=true;
        pos=site(width,height,()=>true);
      }
    }else pos=(k%3!==1 && cliffSite(width,height)) || site(width,height,()=>true);
    if(!pos) continue;
    const {x,y,z}=pos,hole=pos.hole??(mesa?z+2>levels && z>0:z===levels || (z>0 && rng.chance(.48)));
    const path=octagon(x,y,width,height,mesa?[3,3,3,3]:cuts(width,height));
    // Give longer outcrops and hollows an offset shoulder along one flank.
    const [a,b]=path;
    if(b[0]-a[0]>=9 && path[2][0]-b[0]>=5){
      const inset=rng.range(2,3),start=rng.range(a[0]+2,b[0]-inset-2);
      path[1]=[b[0]+inset,y+inset];
      path.splice(1,0,[start,y],[start+inset,y+inset]);
    }
    if(hole) path.reverse();
    const inner=shiftInward(path,hole?-1:1);
    // A very short run near a tight cut can disappear at the offset edge.
    if(inner.some(([x,y],i)=>{
      const [a,b]=inner[(i+1)%inner.length],[px,py]=path[i],[qx,qy]=path[(i+1)%path.length];
      return (a-x)*(qx-px)+(b-y)*(qy-py)<=0;
    })) continue;
    contours.push({level:hole?z:z+1,hole,closed:true,toe:hole?inner:path,crest:hole?path:inner});
    if(mesa && (hole?z>=2:z+2<=levels)){
      const cap=shiftInward(inner,hole?-1:1);
      const wall={level:hole?z-1:z+2,hole,closed:true,toe:hole?cap:inner,crest:hole?inner:cap};
      if(validWall(wall)) contours.push(wall);
    }
  }
}

export function generateTerrain(seed=defaults.seed,options={}){
  const legacyGrid=options.legacyGrid??false;
  const settings={...defaults,...(legacyGrid?{levels:3,north:1.35,shelves:1,detail:0,
    cliffRuns:'long',terraces:'flanks',placement:'scattered'}:{}),...options};
  const {levels,cliffRuns,terraces,placement,size}=settings;
  const value=key=>numericSetting(key,settings[key],seed);
  const amplitude=value('relief'),northwardRise=value('north'),shelves=value('shelves');
  const detail=value('detail'),variation=value('variation');
  const [w,h]=({compact:[104,80],standard:[176,132],large:[224,168]})[size]??[176,132];
  const hashed=hashStr(String(seed)),rng=new Rng(hashed);
  if(!Number.isSafeInteger(levels) || levels<1) throw new RangeError('Height limit must be a positive integer');
  const shelfRng=new Rng(hashStr('walkable shelves',hashed));
  const shelfLevel=levels>1?shelfRng.range(1,levels-1):0;
  const shelfWidth=!shelves || !shelfLevel?0:Math.min(4,Math.max(2,Math.round(2+shelves)));
  // All shelf settings sample the same field, with space for the widest ledge.
  const margin=levels===1 || (legacyGrid && !shelfWidth)?0:2;
  const cut=Math.ceil((levels+1+margin)/2);
  const pitch=2*(2*cut+levels+margin+1+rng.int(3));
  const ox=-2*pitch+rng.int(pitch),oy=-2*pitch+rng.int(pitch);
  const regular=variation===0;
  // Project from the middle storey in the variable grid. Both the lowest
  // toe and the highest crest fit without reserving the full height twice.
  const anchor=regular?0:Math.floor(levels/2);
  const clearance=Math.max(levels-anchor+1,Math.ceil((3*anchor+2)/2))+margin;
  const xAxis=makeAxis(rng,w,clearance,variation),yAxis=makeAxis(rng,h,clearance,variation);
  const cols=regular?Math.ceil((w-ox)/pitch)+2:xAxis.coords.length-1;
  const rows=regular?Math.ceil((h-oy)/pitch)+2:yAxis.coords.length-1;
  const chainRng=new Rng(hashStr('ridges',hashed));
  chainRng.int(2); // Preserve chain geometry for existing seeded range counts.
  const count=value('ridges');
  const width=value('ridgeWidth')/100;
  const chains=ridgeChains(chainRng,w,h,count,width);
  const warp=variation;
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
      if(patch>Math.max(.05,.58-.2*shelves)) z+=raw-z<.5?-1:1;
    }
    field[y*cols+x]=z;
  }
  const center=(x,y)=>regular?[ox+(x+.5)*pitch,oy+(y+.5)*pitch]:
    [(xAxis.coords[x]+xAxis.coords[x+1])/2,(yAxis.coords[y]+yAxis.coords[y+1])/2];
  const normal=detail>0 && shelfWidth && planShelf(field,cols,rows,shelfLevel,center,w,h,shelfRng);
  const loops=[];
  for(let level=1;level<=levels;level++){
    for(const loop of trace(field,cols,rows,level)) loops.push({...loop,level});
  }
  const paths=regular?loops.map(loop=>outline(loop.boundary,cols,pitch,ox,oy,cut)):
    roundedContours(loops,cols,xAxis,yAxis,clearance);
  const [dx,dy]=terraces==='local'?[0,0]:normal || (shelfWidth?shelfDirection(loops,paths,shelfLevel,w,h,shelfRng):[0,0]);
  const contours=loops.map(({level,hole},i)=>{
    const setback=level>shelfLevel?Math.ceil(shelfWidth/2):-Math.floor(shelfWidth/2);
    return {level,hole,closed:true,toe:shiftInward(paths[i],level-anchor-1,setback,dx,dy),
      crest:shiftInward(paths[i],level-anchor,setback,dx,dy)};
  });
  const scene={name:'Generated terrain',w,h,low:'grass',contours};
  if(cliffRuns==='jogged') shapeCliffRuns(scene,new Rng(hashStr('cliff jogs',hashed)));
  let recesses=[];
  if(terraces==='local'){
    scene.terraces=terraces;
    if(shelfWidth) recesses=openTerraces(scene,new Rng(hashStr('cliff terraces',hashed)),shelves);
  }
  if(detail>0){
    localLandforms(scene,new Rng(hashStr('local relief',hashed)),levels,detail,shelves,terraces,placement,recesses);
  }else verifyTerraces(scene,recesses,[]);
  return scene;
}
