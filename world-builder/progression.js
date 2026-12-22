'use strict';

// Three distinct sets of edges. Survey offers never enter the travel
// search. Intent edges are checked against freshly resolved ports on build.
const Progression=(()=>{
  const node=typeof module!=='undefined';
  const C=()=>node ? require('./connectivity.js') : Connectivity;
  const point=(width,cells)=>([x,y])=>cells[y*width+x];
  function surface(o,area) {
    if (o.voyage) return {id:'surface:'+o.id,from:area(o.ports[0]),to:area(o.voyage.land),
      object:o.id,kind:'voyage',peer:o.voyage.peer};
    if (!['bridge','stairs','opening'].includes(o.kind)) return;
    const [from,to]=o.ports.map(area);
    if (from && to) return {id:'surface:'+o.id,from,to,object:o.id,kind:o.kind==='bridge'?o.variant:o.kind};
  }
  function passage(id,a,b) {
    if (a.mode==='drop') return {id,from:a.area,to:b.area,oneWay:true,kind:'passage'};
    if (b.mode==='drop') return {id,from:b.area,to:a.area,oneWay:true,kind:'passage'};
    return {id,from:a.area,to:b.area,kind:'passage'};
  }
  // Breadth first from one spawn. Each predecessor references the exact
  // built route, so two bridges between the same banks remain distinct.
  function network(n,start) {
    const adj=Array.from({length:n+1},()=>[]),depth=new Int32Array(n+1).fill(-1);
    const previous=[],edges=[];
    const root=start?.area;
    if (root) depth[root]=0;
    function relax(queue) {
      for (const a of queue) for (const [b,e] of adj[a]) {
        if (depth[b]>=0 && depth[b]<=depth[a]+1) continue;
        depth[b]=depth[a]+1;
        previous[b]=[a,e];
        queue.push(b);
      }
    }
    function add(e) {
      edges.push(e);
      adj[e.from].push([e.to,e]);
      if (!e.oneWay) adj[e.to].push([e.from,e]);
      relax([e.from,e.to].filter(i=>depth[i]>=0));
    }
    function path(i) {
      const result=[];
      while (previous[i]) {
        const [from,e]=previous[i];
        result.push({route:e.id,from,to:i,kind:e.kind,requires:e.requires});
        i=from;
      }
      return result.reverse();
    }
    function distance(a,b,exclude) {
      const seen=new Map([[a,0]]);
      for (const [i,d] of seen) {
        if (i===b) return d;
        for (const [j,e] of adj[i]) if (e.id!==exclude && !seen.has(j)) seen.set(j,d+1);
      }
      return Infinity;
    }
    return {edges,depth,adj,path,add,distance};
  }

  function startPoint(ctx) {
    const {steps,seed,TD,width,objects,walk:{cells,masks,areas,offers},world:{Grammar}}=ctx;
    if(ctx.origin) {
      const {x,y}=ctx.origin,i=y*width+x;
      if(cells[i] && masks[i]===15) {
        const town=objects.find(o=>o.buildings && !o.abandoned && o.x===x && o.y===y);
        steps.indicator('retained',true);
        return steps.output('start',{x,y,area:cells[i],...(town?{settlement:town.id}:{})});
      }
    }
    const candidates=[],rooms=new Map(),towns=[];
    const offerCount=new Uint32Array(areas.length+1);
    for (const e of offers) if (e.to && e.from!==e.to) {offerCount[e.from]++;offerCount[e.to]++;}
    function candidate(i,town) {
      const area=cells[i];
      if (!area || masks[i]!==15) return;
      const reach=ctx.walk.demand.reach(area);
      const weight=Math.sqrt(areas[area-1].size)*(1+Math.log1p(offerCount[area]))*reach**2;
      const site={x:i%width,y:Math.floor(i/width),area,weight};
      if (town) towns.push({...site,settlement:town.id});
      else candidates.push(site);
    }
    for (const o of objects) if (o.buildings && !o.abandoned) candidate(o.y*width+o.x,o);
    // Reservoir sample one unobstructed start per component.
    const rng=TD.Rng(seed+17333);
    for (let i=0;i<cells.length;i++) if (masks[i]===15) {
      const a=cells[i],r=rooms.get(a);
      if (!r) rooms.set(a,{i,count:1});
      else if (rng.f()*++r.count<1) r.i=i;
    }
    for (const {i} of rooms.values()) candidate(i);
    if (!candidates.length) {steps.reject('No full dry tile');return null;}
    const g=Grammar.create({nodes:[{id:'spawn',type:'origin'}]});
    const rules=[['Settlement',towns,9],['Open',candidates,1]].map(([id,list,bias])=>{
      const total=list.reduce((sum,c)=>sum+c.weight,0);
      return {id,at:'origin',match:()=>list,weight:(_,n,c)=>bias*c.weight/total*ctx.walk.demand.reach(c.area)**2,
        replace:(_,n,c)=>({nodes:[{...n,...c,type:'start'}]})};
    });
    steps.snapshot('candidates',()=>({towns,candidates}));
    Grammar.rewrite(g,rules,{steps,singleDraw:true,random:rng.f});
    const {id,type,weight,...start}=g.node('spawn');
    steps.mark('start',start);
    steps.indicator('area',start.area);
    return steps.output('start',start);
  }

  function plan(ctx) {
    const {steps,width,height,objects,options}=ctx;
    const survey=node?require('./crossings.js'):surveyCrossings;
    const walk=ctx.walk=steps.run('potential',()=>{
      const {levels,masks}=steps.value('floors',()=>C().floors({...ctx,objects:objects.filter(o=>o.buildings||o.door)}));
      const {areas,cells}=steps.value('partition',()=>C().partition(width,height,levels,masks));
      const area=point(width,cells);
      const candidates=steps.value('proposals',()=>survey(ctx,null,{area}));
      const offers=candidates.map((o,index)=>({index,kind:o.kind,from:area(o.ports[0]),to:o.kind==='dock'?0:area(o.ports[1]),ports:o.ports}));
      for (const site of ctx.entrances) site.area=area(site.front);
      steps.output('offers',offers);
      steps.result('ownership',()=>({cols:width,rows:height,pitch:1,owners:cells,masks}));
      return {cells,areas,masks,area,candidates,offers};
    });
    walk.demand=steps.run('network',()=>(node?require('./route-demand.js'):RouteDemand).survey(ctx,walk));
    ctx.potential={
      areas:walk.areas.map(({id,size,tier})=>({id,size,tier})),edges:walk.offers,
      entrances:ctx.entrances.map(({area,front,form})=>({area,front,form})),
      settlements:objects.filter(o=>o.buildings).map(o=>({id:o.id,area:walk.area([o.x,o.y]),abandoned:o.abandoned}))
    };
    const start=steps.run('start',()=>startPoint(ctx));
    ctx.progression={start,branches:[],dungeons:[]};
    walk.routes=network(walk.areas.length,start);
    walk.protected=new Set();
    walk.reserved=new Set();
    walk.conflicts=o=>[o.tiles,o.clearance||[]].some(group=>group.some(([x,y])=>walk.reserved.has(y*width+x)));
    for (const o of objects) {
      const edge=surface(o,walk.area);
      if (edge) walk.routes.add(edge);
    }
    if (start) walk.reserved.add(start.y*width+start.x);
    steps.run('inner-areas',()=>(node?require('./inner-areas.js'):InnerAreas).plan(ctx));
    steps.run('exploration',()=> (node?require('./crossing-grammar.js'):planCrossings)(ctx,true));
    if (start && options.dungeons) steps.run('purposes',()=>purposes(ctx));
    else steps.skip('purposes',start?'Dungeons disabled':'No start');
    steps.output('intent',ctx.progression);
  }

  // A new edge must not reduce the price of an established destination
  // or route around a required barrier. Both endpoints can be new.
  function bypass(walk,a,b) {
    const {routes:{depth,path},protected:locks}=walk;
    if (a===b || !b || depth[a]<0 || depth[b]<0) return false;
    if (Math.abs(depth[a]-depth[b])>1) return true;
    if (!locks.size) return false;
    const side=new Set(path(a).map(h=>h.route));
    for (const {route} of path(b)) if (locks.has(route) && !side.delete(route)) return true;
    return [...side].some(id=>locks.has(id));
  }

  function purposes(ctx) {
    const {steps,walk,world:{Grammar},entrances,TD,seed,width,options,objects,progression}=ctx;
    const {routes,area}=walk, {depth,path}=routes;
    const g=Grammar.create({nodes:entrances.map((s,id)=>({id,type:'opportunity',area:s.area,form:s.form,front:s.front}))});
    const used=new Map(),nearby=new Map(),regions=new Map();
    const demand=region=>options.dungeons/(1+(used.get(region)||0)*1200/(regions.get(region)||1));
    for (const s of entrances) regions.set(s.o.region,(regions.get(s.o.region)||0)+(s.form==='shaft'?260:40));
    const key=(x,y)=>Math.floor(x/64)+','+Math.floor(y/64);
    const anchors=new Map();
    for (const o of objects) if ((o.buildings && !o.abandoned) || o.door) {
      const a=area(o.buildings?[o.x,o.y]:o.ports[0]);
      if (!anchors.has(a)) anchors.set(a,[]);
      anchors.get(a).push(o);
    }
    const order=entrances.map((s,id)=>{
      const [x,y]=s.front;
      const bucket=key(x,y);
      if (!nearby.has(bucket)) nearby.set(bucket,[]);
      nearby.get(bucket).push(id);
      return {id,rank:TD.hash2(x,y,seed+9872)};
    }).sort((a,b)=>a.rank-b.rank);
    const legal=s=>s.area && (s.building!=null || (ctx.canReserve(s.o) && !walk.conflicts(s.o)));
    const chosen=ctx.complexes=[];
    function partners(s) {
      const [x,y]=s.front,result=[];
      for (let i=-64;i<=64;i+=64) for (let j=-64;j<=64;j+=64)
        for (const id of nearby.get(key(x+i,y+j))||[]) {
          const t=entrances[id],a=s.area,b=t.area;
          if (a===b || g.node(id).type==='gate' || !legal(t)) continue;
          const distance=Math.hypot(t.front[0]-x,t.front[1]-y);
          if (distance<6 || distance>=64) continue;
          const remote=depth[b]<0;
          if (!remote && (depth[b]<depth[a] || bypass(walk,a,b) || routes.distance(a,b)<3)) continue;
          const requested=remote && ctx.progression.targets?.some(g=>g.area===b);
          const gain=remote?1+Math.log1p(walk.demand.interest[b]):Math.min(3,routes.distance(a,b)/3);
          const weight=gain*(requested?5:1)*(1-distance/64)*(1-Math.exp(-walk.areas[b-1].size/85))*
            (t.form==='house'?.12:t.form==='wall'?.18:1)*demand(t.o.region);
          result.push({id,role:remote?'passage':'shortcut',weight});
        }
      return result;
    }
    for (const {id} of order) {
      const s=entrances[id];
      if (g.node(id).type==='gate') continue;
      steps.run('candidate',()=>{
        const a=s.area,d=depth[a];
        steps.indicator('area',a);
        steps.indicator('form',s.form);
        steps.indicator('x',s.front[0]);
        steps.indicator('y',s.front[1]);
        steps.indicator('distance',d);
        if (!legal(s)) return steps.reject('Blocked entrance or approach');
        if (d<0) return steps.reject('No route from start. Eligible as a passage exit');
        const hurdles=path(a).map(h=>({...h,rise:walk.areas[h.to-1].tier-walk.areas[h.from-1].tier}));
        const inner=walk.inner[a];
        const destination=progression.innerAreas[inner-1];
        const approach=hurdles.filter(h=>walk.inner[h.from]!==walk.inner[h.to]);
        steps.indicator('innerArea',inner);
        steps.indicator('thresholds',approach.length);
        const other=partners(s);
        const anchor=anchors.get(a)?.reduce((best,o)=>{
          const distance=Math.hypot(s.front[0]-o.x,s.front[1]-o.y);
          return !best || best.distance>distance ? {object:o.id,distance}:best;
        },null);
        const requiredPath=hurdles.filter(h=>!Number.isFinite(routes.distance(h.from,h.to,h.route)));
        const blocked=requiredPath.length>0;
        const host=ctx.map.regions[s.o.region];
        const focus=destination.focus.area===a;
        const affinity=(focus && destination.focus.reason==='summit'?1.7:1)*(host?.kind==='peak' || host?.kind==='hills'?1.5:1)*(ctx.bias?.(...s.front,'vertical')??1);
        const remote=hurdles.some(h=>['water','mountain','passage','voyage'].includes(h.kind));
        const secret=s.form!=='shaft',degree=new Set(routes.adj[a].map(([b])=>b)).size;
        const odds={
          progression:blocked?Math.min(4,(approach.length+Math.sqrt(d-approach.length))*.85)*affinity:0,regional:d && degree<=1?1.4:0,
          side:anchor?1/(1+(anchor.distance/28)**2):0,hidden:secret?1.15:0,challenge:d>1 && degree<=2?.9:0,
          early:d?0:.14,remote:remote?1.1:0
        };
        const scale=demand(s.o.region)*(ctx.bias?.(...s.front,'dungeons')??1)*(s.form==='house'?.076:s.form==='wall'?.056:.21);
        steps.indicator('required',requiredPath.length);
        if (!blocked) steps.indicator('progressionExcluded','No unavoidable hurdle');
        if (!other.length) steps.indicator('passagesExcluded','No useful safe connection');
        const weights=Object.entries(odds).map(([role,weight])=>({role,weight:weight*scale}));
        for (const role of ['passage','shortcut']) {
          const group=other.filter(b=>b.role===role),sum=group.reduce((n,b)=>n+b.weight,0);
          for (const b of group) weights.push({...b,weight:scale*b.weight/(1+sum)*(role==='passage'?2.8:6)});
        }
        steps.indicator('demand',scale);
        steps.indicator('hurdles',hurdles.map(h=>h.kind).join(' → '));
        steps.snapshot('choices',()=>({weights,hurdles}));
        const rules=[...Object.keys(odds),'passage','shortcut'].map(role=>({
          id:role,at:'opportunity',match:()=>weights.filter(w=>w.role===role),weight:(_,n,w)=>w.weight,
          replace(_,n,w) {
            const gates=w.id==null?[id]:[id,w.id],complex=chosen.length,target='purpose:'+complex;
            return {nodes:[{id:target,type:role,complex,hurdles},...gates.map(k=>({...g.node(k),type:'gate'}))],
              edges:gates.map(k=>({id:k,from:k,to:target,type:'enters'}))};
          },
          commit(_,n,w,patch) {
            const gates=patch.edges.map(e=>entrances[e.from]);
            const complex=chosen.length;
            const required=requiredPath.filter(h=>
              (role!=='shortcut' || path(gates[1].area).some(p=>p.route===h.route))).map(h=>h.route);
            for (const lock of required) walk.protected.add(lock);
            for (const t of gates) {
              used.set(t.o.region,(used.get(t.o.region)||0)+1/gates.length);
              if (t.building==null) for (const [x,y] of [...t.o.tiles,...t.o.clearance]) walk.reserved.add(y*width+x);
              t.mode=t.form==='dive'?'swim':t.form==='wall'?'walk':'light';
            }
            let requires;
            if (gates.length===2) {
              if (role==='shortcut') chooseDrop(ctx,gates);
              const edge=passage('dungeon:'+complex,...gates);
              if (role==='passage') {
                const earlier=new Set([progression.start.area,a,...hurdles.map(h=>h.from)]);
                const branches=[];
                for (let i=1;i<depth.length;i++) if (depth[i]>0 && !earlier.has(i))
                  branches.push(i);
                const lock=Grammar.create({nodes:[{id:0,type:'passage-access'}]});
                Grammar.rewrite(lock,[
                  {id:'Open',at:'passage-access',weight:4,replace:()=>({nodes:[{id:0,type:'open'}]})},
                  {id:'Visit',at:'passage-access',match:()=>branches,
                    weight:(_,n,i)=>2/(branches.length*(1+Math.abs(d-depth[i]))),
                    replace:(_,n,i)=>({nodes:[{id:0,type:'locked',requires:i}]}),
                    commit:(_,n,i)=>{requires=i;edge.requires=i;steps.indicator('visitArea',i);}}
                ],{steps,singleDraw:true,random:()=>TD.hash2(...s.front,seed+9878)});
                walk.protected.add(edge.id);
              }
              routes.add(edge);
            }
            const goal={complex,role,requires,inner,thresholds:approach.map(h=>h.route),region:s.o.region,area:a,distance:d,hurdles,required,
              ...(role==='side'?{anchor:anchor.object}:{}),
              gates:gates.map(({front,area,form,mode})=>({front,area,form,mode}))};
            if(ctx.diving && options.waterDungeons) {
              const submerged=gates.some(t=>t.form==='dive');
              let water=0;
              for(const {front:[x,y]} of gates) for(let u=-8;u<=8;u++) for(let v=-8;v<=8;v++) {
                if(u*u+v*v>64) continue;
                const t=ctx.tile(x+u,y+v);
                if(t.wet && !t.river) water+=1/(1+Math.hypot(u,v));
              }
              const wet=water*options.waterDungeons/25;
              const environment=Grammar.create({nodes:[{id:complex,type:'environment'}]});
              Grammar.rewrite(environment,[
                {id:'Flood',at:'environment',weight:submerged?1:wet,
                  replace:(_,n)=>({nodes:[{...n,type:'flooded'}]}),commit(){goal.diving=ctx.diving;}},
                {id:'Dry',at:'environment',weight:submerged?0:1,replace:(_,n)=>({nodes:[{...n,type:'dry'}]})}
              ],{steps,singleDraw:true,random:()=>TD.hash2(...s.front,seed+53249)});
            }
            progression.dungeons.push(goal);
            chosen.push(gates);
            steps.indicator('distance',d);
            steps.indicator('route',hurdles.map(h=>h.kind+' → '+h.to).join(' · ') || 'Starting area');
            if (requires) steps.indicator('visitArea',requires);
            steps.output('purpose',goal);
          }
        }));
        rules.push({id:'Leave',at:'opportunity',weight:5,replace:(_,n)=>({nodes:[{...n,type:'available'}]})});
        Grammar.rewrite(g,rules,{steps,order:[id],singleDraw:true,random:()=>TD.hash2(...s.front,seed+9877),
          describe(_,n,r) {
            if (r.id==='Leave') steps.reject('Regional demand and vacancy draw');
            else steps.indicator('purpose',r.id);
          }});
      });
    }
    steps.output('dungeons',progression.dungeons);
  }

  // Draw a whole return assignment at once. A shortcut already has a
  // surface detour. A passage into a new component needs both ways open.
  function chooseDrop(ctx,gates) {
    const {steps,world:{Grammar},seed,TD}=ctx;
    const g=Grammar.create({nodes:[{id:0,type:'returns'}]});
    const choices=gates.filter(t=>t.mode==='light').sort((a,b)=>a.front[1]-b.front[1]||a.front[0]-b.front[0]);
    Grammar.rewrite(g,[
      {id:'Light',at:'returns',replace:()=>({nodes:[{id:0,type:'reversible'}]})},
      {id:'Drop',at:'returns',match:()=>choices,weight:2,
        replace:(_,n,t)=>({nodes:[{id:0,type:'directed',front:t.front}]}),
        commit:(_,n,t)=>{t.mode='drop';}}
    ],{steps,singleDraw:true,random:()=>TD.hash2(...choices[0].front,seed+9876)});
  }
  function realize(ctx) {
    const {steps,world,progression,walk}=ctx;
    for (const [complex,gates] of (ctx.complexes||[]).entries()) steps.run('entrances',()=>{
      const {role}=progression.dungeons[complex];
      steps.indicator('purpose',role);
      for (const t of gates) {
        const {o,building,mode}=t;
        const portal={complex,role,mode,diving:progression.dungeons[complex].diving,requires:progression.dungeons[complex].requires};
        if (building!=null) {
          o.buildings[building].portal=portal;
          steps.mark('house',{object:o.id,building});
        } else {
          o.portal=portal;
          const accepted=world.offer({type:'entrance',x:o.x,y:o.y,region:o.region,sub:o.sub,traits:portal,
            weights:()=>({dungeon:1}),fit:()=>o,roll:0});
          if (!accepted) throw new Error('Reserved entrance was lost');
        }
      }
      ctx.showObjects();
    });
    steps.run('branches',()=>{
      // A progression edge describes first access. Parallel alternatives
      // and unreachable local routes belong to the physical graph.
      const {routes}=walk;
      for (const to of reachable(routes,progression.start)) {
        const last=routes.path(to).at(-1);
        if (!last) continue;
        const {from,route,kind,requires}=last;
        const rise=walk.areas[to-1].tier-walk.areas[from-1].tier;
        progression.branches.push({from,to,route,kind,distance:routes.depth[to],rise,requires});
      }
      steps.output('branches',progression.branches);
    });
  }

  function validate(map,objects,interiors,progression,steps=(node?require('./gen.js'):TD).Steps.idle,cache) {
    const {width,height}=map;
    const O=node?require('./objects.js'):WorldObjects;
    const ctx=O.context(map);
    const {levels,masks,cliff}=C().floors({...ctx,airspace:!!cache,objects:objects.filter(o=>o.buildings||o.door)});
    const {cells,areas}=C().partition(width,height,levels,masks);
    if(cache) Object.assign(cache,{levels,masks,cells,cliff});
    const area=point(width,cells),{start,dungeons}=progression;
    if (start && (area([start.x,start.y])!==start.area || masks[start.y*width+start.x]!==15))
      throw new Error('Player start obstructed');
    const graph=network(areas.length,start),entries=[];
    const deck=new Set();
    for(const o of objects) if(o.ports) for(const [x,y] of o.tiles||[]) deck.add(y*width+x);
    for (const o of objects) {
      const edge=surface(o,area);
      if (o.voyage) {
        const {path,peer,land}=o.voyage,other=objects[peer];
        const same=(a,b)=>a[0]===b[0] && a[1]===b[1];
        if(!other || other.kind!=='dock' || o.kind!=='dock' || path.length<2 || other.returnDock!==o.id || !same(land,other.ports[0]) ||
          !same(path[0],o.ports[1]) || !same(path.at(-1),other.ports[1]) ||
          path.some(([x,y],i)=>ctx.tile(x,y).kind!=='sea' || (i && i<path.length-1 && deck.has(y*width+x)) || (i && Math.abs(x-path[i-1][0])+Math.abs(y-path[i-1][1])!==1)))
          throw new Error('Invalid sea passage');
      }
      if (edge) graph.add(edge);
      else if (['bridge','stairs','opening'].includes(o.kind)) throw new Error('Missing crossing approach');
    }
    const floor=(node?require('./interiors.js'):Interiors).floor;
    function connected(m) {
      const mask=floor(m),levels=new Uint8Array(mask.length).fill(1);
      const partition=C().partition(m.w,m.h,levels,mask);
      const component=e=>partition.cells[e.y*m.w+e.x];
      const first=component(m.exits[0]);
      if (!first || m.exits.some(e=>component(e)!==first)) throw new Error('Disconnected interior landings');
    }
    const drops=[];
    const seen=new Set();
    for (const m of interiors) if (m.kind==='dungeon') {
      connected(m);
      const goal=dungeons[m.complex];
      const gates=m.exits.map(e=>{
        const a=area(e.front),mode=e.returnVia||'walk';
        if (!a || !goal.gates.some(g=>g.area===a && g.mode===mode && g.front.every((v,k)=>v===e.front[k])))
          throw new Error('Entrance differs from plan');
        if (e.target!=null) {
          const house=interiors[e.target];
          if (!house.exits.some(p=>p.form==='down' && p.target===m.id) ||
              !house.exits.some(p=>p.form==='door' && p.object===e.object && p.building===e.building))
            throw new Error('House shaft is disconnected');
          connected(house);
        }
        entries.push({area:a,interior:m.id,object:e.object,building:e.building,mode,complex:m.complex});
        return {area:a,mode};
      });
      if (seen.has(m.complex) || gates.length!==goal.gates.length || gates.every(t=>t.mode==='drop'))
        throw new Error('Incomplete dungeon');
      seen.add(m.complex);
      if (gates.length===2) {
        const edge=passage('dungeon:'+m.complex,...gates);
        graph.add({...edge,requires:m.requires,interior:m.id});
        if (edge.oneWay) drops.push(edge);
      }
    }
    if (seen.size!==dungeons.length) throw new Error('Unbuilt destination');
    for (const edge of drops) if (!Number.isFinite(graph.distance(edge.to,edge.from,edge.id)))
      throw new Error('Drop without a return path');
    const visits=reachable(graph,start);
    const realized=new Map(graph.edges.map(e=>[e.id,e]));
    for (const b of progression.branches) {
      const edge=realized.get(b.route);
      if (!edge || b.requires!==edge.requires || b.distance!==graph.depth[b.to] ||
          !(b.from===edge.from && b.to===edge.to || !edge.oneWay && b.from===edge.to && b.to===edge.from))
        throw new Error('Unrealized exploration branch');
    }
    for (const goal of dungeons) {
      if (goal.gates.some(g=>!visits.has(g.area))) throw new Error('Unobtainable prerequisite');
      if (goal.gates.some(g=>graph.depth[g.area]<goal.distance) || graph.depth[goal.area]!==goal.distance)
        throw new Error('Dungeon unreachable or bypassed');
      if (goal.requires && Number.isFinite(graph.distance(start.area,goal.gates[1].area,'dungeon:'+goal.complex)))
        throw new Error('Locked passage bypassed');
      for (const id of goal.required) if (Number.isFinite(graph.distance(start.area,goal.area,id)))
        throw new Error('Required hurdle bypassed');
    }
    steps.indicator('reachable',graph.depth.reduce((n,x)=>n+(x>=0),0));
    steps.indicator('destinations',seen.size);
    steps.indicator('safeDrops',drops.length);
    return steps.output('actual',{edges:graph.edges,depth:graph.depth,entries,visits:[...visits]});
  }
  // Visiting a branch permanently enables its dependent passages. A
  // cycle of unmet conditions never unlocks itself.
  function reachable(graph,start) {
    const seen=new Set(start?[start.area]:[]),pending=new Map();
    for (const i of seen) {
      for (const j of pending.get(i)||[]) seen.add(j);
      for (const [j,e] of graph.adj[i]) {
        if (!e.requires || seen.has(e.requires)) seen.add(j);
        else {
          if (!pending.has(e.requires)) pending.set(e.requires,[]);
          pending.get(e.requires).push(j);
        }
      }
    }
    return seen;
  }
  return {plan,realize,bypass,validate,network,surface,reachable};
})();
if (typeof module!=='undefined') module.exports=Progression;
