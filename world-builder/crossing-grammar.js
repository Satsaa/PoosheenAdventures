'use strict';

// Settlements have first choice of exits. Once all buildings are known,
// use the remaining sites to connect walking areas or reach open water.
function planCrossings(ctx,explore=false) {
  const node=typeof module!=='undefined';
  const P=node ? require('./progression.js') : Progression;
  const survey=node ? require('./crossings.js') : surveyCrossings;
  const {world,steps,width,height,seed,TD,objects,map}=ctx;
  const {graph,Grammar}=world;
  const start=objects.length;
  const {walk}=ctx;
  const {cells,masks,areas,candidates,offers,routes}=walk;
  if (!candidates.length && !objects.some(o=>o.kind==='dock')) return;
  if (explore) {
    walk.network=(node ? survey.bridgeNetwork : bridgeNetwork)(width,height,cells,masks);
    walk.network.compare(candidates,map,steps);
    walk.tried=new Set();
  }
  const network=walk.network;
  if (!explore) {
    let transfers=0;
    for (const goal of ctx.progression.dungeons) {
      if (goal.gates.length!==2 || goal.requires) continue;
      const [a,b]=goal.gates;
      network.connect(b.mode==='drop'?[b.front,a.front]:[a.front,b.front],a.mode==='drop'||b.mode==='drop');
      transfers++;
    }
    steps.indicator('dungeonConnections',transfers);
  }
  const at=([x,y])=>y*width+x;
  const ports=new Set();
  function install(o) {
    if (explore || o.id>=start) network.install(o);
    for (const p of o.ports) ports.add(at(p));
  }
  for (const o of objects) if (o.ports && !o.door && !o.buildings) install(o);

  // The city survey predates construction. Give the new floor components
  // separate IDs and share them between all subsequent route decisions.
  function areaNode(cell) {
    const id='walk:'+cell;
    if (!graph.node(id)) graph.apply({nodes:[{id,type:'area',size:areas[cell-1].size}]});
    return id;
  }
  const wall=o=>o.kind==='stairs' || o.kind==='opening';
  function fits(o) {
    if (o.ports.some(p=>ports.has(at(p))) || !ctx.canReserve(o)) return false;
    // Preserve the jambs checked by the survey if a nearby cut won first.
    if (wall(o)) for (let j=0;j<o.length;j++) {
      const y=o.y+j*TD.DIRS[o.f][1];
      if (!ctx.free(o.x-1,y) || !ctx.free(o.x+o.width,y)) return false;
    }
    return true;
  }
  const access=size=>0.12+0.88*(1-Math.exp(-size/72));
  function weight(g,n) {
    const o=candidates[n.index];
    const a=g.node(g.links(n.id,'approach','in')[0].from);
    const b=g.node(g.links(n.id,'landing')[0].to);
    const settled=g.links(n.id,'near').some(e=>e.distance<20 && ['city','village'].includes(g.node(e.to).type));
    const region=key=>Math.sqrt(o.ports.reduce((n,p)=>n*(ctx.bias?.(...p,key)??1),1));
    const demand=access(a.size)*(settled?1.6:1)*region('crossings');
    steps.indicator('requested',!!n.obligation);
    steps.indicator('nearSettlement',settled);
    const route=network.measure(o);
    steps.indicator('span',route.span);
    steps.indicator('pressure',route.pressure);
    for (const key of ['room','alignment','bend','mouth','falls','junction','competition'])
      if (route[key]!=null) steps.indicator(key,route[key]);
    if (b.type==='berth') return demand*(settled?0.34:0.11)*route.weight;
    steps.indicator('detour',Number.isFinite(route.detour)?route.detour:'Beyond search');
    // A previous crossing can make a nearby route redundant. Re-evaluate
    // the walk after each accepted production, including diagonal banks.
    const preference=o.kind==='opening'?(o.width===1?.035:1.3):o.kind==='stairs'?0.55:1.75;
    const {from,to}=offers[n.index];
    const expansion=(routes.depth[from]<0)!==(routes.depth[to]<0);
    const passage=(i,j)=>routes.adj[i].find(([k,e])=>k===j && e.kind==='passage')?.[1];
    const underground=passage(from,to)||passage(to,from);
    steps.indicator('undergroundAlternative',!!underground);
    steps.indicator('expansion',expansion);
    const benefit=expansion ? 2.5 : !underground ? 1 : underground.oneWay ? .55 : .09;
    return preference*demand*access(b.size)*route.weight*benefit*
      (wall(o)?region('vertical'):1)*(expansion?1:region('detours'));
  }
  const rules=[
    {id:'Connect',at:'crossing-site',weight,
      replace(g,n) {
        const o=candidates[n.index],edge=g.links(n.id,'approach','in')[0];
        return {nodes:[{...n,type:o.kind,object:objects.length}],edges:[{...edge,type:'route'}]};
      },
      commit(g,n) {
        const o=candidates[n.index];
        world.install(n.id,o);
        install(o);
        const edge=P.surface(o,walk.area);
        if (edge) routes.add(edge);
        ctx.showObjects();
      }},
    {id:'Leave',at:'crossing-site',weight:(_,n)=>n.obligation?0:1,replace(g,n) {
      const end=g.node(g.links(n.id,'landing')[0].to);
      return {dropNodes:end.type==='berth'?[n.id,end.id]:[n.id]};
    }}
  ];
  // Shuffle by site, so the first eligible tile on a long face has no
  // advantage and disabling a kind does not reroll the other sites.
  const roll=(o,salt)=>TD.hash2(o.x,o.y,seed+salt+8*['bridge','dock','stairs','opening'].indexOf(o.kind)+o.f);
  const order=candidates.map((o,index)=>({index,rank:roll(o,4701)})).sort((a,b)=>a.rank-b.rank);
  function realize(index,obligation=0) {
    const o=candidates[index],dock=o.kind==='dock';
    const [a,b]=o.ports.map(p=>cells[at(p)]);

    walk.tried.add(index);
    const reject=!a || (!dock && !b)?'Missing approach':
      !fits(o) || walk.conflicts(o)?'Occupied site or reserved landing':
      !dock && P.bypass(walk,a,b)?'Would bypass established hurdles':null;
    if (reject) {
      steps.run('ineligible',()=>{steps.indicator('candidate',index);steps.reject(reject);});
      return false;
    }
    const [x,y]=o.ports[0];
    const {region,sub}=map.survey(x+0.5,y+0.5);
    if (region<0) return false;
    const id='passage:'+index,from=areaNode(a),to=dock?'berth:'+id:areaNode(b);
    o.region=region;
    world.propose(id,'crossing-site',o.x,o.y,region,sub,{index,kind:o.kind,obligation});
    graph.apply({nodes:dock?[{id:to,type:'berth',x:o.ports[1][0],y:o.ports[1][1]}]:[],edges:[
      {id:'approach:'+id,type:'approach',from,to:id},
      {id:'landing:'+id,type:'landing',from:id,to}
    ]});
    Grammar.rewrite(graph,rules,{steps,order:[id],singleDraw:true,random:()=>roll(o,4801),
      describe(g,n,rule,trace) {
        trace.indicator('kind',o.kind);
        trace.indicator('x',o.x);
        trace.indicator('y',o.y);
        if (rule.id==='Leave') trace.reject('Left open');
        else ctx.showObjects();
      }});
    return o.id!=null;
  }
  if(explore) {
    const Demand=node?require('./route-demand.js'):RouteDemand;
    steps.run('demand',()=>Demand.expand(ctx,network,fits,realize));
    const before=routes.edges.length;
    if(ctx.options.docks) steps.run('voyages',()=> (node?require('./voyages.js'):planVoyages)(ctx,
      o=>fits(o) && !walk.conflicts(o),realize));
    if(routes.edges.length>before) steps.run('inland',()=>Demand.expand(ctx,network,fits,realize));
  } else {
    if(ctx.progression.dungeons.some(g=>g.role==='passage')) {
      const Demand=node?require('./route-demand.js'):RouteDemand;
      steps.run('beyond-passages',()=>Demand.expand(ctx,network,fits,realize));
    }
    // Additional links and local docks remain optional. Scale the rate
    // per unit of frontage independently of the exhaustive escape survey.
    for(const {index} of order) {
      if(walk.tried.has(index)) continue;
      const o=candidates[index];
      if(o.voyageOnly) continue;
      const rate=o.kind==='bridge'?(o.variant==='river'?.48:.16)*ctx.options.bridges:
        o.kind==='stairs'?.10*ctx.options.stairs:.13*ctx.options.openings;
      if(o.kind!=='dock' && roll(o,4862)>-Math.expm1(-rate)) continue;
      realize(index);
    }
  }
  steps.indicator('proposals',candidates.length);
  steps.indicator('installed',objects.length-start);
}
if (typeof module!=='undefined') module.exports=planCrossings;
