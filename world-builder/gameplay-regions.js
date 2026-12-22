'use strict';

// Geography and exploration have different borders. A passable plain may
// carry several biomes, and a single biome can span isolated terraces.
const GameplayRegions=(()=>{
  const node=typeof module!=='undefined';
  const C=()=>node?require('./connectivity.js'):Connectivity;
  const engine=()=>node?require('./gen.js'):TD;
  const traits=['settlements','caves','temples','dungeons','crossings','vertical','detours','equipment'];
  function project({width,height,zones,links,runs}) {
    return {width,height,zones,links,runs};
  }
  function bias(plan,x,y,key) {
    if (!plan) return 1;
    const {cells,width,height,zones}=plan;
    const at=(u,v)=>u<0 || u>=width || v<0 || v>=height ? 0 : cells[v*width+u];
    const id=at(x,y);
    if(id) return zones[id-1].traits[key]??1;
    // At a waterline or on a cliff use the neighbouring dry sides.
    let sum=0,n=0;
    for(const [a,b] of [[x-1,y],[x+1,y],[x,y-1],[x,y+1]]) {
      const z=at(a,b);
      if(z) {sum+=zones[z-1].traits[key]??1;n++;}
    }
    return n?sum/n:1;
  }
  function survey(ctx) {
    const {width,height,map}=ctx;
    const {levels,masks}=C().floors({...ctx,objects:[]});
    const {areas,cells}=C().partition(width,height,levels,masks);
    const {regionTriangles,subTriangles,pitch,cols}=map.grid;
    const patches=areas.map(({id,size,tier,necks})=>({id,type:'terrain',size,tier,
      necks:necks.length,regions:new Map(),subs:new Map()}));
    for(let i=0;i<cells.length;i++) if(cells[i]) {
      const a=patches[cells[i]-1];
      if(masks[i]===15) a.sample=i;
      const u=(i%width+.5)/pitch,v=(Math.floor(i/width)+.5)/pitch;
      const col=Math.floor(u),row=Math.floor(v),dx=u-col-.5,dy=v-row-.5;
      const j=4*(row*cols+col)+(Math.abs(dy)>=Math.abs(dx)?dy<0?0:2:dx<0?3:1);
      const r=regionTriangles[j],s=subTriangles[j];
      if(r>=0) a.regions.set(r,(a.regions.get(r)||0)+1);
      if(s>=0) a.subs.set(s,(a.subs.get(s)||0)+1);
    }
    for(const p of patches) {
      p.dominant=Array.from(p.regions).sort((a,b)=>b[1]-a[1])[0]?.[0];
    }
    // This asks only which ports fit the bare land. Relative sliders and
    // town reservations belong to later placement, never to this survey.
    const crossings=node?require('./crossings.js'):surveyCrossings;
    const pairs=new Map();
    crossings({...ctx,options:{docks:0}},o=>{
      const [a,b]=o.ports.map(([x,y])=>cells[y*width+x]);
      if(!a || !b || a===b) return;
      const from=Math.min(a,b),to=Math.max(a,b),id=from+':'+to;
      let e=pairs.get(id);
      if(!e) pairs.set(id,e={id,type:'possible',from,to,sites:0,length:Infinity});
      if(o.kind==='opening' || o.kind==='stairs') e.climb=true;
      const enabled=ctx.options[o.kind==='stairs'?'stairs':o.kind+'s'];
      if(enabled) {
        const rank=ctx.TD.hash2(o.x,o.y,ctx.seed+o.f+7351)*(1+o.length)/enabled;
        if(!e.reserve || e.reserve.rank>rank) e.reserve={rank,site:o};
      }
      e.sites++;
      e.length=Math.min(e.length,o.length);
    });
    return {patches,cells,links:[...pairs.values()]};
  }
  function grow(ctx,{patches,cells,links}) {
    const {seed,TD,steps,world:{Grammar}}=ctx;
    const graph=Grammar.create({nodes:patches,edges:links});
    const order=patches.map(p=>p.id).sort((a,b)=>patches[b-1].size-patches[a-1].size);
    const masses=new Map();
    // Each annexation has an actual feasible crossing to an older member.
    // Wide links and shared geography favour a common exploration area.
    const rules=[
      {at:'terrain',id:'Establish',weight:1,replace:(_,n)=>({nodes:[{...n,type:'member',root:n.id}]}),
        commit:(_,n)=>masses.set(n.id,n.size)},
      {at:'terrain',id:'Extend',match(g,n) {
        const choices=[];
        for(const e of g.links(n.id,'possible','both')) {
          const other=g.node(n.id===e.from?e.to:e.from);
          if(!other.root) continue;
          const weight=(other.dominant===n.dominant?2.5:1.15)*Math.log1p(e.sites)/
            ((1+e.length/8)*(1+n.size/300)*(1+masses.get(other.root)/3200));
          choices.push({root:other.root,edge:e,weight});
        }
        steps.snapshot('neighbors',()=>choices);
        return choices;
      },weight:(_,n,b)=>b.weight,
      replace:(_,n,b)=>({nodes:[{...n,type:'member',root:b.root}],edges:[{...b.edge,type:'internal'}]}),
      commit:(_,n,b)=>masses.set(b.root,masses.get(b.root)+n.size)}
    ];
    Grammar.rewrite(graph,rules,{steps,order,singleDraw:true,random:n=>TD.hash2(seed,n.id,16043)});
    // A ridge may have grown in both directions from different broad
    // shelves. Meet across a saddle even when neither side was processed
    // first. The comparison uses the adjoining land, not number of tiers.
    const parent=Int32Array.from({length:patches.length+1},(_,i)=>i);
    function find(i) {
      while(i!==parent[i]) i=parent[i]=parent[parent[i]];
      return i;
    }
    const seams=links.filter(e=>e.climb).map(e=>({...e,type:'saddle'}));
    const joins=Grammar.create({nodes:seams});
    const ends=n=>[find(graph.node(n.from).root),find(graph.node(n.to).root)];
    Grammar.rewrite(joins,[
      {at:'saddle',id:'Continue',weight:(_,n)=>{
        const [a,b]=ends(n);
        if(a===b) return 0;
        const shared=graph.node(n.from).dominant===graph.node(n.to).dominant;
        const scale=Math.min(masses.get(a),masses.get(b));
        return (shared?12:3)*Math.log1p(n.sites)/(1+(scale/850)**1.5);
      },replace:(_,n)=>({nodes:[{...n,type:'joined'}]}),commit:(_,n)=>{
        const [a,b]=ends(n);
        parent[b]=a;
        masses.set(a,masses.get(a)+masses.get(b));
      }},
      {at:'saddle',id:'Separate',replace:(_,n)=>({nodes:[{...n,type:'boundary'}]})}
    ],{steps,singleDraw:true,random:n=>TD.hash2(n.from,n.to,seed+16401)});
    const roots=new Map(),zones=[];
    const idOf=new Int32Array(patches.length+1);
    for(const p of patches) {
      const root=find(graph.node(p.id).root);
      if(!roots.has(root)) {
        const z={id:zones.length+1,root,territories:[],size:0,necks:0,low:p.tier,high:p.tier,
          regions:new Map(),subs:new Map(),neighbors:new Set()};
        zones.push(z);
        roots.set(root,z);
      }
      const z=roots.get(root);
      z.size+=p.size;z.necks+=p.necks;
      z.low=Math.min(z.low,p.tier);z.high=Math.max(z.high,p.tier);
      z.territories.push(p.id);
      for(const field of ['regions','subs']) for(const [i,n] of p[field])
        z[field].set(i,(z[field].get(i)||0)+n);
      idOf[p.id]=z.id;
    }
    const borders=[];
    for(const e of links) {
      const from=idOf[e.from],to=idOf[e.to];
      if(from===to) continue;
      zones[from-1].neighbors.add(to);
      zones[to-1].neighbors.add(from);
      borders.push({from,to,sites:e.sites,length:e.length});
    }
    const runs=[];
    for(let i=0,j;i<cells.length;i=j) {
      const id=idOf[cells[i]];
      j=i+1;
      while(j<cells.length && idOf[cells[j]]===id) j++;
      if(id) {
        runs.push(i,j,id);
        cells.fill(id,i,j);
      }
    }
    steps.indicator('zones',zones.length);
    steps.indicator('possibleBorders',borders.length);
    return {cells,zones,links:borders,runs:Uint32Array.from(runs)};
  }
  function characterize({map,seed,TD},zones) {
    const types=TD.regionTypes;
    const samples=new Map();
    function local(s) {
      const sub=map.subs[s],parent=types[map.regions[sub.region].kind];
      return parent.subregions[sub.kind].gameplay;
    }
    for(const z of zones) {
      const relief=Math.tanh((z.high-z.low)/3),hub=Math.tanh(z.neighbors.size/4);
      const pressure=Math.tanh(z.necks/Math.sqrt(z.size));
      const terrain={vertical:.45*relief,settlements:.32*hub-.25*pressure,
        crossings:.27*hub,detours:.4*pressure, equipment:.35*pressure,
        caves:.3*relief,dungeons:.22*(1-hub)};
      const base={};
      for(const [i,k] of traits.entries()) {
        let v=0;
        for (const [field,get] of [['regions',r=>types[map.regions[r].kind].gameplay],['subs',local]]) {
          let count=0,total=0;
          for(const [id,n] of z[field]) {
            total+=n*Math.log(get(id)?.[k]??1);count+=n;
          }
          if(count) v+=total/count;
        }
        const variation=TD.hash2(z.root,seed,16061+i)-TD.hash2(z.root,seed,16081+i);
        base[k]=v+(terrain[k]||0)+variation;
      }
      samples.set(z.id,base);
    }
    for(const z of zones) {
      const own=samples.get(z.id),adjusted={};
      const exchange=TD.hash2(z.root,seed,16101)-.34;
      for(const k of traits) {
        let neighbor=0;
        for (const id of z.neighbors) neighbor+=samples.get(id)[k];
        const diff=z.neighbors.size?own[k]-neighbor/z.neighbors.size:0;
        adjusted[k]=Math.exp(1.05*Math.tanh(own[k]+exchange*diff));
      }
      z.traits=adjusted;
      z.neighbors=[...z.neighbors];
      for(const field of ['regions','subs']) z[field]=[...z[field]].sort((a,b)=>b[1]-a[1]);
    }
    return zones;
  }
  function plan(ctx) {
    const {steps,width,height}=ctx;
    const raw=steps.run('survey',()=>survey(ctx));
    // Keep an alternative for layout repair, without reserving or
    // building any crossing during the bare-ground survey.
    ctx.approaches=raw.links.filter(e=>e.reserve).map(e=>({
      a:raw.patches[e.from-1].sample,b:raw.patches[e.to-1].sample,site:e.reserve.site
    }));
    const intent=steps.run('growth',()=>grow(ctx,raw));
    steps.run('traits',()=>steps.output('zones',characterize(ctx,intent.zones)));
    ctx.gameplay={width,height,...intent};
    ctx.bias=(x,y,key)=>bias(ctx.gameplay,x,y,key);
    steps.result('ownership',()=>({cols:width,rows:height,pitch:1,owners:intent.cells}));
    return ctx.gameplay;
  }
  // Aggregate only traversable links and reachable floor. Offer counts
  // remain available in the separate intent layer for comparison.
  function reconcile(gameplay,map,objects,actual,items,steps=engine().Steps.idle,progression) {
    if(!gameplay || !actual) return null;
    const {cells}=gameplay,plan=items?.itemPlan??items;
    const round=new Map();
    for(const [i,w] of (plan?.waves||[]).entries()) for(const id of w.reached) round.set(id,i+1);
    const areas=[],zones=gameplay.zones.map(z=>({id:z.id,areas:[],reachable:0,routes:0,settlements:0,dungeons:0,items:0}));
    const lookup=new Map();
    function bind(area,index,count=1) {
      const zone=cells[index];
      if(!zone || !round.has(area) && plan?.waves) return;
      let a=lookup.get(area);
      if(!a) {
        const physical=plan?.graph.exposure?.parent[area]??area;
        a={id:area,physical,zone,round:round.get(area),distance:actual.depth[physical],tiles:0};
        areas.push(a);
        lookup.set(area,a);
        zones[zone-1].areas.push(area);
      }
      if(a.zone!==zone) throw new Error('Walking area crosses an unbuilt terrain connection');
      a.tiles+=count;zones[zone-1].reachable+=count;
    }
    if(items?.itemRuns) {
      const runs=items.itemRuns;
      for(let j=0;j<runs.length;j+=3) bind(runs[j+2],runs[j],runs[j+1]-runs[j]);
    } else {
      const O=node?require('./objects.js'):WorldObjects;
      const {levels,masks}=C().floors({...O.context(map),objects:objects.filter(o=>o.buildings||o.door)});
      const partition=C().partition(map.width,map.height,levels,masks);
      const visited=new Set(actual.visits);
      for(let i=0;i<cells.length;i++) if(visited.has(partition.cells[i])) bind(partition.cells[i],i);
    }
    const links=[];
    const skills=new Set(plan?.pickups?.flatMap(t=>t.grants)||[]);
    const actions=plan?.graph?.edges?.filter(e=>e.action && e.interior==null && e.from!==e.to &&
      (!e.needs || e.needs.some(group=>group.every(key=>skills.has(key)))))||[];
    const routes=plan?.graph ? plan.graph.edges.filter(e=>e.object!=null || e.kind==='border') : actual.edges;
    const passages=[];
    if(plan?.graph) for(const e of actual.edges) if(e.interior!=null) {
      const entrances=plan.graph.edges.filter(t=>t.interior===e.interior && t.id.startsWith('entry:'));
      const ports=entrances.map(t=>Number.isInteger(t.from)?t.from:
        plan.graph.edges.find(f=>f.to===t.from && Number.isInteger(f.from))?.from);
      if(entrances[1]?.oneWay) ports.reverse();
      const needs=[...new Set(entrances.flatMap(t=>t.needs?.flat()??[]))];
      passages.push({...e,from:ports[0]??e.from,to:ports[1]??e.to,...(needs.length?{needs:[needs]}:{})});
    }
    for(const e of routes.concat(passages,actions)) {
      const a=lookup.get(e.from),b=lookup.get(e.to);
      if(!a||!b) continue;
      zones[a.zone-1].routes++;
      if(a.zone!==b.zone) zones[b.zone-1].routes++;
      links.push({...e,fromZone:a.zone,toZone:b.zone});
    }
    const at=([x,y])=>zones[cells[y*map.width+x]-1];
    for(const o of objects) if(o.buildings) {
      const z=at([o.x,o.y]);if(z) z.settlements++;
    }
    const counted=new Set();
    for(const e of actual.entries) {
      const a=lookup.get(e.area);
      if(a&&!counted.has(e.interior)) {zones[a.zone-1].dungeons++;counted.add(e.interior);}
    }
    // Wall entrances are on the face itself. Attribute floor rewards
    // through the landing belonging to their door, including upstairs.
    const landings=new Map();
    for(const o of objects) {
      if(o.door) landings.set(o.door.join(','),o.ports[0]);
      for(const b of o.buildings||[]) if(b.door) landings.set(b.door.join(','),b.front);
    }
    for(const p of plan?.pickups||[]) {
      const z=at(landings.get(p.point.join(','))||p.point);
      if(z) z.items++;
    }
    steps.indicator('zones',zones.length);
    steps.indicator('reached',zones.filter(z=>z.areas.length).length);
    steps.indicator('links',links.length);
    const inner=steps.run('inner-areas',()=>(node?require('./inner-areas.js'):InnerAreas)
      .resolve({progression,actual,plan,areas,zones,links,objects,runs:items?.itemRuns,width:map.width,steps}));
    return {zones,links,areas,inner};
  }
  return {plan,bias,project,reconcile};
})();
if(typeof module!=='undefined') module.exports=GameplayRegions;
