'use strict';
// Potential crossings are grouped by their endpoints. No terrain changes
// are made by this pass. The grammar still has to claim a legal footprint.
const RouteDemand=(()=>{
  const Core=typeof module==='undefined'?BuilderCore:require('./rust-core.js');
  const key=(a,b)=>a<b?a+':'+b:b+':'+a;
  function survey(ctx,walk) {
    const {areas,area}=walk,root=Int32Array.from({length:areas.length+1},(_,i)=>i);
    const mass=new Float64Array(root.length),interest=new Float64Array(root.length);
    function find(i) {
      while(root[i]!==i) i=root[i]=root[root[i]];
      return i;
    }
    function join(a,b) {
      a=find(a);b=find(b);
      if (a!==b) root[Math.max(a,b)]=Math.min(a,b);
    }
    for (const o of ctx.objects) {
      if(o.buildings || o.door) interest[area(o.buildings?[o.x,o.y]:o.ports[0])]+=o.buildings?Math.sqrt(o.buildings.length):1;
      else if(o.ports && o.kind!=='dock') join(area(o.ports[0]),area(o.ports[1]));
    }
    const pairs=new Map();
    for(const {from:a,to:b,index} of walk.offers) if(a && b && a!==b) {
      const k=key(a,b);
      if(!pairs.has(k)) pairs.set(k,{a,b,indices:[]});
      pairs.get(k).indices.push(index);
      join(a,b);
    }
    let peak=0;
    for(const a of areas) peak=Math.max(peak,mass[find(a.id)]+=a.size+interest[a.id]*64);
    return {pairs,interest,component:find,reach:i=>mass[find(i)]/(peak||1)};
  }
  // Tentative claims belong to the search, never to the live map. If all
  // placements for a later edge collide, jump back to a conflicting choice
  // and try its next footprint. Unrelated corridors need no reroll.
  function fitRoutes(tasks,steps) {
    const blocked=new Map(),frames=[];
    let i=0,revisions=0;
    while(i<tasks.length) {
      const t=tasks[i];
      const frame=frames[i]??={next:0,conflicts:new Set()};
      let found=false;
      while(frame.next<t.options.length) {
        const option=t.options[frame.next++];
        let ok=true;
        for(const cell of option.claim) {
          const earlier=blocked.get(cell);
          if(earlier!=null) {frame.conflicts.add(earlier);ok=false;}
        }
        if(!ok) continue;
        t.chosen=option;
        for(const cell of option.claim) blocked.set(cell,i);
        found=true;
        break;
      }
      if(found) {i++;continue;}
      let retry=-1;
      for(const k of frame.conflicts) if(k>retry) retry=k;
      if(retry<0) {
        steps.indicator('revisions',revisions);
        return t;
      }
      revisions++;
      for(const k of frame.conflicts) if(k!==retry) frames[retry].conflicts.add(k);
      for(let j=retry;j<i;j++) for(const cell of tasks[j].chosen.claim) blocked.delete(cell);
      steps.run('revise',()=>{
        steps.indicator('blocked',t.b);
        steps.indicator('reconsider',tasks[retry].b);
        steps.reject('Later landing needs this footprint');
      });
      frames.length=retry+1;
      i=retry;
    }
    steps.indicator('revisions',revisions);
    return null;
  }

  // Estimate demand beyond each bottleneck by propagating the value of
  // destinations back through a shortest-path forest. Local alternatives
  // compete by cost, room on the banks, scarcity and regional tendencies.
  function expand(ctx,network,fits,place) {
    const {walk,TD,seed,steps,options}=ctx;
    const {areas,candidates,routes,demand}=walk;
    const {interest,pairs}=demand;
    const at=i=>candidates[i];
    const factor=o=>options[o.kind==='stairs'?'stairs':o.kind+'s'];
    const chance=(o,s)=>TD.hash2(o.x,o.y,seed+19089+s+o.f);
    function choices(pair) {
      const list=[];
      for(const i of pair.indices) {
        const o=at(i);
        if(walk.tried.has(i) || !factor(o) || !fits(o) || walk.conflicts(o)) continue;
        const wall=o.kind!=='bridge';
        const preference=o.kind==='opening'?(o.width===1?.035:o.width===2?2:1.55):o.kind==='stairs'?.65:1;
        const regional=(ctx.bias?.(o.x,o.y,'crossings')??1)*(wall?(ctx.bias?.(o.x,o.y,'vertical')??1):1);
        const metric=network.measure(o);
        const weight=factor(o)*preference*regional*metric.weight;
        if(weight>0) list.push({i,weight,span:metric.span});
      }
      return list;
    }
    const links=[];
    for(const pair of pairs.values()) {
      // The tree chooses a corridor. The site draw then chooses between
      // its feasible footprints, accounting for earlier landings.
      let cost=Infinity;
      for(const i of pair.indices) {
        const o=at(i);
        if(walk.tried.has(i) || !factor(o) || !fits(o) || walk.conflicts(o)) continue;
        const span=o.length*(o.f&1?Math.SQRT2:1);
        const price=o.kind==='bridge'?1+(span/6)**2:1;
        const [u,v]=o.ports;
        const affinity=(ctx.bias?.(...u,'crossings')??1)*(ctx.bias?.(...v,'crossings')??1);
        cost=Math.min(cost,price/(Math.sqrt(factor(o))*Math.sqrt(affinity)));
      }
      if(Number.isFinite(cost)) links.push({a:pair.a,b:pair.b,cost:cost*(.8+.4*TD.hash2(pair.a,pair.b,seed+5270))});
    }
    // A competing site can consume a landing. Re-plan while another
    // feasible route to a requested target exists.
    const rejected=new Set(),goals=ctx.progression.targets;
    const requests=new Set(goals.map(g=>g.area));
    let stalled=false;
    do {
      const roots=areas.filter(a=>routes.depth[a.id]>=0).map(a=>a.id);
      const {order,parent}=Core.expansion(areas.length+1,roots,
        links.filter(e=>!rejected.has(key(e.a,e.b))));
      const value=new Map();
      // A lone seed needs somewhere to go even if every nearby landing
      // is small. Prefer a path into the larger connected terrain.
      const exits=order.filter(i=>routes.depth[i]<0);
      if(!exits.length) break;
      if(order.length-exits.length===1 && !exits.some(i=>requests.has(i))) {
        const best=exits.reduce((a,b)=>areas[a-1].size>areas[b-1].size?a:b);
        requests.add(best);goals.push({area:best,escape:true});
      }
      for(let j=order.length-1;j>=0;j--) {
        const b=order[j],a=parent[b];
        if(a<0) continue;
        const v=(value.get(b)||0)+(requests.has(b)?areas[b-1].size+interest[b]*100:0);
        if(v) {value.set(b,v);value.set(a,(value.get(a)||0)+v);}
      }
      stalled=false;
      // Choose a desired interaction at a meaningful threshold. Work
      // backwards from the goal to compatible crossing kinds and widths.
      const tasks=[];
      for(const b of exits) {
        if(!value.has(b)) continue;
        const a=parent[b],pair=pairs.get(key(a,b));
        const options=choices(pair),count=new Map();
        const matches=typeof module==='undefined'?WorldItems.matches:require('./items.js').matches;
        const boundary=walk.inner[a]!==walk.inner[b];
        const available=new Map();
        for(const c of options) {
          const o=at(c.i);
          count.set(o.kind,(count.get(o.kind)||0)+1);
          const tiles=[...o.tiles,...o.clearance];
          if(o.kind!=='bridge') for(let j=0;j<o.length;j++) {
            const y=o.y+j*TD.DIRS[o.f][1];
            tiles.push([o.x-1,y],[o.x+o.width,y]);
          }
          c.claim=tiles.map(([x,y])=>y*ctx.width+x);
          c.rules=[];
          if(boundary) for(const rule of ctx.construction) if(matches(rule.match,
            {kind:o.variant||o.kind,form:o.kind,width:o.width,length:o.length})) {
            c.rules.push(rule.key);
            available.set(rule.key,rule.weight);
          }
        }
        const total=[...available.values()].reduce((s,w)=>s+w,0);
        const trait=ctx.gameplay?.zones[ctx.progression.innerAreas[walk.inner[b]-1].zone-1]?.traits.equipment??1;
        let ticket=TD.hash2(a,b,seed+12907)*(total+2/trait),request;
        for(const [k,w] of available) if((ticket-=w)<0) {request=k;break;}
        for(const c of options) {
          const o=at(c.i),jitter=chance(o,({stairs:1,opening:30,bridge:60})[o.kind]+o.width*100);
          c.rank=-Math.log1p(-jitter)*Math.sqrt(count.get(o.kind))/c.weight;
          if(request && c.rules.includes(request)) c.request=request;
        }
        options.sort((x,y)=>Number(!!y.request)-Number(!!x.request) || x.rank-y.rank);
        tasks.push({a,b,options,request,demand:value.get(b)});
      }
      const invalid=steps.run('fit-routes',()=>fitRoutes(tasks,steps));
      if(invalid) {
        rejected.add(key(invalid.a,invalid.b));
        steps.run('reroute',()=>{
          steps.indicator('from',invalid.a);steps.indicator('to',invalid.b);
          steps.reject('Incompatible approaches. Recompute the route forest');
        });
        stalled=true;
        continue;
      }
      // Only a consistent route forest can modify the world. Install in
      // forward order so each new span extends a reachable bank.
      for(const {a,b,options,demand,request,chosen} of tasks) {
        if(routes.depth[b]>=0) continue;
        const pick=steps.run('connection',()=>{
          steps.indicator('from',a);steps.indicator('to',b);steps.indicator('demand',demand);
          steps.indicator('innerArea',walk.inner[b]);
          steps.snapshot('alternatives',()=>options);
          if(request) steps.indicator('requestedInteraction',request);
          if(chosen.request) at(chosen.i).request=chosen.request;
          else if(request) steps.indicator('revision','Use a different approach');
          return routes.depth[a]>=0 && place(chosen.i,demand);
        });
        if(!pick){rejected.add(key(a,b));stalled=true;break;}
      }
    } while(stalled);
    steps.indicator('requested',goals.length);
    steps.indicator('reached',goals.filter(t=>routes.depth[t.area]>=0).length);
  }
  return {survey,expand,fitRoutes};
})();
if(typeof module!=='undefined') module.exports=RouteDemand;
