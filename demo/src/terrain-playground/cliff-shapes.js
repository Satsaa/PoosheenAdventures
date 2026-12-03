import {contains} from './geometry.js';
import {shelfRoutes} from './shelves.js';

// Intersect the inward-shifted lines on either side of each corner. Adjacent
// normals differ by 45 degrees, so the determinant is ±1 and every new crest
// lands exactly on a tile corner. A south-facing storey consumes two rows.
export function shiftInward(points,storeys,setback=0,dx=0,dy=0,edgeOffsets){
  const normals=points.map(([x,y],i)=>{
    const [ex,ey]=points[(i+1)%points.length];
    const nx=-Math.sign(ey-y),ny=Math.sign(ex-x);
    return [nx,ny,storeys*(ny<0?2:1)+(edgeOffsets?.[i]??0)+setback*Math.max(0,nx*dx+ny*dy)];
  });
  return points.map(([x,y],i)=>{
    const [a,b,p]=normals[(i+points.length-1)%points.length];
    const [c,d,q]=normals[i];
    const det=a*d-b*c;
    return [x+(p*d-b*q)/det,y+(a*q-p*c)/det];
  });
}

// All wall edges are cardinal or diagonal. Those four axes suffice to test
// whether a segment crosses the padded footprint of a proposed landform.
export function crossesBox(path,x,y,w,h,skip=-1){
  return path.some(([ax,ay],i)=>{
    if(i===skip) return false;
    const [bx,by]=path[(i+1)%path.length];
    if(Math.max(ax,bx)<x || Math.min(ax,bx)>x+w || Math.max(ay,by)<y || Math.min(ay,by)>y+h) return false;
    if(ax===bx || ay===by) return true;
    const slope=Math.sign((by-ay)*(bx-ax)),intercept=ay-slope*ax;
    const a=intercept+slope*x,b=intercept+slope*(x+w);
    return Math.max(a,b)>=y && Math.min(a,b)<=y+h;
  });
}

// The intermediate floor wraps a corner between two wider chambers. Beyond
// both chambers the walls meet, so there is no return path around the back.
export function terraceContours({width:w,height:h,corner:k,gap=3,landing=7,storeys=1,
  x=0,y=0,rotate=false,mirror=false,floor=0,basin=false}){
  const base=[[2,0],[w-3,0],[w,3],[w,h-2],[w-2,h],[k,h],[0,h-k],[0,2]];
  const diagonal=gap+2; // at least two full, side-connected tiles on the diagonal
  const westEnd=h-k-2,westStart=westEnd-3;
  const left=gap+5;
  const inner=[[left+2,0],[w-3,0],[w,3],[w,h-2],[w-2,h],[w-4,h],
    [w-4-landing,h-landing],[w-7-landing,h-landing],
    [w-7-2*landing+gap,h-gap],[k+diagonal-gap,h-gap],
    [gap,h-k+gap-diagonal],[gap,westStart],[left,westStart-5],[left,2]];
  function place(points){
    const path=points.map(([u,v])=>{
      if(mirror) u=w-u;
      return rotate?[x+h-v,y+u]:[x+u,y+v];
    });
    if(mirror!==basin) path.reverse();
    return path;
  }
  const contours=[];
  let edge=place(base);
  for(let i=storeys;i>0;i--){
    const outer=shiftInward(edge,basin?1:-1);
    contours.push({closed:true,hole:basin,level:basin?floor-i+1:floor+i,
      toe:basin?edge:outer,crest:basin?outer:edge});
    edge=outer;
  }
  const last=place(inner),inside=shiftInward(last,basin?-1:1);
  contours.push({closed:true,hole:basin,level:basin?floor-storeys:floor+storeys+1,
    toe:basin?inside:last,crest:basin?last:inside});
  return contours;
}

export const terraceWrap={name:'Terrace wrap',w:24,h:20,low:'grass',terraces:'local',
  contours:terraceContours({width:33,height:21,corner:4,storeys:2,x:2,y:-5})};

function retainsEdges(original,moved){
  return original.every(([x,y],i)=>{
    const j=(i+1)%original.length,[a,b]=original[j],[u,v]=moved[i],[p,q]=moved[j];
    return (a-x)*(p-u)+(b-y)*(q-v)>0;
  });
}

export function validWall({toe,crest}){
  return [toe,crest].every(path=>path.every(([x,y],i)=>{
    const [a,b]=path.at(i-1),[p,q]=path[(i+1)%path.length];
    const dx=p-x,dy=q-y;
    return Number.isInteger(x) && Number.isInteger(y) && (dx===0 || dy===0 || Math.abs(dx)===Math.abs(dy)) &&
      (x-a)*dx+(y-b)*dy>0 && (x-a)*dy!==(y-b)*dx;
  })) && retainsEdges(toe,crest);
}

