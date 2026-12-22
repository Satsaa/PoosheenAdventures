'use strict';

// Physical walking IDs are local to a particular survey. Bind them to the
// persistent geography by tile, never by assuming the numbering survived.
const InnerAreas=(()=>{
  function groups(count) {
    const parent=Int32Array.from({length:count+1},(_,i)=>i);
    function find(i) {
      while(parent[i]!==i) i=parent[i]=parent[parent[i]];
      return i;
    }
    function join(i,j) {
      i=find(i);j=find(j);
      if(i!==j) parent[Math.max(i,j)]=Math.min(i,j);
    }
    return {find,join};
  }

  function plan(ctx) {
    const {walk,gameplay,progression,objects,TD,seed,steps,world:{Grammar}}=ctx;
    const {areas,cells,routes,demand}=walk;
    const zone=new Int32Array(areas.length+1),degree=new Int32Array(zone.length);
    for(let i=0;i<cells.length;i++) if(cells[i]) zone[cells[i]]=gameplay?.cells[i]??1;
    const pairs=new Map(demand.pairs);
    const set=groups(areas.length);
    for(const e of routes.edges) {
      const o=objects[e.object];
      if(zone[e.from]!==zone[e.to]) continue;
      if(o.requiredBy!=null || o.settlements?.length) set.join(e.from,e.to);
      const id=[Math.min(e.from,e.to),Math.max(e.from,e.to)].join(':');
      if(!pairs.has(id)) pairs.set(id,{a:e.from,b:e.to,indices:[]});
    }
    for(const {a,b} of pairs.values()) {degree[a]++;degree[b]++;}
    const nodes=[];
    for(const [id,{a,b,indices}] of pairs) {
      if(zone[a]!==zone[b] || a===b) continue;
      const left=areas[a-1],right=areas[b-1];
      const sameSlope=left.tier!==right.tier;
      // Most ledges are simply part of the climb. A sheltered destination,
      // settlement or a narrow crossing onto broad ground can start a branch.
      const narrow=1/Math.sqrt(1+indices.length);
      const end=degree[a]===1 || degree[b]===1;
      const destination=Math.max(demand.interest[a],demand.interest[b]);
      const space=Math.min(left.size,right.size);
      const divide=(sameSlope?.08:.9)*(1+narrow)*(1+Math.log1p(space/150))*
        (1+Math.sqrt(destination))*(end?1.6:1);
      nodes.push({id,a,b,type:'approach',divide});
    }
    const graph=Grammar.create({nodes});
    Grammar.rewrite(graph,[
      {at:'approach',id:'Continue',replace:(_,n)=>({nodes:[{...n,type:'internal'}]}),commit:(_,n)=>set.join(n.a,n.b)},
      {at:'approach',id:'Branch',weight:(_,n)=>set.find(n.a)===set.find(n.b)?0:n.divide,
        replace:(_,n)=>({nodes:[{...n,type:'threshold'}]})}
    ],{steps,singleDraw:true,random:n=>TD.hash2(n.a,n.b,seed+65191)});

    const ids=new Map(),plans=[],owner=new Int32Array(zone.length);
    for(const a of areas) {
      const root=set.find(a.id);
      if(!ids.has(root)) {
        const p={id:plans.length+1,zone:zone[a.id],areas:[],low:a.tier,high:a.tier,size:0};
        plans.push(p);ids.set(root,p);
      }
      const p=ids.get(root);
      owner[a.id]=p.id;
      p.areas.push(a.id);p.size+=a.size;
      p.low=Math.min(p.low,a.tier);p.high=Math.max(p.high,a.tier);
    }
    const start=progression.start?.area;
    const targets=[];
    const scale=Math.sqrt((ctx.options.stairs+ctx.options.openings+ctx.options.bridges)/3);
    for(const p of plans) {
      const destinations=[];
      for(const area of p.areas) {
        const a=areas[area-1],interest=demand.interest[area];
        const rise=a.tier-p.low;
        const summit=rise && a.tier===p.high && degree[area]<=2;
        const value=a.size/140+interest*1.4+(summit?Math.log1p(rise):0);
        const reason=area===start?'start':interest?'landmark':summit?'summit':degree[area]>2?'junction':'exploration';
        const rank=-Math.log1p(-TD.hash2(area,0,seed+4007))/value;
        destinations.push({area,interest,reason,rank});
      }
      destinations.sort((a,b)=>a.rank-b.rank);
      p.focus=destinations.find(d=>d.area===start)??destinations[0];
      // A destination can require many physical crossings. Intermediate
      // terraces do not each need their own successful draw.
      for(const d of destinations) {
        if(routes.depth[d.area]>=0 || d.rank>=scale) continue;
        if(d!==p.focus && d.reason==='exploration' && degree[d.area]===2) continue;
        targets.push({...d,inner:p.id});
      }
    }
    walk.inner=owner;
    progression.innerAreas=plans;
    progression.targets=targets;
    steps.output('areas',plans);
    steps.output('destinations',targets);
  }

  // Resolve the intended boundaries against the final directed graph. A
  // gate, voyage or visit condition cannot silently turn into free movement.
  function resolve({progression,actual,plan,areas,zones,links,objects,runs,width,steps}) {
    const byId=new Map(areas.map(a=>[a.id,a])),intents=progression?.innerAreas??[];
    const set=groups(areas.reduce((n,a)=>Math.max(a.id,n),actual.depth.length));
    for(const p of intents) for(const id of p.areas) {
      const a=byId.get(id);
      if(a) a.intent=p.id;
    }
    for(const a of areas) if(a.physical && a.physical!==a.id) a.intent=byId.get(a.physical)?.intent;
    const gates=new Map((plan?.gates??[]).map(g=>[g.id,g]));
    const opening=new Map();
    for(const [i,w] of (plan?.waves??[]).entries()) for(const id of w.opened) opening.set(id,i+1);
    for(const e of links) {
      const a=byId.get(e.from),b=byId.get(e.to);
      const gate=gates.get(e.id);
      if(gate) {e.needs=e.needs?gate.needs.flatMap(g=>e.needs.map(t=>[...new Set([...t,...g])])):gate.needs;e.obstacle=gate.name;e.openRound=opening.get(e.id);}
      if(a.intent===b.intent && a.zone===b.zone && a.round===b.round && !e.needs &&
          !e.requires && !e.oneWay && e.kind!=='passage' && e.kind!=='voyage') set.join(a.id,b.id);
    }
    const inner=[],roots=new Map();
    for(const z of zones) z.inner=[];
    for(const a of areas) {
      const k=set.find(a.id);
      if(!roots.has(k)) {
        const p={id:inner.length+1,zone:a.zone,intent:a.intent,areas:[],round:a.round,
          access:[],features:[],size:0};
        inner.push(p);roots.set(k,p);
        zones[a.zone-1].inner.push(p.id);
      }
      const p=roots.get(k);
      a.inner=p.id;p.areas.push(a.id);p.size+=a.tiles;
    }
    const at=i=>inner[(byId.get(i)?.inner??0)-1];
    const add=(i,s)=>{const a=at(i);if(a && !a.features.includes(s)) a.features.push(s);};
    const contents=new Map();
    for(const o of objects) if(o.buildings || o.door && o.kind!=='dungeon') {
      const [x,y]=o.buildings?[o.x,o.y]:o.ports[0];
      contents.set(y*width+x,o.kind);
    }
    const positions=[...contents.keys()].sort((a,b)=>a-b);
    let pos=0;
    for(let i=0;runs && i<runs.length && pos<positions.length;i+=3) {
      while(pos<positions.length && positions[pos]<runs[i+1]) {
        if(positions[pos]>=runs[i]) add(runs[i+2],contents.get(positions[pos]));
        pos++;
      }
    }
    add(progression?.start?.area,'Start');
    for(const goal of progression?.dungeons??[]) for(const g of goal.gates) add(g.area,goal.role+' dungeon');
    for(const t of progression?.targets??[]) if(t.reason==='summit') add(t.area,'Summit');
    for(const t of plan?.pickups??[]) if(t.interior==null) add(t.node,t.name);
    for(const e of links) {
      const a=at(e.from),b=at(e.to);
      e.fromInner=a.id;e.toInner=b.id;
      if(a===b) continue;
      b.access.push({via:e.id,from:a.id});
      if(!e.oneWay) a.access.push({via:e.id,from:b.id});
    }
    for(const p of inner) {
      const approach=new Set(p.access.map(a=>a.from)).size;
      if(!p.features.length) p.features.push(approach>2?'Junction':approach===2?'Passage':approach?'Retreat':'Open ground');
    }
    steps.indicator('innerAreas',inner.length);
    steps.indicator('walkingAreas',areas.length);
    return inner;
  }
  return {plan,resolve};
})();
if(typeof module!=='undefined') module.exports=InnerAreas;
