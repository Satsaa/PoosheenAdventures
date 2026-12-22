'use strict';
// Single synchronous bridge per worker. Only the selected stage's buffers
// cross the boundary. Returned arrays never alias growable wasm memory.
const BuilderCore=(()=>{
  const node=typeof module!=='undefined';
  const image=/*BUILDER_WASM*/'';
  function load() {
    if(typeof WebAssembly==='undefined') return null;
    let bytes;
    if(node) {
      if(process.env.WORLD_BUILDER_JS==='1') return null;
      const fs=require('node:fs'),path=__dirname+'/rust-core.wasm';
      if(!fs.existsSync(path)) return null;
      bytes=fs.readFileSync(path);
    } else {
      if(!image) return null;
      bytes=Uint8Array.from(atob(image),c=>c.charCodeAt(0));
    }
    try {
      return new WebAssembly.Instance(new WebAssembly.Module(bytes)).exports;
    } catch(error) {
      console.warn('World Builder using JavaScript kernels',error);
      return null;
    }
  }

  const wasm=load();
  function output() {
    return new Uint32Array(wasm.memory.buffer,wasm.output_ptr(),wasm.output_len());
  }
  function pairs() {
    const raw=output(),out=[];
    for(let i=0;i<raw.length;i+=2) out.push([raw[i]|0,raw[i+1]|0]);
    return out;
  }

  const directions=[[0,-1],[1,0],[0,1],[-1,0],[1,-1],[1,1],[-1,1],[-1,-1]];
  function offsets(shape,range,cardinal=true) {
    if(shape!=='disc' && shape!=='rays') throw new RangeError('Unknown shape '+shape);
    if(!Number.isSafeInteger(range) || range<0) throw new RangeError('Invalid range');
    if(wasm) {
      wasm.offsets(shape==='disc'?0:cardinal?4:8,range);
      return pairs();
    }
    const cells=[];
    if(shape==='disc') {
      for(let y=-range;y<=range;y++) for(let x=-range;x<=range;x++)
        if((x || y) && x*x+y*y<=range*range) cells.push([x,y]);
    } else {
      for(const [x,y] of directions.slice(0,cardinal?4:8))
        for(let i=1;i<=range;i++) cells.push([x*i,y*i]);
    }
    return cells;
  }
  function path(dx,dy) {
    if(!Number.isSafeInteger(dx) || !Number.isSafeInteger(dy)) throw new RangeError('Invalid tile offset');
    if(wasm) {wasm.path(dx,dy);return pairs();}
    const cells=[],ax=Math.abs(dx),ay=Math.abs(dy),sx=Math.sign(dx),sy=Math.sign(dy);
    let x=0,y=0;
    while(x!==dx || y!==dy) {
      const tx=(2*Math.abs(x)+1)*ay,ty=(2*Math.abs(y)+1)*ax;
      if(tx===ty) cells.push([x+sx,y],[x,y+sy]);
      if(tx<=ty) x+=sx;
      if(tx>=ty) y+=sy;
      cells.push([x,y]);
    }
    return cells;
  }

  // Directed traversal with permanent visit prerequisites. An edge met
  // before its condition waits for that node to be discovered.
  function reachable(start,count,edges) {
    if(start==null) return [];
    if(wasm) {
      const ptr=wasm.words(4*edges.length);
      const data=new Uint32Array(wasm.memory.buffer,ptr,4*edges.length);
      let i=0;
      for(const e of edges) {
        data[i++]=e.from;data[i++]=e.to;
        data[i++]=e.oneWay?1:0;data[i++]=e.requires??-1;
      }
      wasm.reachable(start,count);
      return Array.from(output());
    }
    const adj=Array.from({length:count},()=>[]),pending=[],seen=new Set([start]);
    for(const e of edges) {
      adj[e.from].push([e.to,e.requires]);
      if(!e.oneWay) adj[e.to].push([e.from,e.requires]);
    }
    for(const i of seen) {
      for(const j of pending[i]||[]) seen.add(j);
      for(const [j,req] of adj[i]) {
        if(req==null || seen.has(req)) seen.add(j);
        else (pending[req]??=[]).push(j);
      }
    }
    return [...seen];
  }
  // Intern arbitrary room and ability names at the boundary. Variable
  // length clauses preserve alternatives without a fixed bitset limit.
  function inventory(graph,gates,pickups) {
    const ids=[],index=new Map(),abilities=new Map(),data=[];
    function node(i) {
      if(i==null) return -1;
      if(!index.has(i)) {index.set(i,ids.length);ids.push(i);}
      return index.get(i);
    }
    const start=node(graph.start);
    const gateId=new Map(gates.map((g,i)=>[g.id,i]));
    function keys(list) {
      data.push(list.length);
      for(const k of list) {
        if(!abilities.has(k)) abilities.set(k,abilities.size);
        data.push(abilities.get(k));
      }
    }
    function clauses(needs) {
      data.push(needs.length);
      for(const group of needs) keys(group);
    }
    data.push(gates.length);
    for(const g of gates) clauses(g.needs);
    data.push(pickups.length);
    for(const p of pickups) {data.push(node(p.node));keys(p.grants);}
    data.push(graph.edges.length);
    for(const e of graph.edges) {
      data.push(node(e.from),node(e.to),+!!e.oneWay,node(e.requires),gateId.get(e.site)??-1,+!!e.needs);
      if(e.needs) clauses(e.needs);
    }
    const ptr=wasm.words(data.length);
    new Uint32Array(wasm.memory.buffer,ptr,data.length).set(data);
    wasm.inventory(start,ids.length,abilities.size);
    const raw=output(),waves=[],held=new Set(),inventory=new Set(),open=new Set();
    let i=1;
    function list(lookup) {
      const n=raw[i++],values=[];
      for(let j=0;j<n;j++) values.push(lookup(raw[i++]));
      return values;
    }
    for(let w=0;w<raw[0];w++) {
      const reached=list(j=>ids[j]);
      const found=list(j=>{
        const p=pickups[j];
        inventory.add(p.id);
        for(const k of p.grants) held.add(k);
        return p.id;
      });
      const opened=list(j=>gates[j].id);
      for(const id of opened) open.add(id);
      waves.push({reached,found,opened});
    }
    const seen=new Set(Array.from(raw.subarray(i),j=>ids[j]));
    return {waves,seen,inventory,abilities:held,open};
  }

  function partition(width,height,levels,masks) {
    const n=width*height;
    if(!wasm || !n || levels.length!==n || masks.length!==n ||
       !(levels instanceof Uint8Array) || !(masks instanceof Uint8Array)) return;
    const ptr=wasm.bytes(2*n);
    const input=new Uint8Array(wasm.memory.buffer,ptr,2*n);
    input.set(levels);input.set(masks,n);
    const labels=wasm.partition(width);
    const cells=new Int32Array(wasm.memory.buffer,labels,n).slice();
    const meta=output(),areas=[];
    for(let i=0;i<meta.length;) {
      const tier=meta[i++],size=meta[i++]/4,count=meta[i++],necks=[];
      for(let j=0;j<count;j++) necks.push({i:meta[i++],parent:meta[i++],size:meta[i++]/4});
      areas.push({id:areas.length+1,tier,size,necks,regions:[],neighbors:[],options:{},built:0});
    }
    return {areas,cells};
  }
  function buffer(name,Type,length) {
    const ptr=wasm[name](length);
    return new Type(wasm.memory.buffer,ptr,length);
  }
  function warp(cols,pitch,spacing,seed,u,v) {
    const data=buffer('floats',Float32Array,2*u.length);
    wasm.warp(cols,pitch,spacing,seed);
    u.set(data.subarray(0,u.length));
    v.set(data.subarray(u.length));
  }
  function climate(stride,centres,u,v,field) {
    const data=buffer('floats',Float32Array,2*u.length);
    data.set(u);data.set(v,u.length);
    const air=buffer('doubles',Float64Array,4*centres.length);
    let i=0;
    for(const c of centres) {
      air[i++]=c.cx;air[i++]=c.cy;air[i++]=c.reach;air[i++]=c.warmth;
    }
    const result=buffer('bytes',Uint8Array,field.length);
    wasm.climate(stride);
    field.set(result);
  }
  function propagateDepth(depth,links,cost,cols) {
    buffer('bytes',Uint8Array,links.length).set(links);
    const fields=buffer('floats',Float32Array,2*depth.length);
    fields.set(cost);fields.set(depth,depth.length);
    wasm.propagate_depth(cols);
    depth.set(fields.subarray(depth.length));
  }
  function relief(owners,material,profiles,cols,pitch,band) {
    buffer('bytes',Uint8Array,material.length).set(material);
    buffer('words',Uint32Array,owners.length).set(owners);
    const ptr=wasm.doubles(4*profiles.length);
    wasm.relief(cols,pitch,band);
    // Traversal scratch may have grown memory and invalidated old views.
    const fields=new Float64Array(wasm.memory.buffer,ptr,4*profiles.length);
    let i=0;
    for(const p of profiles) {
      p.area=fields[i++];p.sum=fields[i++];p.squares=fields[i++];p.crests=fields[i++];
    }
  }
  function grow({cols,pitch,band,seed,draft,parents,claimedLake,scale,
                 material,lakeBits,travelCost,resistance,seaDistance,
                 sites,anchor,costs,climb,ids,dist,shelfState}) {
    const n=material.length/4;
    const words=buffer('words',Uint32Array,5*n);
    words.set(parents || claimedLake);
    words.set(seaDistance,4*n);
    const points=buffer('doubles',Float64Array,4*sites.length);
    for(const s of sites) {
      const i=4*s.id;
      points[i]=anchor[s.site];
      points[i+1]=costs[s.id];
      points[i+2]=climb[s.id];
      points[i+3]=+(s.kind==='shore');
    }
    const ptr=wasm.bytes(11*n);
    const fields=new Uint8Array(wasm.memory.buffer,ptr,7*n);
    fields.set(material);
    fields.set(lakeBits,4*n);
    fields.set(travelCost,5*n);
    if(resistance) fields.set(resistance,6*n);
    const result=wasm.grow(cols,pitch,band,seed,!!draft,!!parents,scale);
    ids.set(new Int32Array(wasm.memory.buffer,result,4*n));
    dist.set(new Int32Array(wasm.memory.buffer,result+16*n,4*n));
    shelfState.set(new Uint8Array(wasm.memory.buffer,ptr+7*n,4*n));
  }
  function repair(width,mask,allow,passes,actions) {
    buffer('words',Uint32Array,actions.length).set(actions);
    const data=buffer('bytes',Uint8Array,mask.length*(allow?2:1));
    data.set(mask);
    if(allow) data.set(allow,mask.length);
    const settled=wasm.repair(width,!!allow,passes);
    mask.set(data.subarray(0,mask.length));
    return !!settled;
  }
  function settle(width,toe,crest,kernel,actions) {
    const rules=buffer('words',Uint32Array,actions.length+2*kernel.length);
    rules.set(actions);
    for(let i=0;i<kernel.length;i++) rules.set(kernel[i],actions.length+2*i);
    const ptr=wasm.bytes(2*toe.length);
    new Uint8Array(wasm.memory.buffer,ptr,toe.length).set(toe);
    wasm.settle(width);
    toe.set(new Uint8Array(wasm.memory.buffer,ptr,toe.length));
    crest.set(new Uint8Array(wasm.memory.buffer,ptr+toe.length,toe.length));
  }
  function expansion(count,roots,links) {
    const valid=i=>Number.isSafeInteger(i) && i>=0 && i<count;
    if(!Number.isSafeInteger(count) || count<0 || !roots.every(valid) ||
        links.some(e=>!valid(e.a) || !valid(e.b) || !Number.isFinite(e.cost) || e.cost<=0))
      throw new RangeError('Invalid expansion graph');
    if(wasm) {
      buffer('words',Uint32Array,roots.length).set(roots);
      const data=buffer('doubles',Float64Array,3*links.length);
      let i=0;
      for(const {a,b,cost} of links) {data[i++]=a;data[i++]=b;data[i++]=cost;}
      const ptr=wasm.expansion(count);
      return {order:Array.from(output()),parent:new Int32Array(wasm.memory.buffer,ptr,count).slice()};
    }
    const adj=Array.from({length:count},()=>[]),order=[],queue=[];
    const parent=new Int32Array(count).fill(-1),best=new Float64Array(count).fill(Infinity);
    const finished=new Uint8Array(count);
    for(const {a,b,cost} of links) {adj[a].push([b,cost]);adj[b].push([a,cost]);}
    const earlier=(a,b)=>a.d<b.d || a.d===b.d && a.i<b.i;
    function put(i,d) {
      const entry={i,d};
      let k=queue.length;
      while(k) {
        const p=(k-1)>>1;
        if(!earlier(entry,queue[p])) break;
        queue[k]=queue[p];k=p;
      }
      queue[k]=entry;
    }
    for(const i of roots) {best[i]=0;put(i,0);}
    while(queue.length) {
      const {i:a,d}=queue[0],last=queue.pop();
      if(queue.length) {
        let k=0;
        while(2*k+1<queue.length) {
          let m=2*k+1;
          if(m+1<queue.length && earlier(queue[m+1],queue[m])) m++;
          if(!earlier(queue[m],last)) break;
          queue[k]=queue[m];k=m;
        }
        queue[k]=last;
      }
      if(finished[a]) continue;
      finished[a]=1;
      order.push(a);
      for(const [b,cost] of adj[a]) if(!finished[b]) {
        const next=d+cost;
        if(next<best[b]) {
          parent[b]=a;best[b]=next;put(b,next);
        } else if(next===best[b] && a<parent[b]) parent[b]=a;
      }
    }
    return {order,parent};
  }
  return {active:!!wasm,inventory:wasm?.inventory?inventory:null,offsets,path,reachable,partition,warp,climate,propagateDepth,relief,grow,repair,settle,expansion};
})();
if(typeof module!=='undefined') module.exports=BuilderCore;
