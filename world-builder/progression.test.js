'use strict';

const test=require('node:test');
const assert=require('node:assert/strict');
const Builder=require('./objects.js');
const P=require('./progression.js');
const C=require('./connectivity.js');

test('unbuilt alternatives cannot create loops, and parallel built routes remove cut edges',()=>{
  const areas=[{id:1},{id:2},{id:3}],links=[{a:1,b:2},{a:2,b:3}];
  C.topology(areas,links);
  assert.ok(areas[1].choke && links.every(e=>e.cut));
  links.push({a:1,b:2});
  C.topology(areas,links);
  assert.deepEqual(links.map(e=>e.cut),[false,true,false]);
  assert.deepEqual(areas[1].neighbors,[1,3]);
  assert.ok(!areas[1].roles.includes('Hub'));
});

test('directed branches require a reachable prerequisite and cannot bypass a protected hurdle',()=>{
  const start={area:1},routes=P.network(5,start);
  const add=(id,from,to,requires,oneWay)=>routes.add({id,from,to,requires,oneWay});
  add('ridge',1,2);
  add('river',2,3);
  add('gate',3,4,5);
  add('cycle',4,5);
  assert.deepEqual([...P.reachable(routes,start)],[1,2,3]);
  assert.equal(P.bypass({routes,protected:new Set()},1,3),true);
  assert.equal(P.bypass({routes,protected:new Set(['ridge'])},1,2),true);
  add('visit',2,5,undefined,true);
  assert.equal(P.reachable(routes,start).size,5);
  assert.equal(routes.distance(5,2,'gate'),Infinity);
  assert.equal(routes.distance(2,5,'gate'),1);
});

test('start, route contracts and actual landings agree across all purposes',()=>{
  const build=Builder.createBuilder(),roles=new Set(),drops=new Set();
  for (const seed of [2,3,7,8,9,13,14,19,24,46,60]) {
    const {actual,progression:p,objects,interiors,potential}=build(seed,320,240);
    const graph=build.connectivity(),{start}=p;
    const at=([x,y])=>graph.cells[y*320+x];
    assert.equal(start.area,at([start.x,start.y]));
    assert.equal(graph.masks[start.y*320+start.x],15);
    if (start.settlement!=null) assert.equal(objects[start.settlement].abandoned,false);
    assert.deepEqual(p.branches.length,actual.visits.length-1);
    assert.equal(new Set(p.branches.map(b=>b.to)).size,p.branches.length);
    assert.ok(potential.edges.every(e=>e.index>=0 && e.from));
    assert.deepEqual(actual.depth.slice(1),Int32Array.from(graph.areas,a=>a.distance));
    // Independent search, using only physical inspector links.
    function flood(root,omit) {
      const result=new Set([root]);
      for (const a of result) for (const link of graph.links) {
        const o=graph.options[link.sites[0]];
        const key=o.type==='voyage'?'surface:'+o.dock:o.interior!=null?'dungeon:'+interiors[o.interior].complex:'surface:'+o.object;
        if (key===omit) continue;
        if (o.from===a) result.add(o.to);
        if (!o.oneWay && o.to===a) result.add(o.from);
      }
      return result;
    }
    const visited=flood(start.area);
    assert.deepEqual(visited,new Set(actual.visits));
    for (const goal of p.dungeons) {
      roles.add(goal.role);
      assert.equal(goal.distance,goal.hurdles.length);
      assert.equal(goal.distance,actual.depth[goal.area]);
      assert.equal(goal.gates.length,['passage','shortcut'].includes(goal.role)?2:1);
      const m=interiors.find(m=>m.complex===goal.complex);
      assert.equal(m.purpose,goal.role);
      if (goal.role==='progression') assert.ok(goal.required.length);
      if (goal.role==='early') assert.equal(goal.distance,0);
      if (goal.role==='side') assert.ok(objects[goal.anchor]);
      if (goal.role==='hidden') assert.notEqual(goal.gates[0].form,'shaft');
      for (const id of goal.required) assert.ok(!flood(start.area,id).has(goal.area));
      for (const [k,e] of m.exits.entries()) {
        const a=at(e.front);
        assert.ok(visited.has(a));
        assert.ok(actual.depth[a]>=goal.distance);
        const area=graph.areas[a-1];
        assert.ok(area.entrances.includes(e.object));
        assert.ok(area.gates.some(g=>g.interior===m.id && g.building===e.building));
        if (e.target!=null) {
          const house=interiors[e.target];
          assert.equal(house.kind,'house');
          assert.ok(house.exits.some(p=>p.form==='down' && p.target===m.id));
        }
        if (e.returnVia==='drop') {
          drops.add(k);
          const other=m.exits.find(p=>p!==e);
          assert.ok(flood(at(other.front),'dungeon:'+m.complex).has(a));
        }
      }
    }
  }
  assert.deepEqual(roles,new Set(['early','regional','side','passage','challenge','shortcut','progression','hidden','remote']));
  assert.deepEqual(drops,new Set([0,1]));
});