// Work along exposed cardinal runs. Bracket every modification with untouched
// rock so that adjacent turns, stacked faces and existing passages keep their joins.
export function shapeCliffRuns(scene,rng){
  const {w,h,contours}=scene;
  for(const layer of contours){
    const original=layer.toe;
    const insertions=new Map();
    for(let i=0;i<original.length;i++){
      const [x,y]=original[i],[a,b]=original[(i+1)%original.length];
      if(x!==a && y!==b) continue;
      const tx=Math.sign(a-x),ty=Math.sign(b-y),nx=-ty,ny=tx;
      const start=tx?x:y,end=tx?a:b,limit=tx?w:h,sign=tx||ty;
      if((tx?y:x)<1 || (tx?y:x)>(tx?h:w)-1) continue;
      const lo=Math.max(0,Math.min(start,end)),hi=Math.min(limit,Math.max(start,end));
      const length=hi-lo,points=[];
      for(let t=rng.range(3,6);t<length-9;){
        const depth=rng.range(2,3),run=rng.range(3,6),side=rng.chance(.5)?1:-1,span=depth*2+run;
        if(t+span>length-3) break;
        const station=sign>0?lo+t:hi-t;
        const px=tx?station:x,py=tx?y:station;
        const step=(along,across)=>[px+tx*along+nx*across,py+ty*along+ny*across];
        const jog=[step(0,0),step(depth,depth*side),step(depth+run,depth*side),step(span,0)];
        const xs=jog.map(p=>p[0]),ys=jog.map(p=>p[1]);
        const bx=Math.min(...xs)-2,by=Math.min(...ys)-2,bw=Math.max(...xs)-bx+2,bh=Math.max(...ys)-by+2;
        if(!contours.some(c=>[c.crest,c.toe].some(p=>crossesBox(p,bx,by,bw,bh,c===layer?i:-1)))) points.push(...jog);
        t+=span+rng.range(4,10);
      }
      if(points.length) insertions.set(i,points);
    }
    if(!insertions.size) continue;
    const toe=original.flatMap((p,i)=>[p,...(insertions.get(i)??[])]);
    const crest=shiftInward(toe,1);
    if(retainsEdges(toe,crest)) Object.assign(layer,{toe,crest});
  }
}

