import {valueNoise} from '../core/rng.ts';
import {neighbours,spread} from './watershed.js';

// Start from physical floors. A river, an ocean or a change of storey ends a floor.
function collectFloors(map,land,label,shore){
  const {w,bed,flat,water}=map,n=label.length,floors=[];
  for(const start of land){
    if(!flat[start] || label[start]>=0) continue;
    const floor=[start],id=floors.length;
    label[start]=id;
    for(let k=0;k<floor.length;k++) for(const j of neighbours(floor[k],w,n)){
      if(j>=0 && label[j]<0 && !water[j] && flat[j] && bed[j]===bed[start] && (!shore || shore[j]===shore[start])){
        label[j]=id;floor.push(j);
      }
    }
    floors.push(floor);
  }
  return floors;
}

// A broad low shore can support its own habitat. Only separate connected
// strands of useful size, with enough inland floor left behind.
function shoreBands(map,floors,coast,shelves,area){
  const n=coast.length,band=new Uint8Array(n),least=Math.max(24,.04*area);
  for(const floor of floors){
    if(floor.length<2*least) continue;
    const coastal=floor.filter(i=>coast[i]<=4 && !shelves[i]);
    if(coastal.length<least || floor.length-coastal.length<least || !coastal.some(i=>coast[i]===1)) continue;
    for(const i of coastal) band[i]=2;
    for(const i of coastal){
      if(band[i]!==2) continue;
      const cells=[i];band[i]=1;
      for(let k=0;k<cells.length;k++) for(const j of neighbours(cells[k],map.w,n)){
        if(j>=0 && band[j]===2){band[j]=1;cells.push(j);}
      }
      if(cells.length<least || !cells.some(j=>coast[j]===1)) for(const j of cells) band[j]=0;
    }
  }
  return band;
}

function shelfPassages(map){
  const {w,shelves}=map,n=map.water.length,marked=shelves.mask.slice();
  for(const {path} of shelves.routes) for(const end of [path[0],path.at(-1)]){
    for(let y=-2;y<=2;y++) for(let x=-2;x<=2;x++) marked[end+y*w+x]=1;
  }
  const part=new Int32Array(n).fill(-1),cells=[];
  for(let i=0;i<n;i++) if(marked[i] && part[i]<0){
    const passage=[i],id=cells.length;part[i]=id;
    for(let k=0;k<passage.length;k++) for(const j of neighbours(passage[k],w,n)){
      if(j>=0 && marked[j] && part[j]<0 && map.bed[j]===map.bed[i]){
        passage.push(j);part[j]=id;
      }
    }
    cells.push(passage);
  }
  return {marked,part,cells};
}

function splitFloors(w,floors,label,target,area,hash,passages){
  const n=label.length,clearance=new Uint16Array(n),cost=new Uint8Array(n);
  const pieces=floors.map(f=>f.length<1.5*area?1:Math.round(f.length/area));
  // Leave enough sizeable pieces to absorb adjoining slivers in the merge.
  let viable=pieces.reduce((sum,k,f)=>sum+(floors[f].length>=.15*area?k:0),0);
  while(viable<target){
    let best=-1;
    for(let f=0;f<floors.length;f++){
      if(pieces[f]>=floors[f].length) continue;
      if(best<0 || floors[f].length/pieces[f]>floors[best].length/pieces[best]) best=f;
    }
    if(best<0) break;
    pieces[best]++;viable++;
  }

  const distance=new Int32Array(n).fill(0x7fffffff),owner=new Int32Array(n);
  const passageCost=new Int32Array(passages.cells.length).fill(0x7fffffff);
  // Incremental geodesic Voronoi on one floor. A new seed only traverses
  // cells it can reach sooner. A traversable shelf and its two landings
  // have one owner, even when the narrow passage links two broad plains.
  function growFrom(seed,id,f){
    const buckets=[[seed]];
    const visit=(i,d)=>{
      if(d>=distance[i]) return;
      distance[i]=d;owner[i]=id;(buckets[d]??=[]).push(i);
    };
    distance[seed]=0;owner[seed]=id;
    for(let d=0;d<buckets.length;d++){
      if(!buckets[d]) continue;
      for(const i of buckets[d]){
        if(distance[i]!==d) continue;
        const part=passages.part[i];
        if(part>=0 && d<passageCost[part]){
          passageCost[part]=d;
          for(const j of passages.cells[part]) visit(j,d);
        }
        for(const j of neighbours(i,w,n)) if(j>=0 && label[j]===f) visit(j,d+cost[j]);
      }
    }
  }

  let next=floors.length;
  for(const [f,floor] of floors.entries()){
    if(pieces[f]===1) continue;
    const rim=floor.filter(i=>neighbours(i,w,n).some(j=>j<0 || label[j]!==f));
    for(const i of rim) clearance[i]=1;
    for(let k=0;k<rim.length;k++) for(const j of neighbours(rim[k],w,n)){
      if(j>=0 && label[j]===f && !clearance[j]){
        clearance[j]=clearance[rim[k]]+1;rim.push(j);
      }
    }
    for(const i of floor) cost[i]=2+Math.ceil(12/clearance[i])+Math.floor(3*valueNoise(hash^153,i%w/6,Math.floor(i/w)/6));
    let seed=floor.reduce((best,i)=>clearance[i]>clearance[best]?i:best);
    growFrom(seed,f,f);
    for(let k=1;k<pieces[f];k++){
      let score=0;seed=-1;
      for(const i of floor){
        const separation=distance[i]*Math.sqrt(clearance[i]);
        if(separation>score){seed=i;score=separation;}
      }
      if(seed<0) break;
      growFrom(seed,next++,f);
    }
    for(const i of floor) label[i]=owner[i];
  }
  return next;
}