test('dungeon settings leave cave and temple streams alone, including house-only hosts',()=>{
  const build=Builder.createBuilder();
  const base=build(6,320,240,{dungeons:0}),many=build(6,320,240,{dungeons:3});
  const fixed=r=>r.objects.filter(o=>['temple','cave'].includes(o.kind));
  assert.ok(fixed(base).length);
  assert.deepEqual(fixed(base),fixed(many));
  assert.deepEqual(base.progression.start,many.progression.start);
  assert.equal(base.progression.dungeons.length,0);
  assert.ok(many.progression.dungeons.length);
  assert.ok(base.interiors.every(m=>!m.exits.some(e=>e.form==='down')));
  const none=Object.fromEntries(Object.keys(Builder.settings).map(k=>[k,0]));
  const empty=build(6,160,120,none);
  assert.ok(empty.progression.start.area);
  assert.equal(empty.actual.visits.length,1);
});

test('replay exposes weighted intent before realization and independent validation afterwards',()=>{
  const build=Builder.createBuilder();
  const {objects,actual,progression:p}=build(8,320,240);
  const trace=build.capture();
  const before=trace.replay('objects/crossings');
  assert.ok(!before.outputs.objects.some(o=>o.kind==='dungeon'));
  assert.ok(objects.some(o=>o.kind==='dungeon'));
  const anchor=trace.events.find(e=>e.key==='opportunity' && e.indicators.rule==='shortcut');
  assert.ok(anchor.indicators['weight.shortcut']>0 && anchor.indicators['weight.Leave']>0);
  const decision=trace.replay(anchor.parent);
  assert.ok(decision.outputs.choices.hurdles.length);
  assert.ok(trace.events.some(e=>e.key==='candidate' && e.reason));
  assert.deepEqual(trace.replay('objects').outputs.progression,p);
  assert.deepEqual(trace.replay('interiors/validation').outputs.actual,actual);
  build.resume('connectivity');
  const frame=build.subgraph('connectivity','connectivity','connectivity/progression');
  assert.deepEqual(frame.result.data.graph.progression,p);
  assert.equal(frame.result.data.variant,'Progression');
});

test('conditional passages depend on a previous accessible branch and reject a bypass',()=>{
  const build=Builder.createBuilder();
  const {map,objects,interiors,progression,actual}=build(13,320,240);
  const goal=progression.dungeons.find(d=>d.requires);
  const route=actual.edges.find(e=>e.id==='dungeon:'+goal.complex);
  assert.equal(route.requires,goal.requires);
  const prerequisite=build.connectivity().areas[goal.requires-1];
  assert.ok(prerequisite.unlocks.includes(goal.complex));
  const graph=P.network(actual.depth.length-1,progression.start);
  for (const e of actual.edges) if (e!==route) graph.add(e);
  const seen=P.reachable(graph,progression.start);
  assert.ok(seen.has(goal.requires));
  assert.ok(!seen.has(goal.gates[1].area));
  // A parallel crossing invalidates the unlock condition even if both
  // routes have exactly the same number of transitions.
  const forged={id:objects.length,kind:'bridge',variant:'river',ports:goal.gates.map(g=>g.front)};
  assert.throws(()=>P.validate(map,[...objects,forged],interiors,progression),/Locked passage bypassed/);
});

