'use strict';
// Two docks make a route only with a continuous water path between
// their heads. The deck still has one land approach, like a local pier.
function planVoyages(ctx,canUse,install) {
  const {walk,width,height,objects,TD,steps,options,seed,world}=ctx;
  const {area,routes,candidates,demand}=walk;
  if(!options.docks || !ctx.progression.start) return;
  const key=([x,y])=>y*width+x;
  const blocked=new Set();
  for(const o of objects) if(o.ports) for(const p of o.tiles) blocked.add(key(p));
  const preferred=new Set(),proposals=[];
  function offer(o,index) {
    if(o.kind!=='dock'||(index!=null && !canUse(o))) return;
    const a=area(o.ports[0]);
    if(!a || ctx.tile(o.x,o.y).kind!=='sea') return;
    if(!o.voyageOnly) preferred.add(a);
    proposals.push({o,index,a,head:o.ports[1],root:demand.component(a)});
  }
  for(const o of objects) offer(o);
  candidates.forEach(offer);
  // Where no ordinary pier was nominated, the graph can still request
  // a landing. These additional sites cannot turn into decorative docks.
  const ports=proposals.filter(p=>!p.o.voyageOnly || !preferred.has(p.a));
  steps.indicator('reserveBerths',ports.filter(p=>p.o.voyageOnly).length);
  const remote=ports.filter(p=>routes.depth[p.a]<0);
  if(!remote.length) return;
  // A multi-source search finds the nearest usable port on each island.
  // Store a direction per wet cell. Only frontier rows need a queue.
  const prev=new Uint8Array(width*height),origins=new Map();
  let queue=[];
  const ends=new Map();
  for(const p of ports) {
    const i=key(p.head);
    if(routes.depth[p.a]>=0) {
      if(!prev[i]) {prev[i]=5;origins.set(i,p);queue.push(i);}
    } else ends.set(i,p);
  }
  if(!queue.length) return;
  const next=[1,width,-1,-width],groups=new Map();
  const valid=i=>{
    if(blocked.has(i)) return false;
    const x=i%width,y=(i-x)/width;
    const {cols,pitch}=ctx.map.grid;
    const j=4*(Math.floor(y/pitch)*cols+Math.floor(x/pitch)),mat=ctx.map.shapes.material;
    return !(mat[j]||mat[j+1]||mat[j+2]||mat[j+3]) && !ctx.map.shapes.lakeBits[j/4];
  };
  while(queue.length && ends.size) {
    const todo=[];
    for(const i of queue) for(let d=0;d<4;d++) {
      const j=i+next[d];
      if(j<0 || j>=prev.length || prev[j] || (!d && j%width===0) || (d===2 && i%width===0)) continue;
      prev[j]=6;
      if(!valid(j) && !(ends.has(j) && ends.get(j).index==null)) continue;
      prev[j]=d+1;
      const b=ends.get(j);
      if(!b){todo.push(j);continue;}
      ends.delete(j);
      let k=j;
      const path=[];
      while(prev[k]!==5) {path.push([k%width,Math.floor(k/width)]);k-=next[prev[k]-1];}
      const a=origins.get(k);
      if(a.root===b.root) continue;
      path.push(a.head);
      const priority=(1+demand.interest[b.a]+(b.index==null?2:0))*
        Math.sqrt(walk.areas[b.a-1].size)/(10+path.length);
      const rank=-Math.log1p(-TD.hash2(...b.head,seed+42171))/priority;
      const group=groups.get(b.root)||[];
      group.push({a,b,path:path.reverse(),rank});
      groups.set(b.root,group);
    }
    queue=todo;
  }
  // During the shared flood neither proposed deck exists yet. If it
  // would cross its own route, search again with both footprints fixed.
  function sailingPath(a,b,path) {
    const deck=new Set([...a.o.tiles,...b.o.tiles].map(key));
    const clear=p=>!deck.has(key(p)) && !blocked.has(key(p)) && ctx.tile(...p).kind==='sea';
    if(path.slice(1,-1).every(clear)) return path;
    const start=key(a.head),end=key(b.head),parent=new Map([[start,null]]);
    for(const [i] of parent) {
      for(const delta of next) {
        const j=i+delta;
        if(parent.has(j) || j<0 || j>=prev.length || Math.abs(j%width-i%width)>1) continue;
        if(j===end) {
          const points=[b.head];
          for(let k=i;k!=null;k=parent.get(k)) points.push([k%width,Math.floor(k/width)]);
          return points.reverse();
        }
        if(valid(j) && !deck.has(j) && ctx.tile(j%width,Math.floor(j/width)).kind==='sea') parent.set(j,i);
      }
    }
  }
  const offered=ctx.progression.targets||[];
  const wanted=new Set(offered.map(t=>demand.component(t.area)));
  for(const [id,group] of groups) steps.run('sea-route',()=>{
    group.sort((a,b)=>a.rank-b.rank);
    const available=p=>p.index==null?!p.o.voyage && p.o.returnDock==null:!walk.tried.has(p.index)&&canUse(p.o);
    const pair=group.find(candidate=>{
      const {a,b,path}=candidate;
      if(!available(a)||!available(b)) return false;
      const claimed=new Set([...a.o.tiles,...a.o.clearance].map(key));
      if([...b.o.tiles,...b.o.clearance].some(p=>claimed.has(key(p)))) return false;
      candidate.path=sailingPath(a,b,path);
      return !!candidate.path;
    });
    if(!pair) return steps.reject('No clear sailing route');
    const {a,b,path}=pair;
    const graph=world.Grammar.create({nodes:[{id:0,type:'connection'},{id:a.a,type:'area'},{id:b.a,type:'area'}]});
    const weight=options.docks*(wanted.has(id)?3:0.4)*(1+Math.sqrt(walk.areas[b.a-1].size)/(1+path.length));
    world.Grammar.rewrite(graph,[
      {id:'Sail',at:'connection',weight,replace:()=>({nodes:[{id:0,type:'voyage',path}],
        edges:[{id:0,type:'sail',from:a.a,to:b.a}]}),
        commit(){
          for(const p of [a,b]) if(p.index!=null && !install(p.index,weight)) throw new Error('Unrealized berth');
          for(const p of [a,b]) for(const q of p.o.tiles) blocked.add(key(q));
          a.o.voyage={peer:b.o.id,path,land:b.o.ports[0]};
          b.o.returnDock=a.o.id;
          for(const p of path) walk.reserved.add(key(p));
          const edge=(typeof module!=='undefined'?require('./progression.js'):Progression).surface(a.o,area);
          routes.add(edge);
          walk.network.connect([a.o.ports[0],b.o.ports[0]],false);
          steps.output('voyage',a.o.voyage);
        }},
      {id:'Isolate',at:'connection',replace:()=>({nodes:[{id:0,type:'separate'}]})}
    ],{steps,singleDraw:true,random:()=>TD.hash2(...b.head,seed+7831)});
  });
}
if(typeof module!=='undefined') module.exports=planVoyages;
