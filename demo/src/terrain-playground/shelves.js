import {compile} from './geometry.js';
import {tileSectors} from './tileset.js';

// The generator can inspect the same sectors before texture IDs are assigned.
export function shelfRoutes(scene,tiles){
  const {w,h,terraces}=scene,model=tiles?null:compile(scene);
  const floor=new Int16Array(w*h),heights=new Float64Array(w*h);
  for(let i=0;i<floor.length;i++){
    const sectors=tiles?tiles[i].sectors:tileSectors(model,i%w,Math.floor(i/w));
    const s=sectors[0];
    floor[i]=sectors.every(p=>p.kind!=='wall' && p.level===s.level)?s.level:-1;
    heights[i]=s.kind==='wall'?s.level-1+(s.offset+.5*s.nx+.5*s.ny)/s.depth:s.level;
  }
  const marked=new Uint8Array(w*h);
  const directions=[[1,0],[0,1],[1,1],[1,-1]];
  for(let i=0;i<floor.length;i++){
    const z=floor[i];
    if(z<=0) continue;
    const x=i%w,y=Math.floor(i/w);
    for(const [vx,vy] of directions){
      let left=0,right=0;
      for(let d=1;d<=Math.round(5/Math.hypot(vx,vy));d++){
        const dx=vx*d,dy=vy*d;
        if(x<dx || x+dx>=w || y<Math.abs(dy) || y+Math.abs(dy)>=h) break;
        const side=dy*w+dx;
        if(!left && Math.abs(heights[i-side]-z)>=.5) left=Math.sign(heights[i-side]-z);
        if(!right && Math.abs(heights[i+side]-z)>=.5) right=Math.sign(heights[i+side]-z);
      }
      if(left*right<0){marked[i]=1;break;}
    }
  }
  const neighbours=i=>[i%w?i-1:-1,i%w<w-1?i+1:-1,i-w,i+w];
  // Every center in a landing has a full 5×5 square of level ground.
  const interior=new Uint8Array(w*h);
  for(let y=2;y<h-2;y++) for(let x=2;x<w-2;x++){
    const i=y*w+x;
    if(floor[i]<=0) continue;
    let open=true;
    for(let v=-2;v<=2 && open;v++) for(let u=-2;u<=2;u++){
      if(floor[i+v*w+u]!==floor[i]){open=false;break;}
    }
    interior[i]=Number(open);
  }
  // Record the shortest flat approach from each mouth to a landing center.
  const approach=new Int32Array(w*h).fill(-1),distance=new Uint8Array(w*h);
  const starts=[];
  for(let i=0;i<interior.length;i++) if(interior[i]){starts.push(i);approach[i]=i;}
  for(let j=0;j<starts.length;j++){
    const i=starts[j];
    if(distance[i]===3) continue;
    for(const to of neighbours(i)) if(floor[to]===floor[i] && approach[to]===-1){
      starts.push(to);approach[to]=i;distance[to]=distance[i]+1;
    }
  }
  function toLanding(i){
    const path=[i];
    while(approach[i]!==i){i=approach[i];path.push(i);}
    return path;
  }
  const component=new Int32Array(w*h),routes=[],mask=new Uint8Array(w*h);
  const visited=new Int32Array(w*h),parent=new Int32Array(w*h);
  let search=0;
  function walk(start,allowed,limit,visit){
    const queue=[start];visited[start]=++search;parent[start]=-1;
    let nextLayer=1,depth=0;
    for(let j=0;j<queue.length;j++){
      if(j===nextLayer){depth++;nextLayer=queue.length;}
      const i=queue[j];
      if(visit(i)) return true;
      if(depth===limit) continue;
      for(const to of neighbours(i)) if(to>=0 && to<floor.length && visited[to]!==search && allowed(to)){
        queue.push(to);visited[to]=search;parent[to]=i;
      }
    }
    return false;
  }
  for(let start=0;start<floor.length;start++){
    if(!marked[start] || approach[start]!==-1 || component[start]) continue;
    const id=start+1,z=floor[start],mouths=new Set();
    walk(start,i=>floor[i]===z && marked[i] && approach[i]===-1,Infinity,i=>{
      component[i]=id;
      for(const to of neighbours(i)) if(floor[to]===z && approach[to]!==-1) mouths.add(to);
    });
    // One opening can be several tiles wide. Count it once, even on a bend.
    const entries=[];
    for(const i of mouths){
      const opening=[i];mouths.delete(i);
      for(let j=0;j<opening.length;j++){
        const a=opening[j];
        for(let v=-1;v<=1;v++) for(let u=-1;u<=1;u++){
          const to=a+v*w+u;
          if(a%w+u>=0 && a%w+u<w && mouths.delete(to)) opening.push(to);
        }
      }
      entries.push(opening[Math.floor(opening.length/2)]);
    }
    for(let a=0;a<entries.length;a++) for(let b=a+1;b<entries.length;b++){
      const left=entries[a],right=entries[b];
      if(!walk(left,i=>component[i]===id || i===right,Infinity,i=>i===right)) continue;
      const middle=[];
      for(let i=parent[right];i!==left;i=parent[i]) middle.push(i);
      if(middle.length<5) continue;
      const path=toLanding(left).reverse().concat(middle.reverse(),toLanding(right));
      // If the same two places can be reached just as cheaply around the
      // ledge, it contributes no useful route. A disconnected pair also passes.
      const steps=path.length-1;
      const limit=Math.max(steps+8,Math.ceil(steps*(terraces==='local'?3:1.5)))-1;
      const end=path.at(-1);
      if(walk(path[0],i=>floor[i]===z && component[i]!==id,limit,i=>i===end)) continue;
      routes.push({level:z,path});
      for(const i of path) mask[i]=1;
    }
  }
  for(const {path} of routes) mask[path[0]]=mask[path.at(-1)]=2;
  return {routes,mask};
}