test('validation rejects a broken house connection and missing ground approaches',()=>{
  const {map,objects,interiors,progression}=Builder.createBuilder()(22,320,240);
  const house=interiors.find(m=>m.exits.some(e=>e.form==='down'));
  const damaged=interiors.map(m=>m!==house?m:{...m,exits:m.exits.filter(e=>e.form!=='down')});
  assert.throws(()=>P.validate(map,objects,damaged,progression),/House shaft is disconnected/);
  const lost=objects.map(o=>o.kind==='bridge'?{...o,ports:[[0,0],o.ports[1]]}:o);
  assert.throws(()=>P.validate(map,lost,interiors,progression),/Missing crossing approach/);
});

test('sea crossings use real berths with clear water and cannot pass through a deck',()=>{
  const build=Builder.createBuilder();
  const w=build(8,320,240);
  const {actual,objects,map,interiors,progression,itemPlan}=w;
  const ctx=Builder.context(map),g=build.connectivity();
  const deck=new Set(objects.filter(o=>o.ports).flatMap(o=>o.tiles.map(String)));
  const e=actual.edges.find(e=>e.kind==='voyage');
  assert.ok(e && e.from!==e.to);
  const a=objects[e.object],b=objects[e.peer],{path}=a.voyage;
  assert.equal(b.returnDock,a.id);
  assert.deepEqual(path[0],a.ports[1]);
  assert.deepEqual(path.at(-1),b.ports[1]);
  assert.ok(path.slice(1,-1).every(p=>!deck.has(String(p)) && ctx.tile(...p).kind==='sea'));
  assert.ok(path.slice(1).every(([x,y],i)=>Math.abs(x-path[i][0])+Math.abs(y-path[i][1])===1));
  const option=g.options.find(o=>o.type==='voyage' && o.dock===a.id && o.peer===b.id);
  assert.deepEqual(option.path,[a.ports[0],...path,b.ports[0]]);
  const view=require('./gameplay-draw.js').prepare({world:map,data:w,px:4});
  assert.match(view.inspect(...path[1]),/Sea route/);
  const physical=i=>itemPlan.graph.exposure?.parent[i]??i;
  assert.ok(itemPlan.graph.edges.some(r=>r.site===e.id && physical(r.from)===e.from && physical(r.to)===e.to));
  const wreck={kind:'dock',ports:b.ports,tiles:[path[1]]};
  assert.throws(()=>P.validate(map,[...objects,wreck],interiors,progression),/Invalid sea passage/);
});

test('a start can request a series of crossings through low-interest terraces',()=>{
  const build=Builder.createBuilder();
  const {actual,progression,potential}=build(30,480,360);
  const sizes=build.connectivity().areas;
  const total=a=>a.reduce((n,x)=>n+x.size,0);
  assert.ok(total(sizes.filter(a=>actual.visits.includes(a.id)))>total(sizes)*.9);
  const planned=new Set(progression.targets.map(t=>t.area));
  assert.ok(actual.visits.some(i=>planned.has(i) && actual.depth[i]>=3));
  assert.ok(progression.branches.some(b=>!planned.has(b.to) && progression.branches.some(c=>c.from===b.to)));
  const events=build.subgraph('objects','objects').events;
  const requests=events.filter(e=>e.key==='connection' && e.indicators.demand>0 &&
    e.id.startsWith('objects/review-layout/refit/')===!!progression.recovered);
  assert.ok(requests.length>1);
  for(const {indicators:{from,to}} of requests) {
    assert.ok(potential.edges.some(e=>e.from===from && e.to===to || e.from===to && e.to===from));
  }
});
