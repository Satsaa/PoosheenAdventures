'use strict';

const test=require('node:test');
const assert=require('node:assert/strict');
const Builder=require('./objects.js');
const TD=require('./gen.js');
const Gameplay=require('./gameplay-regions.js');
const Draw=require('./gameplay-draw.js');

test('local habitat rules compete in both ownership modes without changing relief',()=>{
  const build=TD.createAtlasBuilder();
  for (const regionGrammar of [false,true]) {
    const {map}=build(3,240,180,{regionGrammar});
    let varied=0;
    for(const s of map.subs) {
      const host=TD.regionTypes[map.regions[s.region].kind];
      const local=host.subregions[s.kind];
      assert.ok(local);
      if(local.habitat) varied++;
    }
    assert.ok(varied>0);
    const changed=build(3,240,180,{regionGrammar,subregionSize:.5}).map;
    assert.equal(map.shapes,changed.shapes);
    assert.deepEqual(map.grid.regionTriangles,changed.grid.regionTriangles);
  }
});

test('terrain intent spans natural regions, stays independent of placements and reconciles actual visits',()=>{
  const build=Builder.createBuilder();
  const world=build(3,240,180);
  const {gameplay,gameAccess,actual,itemPlan}=world;
  assert.ok(gameplay.zones.some(z=>z.territories.length>1));
  assert.ok(gameplay.zones.some(z=>z.regions.length>1));
  assert.ok(gameplay.links.every(e=>e.from!==e.to && e.sites>0));
  const split=new Map();
  for(const z of gameplay.zones) {
    for(const [region] of z.regions) split.set(region,1+(split.get(region)||0));
    for(const value of Object.values(z.traits)) assert.ok(value>0 && Number.isFinite(value));
  }
  assert.ok([...split.values()].some(n=>n>1));
  const projected=Gameplay.project(gameplay);
  assert.ok(!projected.cells);
  const frame=Draw.prepare({world:world.map,data:{...world,gameplay:projected,regions:world.map.regions},px:8});
  assert.deepEqual(frame.areas,gameplay.cells);
  const {x,y}=world.progression.start;
  assert.match(frame.inspect(x,y),/Gameplay region/);
  assert.equal(Gameplay.bias(gameplay,x,y,'caves'),gameplay.zones[gameplay.cells[y*240+x]-1].traits.caves);
  const reached=new Set(itemPlan.waves.flatMap(w=>w.reached).filter(Number.isInteger));
  assert.deepEqual(new Set(gameAccess.areas.map(a=>a.id)),reached);
  assert.ok(actual.visits.every(a=>reached.has(a)));
  assert.ok(gameAccess.links.every(link=>[...actual.edges,...itemPlan.graph.edges].some(e=>e.id===link.id)));
  for(const area of gameAccess.areas) assert.ok(itemPlan.waves[area.round-1].reached.includes(area.id));
  assert.equal(gameAccess.zones.reduce((n,z)=>n+z.items,0),itemPlan.pickups.length);
  const disabled={cities:0,villages:0,bridges:0,openings:0,stairs:0,dungeons:0,itemDensity:0,docks:0,'anchors-turbo':0};
  const launch=build(3,240,180,disabled);
  assert.equal(launch.actual.edges.length,0);
  assert.equal(launch.itemPlan.pickups.length,0);
  assert.ok(launch.gameAccess.links.length && launch.gameAccess.links.every(e=>e.action==='launch'));
  const empty=build(3,240,180,{...disabled,'anchors-flower':0});
  assert.deepEqual(empty.gameplay,gameplay);
  assert.equal(empty.gameAccess.links.length,0);
  assert.equal(empty.gameAccess.areas.length,1);
});

