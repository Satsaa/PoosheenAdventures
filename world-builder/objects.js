'use strict';
// The object pass consumes the finished atlas. Its coordinates are always
// native tiles, even when the terrain survey contains several tiles per cell.
const WorldObjects = (() => {
  const node=typeof module!=='undefined';
  const engine=node ? require('./gen.js') : TD;
  const equipment=()=>node?require('./items.js'):WorldItems;
  const game=()=>node?require('./gameplay-regions.js'):GameplayRegions;
  const plans=node ? require('./town-plans.js') : TownPlans;
  const settings={
    cities:'Cities', villages:'Villages', bridges:'Bridges', stairs:'Stairs',
    openings:'Openings', docks:'Docks', caves:'Caves', temples:'Temples', dungeons:'Dungeons',waterDungeons:'Water dungeons'
  };
  const outside={kind:'outside',tier:-1,region:-1,sub:-1,depth:0,f:-1,wet:false,rock:false,river:false,fall:false};
  function context(map, values={}, steps=engine.Steps.idle,approachSpace) {
    const {seed,width,height}=map;
    const {TK}=engine, geometry=map.shelves();
    const options={};
    for (const key of Object.keys(settings)) {
      const n=values[key] ?? 1;
      if (!Number.isFinite(n) || n<0 || n>3) throw new RangeError('Invalid '+key+' likelihood');
      options[key]=n;
    }
    const objects=[],reserved=new Set(),street=new Map(),aprons=new Set();
    const inside=(x,y)=>Number.isInteger(x)&&Number.isInteger(y)&&x>=0&&y>=0&&x<width&&y<height;
    const free=(x,y)=>inside(x,y)&&!reserved.has(y*width+x);
    // A diagonal city edge leaves no full building lot. Crossings can
    // still use this ground for their approaches and overhanging decks.
    const yards=new Set();
    const buildable=(x,y)=>free(x,y)&&!yards.has(y*width+x)&&!approachSpace?.has(y*width+x);
    // Read every triangle. A centre-only test admits buildings over
    // diagonal banks and overlooks the ends of mitred walls.
    const kinds=['sea','ground','wall','water','fall'];
    const cache=new Map();
    const samples=[[0.5,1/6],[5/6,0.5],[0.5,5/6],[1/6,0.5]];
    function tile(x,y) {
      if (!inside(x,y)) return outside;
      const i=y*width+x;
      const prior=cache.get(i);
      if (prior) return prior;
      let t,side=1;
      for (const [u,v] of samples) {
        const a=map.survey(x+u,y+v);
        if (!t) t={kind:kinds[a.kind],tier:a.tier,f:a.facing,region:a.region,sub:a.sub,
          depth:a.depth,wet:false,rock:false,fall:false,river:false,groundMask:0,groundTier:-1,
          maxTier:a.tier,wallTier:-1,wallFacing:-1};
        t.maxTier=Math.max(t.maxTier,a.tier);
        if (a.kind===TK.WALL && a.tier>=t.wallTier) {
          if (a.tier>t.wallTier) t.wallFacing=a.facing;
          else if (t.wallFacing!==a.facing) t.wallFacing=-1;
          t.wallTier=a.tier;
        }
        // Terrain cuts leave a contiguous patch of dry ground on one tier.
        // N/E/S/W are the four triangle bases, matching the river mask.
        if (a.kind===TK.GROUND) {
          t.groundMask|=side;
          t.groundTier=a.tier;
        }
        side<<=1;
        if (a.tier!==t.tier || a.facing!==t.f || kinds[a.kind]!==t.kind) t.kind='mixed';
        if (a.region!==t.region) t.region=-1;
        if (a.sub!==t.sub) t.sub=-1;
        t.depth=Math.max(t.depth,a.depth);
        t.rock ||= a.kind===TK.WALL || a.kind===TK.FALL;
        t.fall ||= a.kind===TK.FALL;
        t.wet ||= a.kind===TK.WATER || a.kind===TK.SEA || a.kind===TK.FALL;
      }
      t.river=!!geometry.riverTiles[y*map.grid.cols*map.grid.pitch+x];
      if (cache.size>=65536) cache.clear();
      cache.set(i,t);
      return t;
    }
    const showObjects=()=>steps.result('objects',()=>({objects}),'depth');
    function add(obj) {
      return steps.run('place-'+obj.kind,()=>{
        steps.indicator('x',obj.x);
        steps.indicator('y',obj.y);
        steps.output('object',obj);
        if (steps.selected) for (const [x,y] of obj.ports || []) steps.mark('port',{x,y});
        const ok=reserve(obj);
        if (!ok) steps.reject('Footprint or approach unavailable');
        else showObjects();
        return ok;
      });
    }
    function approaches(obj) {
      if (!obj.tiles.length) return false;
      const space=obj.clearance || [];
      const available=obj.buildings || obj.door ? buildable : free;
      for (const [x,y] of obj.tiles) if (!available(x,y)) return false;
      const connects=new Set();
      for (const [x,y] of space) {
        if (free(x,y)) continue;
        // A public street can be an approach. Never allow the span or
        // building itself to overlap another footprint.
        const id=street.get(y*width+x);
        if (!obj.ports || id===undefined || obj.door || aprons.has(y*width+x)) return false;
        connects.add(id);
      }
      return connects;
    }
    function reserve(obj) {
      const connects=approaches(obj);
      if (!connects) return false;
      const space=obj.clearance || [];
      if (connects.size) obj.settlements=[...connects];
      if (obj.aprons) for (const k of obj.aprons.keys()) {
        const [x,y]=obj.ports[k];
        aprons.add(y*width+x);
      }
      for (const group of [obj.tiles,space]) for (const [x,y] of group) reserved.add(y*width+x);
      obj.id=objects.length;
      objects.push(obj);
      if (obj.streets) for (const [k,[x,y]] of obj.streets.entries())
        if (!obj.streetMasks || obj.streetMasks[k]===15) street.set(y*width+x,obj.id);
      return true;
    }
    function extend(host,plot,approach) {
      const district=host.districts.length;
      const ward=plot.districts[0];
      if (host.kind==='city') {
        ward.kind='residential';
        ward.name=host.name+' '+(district+1);
      } else ward.name=host.name;
      Object.assign(host.style.families,plot.style.families);
      host.districts.push(ward);
      for (const b of plot.buildings) b.district=district;
      host.buildings.push(...plot.buildings);
      host.tiles.push(...plot.tiles);
      host.main.push(...plot.main);
      for (const [x,y] of plot.tiles) reserved.add(y*width+x);
      const paved=new Map(host.streets.map(([x,y],i)=>[y*width+x,i]));
      for (const p of [...approach,...plot.streets]) {
        const i=p[1]*width+p[0];
        if (!paved.has(i)) {
          paved.set(i,host.streets.length);
          host.streets.push(p);
        }
        if (host.streetMasks) host.streetMasks[paved.get(i)]=15;
        street.set(i,host.id);
      }
    }
    return {diving:equipment().diving(values),construction:equipment().construction(values),towns:plans.settings(values),map,steps,TD:engine,seed,width,height,options,objects,tile,free,buildable,yards,add,extend,street,showObjects,
      hilliness:values.hilliness ?? 1,regionSettings:values.regionSettings,
      canReserve:obj=>!!approaches(obj)};
  }

  // Resolve lazily because city planning consumes the connectivity module.
  function stages() {
    return [
      {id:'gameplay-intent',run:ctx=>game().plan(ctx)},
      {id:'settlements',run:node ? require('./settlements.js') : placeSettlements},
      {id:'landmarks',run:node ? require('./landmarks.js') : placeLandmarks},
      {id:'progression',run:ctx=>(node ? require('./progression.js') : Progression).plan(ctx)},
      {id:'crossings',when:({options:o})=>o.bridges || o.docks || o.stairs || o.openings,
        reason:'Crossings disabled',run:node ? require('./crossing-grammar.js') : planCrossings},
      {id:'realization',run:ctx=>(node ? require('./progression.js') : Progression).realize(ctx)}
    ];
  }
  // Feed unsatisfied destinations back into the lot and landmark fitters.
  // The tentative world remains available until its replacement proves
  // it can serve the original locations. IDs can change between attempts.
  function reconsider(ctx,attempt) {
    const {steps,walk,width,progression,approaches}=ctx;
    if(!approaches || !walk || !progression?.start) return ctx;
    const reachable=(world,i)=>{
      const a=world.walk.cells[i];
      return !!a && world.walk.routes.depth[a]>=0;
    };
    const goals=new Set(progression.targets.map(t=>t.area));
    const hold=new Set(),destinations=[];
    const key=([x,y])=>y*width+x;
    const portals=new Set();
    for(const o of ctx.objects) if(o.portal) for(const p of o.tiles) portals.add(key(p));
    for(const {a,b,site} of approaches) {
      if(!walk.cells[a] || !walk.cells[b] || reachable(ctx,a)===reachable(ctx,b)) continue;
      const goal=reachable(ctx,a)?b:a;
      if(!goals.has(walk.cells[goal])) continue;
      const cells=[...site.tiles,...site.clearance].map(key);
      if(!cells.some(i=>!ctx.free(i%width,Math.floor(i/width)) && !portals.has(i))) continue;
      for(const i of cells) hold.add(i);
      destinations.push(goal);
    }
    steps.indicator('blockedTargets',destinations.length);
    if(!hold.size) return ctx;
    const revised=steps.run('refit',()=>attempt(hold,progression.start));
    const sameStart=revised.progression.start?.x===progression.start.x &&
      revised.progression.start?.y===progression.start.y;
    const lost=ctx.objects.filter(o=>o.buildings || o.kind==='cave' || o.kind==='temple').filter(o=>{
      const i=key(o.buildings?[o.x,o.y]:o.ports[0]);
      return reachable(ctx,i) && !reachable(revised,i);
    });
    steps.indicator('lostLandings',lost.length);
    steps.indicator('sameStart',sameStart);
    const gain=destinations.filter(i=>reachable(revised,i)).length;
    const access=world=>world.walk.areas.reduce((n,a)=>n+(world.walk.routes.depth[a.id]>=0?a.size:0),0);
    const old=access(ctx),next=access(revised);
    steps.indicator('recovered',gain);
    steps.indicator('walkableGain',next-old);
    if(!gain || next<old || !sameStart || lost.length) {
      steps.reject('Refit did not improve access to the requested destinations');
      ctx.showObjects();
      return ctx;
    }
    revised.progression.recovered=destinations.filter(i=>reachable(revised,i)).map(i=>[i%width,Math.floor(i/width)]);
    revised.showObjects();
    return revised;
  }
  function generate(map,values,steps=engine.Steps.idle,placements=stages(),out={}) {
    const initialize=node ? require('./world-grammar.js') : worldGrammar;
    function attempt(space,origin) {
      const current=context(map,values,steps,space);
      current.origin=origin;
      current.world=initialize(current);
      let previous=0;
      steps.sequence(placements,current,()=>{
        steps.indicator('placed',current.objects.length-previous);
        steps.output('objects',current.objects);
        current.showObjects();
        previous=current.objects.length;
      });
      return current;
    }
    const original=attempt();
    const ctx=original.approaches && original.progression ?
      steps.run('review-layout',()=>reconsider(original,attempt)) : original;
    if (steps.selected) steps.snapshot('graph',ctx.world.graph.snapshot);
    if(ctx.gameplay) out.gameplay=ctx.gameplay;
    if (ctx.progression) {
      out.progression=steps.output('progression',ctx.progression);
      out.potential=steps.output('potential',ctx.potential);
    }
    return ctx.objects;
  }

  // Keep the biome and natural locality beneath a settlement. A city
  // owns its own region, whereas a village is a new locality of its host.
  function index(map,objects) {
    const regions=map.regions.slice(),subs=map.subs.slice(),cells=new Map();
    const key=(x,y)=>y*map.width+x;
    const counts={},rows=[],decks=new Map();
    for (const obj of objects) {
      counts[obj.kind]=(counts[obj.kind]||0)+1;
      const city=obj.kind==='city';
      const region=city ? regions.length : obj.region;
      if (city) regions.push({id:region,kind:'city',name:obj.name,object:obj.id,x:obj.x,y:obj.y});
      if (city || obj.kind==='village') {
        const parts=city ? obj.districts : [obj];
        for (const part of parts) {
          const sub=subs.length;
          subs.push({id:sub,kind:part.kind,name:part.name,object:obj.id,region});
          const entry={object:obj.id,region,sub};
          for (const [x,y] of part.tiles) {
            cells.set(key(x,y),entry);
          }
          for (const [x,y,mask] of part.yards || []) {
            cells.set(key(x,y),mask===15 ? entry : {...entry,mask});
            (rows[y] ||= []).push(x,region,sub,mask);
          }
        }
      } else {
        const entry={object:obj.id};
        const deck=obj.kind==='bridge'||obj.kind==='dock';
        for (const [k,[x,y]] of obj.tiles.entries()) {
          const mask=obj.masks?.[k] ?? 15;
          if (deck) decks.set(key(x,y),{...entry,mask});
          else cells.set(key(x,y),entry);
        }
        if (obj.aprons) for (const [k,mask] of obj.aprons.entries()) {
          const [x,y]=obj.ports[k],i=key(x,y);
          decks.set(i,{...entry,mask});
        }
      }
    }
    // Cities already own their outside diagonals. Only trim internal
    // district corners and village corners, keeping lots and roads whole.
    const steps=[-map.width,1,map.width,-1];
    const bounds=(x,y)=>x>=0 && y>=0 && x<map.width && y<map.height;
    const footprint=new Map();
    for (const obj of objects) if (obj.buildings) {
      for (const [k,[x,y]] of obj.streets.entries())
        footprint.set(key(x,y),{surface:'street',paving:obj.streetMasks?.[k]});
      for (const [building,b] of obj.buildings.entries()) {
        for (const [x,y,cover] of b.footprint) {
          const door=x===b.door?.[0] && y===b.door[1];
          footprint.set(key(x,y),{surface:door?'entrance':'building',building,cover});
        }
      }
      for (const [x,y] of obj.tiles) {
        const i=key(x,y),entry=cells.get(i);
        let mask=15,other;
        if (!footprint.has(i)) {
          for (let k=0;k<4;k++) {
            const l=(k+1)%4;
            const a=cells.get(i+steps[k]),b=cells.get(i+steps[l]);
            // Only one side may bevel a shared edge. Cutting both
            // creates little detached triangles along diagonal streets.
            if ((!a && obj.kind==='city') || a!==b || (a && (a.object!==entry.object || a.sub>=entry.sub))) continue;
            if (cells.get(i-steps[k])!==entry || cells.get(i-steps[l])!==entry) continue;
            // Keep at least one full tile between cuts at a narrow neck.
            if (cells.get(i-steps[k]-steps[l])!==entry) continue;
            mask^=(1<<k)|(1<<l);
            other=a;
            break;
          }
        }
        const row=rows[y] ||= [];
        row.push(x,entry.region,entry.sub,mask);
        if (other) row.push(x,other.region,other.sub,15^mask);
        if (mask!==15) footprint.set(i,{mask,other});
      }
    }
    function triangle(x,y) {
      const dx=x-Math.floor(x)-0.5,dy=y-Math.floor(y)-0.5;
      return 1<<(dx>=Math.abs(dy) ? 1 : -dx>Math.abs(dy) ? 3 : dy<0 ? 0 : 2);
    }
    function at(x,y) {
      if (!bounds(x,y)) return;
      const i=key(Math.floor(x),Math.floor(y));
      const entry=cells.get(i),part=entry?.mask ? entry : footprint.get(i);
      const base=part?.mask && !(part.mask & triangle(x,y)) ? part.other : entry;
      const deck=decks.get(i);
      if (deck && (deck.mask & triangle(x,y))) return base ? {...base,...deck} : deck;
      return base;
    }
    function buildingAt(x,y) {
      const lot=footprint.get(key(Math.floor(x),Math.floor(y)));
      if (lot?.cover & triangle(x,y)) return lot.building;
    }
    function survey(x,y) {
      const base=map.survey(x,y),cell=at(x,y);
      if (!cell) return base;
      const obj=objects[cell.object],u=Math.floor(x),v=Math.floor(y);
      const result={...base,...cell};
      if (obj.buildings) {
        const lot=footprint.get(key(u,v));
        result.surface=lot?.paving && !(lot.paving & triangle(x,y)) ? 'yard' : lot?.surface || 'yard';
        if (lot?.building!==undefined) {
          if (buildingAt(x,y)!=null) result.building=lot.building;
          else result.surface='yard';
        }
      } else if (obj.door) {
        result.surface=obj.door[0]===u && obj.door[1]===v ? 'entrance' : 'building';
      } else {
        result.surface=obj.kind;
        if (decks.has(key(u,v)) && footprint.get(key(u,v))?.surface==='street')
          result.underlyingSurface='street';
        // A deck has an independent walking surface. A slope connects
        // landings at two tiers without assigning a fractional tile height.
        if (obj.kind==='bridge' || obj.kind==='dock') result.deckTier=obj.tier;
        else result.landings=[obj.tier,obj.tier-1];
      }
      result.walkable=result.surface!=='building';
      return result;
    }
    return {objects,regions,subs,counts,rows,at,survey,buildingAt};
  }
  function analyses() {
    return [(node ? require('./connectivity.js') : Connectivity).step];
  }
  function createBuilder({onStep,placements=stages(),analysisSteps=analyses()}={}) {
    const {Steps}=engine;
    const definitions=[
      ...engine.atlasStages(),
      {id:'objects',reportChange:true,needs:['map'],preview:{title:'Objects',renderer:'objects',inputs:['depth']},
        project:({gameplay,...rest})=>gameplay?{...rest,gameplay:game().project(gameplay)}:rest,
        key:c=>[...Object.keys(settings).map(k=>c.sizes[k] ?? 1),...Object.values(plans.settings(c.sizes)),equipment().construction(c.sizes),equipment().diving(c.sizes)],
        run({config,steps,inputs}) {
          const out={},objects=generate(inputs.map,config.sizes,steps,placements,out);
          return {objects:steps.output('objects',objects),...out};
        }},
      (node ? require('./interiors.js') : Interiors).step,
      (node ? require('./items.js') : WorldItems).step,
      {id:'gameplay',needs:['items','objects','interiors','map'],
        preview:{title:'Gameplay regions',renderer:'gameplay',inputs:['items']},
        run({inputs,steps}) {
          const {objects,gameplay}=inputs.objects;
          const gameAccess=gameplay && inputs.interiors.actual && steps.run('reconcile',()=>
            game().reconcile(gameplay,inputs.map,objects,inputs.interiors.actual,inputs.items,steps,inputs.objects.progression));
          return {gameAccess:steps.output('gameAccess',gameAccess)};
        }},
      ...analysisSteps,
      {id:'final',composite:{title:'Final',renderer:'final',inputs:['gameplay'],primary:true}}
    ];
    const live=Steps.create({onStep}),work=Steps.program(definitions);
    let version=0,config,targets;
    function execute(ids,reportSkipped) {
      if (!config) throw new Error('Build a world first');
      live.reset();
      const result=work.run(live,ids,{reportSkipped});
      targets=ids;
      return result;
    }
    function start(seed,width,height,sizes={}) {
      const options=engine.atlasOptions(seed,width,height,sizes);
      config={...options,sizes:structuredClone(sizes)};
      version++;
      work.configure(config);
    }
    // A normal API build requests the complete world. The viewer can
    // request any one output and extend it using the same applied settings.
    function build(seed,width,height,sizes) {
      start(seed,width,height,sizes);
      const result=execute(work.defaults,true);
      return {...result,map:work.read('map'),...work.read('objects'),
        gameAccess:work.read('gameplay').gameAccess,itemPlan:work.read('items').itemPlan,actual:work.read('interiors').actual,interiors:work.read('interiors').interiors};
    }
    build.views=work.views.filter(v=>v.renderer);
    build.to=(id,seed,width,height,sizes)=>{
      start(seed,width,height,sizes);
      return execute([id]);
    };
    build.resume=id=>execute([id]);
    build.subgraph=work.subgraph;
    // Convenience API for callers requesting a single analysis after a
    // complete build. Subsequent requests reuse the computed analysis.
    build.preview=id=>{
      const view=work.views.find(v=>v.id===id && v.deferred);
      if (!view) throw new RangeError('Unknown deferred step '+id);
      build.resume(id);
      const value=work.read(id);
      const def=definitions.find(d=>d.id===id);
      return {view,data:def.project ? def.project(value) : value};
    };
    build.connectivity=()=>build.preview('connectivity').data.graph;
    build.capture=({connectivity=false,request=connectivity?'connectivity':null}={})=>{
      if (!config) throw new Error('Build a world first');
      const revision=version;
      const ids=request ? [request] : targets;
      const trace=Steps.create({record:true});
      const isolated=Steps.program(definitions);
      isolated.configure(config);
      isolated.run(trace,ids,{reportSkipped:ids===work.defaults});
      const {seed,width,height,pitch}=config;
      return {world:{seed,width,height,pitch},events:trace.events,replay(id) {
        if (revision!==version) throw new Error('World changed. Capture again before replay.');
        const event=trace.events.find(entry=>entry.id===id);
        if (!event) throw new RangeError('Unknown generation step '+id);
        const frame=Steps.replay(id,steps=>work.before(id).run(steps,ids,{reportSkipped:ids===work.defaults}));
        frame.step.order=event.order;
        return frame;
      }};
    };
    return build;
  }
  return {settings,context,generate,index,createBuilder,stages,analyses};
})();
if (typeof module!=='undefined') module.exports=WorldObjects;
