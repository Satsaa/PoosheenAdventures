'use strict';
// Permanent inventory. A route is an actual crossing or one portal between
// floors. All entrances to the same interior share its access condition.
const ItemRoutes=(()=>{
  const node=typeof module!=='undefined';
  const core=node?require('./rust-core.js'):BuilderCore;
  const actions=()=>node?require('./actions.js'):WorldActions;
  const room=(id,piece)=>'room:'+id+':'+piece;
  function survey(map,objects,interiors,actual,start,random,capacity,walking,progression,settings,steps) {
    const I=node?require('./interiors.js'):Interiors;
    const {width,height}=map;
    const {levels,masks}=walking;
    const {cells,zones,edges:borders,parent,owner}=steps.run('temperatures',()=>
      (node?require('./exposure.js'):Exposure).survey(map,walking,start,actual.depth.length-1,settings,steps));
    const area=([x,y])=>cells[y*width+x];
    const sites=[],edges=[],slots=[],anchors=[],moves=[],transitions=[],portals=new Map();
    const occupied=new Set([start.y*width+start.x]),blocked=new Set();
    for (const o of objects) for (const list of [o.tiles,o.clearance,o.ports]) {
      for (const [x,y] of list||[]) {
        occupied.add(y*width+x);
        if(list===o.tiles && !o.buildings) blocked.add(y*width+x);
      }
    }
    for (const e of actual.edges) if (e.interior==null) {
      const o=objects[e.object];
      const from=area(o.ports[0]),to=area(o.voyage?.land??o.ports[1]);
      if(from===to) continue;
      edges.push({...e,from,to,site:e.id});
      sites.push({id:e.id,kind:e.kind,form:o.kind,length:o.length,width:o.width,request:o.request,
        points:e.peer==null?[[o.x,o.y]]:[o.ports[0],objects[e.peer].ports[0]]});
    }
    const rules=settings.actionCatalog??actions().defaults;
    const movable=Object.values(rules.anchors??{}).some(a=>a.weight) ||
      Object.values(rules.actions).some(a=>!a.origin?.tags?.length && !a.target?.tags?.length);
    function spatial(physical,id,m) {
      if(!movable) return;
      const scope=m?'floor:'+m.id+':':'world:';
      const result=actions().generate({...physical,rules,steps,seed:map.seed+13131+(m?.id??-1)});
      for(const a of result.anchors) {
        physical.reserved.add(a.y*physical.width+a.x);
        anchors.push({...a,id:scope+a.id,cell:id(a.cell),interior:m?.id,
          point:m?m.exits[0].door:[a.x,a.y]});
      }
      for(const [list,out] of [[result.edges,moves],[result.transitions||[],transitions]])
        for(const e of list) out.push({...e,id:scope+e.id,anchor:e.anchor==null?undefined:scope+e.anchor,
          from:id(e.from),to:id(e.to),interior:m?.id});
    }
    for (const m of interiors) {
      const parts=I.parts(m),{mask,levels,cells,links,chasm}=parts;
      const id=k=>room(m.id,k);
      const reserved=new Set(),door=m.exits[0].door;
      const tileId=e=>e.y*m.w+e.x;
      for(const [k,e] of m.exits.entries()) {
        const i=tileId(e),piece=cells[i];
        if(!piece) throw new Error('Unwalkable landing in '+m.title);
        reserved.add(i);
        for(const p of [e.door,e.front]) occupied.add(p[1]*width+p[0]);
        const site='entry:'+m.id+'/'+k;
        portals.set(site,{m,e,node:id(piece)});
      }
      for(const p of m.diving?.pockets??[]) reserved.add(tileId(p));
      for(const [k,l] of links.entries()) {
        const site='link:'+m.id+'/'+k;
        edges.push({id:site,site,from:id(l.from),to:id(l.to),kind:l.kind,interior:m.id,ports:l.ports,...(m.diving?{oxygen:m.diving.costs[k]}:{})});
        for(const [x,y] of l.ports) reserved.add(y*m.w+x);
        sites.push({id:site,kind:l.kind,form:m.kind,role:m.purpose,width:l.width,
          points:[door],tile:l.point,interior:m.id});
      }
      if(!m.diving && (m.chasms?.length || settings.actionCatalog)) spatial({width:m.w,height:m.h,mask,levels,cells,chasm,reserved},id,m);
      const best=new Map();
      for(let i=0;i<mask.length;i++) if (cells[i] && mask[i]===15 && !reserved.has(i)) {
        const x=i%m.w,y=Math.floor(i/m.w);
        if (m.layers?.some(({stair:[u,v]})=>x>=u && x<=u+1 && y>=v && y<=v+1)) continue;
        let d=Infinity;
        for(const p of m.exits) d=Math.min(d,Math.max(Math.abs(x-p.x),Math.abs(y-p.y)));
        if (d<2) continue;
        const score=random()*Math.sqrt(d);
        if (score>(best.get(cells[i])?.score??-1)) best.set(cells[i],{tile:[x,y],score});
      }
      for(const [piece,{tile}] of best) slots.push({node:id(piece),kind:m.kind,interior:m.id,title:m.title,point:door,tile});
    }
    for(const [site,{m,e,node:to}] of portals) {
      if (e.form==='down' || e.form==='stairs-down') continue;
      let from;
      if(e.target!=null) {
        const k=interiors[e.target].exits.findIndex(p=>p.target===m.id);
        from=portals.get('entry:'+e.target+'/'+k)?.node;
      } else from=cells[e.front[1]*width+e.front[0]];
      if(!from) continue;
      const upper=e.form==='stairs-up';
      edges.push({id:site,from,to,oneWay:e.returnVia==='drop',site:upper?undefined:site,requires:m.requires,...(m.diving?{needs:[[m.diving.ability]]}:{})});
      if(!upper) sites.push({id:site,kind:m.kind,form:e.form,role:m.purpose,points:[e.door],interior:m.id,tile:[e.x,e.y]});
    }
    const runs=[];
    for (let i=0,end;i<cells.length;i=end) {
      end=i+1;
      while(end<cells.length && cells[end]===cells[i]) end++;
      if (cells[i]) runs.push(i,end,cells[i]);
    }
    if(movable) {
      // Open water and measured cliff crests are distinct overflight
      // layers. Neither can serve as a landing or override a building.
      const water=new Uint8Array(cells.length),{cols,pitch}=map.grid;
      const {material,lakeBits,riverTiles}=map.shapes;
      for(let i=0;i<cells.length;i++) if(!cells[i]) {
        const x=i%width,y=(i-x)/width,k=Math.floor(y/pitch)*cols+Math.floor(x/pitch);
        const j=4*k;
        if(lakeBits[k]===15||riverTiles[y*cols*pitch+x]===15||
           !(material[j]||material[j+1]||material[j+2]||material[j+3])) water[i]=1;
      }
      spatial({width,height,mask:masks,levels,cells,water,cliff:walking.cliff,reserved:occupied,blocked},a=>a);
    }
    // Reservoir sample as many distinct tiles as there could be rewards.
    // Keep alternative sites for combinations on a single starting plain.
    const picks=new Map();
    for(let i=0;i<cells.length;i++) if (masks[i]===15 && cells[i] && !occupied.has(i)) {
      const area=cells[i];
      if (!picks.has(area)) picks.set(area,{tiles:[],count:0});
      const p=picks.get(area);
      const k=Math.floor(random()*++p.count);
      if (k<capacity) {
        if (p.count<=capacity && k<p.tiles.length) p.tiles.push(p.tiles[k]);
        p.tiles[k]=i;
      }
    }
    for (const [area,{tiles}] of picks) for(const i of tiles) {
      const point=[i%width,Math.floor(i/width)];
      slots.push({node:area,kind:'surface',point,tile:point});
    }
    for(const e of borders) edges.push(e);
    const graph={start:start.area,edges};
    if(zones.length) graph.exposure={zones,parent,owner};
    const original=explore(graph,[],null);
    for (const a of actual.visits) if (!original.has(a)) throw new Error('Unrepresented walking area '+a);
    if(transitions.length) {
      const local=actions().encounters(transitions,rules.state??{},steps);
      transitions.length=0;
      for(const t of local.transitions) transitions.push(t);
      for(const e of local.edges) moves.push(e);
    }
    const safe=steps.run('landings',()=>safeMoves(graph,moves,actual,progression,steps));
    edges.push(...safe);
    const base=explore(graph,[],null);
    const connected=new Set(edges.filter(e=>base.has(e.from)&&base.has(e.to)).map(e=>e.site));
    const unsafe=new Set(moves.filter(e=>e.encounter&&!safe.includes(e)).map(e=>e.encounter));
    const local=transitions.filter(t=>!unsafe.has(t.encounter));
    const visible=new Set([...safe,...local].map(e=>e.anchor));
    return {graph,slots:slots.filter(s=>base.has(s.node)),anchors:anchors.filter(a=>visible.has(a.id)),
      transitions:local,runs:Uint32Array.from(runs),sites:sites.filter(s=>connected.has(s.id))};
  }

  // Reject the whole anchor if any landing breaks a route contract.
  // Propagate labels through previously disconnected islands too, so two
  // launches cannot form an indirect bypass of the same protected cut.
  function safeMoves(graph,moves,actual,progression,steps) {
    const protectedEdges=new Set(progression.dungeons.flatMap(g=>g.required));
    const parents=new Map();
    function root(a) {
      let i=a;
      while(parents.has(i)) i=parents.get(i);
      if(a!==i) parents.set(a,i);
      return i;
    }
    for(const e of actual.edges) if(!protectedEdges.has(e.id) && !e.requires) {
      const a=root(e.from),b=root(e.to);
      if(a!==b) parents.set(a,b);
    }
    const owner=new Map(actual.visits.map(i=>[root(i),root(i)]));
    const bad=new Set(),source=e=>e.encounter??e.anchor??e.id;
    for(const e of moves) if(e.interior==null && e.from!==e.to) {
      const physical=i=>graph.exposure?.parent[i]??i;
      const a=root(physical(e.from)),b=root(physical(e.to)),x=actual.depth[physical(e.from)],y=actual.depth[physical(e.to)];
      if((x>=0 && y>=0 && Math.abs(x-y)>1) || (a!==b && owner.has(a) && owner.has(b))) bad.add(source(e));
      else if(a!==b) {
        const group=owner.get(a)??owner.get(b);
        parents.set(a,b);
        if(group!=null) owner.set(b,group);
      }
    }
    let valid;
    // Do not admit one-way movement that would require finding a future
    // item on the far side. Each possible ability set must suffice to exit.
    let changed;
    do {
      valid=moves.filter(e=>!bad.has(source(e)));
      const adj=adjacency({edges:[...graph.edges,...valid]},new Set());
      changed=false;
      for(const e of valid) if(e.from!==e.to) for(const abilities of e.needs??[[]]) {
        const seen=new Set([e.to]);
        for(const a of seen) {
          if(seen.has(e.from)) break;
          for(const [b,r] of adj.get(a)||[]) if(!r.requires && (!r.oneWay || r.action) &&
            (!r.needs || r.needs.some(group=>group.every(key=>abilities.includes(key))))) seen.add(b);
        }
        if(!seen.has(e.from)){bad.add(source(e));changed=true;}
      }
    } while(changed);
    steps.indicator('rejectedAnchors',bad.size);
    steps.indicator('moves',valid.length);
    return valid;
  }
  const allows=(needs,abilities)=>needs.some(group=>group.every(key=>abilities.has(key)));
  function adjacency(graph,blocked) {
    const adj=new Map();
    function add(a,b,e) {
      if (!adj.has(a)) adj.set(a,[]);
      adj.get(a).push([b,e]);
    }
    for (const e of graph.edges) if (!blocked.has(e.site)) {
      add(e.from,e.to,e);
      if (!e.oneWay) add(e.to,e.from,e);
    }
    return adj;
  }
  // Withhold a reversible path back from obstacle placement entirely.
  // This protects arbitrary pickup orders, including intermediate subsets
  // within the same discovery wave.
  function protect(graph) {
    const adj=adjacency(graph,new Set()),reserved=new Set(),conditional=new Set(),returns=[];
    for (const drop of graph.edges) if (drop.oneWay && drop.from!==drop.to) for(const have of drop.needs??[[]]) {
      const back=new Map([[drop.to,null]]);
      for (const [a] of back) {
        if (a===drop.from) break;
        for (const [b,e] of adj.get(a)||[]) if ((!e.oneWay || e.action) && (!e.needs || allows(e.needs,new Set(have))) && !e.requires && !back.has(b))
          back.set(b,{a,e});
      }
      // A shortcut can span a visit-gated passage. In that case the
      // lower end must already have been visited by another route.
      if (!back.has(drop.from)) {
        if(drop.action) throw new Error('Movement lacks independent return '+drop.id);
        conditional.add(drop.id);
        continue;
      }
      const path=[];
      returns.push({edge:drop,path});
      for (let i=drop.from;i!==drop.to;) {
        path.push(i);
        const {a,e}=back.get(i);
        if (e.site) reserved.add(e.site);
        i=a;
      }
    }
    const edges=graph.edges.map(e=>conditional.has(e.id)?{...e,requires:e.to}:e);
    return {reserved,returns,graph:{...graph,edges}};
  }

  function explore(graph,gates,abilities) {
    const blocked=new Set(gates.filter(g=>!allows(g.needs,abilities)).map(g=>g.id));
    const index=new Map(),ids=[];
    function id(i) {
      if(i==null) return;
      if(!index.has(i)) {index.set(i,ids.length);ids.push(i);}
      return index.get(i);
    }
    const start=id(graph.start),links=[];
    for(const e of graph.edges) if(!blocked.has(e.site) && (!e.needs||!abilities||allows(e.needs,abilities)))
      links.push({from:id(e.from),to:id(e.to),oneWay:e.oneWay,requires:id(e.requires)});
    return new Set(core.reachable(start,ids.length,links).map(i=>ids[i]));
  }

  // Reconstruct from empty pockets. Collect simultaneously reachable
  // rewards together, never counting their abilities in their own wave.
  function solve(graph,gates,pickups) {
    if(core.inventory && graph.start!=null) return core.inventory(graph,gates,pickups);
    const inventory=new Set(),abilities=new Set(),waves=[];
    let before=new Set(),seen,open=new Set();
    while (true) {
      seen=explore(graph,gates,abilities);
      const found=pickups.filter(p=>seen.has(p.node) && !inventory.has(p.id));
      const traversable=new Set(graph.edges.filter(e=>seen.has(e.from) && seen.has(e.to) &&
        (e.requires==null || seen.has(e.requires)) && (!e.needs || allows(e.needs,abilities))).map(e=>e.site));
      const routes=gates.filter(g=>!open.has(g.id) && allows(g.needs,abilities) && traversable.has(g.id));
      waves.push({reached:[...seen].filter(i=>!before.has(i)),found:found.map(p=>p.id),opened:routes.map(g=>g.id)});
      for(const g of routes) open.add(g.id);
      if (!found.length) break;
      for (const p of found) {
        inventory.add(p.id);
        for (const key of p.grants) abilities.add(key);
      }
      before=seen;
    }
    return {waves,seen,inventory,abilities,open};
  }
  return {survey,allows,protect,explore,solve};
})();
if (typeof module!=='undefined') module.exports=ItemRoutes;