test('one continuous ascent can be one inner area, a gate divides it and an alternate route rejoins it',()=>{
  const inner=require('./inner-areas.js'),steps=require('./steps.js').idle;
  const ids=Array.from({length:8},(_,i)=>i+1);
  function example(gate,alternate) {
    const links=ids.slice(1).map(i=>({id:'step'+i,kind:'stairs',from:i-1,to:i}));
    if(alternate) links.push({id:'pass',kind:'opening',from:2,to:7});
    const gates=gate?[{id:'step5',needs:[['lift']],name:'Rockfall'}]:[];
    const areas=ids.map(id=>({id,zone:1,round:gate && !alternate && id>4?2:1,tiles:10}));
    return inner.resolve({progression:{start:{area:1},innerAreas:[{id:1,areas:ids}],
      targets:[{area:8,reason:'summit'}]},actual:{depth:ids},plan:{gates},
      areas,zones:[{}],links,objects:[],steps});
  }
  assert.deepEqual(example(false,false).map(p=>p.areas),[ids]);
  const gated=example(true,false);
  assert.deepEqual(gated.map(p=>p.areas),[ids.slice(0,4),ids.slice(4)]);
  assert.deepEqual(gated[1].access,[{via:'step5',from:1}]);
  assert.ok(gated[1].features.includes('Summit'));
  assert.equal(example(true,true).length,1);
});

test('downstream landings can undo earlier choices without leaving partial builds',()=>{
  const {fitRoutes}=require('./route-demand.js');
  const steps=require('./steps.js').create({record:true});
  const tasks=[
    {b:2,options:[{claim:[20,21]},{claim:[24,25]}]},
    {b:3,options:[{claim:[30,31]}]},
    {b:4,options:[{claim:[21,40]}]}
  ];
  assert.equal(steps.run('fit',()=>fitRoutes(tasks,steps)),null);
  assert.equal(tasks[0].chosen,tasks[0].options[1]);
  assert.ok(steps.events.some(e=>e.key==='revise' && e.indicators.reconsider===2));
  tasks[0].options.pop();
  assert.ok(steps.run('fit',()=>fitRoutes(tasks,steps)));
});

test('a surface ability contract changes the actual crossing, with an obtainable provider',()=>{
  const build=Builder.createBuilder();
  const itemCatalog={items:{boots:{name:'Boots',grants:['cross']}},
    interactions:{wind:{name:'Wind',match:{kind:['stairs']},needs:[['cross']],weight:100}}};
  const enabled=build(3,160,120,{itemCatalog});
  const disabled=build(3,160,120,{itemCatalog,'items-boots':0});
  assert.equal(enabled.map.shapes,disabled.map.shapes);
  const stairs=w=>w.objects.filter(o=>o.kind==='stairs').map(o=>o.ports);
  assert.notDeepEqual(stairs(enabled),stairs(disabled));
  assert.ok(enabled.objects.some(o=>o.request==='wind' && o.kind==='stairs'));
  assert.ok(!disabled.objects.some(o=>o.request));
  assert.ok(enabled.itemPlan.gates.some(g=>g.request==='wind' && g.key==='wind'));
  assert.ok(enabled.itemPlan.waves[0].found.includes('boots'));
  assert.equal(disabled.itemPlan.gates.length,0);
});

test('a blocked destination can refit an earlier layout, retain the start and replay its new access',()=>{
  const build=Builder.createBuilder(),world=build(8,320,240);
  const {progression:p,actual,gameAccess:g}=world;
  const trace=build.capture(),original=trace.replay('objects/progression/start').outputs.start;
  assert.deepEqual([p.start.x,p.start.y],[original.x,original.y]);
  assert.ok(p.recovered.length);
  const graph=build.connectivity();
  for(const [x,y] of p.recovered) assert.ok(actual.visits.includes(graph.cells[y*320+x]));
  assert.deepEqual(trace.replay('objects').outputs.progression,p);
  assert.ok(g.inner.some(a=>a.areas.length>=5));
  assert.deepEqual(new Set(g.inner.flatMap(a=>a.areas)),new Set(g.areas.map(a=>a.id)));
  for(const a of g.inner) {
    const members=g.areas.filter(t=>t.inner===a.id);
    assert.ok(members.every(t=>t.zone===a.zone && t.round===a.round));
    for(const entry of a.access) assert.ok(g.links.some(e=>e.id===entry.via &&
      (e.fromInner===entry.from && e.toInner===a.id || !e.oneWay && e.toInner===entry.from && e.fromInner===a.id)));
  }
  const store=require('./steps.js').previews();
  store.apply(structuredClone(world.previews));
  const frame=Draw.prepare({world:world.map,data:store.read('gameplay'),px:5,variant:'Inner areas'});
  assert.match(frame.inspect(p.start.x,p.start.y),/Inner area .*Gameplay region/);
  assert.match(frame.inspect(p.start.x,p.start.y),/Start/);
});