function attachCliffs(map,land,label,next){
  const {w,bed,flat,water}=map,n=label.length;
  // Propagate from the lip down the face more cheaply than from its foot up.
  const floor=land.filter(i=>label[i]>=0);
  const {root}=spread(w,n,floor,(i,j)=>water[j] || flat[j]?0:bed[j]<=bed[i]?1:4);
  for(const i of land) if(label[i]<0 && root[i]>=0) label[i]=label[root[i]];
  // A dry outcrop surrounded by water can consist entirely of wall tiles.
  for(const i of land){
    if(label[i]>=0) continue;
    const cells=[i];label[i]=next;
    for(let k=0;k<cells.length;k++) for(const j of neighbours(cells[k],w,n)){
      if(j>=0 && label[j]<0 && !water[j]){label[j]=next;cells.push(j);}
    }
    next++;
  }
  return next;
}

function mergeNeighbours(map,land,label,count,target,area,coast){
  const {w,bed,water}=map,n=label.length;
  const groups=Array.from({length:count},(_,id)=>({parent:id,size:0,height:0,saline:0,links:new Map()}));
  for(const i of land){
    const a=label[i],group=groups[a];
    group.size++;group.height+=bed[i];group.saline+=Math.exp(-coast[i]/7);
    for(const j of [i%w<w-1?i+1:-1,i+w]){
      if(j<0 || j>=n || water[j] || a===label[j]) continue;
      const b=label[j];
      group.links.set(b,(group.links.get(b)??0)+1);
      groups[b].links.set(a,(groups[b].links.get(a)??0)+1);
    }
  }
  for(const g of groups){g.height/=g.size;g.saline/=g.size;}
  for(let live=count;live>target;live--){
    let best=Infinity,left=-1,right=-1;
    for(const [a,g] of groups.entries()){
      if(g.parent!==a) continue;
      for(const [b,length] of g.links){
        if(b<a) continue;
        const h=groups[b],small=Math.min(g.size,h.size),total=g.size+h.size;
        // A broad shared boundary at similar elevation is easy to erase.
        const contact=Math.max(.05,Math.min(1,length/(2*Math.sqrt(small))));
        const sizePenalty=(total>2.2*area?4:1)*(small<.15*area?.02:1);
        const score=(total/area)*sizePenalty*(1+1.5*Math.abs(g.height-h.height)+3*Math.abs(g.saline-h.saline))/contact;
        if(score<best){best=score;left=a;right=b;}
      }
    }
    if(left<0) break;
    const keep=groups[left],other=groups[right],size=keep.size+other.size;
    keep.height=(keep.height*keep.size+other.height*other.size)/size;
    keep.saline=(keep.saline*keep.size+other.saline*other.size)/size;keep.size=size;
    other.parent=left;keep.links.delete(right);
    for(const [j,length] of other.links){
      if(j===left) continue;
      const shared=(keep.links.get(j)??0)+length;
      keep.links.set(j,shared);groups[j].links.delete(right);groups[j].links.set(left,shared);
    }
    other.links.clear();
  }
  for(const i of land){
    let a=label[i];
    while(groups[a].parent!==a) a=groups[a].parent;
    label[i]=a;
  }
}

export function landRegionLabels(map,land,target,hash,coast){
  const label=new Int32Array(map.water.length).fill(-1);
  if(!land.length) return label;
  const area=land.length/target,passages=shelfPassages(map);
  let floors=collectFloors(map,land,label);
  const shore=shoreBands(map,floors,coast,passages.marked,area);
  if(shore.includes(1)){
    label.fill(-1);
    floors=collectFloors(map,land,label,shore);
  }
  const pieces=splitFloors(map.w,floors,label,target,area,hash,passages);
  const count=attachCliffs(map,land,label,pieces);
  mergeNeighbours(map,land,label,count,target,area,coast);
  return label;
}
