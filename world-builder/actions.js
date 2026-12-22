'use strict';
// Spatial actions use native tile coordinates. A tag selects an anchor, an
// empty selector matches open ground. Every edge retains a physical witness.
const WorldActions=(()=>{
  const node=typeof module!=='undefined';
  const core=node?require('./rust-core.js'):BuilderCore;
  const engine=node?require('./gen.js'):TD;
  const defaults=node?require('./actions.json'):ActionCatalog;
  const paths=new Map();
  const valid=s=>typeof s==='string' && s.length>0;
  const tags=list=>Array.isArray(list) && list.every(valid);
  const number=n=>Number.isSafeInteger(n) && n>=0;

  // Between two consecutive events neither the tile under the endpoint
  // nor any tile along the ray changes. Split at every grid corner inside
  // the circle and every intersection of the circle with a grid line.
  const turn=2*Math.PI;
  function sectors(radius,climb) {
    const cuts=new Set([0,turn]);
    for(let x=.5;x<=radius;x++) {
      const y=Math.sqrt(radius*radius-x*x);
      for(const angle of [Math.atan2(y,x),Math.atan2(x,y)])
        for(let q=0;q<4;q++) cuts.add(angle+q*Math.PI/2);
      for(let j=.5;j<=y;j++) for(let q=0;q<4;q++)
        cuts.add(Math.atan2(j,x)+q*Math.PI/2);
    }
    const bounds=[...cuts].sort((a,b)=>a-b),out=[];
    for(let i=1;i<bounds.length;i++) {
      const lo=bounds[i-1],hi=bounds[i];
      if(hi-lo<1e-12) continue;
      const theta=(lo+hi)/2,u=Math.cos(theta),v=Math.sin(theta);
      let dx=0,dy=0;
      const trace=[];
      while(true) {
        const a=(Math.abs(dx)+.5)/Math.abs(u),b=(Math.abs(dy)+.5)/Math.abs(v);
        if(Math.min(a,b)>=radius) break;
        if(a<b) dx+=Math.sign(u);
        else dy+=Math.sign(v);
        trace.push([dx,dy]);
      }
      out.push({dx,dy,trace,climb,radius,lo,hi});
    }
    return out;
  }

  // Stencils are independent of map dimensions and anchor positions.
  function compile(rules=defaults) {
    return Object.entries(rules.actions).map(([id,a])=>{
      const {type,range,cardinal=true,first=false}=a.shape;
      if (!number(range) || !range || !number(a.step??0) || !tags(a.over??[]) ||
          !tags(a.origin?.tags??[]) || !tags(a.target?.tags??[]) ||
          a.needs && (!Array.isArray(a.needs) || !a.needs.length || !a.needs.every(g=>tags(g)&&g.length)))
        throw new Error('Invalid action '+id);
      const ascent=a.shape.ascent;
      if(type==='ring' && (!Number.isFinite(ascent) || ascent<.5 || ascent>range || !a.origin?.tags?.length))
        throw new Error('Invalid ring '+id);
      const key=[type,range,cardinal,ascent].join(':');
      if(type==='ring' && !paths.has(key)) paths.set(key,[...sectors(range,false),...sectors(ascent,true)]);
      if(!paths.has(key)) paths.set(key,core.offsets(type,range,cardinal)
        .map(([dx,dy])=>({dx,dy,trace:core.path(dx,dy)})));
      const effects=a.effects??[{op:'move'}];
      if(!Array.isArray(effects) || !effects.length || effects.some(e=>
          e.op!=='move' && (!['toggle','add','set'].includes(e.op) || !valid(e.key) ||
          e.op!=='toggle' && !Number.isSafeInteger(e.value))) ||
          !Object.values(a.costs??{}).every(number) || !Object.values(a.when??{}).every(number))
        throw new Error('Invalid transition '+id);
      return {...a,id,first,offsets:paths.get(key),step:a.step??0,over:a.over??[],
        origin:a.origin?.tags??[],target:a.target?.tags??[],effects,
        moves:effects.some(e=>e.op==='move'),
        local:!!(a.when || a.costs || effects.some(e=>e.op!=='move'))};
    });
  }

  function space(input) {
    const {width:w,height:h,mask,cells,levels,reserved,blocked,rules=defaults}=input;
    const anchors=new Map(),actions=compile(rules);
    const inside=(x,y)=>x>=0 && x<w && y>=0 && y<h;
    const wall=i=>blocked?.has?.(i) || blocked?.[i];
    const dry=i=>cells[i]>0 && mask[i]===15 && !wall(i);
    const tagged=(i,keys)=>keys.every(k=>anchors.get(i)?.tags.includes(k));
    function create(x,y,kind,extra={}) {
      const t=rules.anchors?.[kind],i=y*w+x;
      const a={kind,name:t?.name??kind,tags:t?.tags??[],id:kind+':'+i,...extra,x,y,cell:cells[i]};
      if(!inside(x,y) || !dry(i) || anchors.has(i) || !tags(a.tags))
        throw new Error('Invalid anchor at '+x+','+y);
      delete a.arcs;
      anchors.set(i,a);
      return a;
    }
    for(const a of input.anchors??[]) create(a.x,a.y,a.kind,a);

    // Every traversed tile, including both flanks of exact diagonal corners,
    // must be open or an explicitly allowed overflight surface.
    function test(a,x,y,offset) {
      const {dx,dy,trace}=offset,nx=x+dx,ny=y+dy;
      if (!inside(x,y) || !inside(nx,ny)) return;
      const i=y*w+x,j=ny*w+nx;
      if (!dry(i) || !dry(j) || !tagged(i,a.origin) || !tagged(j,a.target)) return;
      const rise=levels?levels[j]-levels[i]:0;
      if(offset.radius && (offset.climb!==(rise>0) || Math.abs(rise)>a.step)) return;
      const ceiling=offset.radius && !offset.climb?0:a.step;
      let gap=false;
      for(const [u,v] of trace) {
        const k=(y+v)*w+x+u;
        if(wall(k)) return;
        if(k!==j && a.first && a.target.length && tagged(k,a.target)) return;
        if(cells[k]>0 && mask[k]===15) {
          if(levels && (levels[k]-levels[i]>ceiling || levels[i]-levels[k]>a.step)) return;
        } else if(input.cliff?.[k] && a.over.includes('cliff')) {
          if(input.cliff[k]>levels[i]+ceiling) return;
          gap=true;
        } else {
          if(k===j || !a.over.some(key=>input[key]?.[k]) || levels && levels[k]>levels[i]) return;
          gap=true;
        }
      }
      const anchor=anchors.get(a.origin.length?i:j)?.id;
      const edge={id:'move:'+a.id+':'+i+':'+j,action:a.id,name:a.name??a.id,anchor,
        from:cells[i],to:cells[a.moves?j:i],oneWay:true,gap,
        path:[[x,y],...trace.map(([u,v])=>[x+u,y+v])]};
      if(offset.radius) edge.arc={radius:offset.radius,lo:offset.lo,hi:offset.hi,rise};
      if(a.needs) edge.needs=a.needs;
      if(a.local) Object.assign(edge,{effects:a.effects,costs:a.costs,when:a.when});
      return edge;
    }
    function around(anchor,visit) {
      const {x,y}=anchor;
      for(const a of actions) {
        // Invert the stencil at a target anchor. A grapple needs only a
        // handful of rays per anchor even on a continent-sized map.
        if(!a.origin.length && !a.target.length) continue;
        const reverse=!a.origin.length;
        if(!tagged(y*w+x,reverse?a.target:a.origin)) continue;
        for(const offset of a.offsets) {
          const hop=test(a,reverse?x-offset.dx:x,reverse?y-offset.dy:y,offset);
          if(hop) visit(hop,a);
        }
      }
    }
    return {anchors,actions,create,test,around,dry,inside,reserved};
  }

  // This is the uncondensed aim query for an inspector or player.
  function aim(input,action,[x,y]) {
    const model=space(input),a=model.actions.find(r=>r.id===action);
    if (!a) throw new RangeError('Unknown action '+action);
    const landings=new Map();
    for(const o of a.offsets) {
      const e=model.test(a,x,y,o);
      if(e && !landings.has(e.id)) landings.set(e.id,e);
    }
    return [...landings.values()];
  }

  // Half-open sectors give a deterministic side at a grid-line tie.
  // Return the actual impact point, including its fractional tile position.
  function fire(input,action,[x,y],angle) {
    const model=space(input),a=model.actions.find(r=>r.id===action);
    if(a?.shape.type!=='ring' || !Number.isFinite(angle)) throw new RangeError('Invalid launch');
    const t=(angle%turn+turn)%turn;
    for(const o of a.offsets) if(t>=o.lo && t<o.hi) {
      const hop=model.test(a,x,y,o);
      if(hop) return {...hop,impact:[x+.5+o.radius*Math.cos(t),y+.5+o.radius*Math.sin(t)]};
    }
  }

  // Reject trivial shortcuts using a bounded walk over the actual open
  // sides of the tiles. Manhattan separation alone misses long detours.
  function detour(input,hop,ratio) {
    const {width:w,cells,mask}=input;
    const [x,y]=hop.path[0],[u,v]=hop.path.at(-1),start=y*w+x,end=v*w+u;
    const limit=ratio*Math.hypot(u-x,v-y),dist=new Map([[start,0]]);
    const steps=[-w,1,w,-1];
    for(const [i,d] of dist) {
      if(d+1>=limit) break;
      for(let dir=0;dir<4;dir++) {
        const j=i+steps[dir];
        if(dir===1 && i%w===w-1 || dir===3 && i%w===0 || cells[j]!==cells[start] ||
            !(mask[i] & (1<<dir)) || !(mask[j] & (1<<(dir^2))) || dist.has(j)) continue;
        if(j===end) return false;
        dist.set(j,d+1);
      }
    }
    return true;
  }

  function plant(input,model,steps) {
    const {width:w,height:h,cells,seed=0,rules=defaults,reserved}=input;
    const {anchors,inside,dry}=model;
    const available=i=>dry(i) && !anchors.has(i) && !reserved?.has(i);
    const candidates=[];
    for(const [kind,t] of Object.entries(rules.anchors??{})) {
      if(t.weight===0 || t.weight==null) continue;
      if(![t.weight,t.localWeight??0,t.shortcutWeight??0,t.detour??1,t.pairChance??0].every(x=>Number.isFinite(x)&&x>=0)
        || (t.pairChance??0)>1 || !number(t.spacing??0) || !tags(t.tags) || !tags(t.near??[]))
        throw new Error('Invalid anchor rule '+kind);
      const near=(t.near??[]).map(k=>input[k]).filter(Boolean);
      if(t.near?.length && !near.length) continue;
      const salt=Array.from(kind).reduce((s,c)=>Math.imul(s^c.charCodeAt(0),16777619),seed+412217);
      const chance=-Math.expm1(-t.weight*Math.max(1,t.shortcutWeight??0,t.localWeight??0));
      for(let i=0;i<cells.length;i++) {
        if(!cells[i] || !available(i)) continue;
        const x=i%w,y=Math.floor(i/w),roll=engine.hash2(x,y,salt);
        if(roll>=chance) continue;
        if(near.length && !near.some(layer=>{
          for(let v=Math.max(0,y-1);v<=Math.min(h-1,y+1);v++)
            for(let u=Math.max(0,x-1);u<=Math.min(w-1,x+1);u++)
              if(layer[v*w+u]) return true;
          return false;
        })) continue;
        candidates.push({kind,t,i,x,y,salt,rank:-Math.log1p(-roll)/t.weight});
      }
    }
    const crowded=(x,y,r)=>{
      for(let v=Math.max(0,y-r);v<=Math.min(h-1,y+r);v++)
        for(let u=Math.max(0,x-r);u<=Math.min(w-1,x+r);u++)
          if(anchors.has(v*w+u) && (x-u)**2+(y-v)**2<r*r) return true;
      return false;
    };
    candidates.sort((a,b)=>a.rank-b.rank);
    let rejected=0,paired=0;
    for(const {kind,t,i,x,y,salt,rank} of candidates) {
      if(!available(i) || crowded(x,y,t.spacing??0)) continue;
      const a=model.create(x,y,kind);
      let across=false,shortcut=false,partner,priority=Infinity;
      model.around(a,(hop,rule)=>{
        if(hop.from!==hop.to) {
          across=true;
          if(rule.needs || rule.local || !rule.origin.length) return;
          const [u,v]=hop.path.at(-1),price=engine.hash2(u,v,salt+2);
          if(available(v*w+u) && price<priority) {
            priority=price;
            partner=[u,v];
          }
        } else if(!across && !shortcut && hop.gap && t.shortcutWeight &&
          detour(input,hop,t.detour??1)) shortcut=true;
      });
      // Interdependent targets can be nominated before their partner
      // exists. The encounter solver discards unused placements.
      const fit=across?1:shortcut?t.shortcutWeight:(t.localWeight??0);
      if (rank>=fit) {
        anchors.delete(i);
        rejected++;
        continue;
      }
      if(partner && engine.hash2(x,y,salt+1)<(t.pairChance??0)) {
        const b=model.create(...partner,kind);
        let back=false;
        model.around(b,(hop,rule)=>{
          if(hop.to===a.cell && hop.from===b.cell && !rule.needs && !rule.local) back=true;
        });
        if(back) {
          a.pair=b.id;
          b.pair=a.id;
          paired++;
        } else anchors.delete(b.y*w+b.x);
      }
    }
    steps.indicator('candidates',candidates.length);
    steps.indicator('rejected',rejected);
    steps.indicator('pairs',paired);
    steps.snapshot('weights',()=>candidates.map(({x,y,kind,t,rank})=>({x,y,kind,weight:t.weight,rank})));
    return steps.output('anchors',[...anchors.values()]);
  }

  function generate(input) {
    const steps=input.steps??engine.Steps.idle,model=space(input);
    const anchors=input.anchors ? [...model.anchors.values()] : steps.run('anchors',()=>plant(input,model,steps));
    return steps.run('moves',()=>{
      const best=new Map();
      function keep(hop,a) {
        if(hop.from===hop.to && !a.local && !hop.gap) return;
        // Never collapse distinct anchors or a return direction. Prefer a
        // short witness for equal component pairs with identical effects.
        const k=JSON.stringify([hop.anchor,a.id,hop.from,hop.to]);
        if(!best.has(k) || best.get(k).path.length>hop.path.length) best.set(k,hop);
      }
      // Keep every legal direction for the viewer, even for launches
      // returning to the same floor. Only the routing graph is condensed.
      for(const anchor of anchors) model.around(anchor,(hop,a)=>{
        if(hop.arc) {
          const arcs=anchor.arcs??=[],last=arcs.at(-1);
          const {radius,lo,hi,rise}=hop.arc;
          if(last && last.action===a.id && last.hi===lo && last.radius===radius && last.rise===rise)
            last.hi=hi;
          else arcs.push({action:a.id,radius,lo,hi,rise});
        }
        keep(hop,a);
      });
      for(const a of model.actions) if(!a.origin.length && !a.target.length) {
        for(let i=0;i<input.cells.length;i++) if(model.dry(i)) {
          for(const o of a.offsets) {
            const hop=model.test(a,i%input.width,Math.floor(i/input.width),o);
            if(hop) keep(hop,a);
          }
        }
      }
      const edges=[],transitions=[];
      for(const hop of best.values()) (hop.effects?transitions:edges).push(hop);
      steps.output('edges',edges);
      steps.output('transitions',transitions);
      return {anchors,edges,transitions};
    });
  }

  // Local state is deliberately separate from permanent reachability.
  // Position, switches and bounded resources together identify a state.
  function solveLocal({start,edges=[],transitions=[],abilities=[],bounds={},initial={},limit=65536,reset=false}) {
    const keys=Object.keys(bounds),have=new Set(abilities),arcs=new Map();
    const seen=new Set(),states=[],links=[],index=new Map();
    if(!Object.values(bounds).every(number) || !Object.keys(initial).every(k=>Object.hasOwn(bounds,k)))
      throw new Error('Invalid state bounds');
    function record(at,values) {
      const key=JSON.stringify([at,...keys.map(k=>values[k])]);
      if(index.has(key)) return index.get(key);
      if(!keys.every(k=>number(values[k]) && values[k]<=bounds[k])) throw new Error('Invalid local state');
      if(states.length>=limit) throw new RangeError('Local state budget exhausted');
      index.set(key,states.length);
      seen.add(at);
      return states.push({at,values})-1;
    }
    record(start,Object.fromEntries(keys.map(k=>[k,initial[k]??0])));
    function join(i,j,e) {
      if(!arcs.has(i)) arcs.set(i,[]);
      arcs.get(i).push([j,e]);
    }
    for(const e of [...edges,...transitions]) {
      if(e.needs && !e.needs.some(group=>group.every(k=>have.has(k)))) continue;
      for(const key of [...Object.keys(e.when??{}),...Object.keys(e.costs??{}),
          ...(e.effects??[]).filter(f=>f.op!=='move').map(f=>f.key)])
        if(!Object.hasOwn(bounds,key)) throw new Error('Unbounded state '+key);
      join(e.from,e.to,e);
      if(!e.oneWay) join(e.to,e.from,e);
    }
    for(const [from,{at,values}] of states.entries()) for(const [to,e] of arcs.get(at)??[]) {
      if(Object.entries(e.when??{}).some(([k,v])=>values[k]!==v) ||
         Object.entries(e.costs??{}).some(([k,v])=>values[k]<v)) continue;
      const next={...values};
      for(const [k,v] of Object.entries(e.costs??{})) next[k]-=v;
      for(const {op,key,value} of e.effects??[]) {
        if(op==='set') next[key]=value;
        else if(op==='add') next[key]+=value;
        else if(op==='toggle') next[key]=1-next[key];
        else if(op!=='move') throw new Error('Unknown effect '+op);
      }
      if(keys.some(k=>next[k]<0 || next[k]>bounds[k])) continue;
      links.push({from,to:record(to,next),edge:e.id});
    }
    // Any state that lacks a way back is a potential soft lock, even if a
    // different sequence of actions can still complete the encounter.
    const back=states.map(()=>[]),safe=new Set();
    for(const [i,s] of states.entries()) if(s.at===start && (!reset || i===0)) safe.add(i);
    for(const e of links) back[e.to].push(e.from);
    for(const i of safe) for(const j of back[i]) safe.add(j);
    return {seen,states,links,unsafe:states.filter((s,i)=>!safe.has(i))};
  }
  // Only a repeatable, reversible sequence can act like a permanent edge.
  // Local variables belong to one connected encounter. A charge spent
  // without any way to refill it must never certify a reusable crossing.
  function encounters(transitions,state,steps=engine.Steps.idle) {
    const incident=new Map(),edges=[],accepted=[];
    for(const t of transitions) for(const node of new Set([t.from,t.to])) {
      if(!incident.has(node)) incident.set(node,[]);
      incident.get(node).push(t);
    }
    for(const root of incident.keys()) steps.run('encounter',()=>{
      const nodes=new Set([root]),group=new Set();
      for(const i of nodes) {
        for(const t of incident.get(i)) {
          group.add(t);nodes.add(t.from);nodes.add(t.to);
        }
        incident.delete(i);
      }
      const local=[...group],encounter='encounter:'+local[0].id;
      // Inventory changes action availability only upon completing a
      // clause. Unions of clauses cover every distinct enabled rule set.
      const sets=new Map([['[]',[]]]);
      for(const t of local) for(const clause of t.needs??[]) for(const have of sets.values()) {
        const union=[...new Set([...have,...clause])].sort();
        sets.set(JSON.stringify(union),union);
        if(sets.size>(state.limit??65536)) throw new RangeError('Local inventory budget exhausted');
      }
      const routes=new Map(),usable=new Set();
      for(const abilities of [...sets.values()].sort((a,b)=>a.length-b.length)) for(const start of nodes) {
        const result=solveLocal({...state,start,transitions:local,abilities,reset:true,edges:[]});
        if(result.unsafe.length) {
          steps.indicator('unsafe',result.unsafe.length);
          return steps.reject('Local action can strand the player or consume the return');
        }
        const parent=new Map();
        for(const link of result.links) {
          usable.add(link.edge);
          if(link.to && !parent.has(link.to)) parent.set(link.to,link);
        }
        for(const [i,s] of result.states.entries()) {
          if(s.at===start || Object.entries(s.values).some(([k,v])=>v!==result.states[0].values[k])) continue;
          const key=JSON.stringify([start,s.at]),prior=routes.get(key);
          if(prior?.some(r=>r.needs[0].every(k=>abilities.includes(k)))) continue;
          const sequence=[];
          for(let j=i;j;) {
            const link=parent.get(j);
            sequence.push(link.edge);
            j=link.from;
          }
          if(!prior) routes.set(key,[]);
          routes.get(key).push({from:start,to:s.at,sequence:sequence.reverse(),needs:[abilities]});
        }
      }
      const byId=new Map(local.map(t=>[t.id,t]));
      let index=0;
      for(const alternatives of routes.values()) for(const route of alternatives) {
        edges.push({...route,id:encounter+'/'+index++,encounter,action:'sequence',oneWay:true,
          paths:route.sequence.map(id=>byId.get(id)).filter(t=>t.from!==t.to && t.path).map(t=>t.path),
          interior:local[0].interior});
      }
      for(const t of local) if(usable.has(t.id)) accepted.push({...t,encounter});
      steps.indicator('routes',index);
      steps.indicator('inventories',sets.size);
    });
    return {edges,transitions:accepted};
  }
  return {defaults,compile,aim,fire,generate,solveLocal,encounters};
})();
if(typeof module!=='undefined') module.exports=WorldActions;
