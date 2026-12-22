'use strict';

// Each expansion binds an actual wall crossing to a second plot. Reject
// the whole rewrite if either end cannot be connected to public paving.
function extendTerraces(ctx,settlements,layout) {
  const {world,steps,width:w,TD,seed,options}=ctx;
  const {Grammar}=world;
  if (!settlements.length || !(options.stairs||options.openings)) return;
  const key=([x,y])=>y*w+x,point=i=>[i%w,Math.floor(i/w)];
  const vacant=new Map(),index=new Map(),installed=new Map();
  for(const id of world.graph.ids()) {
    const n=world.graph.node(id);
    if(n.object!=null) installed.set(n.object,id);
  }
  function indexPlot(host,plot) {
    for(const p of plot.tiles) vacant.set(key(p),host.id);
    for(const b of plot.buildings) {
      for(const p of b.footprint) vacant.delete(key(p));
      for(const p of b.setback||[]) vacant.delete(key(p));
    }
  }
  for(const host of settlements) indexPlot(host,host);
  const survey=typeof module!=='undefined'?require('./crossings.js'):surveyCrossings;
  const crossings=steps.value('wall-options',()=>survey({...ctx,street:vacant,
    options:{stairs:options.stairs*4,openings:options.openings*4,bridges:0,docks:0}}));
  for(const o of ctx.objects) if(o.requiredBy!=null && (o.kind==='stairs'||o.kind==='opening'))
    crossings.push(o);
  for(const o of crossings) for (const [port,p] of o.ports.entries()) {
    const i=key(p);
    if (!index.has(i)) index.set(i,[]);
    index.get(i).push({o,port});
  }
  function access(host,o,port) {
    const path=new Set(),goal=key(o.ports[port]);
    // Follow the two banks independently. A half street may be widened
    // but does not count as a full landing until connected.
    for(const p of o.clearance) {
      const start=key(p);
      if (vacant.get(start)!==host.id) continue;
      const prev=new Map([[start,null]]);
      let end;
      for(const i of prev.keys()) {
        if (ctx.street.get(i)===host.id) {end=i;break;}
        for(const d of [1,-1,w,-w]) if (!prev.has(i+d) && vacant.get(i+d)===host.id) prev.set(i+d,i);
      }
      if (end==null) return;
      for(let j=end;j!=null;j=prev.get(j)) path.add(j);
    }
    if (path.has(goal)) return path;
  }

  for(const host of settlements) steps.run('terrace-growth',()=>{
    const rng=TD.Rng(Math.floor(TD.hash2(host.x,host.y,seed+7628)*4294967296));
    const graph=Grammar.create({nodes:[{id:'base',type:'block',tier:host.tier,depth:0}]});
    const plots=new Map([['base',host]]);
    const {climb,connect}=host.style;
    const expand=n=>connect*(1-(1-climb)**2)/(n.depth+1);
    steps.indicator('regional',host.style.regional);
    steps.indicator('climb',climb);
    steps.indicator('connect',connect);
    function optionsFor(n) {
      const candidates=[];
      for(const p of plots.get(n.id).tiles) for(const entry of index.get(key(p))||[]) {
        const {o,port}=entry;
        if (o.id!=null && o.requiredBy!==host.id) continue;
        const far=o.ports[1-port];
        if (vacant.has(key(far)) || o.id==null && !ctx.buildable(...far)) continue;
        // Preserve the jamb between this opening and earlier expansions.
        if (o.id==null && o.tiles.some(([x,y])=>!ctx.free(x-1,y)||!ctx.free(x+1,y))) continue;
        if (o.id==null && (!o.tiles.every(p=>ctx.free(...p)) ||
          o.clearance.some(p=>!ctx.free(...p) && vacant.get(key(p))!==host.id))) continue;
        const approach=access(host,o,port);
        if (!approach) continue;
        const weight=(o.id!=null ? 8 : 1)/(1+.12*approach.size);
        candidates.push({...entry,approach,weight});
      }
      const sum=candidates.reduce((s,q)=>s+q.weight,0);
      for(const q of candidates) q.weight/=sum;
      return candidates;
    }
    // A block can continue across another ledge. Each extra change of
    // level is less probable, even in a town accustomed to steep slopes.
    let chosen;
    Grammar.rewrite(graph,[
      {id:'Stay',at:'block',weight:(_,n)=>1-expand(n),
        replace:(_,n)=>({nodes:[{...n,type:'settled'}]})},
      {id:'Expand',at:'block',match:(_,n)=>optionsFor(n),
        weight:(_,n,q)=>q.weight*expand(n),
        replace(_,n,q) {
          const {o,port}=q;
          const plot=layout(host,o,port,rng);
          if (!plot) return null;
          const id='block:'+plots.size;
          chosen={...q,plot,id};
          return {nodes:[{...n,type:'settled'},{id,type:'block',tier:plot.tier,depth:n.depth+1}],
            edges:[{id,type:o.kind,from:n.id,to:id}]};
        },
        commit(){
          const {o,plot,approach,id}=chosen;
          ctx.extend(host,plot,[...approach].map(point));
          if (o.id==null) {
            const [x,y]=o.ports[0],{region,sub}=ctx.map.survey(x+.5,y+.5);
            Object.assign(o,{region,sub,internalTo:host.id});
            const node='terrace:'+ctx.objects.length;
            world.propose(node,o.kind,o.x,o.y,region,sub,{object:ctx.objects.length});
            world.install(node,o);
            installed.set(o.id,node);
          }
          world.graph.apply({edges:[{id:'internal:'+o.id,type:'internal',
            from:installed.get(host.id),to:installed.get(o.id),district:host.districts.length-1}]});
          (host.terraces ||= []).push({crossing:o.id,tier:plot.tier,district:host.districts.length-1});
          plots.set(id,plot);
          indexPlot(host,plot);
          ctx.showObjects();
        }}
    ],{steps,random:rng.f});
    steps.indicator('additionalBlocks',plots.size-1);
    steps.snapshot('graph',graph.snapshot);
  });
}
if (typeof module!=='undefined') module.exports=extendTerraces;
