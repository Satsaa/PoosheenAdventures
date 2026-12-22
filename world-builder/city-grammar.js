'use strict';

// Physical footprints stay outside the graph. Edges reference them by ID,
// so a speculative route never owns any tiles.
function planCities(ctx,sites,layout) {
  const {width,height,seed,TD,options,steps}=ctx;
  const node=typeof module!=='undefined';
  const {Grammar,graph}=ctx.world;
  const C=node ? require('./connectivity.js') : Connectivity;
  const survey=node ? require('./crossings.js') : surveyCrossings;
  const key=([x,y])=>y*width+x;
  const drafts=new Map(),streams=new Map(),choices=[];
  const nodes=[],edges=[];
  let network;
  for (const site of sites) {
    drafts.set(site.site,site);
    streams.set(site.site,TD.Rng(Math.floor(TD.hash2(site.site,seed,3101)*4294967296)));
  }
  steps.indicator('sites',sites.length);
  if (!sites.length) {
    steps.skip('choose-role','No eligible sites');
    return 0;
  }

  if (options.stairs || options.openings || options.bridges || options.docks) {
    const {levels,masks}=steps.value('floors',()=>C.floors(ctx));
    const {areas,cells}=steps.value('partition',()=>C.partition(width,height,levels,masks));
    network=(node ? survey.bridgeNetwork : bridgeNetwork)(width,height,cells,masks);
    const frontage=new Map(),pairs=new Map();
    for (const site of sites) {
      edges.push({id:'home:'+site.site,type:'home',from:site.site,to:'area:'+cells[site.site]});
      for (const i of site.cells) {
        if (!frontage.has(i)) frontage.set(i,[]);
        frontage.get(i).push(site);
      }
    }
    steps.run('proposals',()=>{
      for (const o of survey({...ctx,street:frontage})) {
        const a=cells[key(o.ports[0])],dock=o.kind==='dock';
        const b=dock ? 0 : cells[key(o.ports[1])];
        if (!a || (!dock && !b) || (a===b && o.kind!=='bridge')) continue;
        let edge;
        if (b && b!==a) {
          const lo=Math.min(a,b),hi=Math.max(a,b),id=lo*(areas.length+1)+hi;
          if (!pairs.has(id)) pairs.set(id,{a:lo,b:hi});
          edge=pairs.get(id);
        }
        for (let port=0;port<(dock?1:2);port++) {
          const i=key(o.ports[port]);
          for (const site of frontage.get(i)||[]) {
            if (cells[site.site]!==cells[i]) continue;
            const to=port ? a : b;
            const dx=i%width-site.x,dy=Math.floor(i/width)-site.y;
            const distance=Math.hypot(dx,dy);
            const value=to ? 1-Math.exp(-areas[to-1].size/65) : 0.8;
            const weight=(0.04+value)/(1+o.length/14+distance/28);
            const id=choices.length;
            choices.push({o,port,to,edge,weight,dx,dy,distance});
            const target=to ? 'area:'+to : 'berth:'+id;
            if (!to) nodes.push({id:target,type:'berth',x:o.x,y:o.y});
            edges.push({id,type:'option',from:site.site,to:target,kind:o.kind,x:o.x,y:o.y});
          }
        }
      }
      steps.indicator('links',pairs.size);
      steps.output('options',edges);
    });
    network.compare([...new Set(choices.map(q=>q.o))],ctx.map,steps);
    steps.value('potential-topology',()=>C.topology(areas,[...pairs.values()]));
    for (const a of areas) nodes.push({id:'area:'+a.id,type:'area',size:a.size,potentialChoke:!!a.choke});
    for (const e of pairs.values()) edges.push({
      id:'link:'+e.a+':'+e.b,type:'possible',from:'area:'+e.a,to:'area:'+e.b,potentialCut:e.cut
    });
  } else steps.skip('proposals','Crossings disabled');

  if (nodes.length) graph.apply({nodes,edges});
  const random=n=>streams.get(n.id).f();
  const routes=(g,n)=>g.links(n.id,'route');
  const links=(g,n)=>g.links(n.id,'option').filter(e=>e.kind!=='dock');
  // A poor span must lose to leaving the site local even when it is
  // the only candidate. Repeated probes of one bank are alternatives,
  // never extra votes for a junction.
  const appeal=e=>choices[e.id].bridge?.weight ?? 1;
  function demand(pool,rank) {
    const targets=new Map();
    for (const e of pool) targets.set(e.to,Math.max(targets.get(e.to)||0,appeal(e)));
    return [...targets.values()].sort((a,b)=>b-a)[rank] || 0;
  }
  // A candidate must fit all routes already bound to this city. Recompute
  // eligibility after every extension so a rewrite can disable its rivals.
  function pick(pool,chosen,draw) {
    let best,score=Infinity;
    for (const e of pool) {
      const q=choices[e.id];
      let weight=q.weight*appeal(e)*(q.edge?.cut ? 1.5 : 1);
      for (const selected of chosen) {
        const p=choices[selected.id];
        if (q.to===p.to) {weight=0;break;}
        if (q.bridge && p.bridge) weight/=1+network.pressure(q.bridge,p.bridge);
        else if (Math.hypot(q.dx-p.dx,q.dy-p.dy)<5) {weight=0;break;}
        const dot=(q.dx*p.dx+q.dy*p.dy)/Math.max(1,q.distance*p.distance);
        weight*=1-0.8*dot;
        if (q.o.tiles.concat(q.o.clearance).some(t=>p.space.has(key(t)))) {weight=0;break;}
      }
      if (!weight) continue;
      const rank=-Math.log1p(-draw())/weight;
      if (rank<score) {score=rank;best=e;}
    }
    if (!best) return false;
    const c=choices[best.id];
    c.space=new Set(c.o.tiles.concat(c.o.clearance).map(key));
    chosen.push({...best,type:'route'});
    return true;
  }
  function role(id,weight,requirements,expand=false) {
    return {id,at:'site',weight,replace(g,n,binding,draw) {
      const chosen=[];
      for (const pool of requirements) if (!pick(pool(g,n),chosen,draw)) return null;
      return {nodes:[{...n,type:expand?'expanding':'planned',role:id}],edges:chosen};
    }};
  }
  const docks=(g,n)=>g.links(n.id,'option').filter(e=>e.kind==='dock');
  const branch=(g,n)=>{
    const selected=routes(g,n),taken=new Set(selected.map(e=>e.to));
    return 0.9/selected.length*demand(links(g,n).filter(e=>!taken.has(e.to)),0);
  };
  const rules=[
    role('Local',0.36,[]),
    role('Gateway',(g,n)=>{
      const exits=links(g,n);
      return demand(exits,0)*(exits.some(e=>choices[e.id].edge?.cut) ? 1.15 : 0.55);
    },[links]),
    role('Junction',(g,n)=>{
      const second=demand(links(g,n),1);
      if (!second) return 0;
      const home=g.links(n.id,'home')[0];
      return second*(g.node(home.to).potentialChoke ? 2.8 : 1.7);
    },[links,links],true),
    role('Port',(g,n)=>{
      const count=docks(g,n).length;
      return count ? 0.8+0.6*(1-Math.exp(-count/3)) : 0;
    },[docks],true),
    {id:'Extend',at:'expanding',weight:branch,replace(g,n,binding,draw) {
      const selected=routes(g,n);
      if (!pick(links(g,n),selected,draw)) return null;
      return {edges:[selected.at(-1)]};
    }},
    {id:'Finish',at:'expanding',weight:(g,n)=>1-branch(g,n),
      replace:(g,n)=>({nodes:[{...n,type:'planned'}]})}
  ];
  const describe=(g,n,rule,trace)=>{
    const current=g.node(n.id);
    trace.indicator('x',n.x);
    trace.indicator('y',n.y);
    trace.indicator('role',current?.role ?? n.role);
    trace.indicator('routes',routes(g,n).length);
    if (!trace.selected) return;
    trace.mark('point',{x:n.x,y:n.y});
    for (const e of routes(g,n)) {
      const {o}=choices[e.id];
      trace.mark('route',{ports:o.ports,tiles:o.tiles});
    }
  };
  let placed=0,city;
  const realize=[
    {id:'Fit',at:'planned',replace(g,n) {
      const site=drafts.get(n.id),bound=routes(g,n);
      const rng=bound.length ? TD.Rng(Math.floor(TD.hash2(n.id,seed,3103)*4294967296)) : site.random;
      city=layout(site,n.role,bound.map(e=>choices[e.id]),rng);
      if (!city) return {nodes:[{...n,type:'unfit'}]};

      // Subdivide each committed route with a crossing node. A dock's
      // endpoint is a terminal berth, never a link to another island.
      const patch={nodes:[{...n,type:'city',object:ctx.objects.length}],edges:[]};
      for (const [k,e] of bound.entries()) {
        const object=ctx.objects.length+1+k,id='crossing:'+object;
        patch.nodes.push({id,type:e.kind,object,x:e.x,y:e.y});
        patch.edges.push({...e,to:id},{id:'landing:'+object,type:'landing',from:id,to:e.to});
      }
      return patch;
    },commit(g,n) {
      const market=g.node(n.id);
      if (market.type!=='city') return;
      ctx.world.install(n.id,city);
      // The fit has checked every footprint and connected all landings.
      // No other rewrite runs between reserving the market and its exits.
      for (const [k,e] of routes(g,n).entries()) {
        const crossing={...choices[e.id].o,requiredBy:city.id};
        if (!ctx.add(crossing) || crossing.id!==g.node(e.to).object)
          throw new Error('City route no longer fits its reservation');
        city.routes[k].crossing=crossing.id;
        network.install(crossing);
      }
      placed++;
    }},
    {id:'Retry-local',at:'unfit',
      match:(g,n)=>routes(g,n).length ? [routes(g,n)] : [],
      replace:(g,n,bound)=>({nodes:[{...n,type:'planned',role:'Local'}],dropEdges:bound.map(e=>e.id)})},
    {id:'Discard',at:'unfit',
      match:(g,n)=>routes(g,n).length ? [] : [n.id],
      replace:(g,n)=>({dropNodes:[n.id]})}
  ];
  // Resolve each site before scoring the next. Failed fits leave no
  // phantom bridges in the travel network. Give potential hubs first use
  // of their landings, counting distinct neighbours rather than probes.
  const priority=new Map();
  for (const id of drafts.keys()) {
    const exits=graph.links(id,'option').filter(e=>choices[e.id].edge);
    priority.set(id,new Set(exits.map(e=>e.to)).size+Number(docks(graph,graph.node(id)).length>0));
  }
  const order=[...drafts.keys()].sort((a,b)=>priority.get(b)-priority.get(a));
  const productions=[...rules,...realize];
  let rewrites=0;
  for (const id of order) {
    const bridges=graph.links(id,'option').filter(e=>e.kind==='bridge');
    if (bridges.length) steps.run('bridge-preferences',()=>{
      steps.indicator('options',bridges.length);
      for (const e of bridges) {
        const q=choices[e.id];
        q.bridge=network.measure(q.o);
        if (steps.selected) steps.mark('bridge',{ports:q.o.ports,...q.bridge});
      }
    });
    rewrites+=Grammar.rewrite(graph,productions,{steps,random,describe,order:[id],
      stepName:n=>n.type==='site'?'choose-role':n.type==='expanding'?'branch':'realize'});
  }
  steps.indicator('rewrites',rewrites);
  steps.snapshot('graph',graph.snapshot);
  steps.indicator('placed',placed);
  return placed;
}
if (typeof module!=='undefined') module.exports=planCities;
