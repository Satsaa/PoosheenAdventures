'use strict';

const WorldItems=(()=>{
  const node=typeof module!=='undefined';
  const G=node?require('./graph-grammar.js'):GraphGrammar;
  const engine=node?require('./gen.js'):TD;
  const routes=node?require('./item-routes.js'):ItemRoutes;
  const actions=()=>node?require('./actions.js'):WorldActions;
  const defaults=node?require('./items.json'):ItemCatalog;
  function settings(s) {
    const source=s.itemCatalog??defaults;
    const scaled=group=>Object.fromEntries(Object.entries(source[group]??{}).map(([id,t])=>{
      const factor=s[group+'-'+id]??1;
      if (!Number.isFinite(factor) || factor<0) throw new RangeError('Invalid weight for '+id);
      return [id,{...t,weight:(t.weight??1)*factor}];
    }));
    const moves=s.actionCatalog??actions().defaults;
    const anchors=Object.fromEntries(Object.entries(moves.anchors??{}).map(([id,t])=>{
      const factor=s['anchors-'+id]??1;
      if(!Number.isFinite(factor)||factor<0) throw new RangeError('Invalid anchor weight '+id);
      return [id,{...t,weight:(t.weight??0)*factor}];
    }));
    return [s.itemDensity??1,s.itemComplexity??1,
      {...source,items:scaled('items'),interactions:scaled('interactions'),exposure:scaled('exposure')},{...moves,anchors}];
  }

  function compile({items,interactions,sites={}}) {
    const weight=n=>Number.isFinite(n) && n>=0;
    const valid=list=>Array.isArray(list) && list.length && list.every(k=>typeof k==='string' && k);
    const tools=Object.entries(items).map(([id,t])=>{
      if (!id || !t.name || !valid(t.grants) || !weight(t.weight??1) ||
          !Object.values(t.homes||{}).every(weight)) throw new Error('Invalid item '+id);
      return {weight:1,...t,id};
    });
    const known=new Set(tools.flatMap(t=>t.grants));
    const abilities=new Set(tools.filter(t=>t.weight).flatMap(t=>t.grants));
    if (!Object.values(sites).every(weight)) throw new Error('Invalid site weight');
    const rules=Object.entries(interactions).map(([key,r])=>{
      if (!key || !r.name || !weight(r.weight??1) || !Array.isArray(r.needs) ||
          !r.needs.length || !r.needs.every(valid) ||
          !r.match || typeof r.match!=='object' || Array.isArray(r.match) || !Object.values(r.match).every(v=>Array.isArray(v) && v.length))
        throw new Error('Invalid interaction '+key);
      for(const field of Object.keys(r.match)) if(!['kind','form','length','width','role','interior'].includes(field))
        throw new Error('Unknown match field '+field+' for '+key);
      for(const ability of r.needs.flat()) if(!known.has(ability)) throw new Error('Unknown ability '+ability+' for '+key);
      const needs=r.needs.filter(group=>group.every(k=>abilities.has(k)));
      return {weight:1,...r,key,needs};
    });
    return {tools,rules,sites};
  }

  // Only surface interactions inform earlier construction. Inventory
  // grants and placement weights remain authored in the same catalog.
  const matches=(match,site)=>Object.entries(match).every(([field,list])=>list.includes(site[field]));
  function diving(sizes) {
    const [density,,catalog]=settings(sizes);
    const t=catalog.diving;
    if(!density || !t || !Object.values(catalog.items).some(a=>a.weight && a.grants.includes(t.ability))) return null;
    if(!Number.isSafeInteger(t.capacity) || t.capacity<6) throw new RangeError('Invalid oxygen capacity');
    return t;
  }
  function construction(sizes) {
    const [density,complexity,catalog]=settings(sizes);
    if(!density) return [];
    const {rules,tools,sites}=compile(catalog);
    const obtainable=new Set(tools.filter(t=>t.weight && (t.homes?.surface??1)*(sites.surface??1)>0).flatMap(t=>t.grants));
    return rules.flatMap(({key,match,needs,weight})=>{
      const options=needs.filter(g=>g.every(k=>obtainable.has(k)));
      if(!options.length || !weight || match.kind && !match.kind.some(k=>
          ['stairs','opening','river','water','mountain'].includes(k))) return [];
      const scale=options.some(g=>g.length===1)?1:complexity**2;
      return [{key,match,weight:weight*density*scale,needs:options}];
    });
  }

  function propose(sites,protectedSites,rules,density,complexity,random,steps) {
    const gates=[];
    const graph=G.create({nodes:sites.map(site=>({id:site.id,type:'route',site}))});
    const productions=rules.map(({name,key,weight,match,needs})=>({
      at:'route',id:key,
      weight:(_,n)=>{
        if (!needs.length || protectedSites.has(n.id) ||
            !matches(match,n.site) || n.site.request && n.site.request!==key) return 0;
        const extra=Math.min(...needs.map(group=>group.length))-1;
        return density*(n.site.bias??1)*weight*(extra ? complexity**2 : 1);
      },
      replace:(_,n)=>({nodes:[{...n,type:'obstacle',key,needs}]}),
      commit(_,n) {gates.push({...n.site,key,name,needs});}
    }));
    productions.push({id:'free',at:'route',weight:(_,n)=>n.site.request&&!protectedSites.has(n.id)?0:2,replace:(_,n)=>({nodes:[{...n,type:'open'}]})});
    G.rewrite(graph,productions,{steps,random,singleDraw:true,
      describe(_,n,rule,s) {if(protectedSites.has(n.id)) s.indicator('reserved','Return path');}});
    return gates;
  }

  function plan({graph,slots,sites,anchors=[],transitions=[]},sizes,random,steps=engine.Steps.idle) {
    const [density,complexity,catalog]=settings(sizes);
    if (![density,complexity].every(n=>Number.isFinite(n)&&n>=0&&n<=3)) throw new RangeError('Invalid item settings');
    const defs=compile(catalog);
    const enabled=new Set(defs.tools.filter(t=>density && t.weight).flatMap(t=>t.grants));
    const base=routes.explore(graph,[],new Set());
    // An ability may create a new physical connection independently of
    // generated obstacles. Keep these requirements intrinsic to the move.
    function usable(list) {
      return list.flatMap(e=>{
        if(!e.needs) return [e];
        const needs=e.needs.filter(clause=>clause.every(k=>enabled.has(k)));
        return needs.length?[{...e,needs}]:[];
      });
    }
    graph={...graph,edges:usable(graph.edges)};
    transitions=usable(transitions);
    const visible=new Set([...graph.edges,...transitions].map(e=>e.anchor));
    anchors=anchors.filter(a=>visible.has(a.id));
    const baseline=routes.explore(graph,[],enabled);
    const safety=steps.value('returns',()=>routes.protect(graph));
    graph=safety.graph;
    if(graph.exposure) graph=steps.run('climate-access',()=>
      (node?require('./exposure.js'):Exposure).apply(graph,safety.returns,steps));
    if (routes.explore(graph,[],enabled).size!==baseline.size)
      throw new Error('A drop has no independent way back');
    const reachableSites=new Set(graph.edges.filter(e=>baseline.has(e.from) && baseline.has(e.to) &&
      (e.requires==null || baseline.has(e.requires))).map(e=>e.site));
    let gates=steps.run('interactions',()=>propose(sites.filter(s=>reachableSites.has(s.id)),
      safety.reserved,defs.rules,density,complexity,random,steps));
    const used=new Map(),abilities=new Set(),arrival=new Map(),pickups=[];
    const bySite=new Map();
    for(const e of graph.edges) {
      if (!bySite.has(e.site)) bySite.set(e.site,[]);
      bySite.get(e.site).push(e);
    }

    // Bind rewards only to the current reachable side of the frontier.
    // Recompute after each edit, including visits unlocked by parallel routes.
    steps.run('discoveries',()=>{
      while(true) {
        const seen=routes.explore(graph,gates,abilities);
        if (seen.size===baseline.size) break;
        for(const i of seen) if(!arrival.has(i)) arrival.set(i,pickups.length);
        const frontier=gates.filter(g=>!routes.allows(g.needs,abilities) &&
          bySite.get(g.id).some(e=>(!e.requires || seen.has(e.requires)) &&
          (seen.has(e.from) && !seen.has(e.to) || !e.oneWay && seen.has(e.to) && !seen.has(e.from))));
        for(const e of graph.edges) if(e.needs && baseline.has(e.to) && baseline.has(e.from) &&
          (e.requires==null || seen.has(e.requires)) && !routes.allows(e.needs,abilities) &&
          ((seen.has(e.from) && !seen.has(e.to)) || (!e.oneWay && seen.has(e.to) && !seen.has(e.from))))
          frontier.push({id:'intrinsic:'+e.id,needs:e.needs,intrinsic:true});
        if (!frontier.length) throw new Error('Missing discovery frontier');
        const available=new Map();
        for(const slot of slots) if(seen.has(slot.node) && !used.get(slot.node)?.has(slot) && !available.has(slot.node))
          available.set(slot.node,slot);
        // A provider can advance several branches or satisfy just one part
        // of a conjunction. Rare multi-use items compete by catalog weight.
        const candidates=defs.tools.filter(t=>t.weight && !t.grants.every(k=>abilities.has(k)));
        const root=G.create({
          nodes:[{id:0,type:'discovery'},...frontier.map(g=>({id:'route:'+g.id,type:'obstacle',gate:g})),
            ...Array.from(available.keys(),id=>({id:'place:'+id,type:'location',node:id}))],
          edges:frontier.map(g=>({id:g.id,type:'blocked',from:0,to:'route:'+g.id}))
        });
        const rules=candidates.map(t=>{
          const targets=root.links(0,'blocked').filter(e=>root.node(e.to).gate.needs.some(
            group=>group.some(k=>!abilities.has(k) && t.grants.includes(k))));
          const options=targets.flatMap(e=>root.node(e.to).gate.needs.map(group=>group.filter(k=>!abilities.has(k))))
            .filter(keys=>keys.some(k=>t.grants.includes(k)));
          const benefit=options.reduce((sum,keys)=>sum+1/keys.length,0);
          const bindings=Array.from(available.values(),slot=>{
            const age=pickups.length-arrival.get(slot.node);
            const affinity=(defs.sites[slot.kind]??1)*(t.homes?.[slot.kind]??1);
            const crowding=1+(used.get(slot.node)?.size??0);
            return {slot,weight:affinity/(crowding**2*(1+age)**(complexity*2))};
          });
          const sum=bindings.reduce((s,b)=>s+b.weight,0);
          return {at:'discovery',id:t.id,match:()=>sum && benefit?bindings:[],
            weight:(_,n,b)=>t.weight*Math.sqrt(benefit)*b.weight/sum,
            replace:(g,n,b)=>({
              nodes:[{id:n.id,type:'pickup',item:t.id,slot:b.slot}],
              dropEdges:g.links(n.id,'blocked').map(e=>e.id),
              edges:[{id:'placed',type:'found-at',from:n.id,to:'place:'+b.slot.node},
                ...targets.map(e=>({...e,type:'contributes'}))]
            }),
            commit(_,n,{slot}) {
              if(!used.has(slot.node)) used.set(slot.node,new Set());
              used.get(slot.node).add(slot);
              for(const key of t.grants) abilities.add(key);
              pickups.push({...slot,id:t.id,name:t.name,grants:t.grants,color:t.color});
              steps.indicator('location',slot.node);
            }};
        });
        const count=G.rewrite(root,rules,{steps,random,singleDraw:true,
          describe(){steps.snapshot('frontier',()=>frontier);}});
        if (!count) {
          // No legal site on this side. Relax only one proposal, then
          // search again with the newly accessible locations.
          const relax=frontier.filter(g=>!g.intrinsic);
          if(!relax.length) {
            // A temperature cut may isolate every legal pickup location.
            // Reopen one complete scope, retaining all physical gate needs.
            const weather=graph.exposure;
            if(weather) {
              const area=graph.edges.flatMap(e=>seen.has(e.from)?[e.to]:!e.oneWay && seen.has(e.to)?[e.from]:[])
                .find(i=>!seen.has(i) && weather.owner[i] &&
                  !abilities.has(weather.zones[weather.owner[i]-1].ability));
              if(area!=null) {
                const omitted=weather.owner[area];
                const owner=Object.fromEntries(Object.entries(weather.owner).filter(([,id])=>id!==omitted));
                graph=steps.run('release-climate',()=>(node?require('./exposure.js'):Exposure)
                  .apply({...safety.graph,exposure:{...weather,owner}},[],steps));
                continue;
              }
            }
            // A movement item cannot be supplied on this side. Decline
            // this optional expansion, preserving every original area.
            const possible=routes.explore(graph,[],abilities);
            const before=baseline.size;
            for(const a of baseline) if(!possible.has(a) && !base.has(a)) baseline.delete(a);
            if(before===baseline.size)
              throw new Error('No eligible location for required equipment');
            gates=gates.filter(g=>bySite.get(g.id).some(e=>baseline.has(e.from)&&baseline.has(e.to)));
            steps.run('unavailable',()=>steps.reject('No legal pickup before the move'));
            continue;
          }
          const skip=relax[Math.floor(random()*relax.length)];
          steps.run('release',()=>{
            steps.indicator('route',skip.id);
            steps.reject('No reachable pickup site for a provider');
            gates=gates.filter(g=>g!==skip);
          });
        }
      }
    });
    // Retain secondary uses of acquired abilities, discard speculative
    // barriers and rewards made unnecessary by alternate routes.
    gates=gates.filter(g=>routes.allows(g.needs,abilities));
    steps.run('prune',()=>{
      // Removing an optional obstacle can make another item redundant.
      // Test again only when a route actually changed.
      let before;
      do {
        before=gates.length;
        for(let i=pickups.length-1;i>=0;i--) {
          const rest=pickups.filter((p,j)=>j!==i);
          if(routes.solve(graph,gates,rest).seen.size===baseline.size) pickups.splice(i,1);
        }
        const kept=new Set(pickups.flatMap(p=>p.grants));
        gates=gates.filter(g=>routes.allows(g.needs,kept));
      } while(gates.length<before);
    });
    // Keep an optional tool when it adds an actual alternative crossing
    // or a measured walking shortcut. A shortcut can be useful even when
    // both ends already belong to the same walking area.
    steps.run('shortcuts',()=>{
      const tools=defs.tools.filter(t=>density && t.weight && !pickups.some(p=>p.id===t.id));
      for(const t of tools) {
        const held=new Set(pickups.flatMap(p=>p.grants)),withTool=new Set([...held,...t.grants]);
        const gains=graph.edges.filter(e=>e.action && e.needs && baseline.has(e.from) && baseline.has(e.to) &&
          !routes.allows(e.needs,held) && routes.allows(e.needs,withTool));
        if(!gains.length) continue;
        const places=slots.filter(p=>baseline.has(p.node) && !pickups.some(q=>q.node===p.node && q.tile===p.tile));
        const root=G.create({nodes:[{id:0,type:'benefit'}]});
        const weight=p=>(defs.sites[p.kind]??1)*(t.homes?.[p.kind]??1);
        const total=places.reduce((n,p)=>n+weight(p),0);
        G.rewrite(root,[
          {id:t.id,at:'benefit',match:()=>total?places:[],
            weight:(_,n,p)=>t.weight*density*Math.sqrt(gains.length)*weight(p)/total,
            replace:(_,n,p)=>({nodes:[{id:0,type:'reward',slot:p,item:t.id}]}),
            commit:(_,n,p)=>pickups.push({...p,id:t.id,name:t.name,grants:t.grants,color:t.color,
              optional:true,benefit:gains.length})},
          {id:'Leave',at:'benefit',weight:0.5,replace:()=>({nodes:[{id:0,type:'unused'}]})}
        ],{steps,random,singleDraw:true});
      }
    });
    return steps.run('verify',()=>{
      const {waves,seen,inventory,open}=routes.solve(graph,gates,pickups);
      for(const p of pickups) {
        const without=routes.solve(graph,gates,pickups.filter(q=>q!==p));
        p.dependents=pickups.filter(q=>q!==p && !without.inventory.has(q.id)).map(q=>q.id);
        p.access=seen.size-without.seen.size;
        if(!p.access && !p.optional) throw new Error('Redundant pickup '+p.id);
      }
      if (seen.size!==baseline.size || inventory.size!==pickups.length || open.size!==gates.length)
        throw new Error('Item progression is incomplete');
      steps.indicator('items',pickups.length);
      steps.indicator('obstacles',gates.length);
      steps.indicator('rounds',waves.length-1);
      return steps.output('plan',{graph,pickups,gates,waves,anchors,transitions});
    });
  }

  const step={id:'items',needs:['map','objects','interiors'],
    preview:{title:'Items',renderer:'items',inputs:['interiors']},key:c=>settings(c.sizes),
    run({config,inputs,steps}) {
      const {objects,progression}=inputs.objects,{interiors,actual}=inputs.interiors;
      const random=engine.Rng(config.seed+214351).f;
      if (!progression?.start || !actual) return {itemPlan:null};
      const capacity=Object.keys((config.sizes.itemCatalog??defaults).items).length;
      const [density,,catalog,actionCatalog]=settings(config.sizes);
      const exposure=Object.entries(catalog.exposure).flatMap(([id,t])=>{
        if(![t.band,t.region,t.subregion,t.weight].every(v=>Number.isFinite(v)&&v>=0) ||
          !t.band || ![0,1].includes(t.extreme) || !t.ability) throw new Error('Invalid exposure '+id);
        const possible=Object.values(catalog.items).some(a=>a.weight && a.grants.includes(t.ability));
        return possible && density && t.weight?[{...t,id,weight:t.weight*density}]:[];
      });
      if(config.sizes.actionCatalog) {
        const keys=new Set(Object.values((config.sizes.itemCatalog??defaults).items).flatMap(t=>t.grants));
        for(const a of Object.values(actionCatalog.actions)) for(const key of (a.needs??[]).flat())
          if(!keys.has(key)) throw new Error('Unknown action ability '+key);
      }
      const survey=steps.value('routes',()=>routes.survey(inputs.map,objects,interiors,actual,progression.start,random,
        capacity,inputs.interiors.walking,progression,{...config.sizes,actionCatalog,exposure},steps));
      const zones=node?require('./gameplay-regions.js'):GameplayRegions;
      const owner=new Map();
      for(const inner of progression.innerAreas??[]) for(const id of inner.areas) owner.set(id,inner.id);
      const internal=new Set(actual.edges.filter(e=>owner.has(e.from) && owner.get(e.from)===owner.get(e.to)).map(e=>e.id));
      for(const s of survey.sites) {
        const routine=internal.has(s.id) && !s.request;
        s.bias=zones.bias(inputs.objects.gameplay,...s.points[0],'equipment')*(routine?.035:1);
      }
      const itemPlan=plan(survey,config.sizes,random,steps);
      const itemRuns=survey.runs;
      steps.result('items',()=>({itemPlan,itemRuns}),'interiors');
      return {itemPlan:steps.output('itemPlan',itemPlan),itemRuns};
    }};
  return {step,plan,compile,construction,diving,matches};
})();
if (typeof module!=='undefined') module.exports=WorldItems;