// Recess only the upper wall of a stack, along a particular run and its
// adjoining bend. Supporting-line offsets are integers in tile coordinates;
// the larger diagonal offset compensates for its longer normal.
export function openTerraces(scene,rng,frequency){
  const {w,h,contours}=scene;
  const proposals=[];
  for(const layer of contours){
    if(layer.level<2) continue;
    const {toe,crest}=layer,n=toe.length;
    const offsets=new Array(n).fill(0);
    for(let i=0;i<n;i++){
      if(offsets[i]) continue;
      const [x,y]=toe[i],[a,b]=toe[(i+1)%n],tx=Math.sign(a-x),ty=Math.sign(b-y);
      const len=Math.max(Math.abs(a-x),Math.abs(b-y));
      if(len<5 || Math.max(x,a)<1 || Math.min(x,a)>=w-1 || Math.max(y,b)<1 || Math.min(y,b)>=h-1) continue;
      const shared=contours.some(c=>c.level===layer.level-1 && c.crest.some(([u,v],j)=>{
        const [p,q]=c.crest[(j+1)%c.crest.length];
        if(Math.sign(p-u)!==tx || Math.sign(q-v)!==ty || (u-x)*ty!==(v-y)*tx) return false;
        const A=tx?x:y,B=tx?a:b,C=tx?u:v,D=tx?p:q;
        return Math.min(Math.max(A,B),Math.max(C,D))-Math.max(Math.min(A,B),Math.min(C,D))>=4;
      }));
      if(!shared || !rng.chance(Math.min(.98,.26+.32*frequency))) continue;
      const next=offsets.slice(),gap=rng.range(2,4);
      const runs=rng.range(2,4);
      for(let k=0;k<runs;k++){
        const j=(i+k)%n,[px,py]=toe[j],[qx,qy]=toe[(j+1)%n];
        if(next[j]) break;
        next[j]=px!==qx && py!==qy?Math.max(4,Math.ceil(gap*Math.SQRT2)):gap;
      }
      const moved=shiftInward(toe,0,0,0,0,next),rim=shiftInward(toe,1,0,0,0,next);
      if(!retainsEdges(toe,moved) || !retainsEdges(toe,rim)) continue;
      // Guard the newly occupied part of the upper floor. Lower storeys stay
      // in place as their crest is exposed. Nearby upper walls limit the cut.
      let clear=true;
      for(let j=0;j<n && clear;j++){
        const k=(j+1)%n;
        if(!next[j] || next[j]===offsets[j]) continue;
        const box=[toe[j],toe[k],rim[j],rim[k],crest[j],crest[k]];
        const xs=box.map(p=>p[0]),ys=box.map(p=>p[1]);
        const bx=Math.min(...xs)-1,by=Math.min(...ys)-1,bw=Math.max(...xs)-bx+1,bh=Math.max(...ys)-by+1;
        for(const c of contours){
          if(c.level<layer.level) continue;
          for(const path of [c.toe,c.crest]){
            if(c===layer){
              for(let e=0;e<n;e++){
                const around=Math.min((j-e+n)%n,(e-j+n)%n);
                if(around>2 && crossesBox([path[e],path[(e+1)%n]],bx,by,bw,bh)){clear=false;break;}
              }
            }else if(crossesBox(path,bx,by,bw,bh)){clear=false;break;}
          }
          if(!clear) break;
        }
      }
      if(clear) for(let j=0;j<n;j++) offsets[j]=next[j];
    }
    if(offsets.some(Boolean)){
      layer.toe=shiftInward(toe,0,0,0,0,offsets);
      layer.crest=shiftInward(toe,1,0,0,0,offsets);
      // Adjacent recessed edges form one terrace around a bend. Their two
      // ends depend on the local angle, so validate the whole interval.
      const first=Math.max(0,offsets.indexOf(0));
      let group;
      const groups=[];
      for(let k=0;k<n;k++){
        const j=(first+k)%n;
        if(!offsets[j]){group=null;continue;}
        if(!group){group=[];groups.push(group);}
        group.push(j);
      }
      proposals.push({layer,toe,offsets,groups});
    }
  }
  return proposals;
}

// A proposed recess is kept only if the new intermediate floor actually
// serves a route. Recheck after closing a recess: restoring rock can change
// the approaches to another ledge. Each pass removes at least one proposal.
export function verifyTerraces(scene,recesses,wraps){
  if(!recesses.length && !wraps.length) return;
  const {w,h}=scene;
  for(;;){
    const {routes}=shelfRoutes(scene);
    const used=(level,polys)=>routes.some(r=>r.level===level && r.path.some(i=>
      polys.some(p=>contains(p,i%w+.5,Math.floor(i/w)+.5))));
    let changed=false;
    for(const entry of recesses){
      const {layer,toe,offsets,groups}=entry,n=toe.length;
      const keep=groups.filter(group=>used(layer.level-1,group.map(i=>{
        const j=(i+1)%n;
        return [toe[i],toe[j],layer.toe[j],layer.toe[i]];
      })));
      if(keep.length===groups.length) continue;
      for(const group of groups) if(!keep.includes(group)) for(const i of group) offsets[i]=0;
      layer.toe=shiftInward(toe,0,0,0,0,offsets);
      layer.crest=shiftInward(toe,1,0,0,0,offsets);
      entry.groups=keep;
      // Two intervals may share a very short straight between them. Closing
      // just one can reverse that edge. Restore the original face in that case.
      if(!retainsEdges(toe,layer.toe) || !validWall(layer)){
        offsets.fill(0);layer.toe=toe;layer.crest=shiftInward(toe,1);entry.groups=[];
      }
      changed=true;
    }
    for(let i=wraps.length-1;i>=0;i--){
      const wrap=wraps[i],upper=wrap.at(-1),first=wrap[0];
      if(used(upper.hole?upper.level:upper.level-1,[first.hole?first.toe:first.crest])) continue;
      for(const layer of wrap) scene.contours.splice(scene.contours.indexOf(layer),1);
      wraps.splice(i,1);changed=true;
    }
    if(!changed){
      // Later outcrops may border a route. Reserve its walking tiles and the
      // complete 5×5 landing at each end before choosing their footprints.
      const reserved=new Uint8Array(w*h);
      for(const {path} of routes){
        for(const i of path) reserved[i]=1;
        for(const i of [path[0],path.at(-1)]) for(let y=-2;y<=2;y++) for(let x=-2;x<=2;x++) reserved[i+y*w+x]=1;
      }
      return reserved;
    }
  }
}
