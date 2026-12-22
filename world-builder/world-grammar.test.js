'use strict';

const test=require('node:test');
const assert=require('node:assert/strict');
const Grammar=require('./graph-grammar.js');
const TD=require('./gen.js');
const WorldObjects=require('./objects.js');

test('a single site draw includes vacancy, ignores zero weights and never retries a failed fit',()=>{
  const results=[];
  const rules=[['Disabled',0],['Occupied',1],['Leave',3]].map(([id,weight])=>({
    id,weight,at:'site',replace(g,n) {
      results.push(id);
      return id==='Leave' ? {dropNodes:[n.id]} : null;
    }
  }));
  for (const roll of [0,0.24,0.25,0.99]) {
    const g=Grammar.create({nodes:[{id:1,type:'site'}]});
    assert.equal(Grammar.rewrite(g,rules,{singleDraw:true,random:()=>roll}),Number(roll>=0.25));
  }
  assert.deepEqual(results,['Occupied','Occupied','Leave','Leave']);
});

test('every installed object has a graph production and either a host or a requested route',()=>{
  const build=WorldObjects.createBuilder();
  const settings={...Object.fromEntries(Object.keys(WorldObjects.settings).map(k=>[k,3])),
    regionGrammar:true,caves:2,villages:2};
  const seen=new Set(),rules=new Set();
  for (const seed of [2,4,5,10]) {
    const {objects,map}=build(seed,320,240,settings);
    const trace=build.capture();
    for (const e of trace.events) if (e.key==='rewrite') rules.add(e.indicators.rule);
    const frame=trace.replay('objects');
    assert.deepEqual(frame.outputs.objects,objects);
    const graph=Grammar.create(frame.outputs.graph);
    const installed=frame.outputs.graph.nodes.filter(n=>n.object!=null);
    assert.deepEqual(installed.map(n=>n.object).sort((a,b)=>a-b),objects.map(o=>o.id));
    for (const n of installed) {
      const o=objects[n.object];
      seen.add(o.kind+(o.embedded?'*':''));
      assert.equal(n.type,o.kind);
      if (o.requiredBy!=null) {
        const [route]=graph.links(n.id,'route','in');
        assert.equal(graph.node(route.from).object,o.requiredBy);
        assert.equal(graph.links(n.id,'landing').length,1);
      } else {
        const [edge]=graph.links(n.id,'host');
        assert.equal(edge.to,'region:'+o.region);
        assert.equal(graph.node(edge.to).kind,map.regions[o.region].kind);
      }
    }
    assert.ok(frame.outputs.graph.edges.some(e=>e.type==='near' && e.distance<=32));
  }
  for (const kind of ['city','village','cave*','temple*','dungeon*','temple','dungeon',
                      'dock','bridge','opening','stairs']) assert.ok(seen.has(kind),kind);
  for (const rule of ['Zone','Yard','Build','Leave','Fit','village','temple','dungeon','cave'])
    assert.ok(rules.has(rule),rule);
  const none=Object.fromEntries(Object.keys(WorldObjects.settings).map(k=>[k,0]));
  assert.deepEqual(build(2,320,240,{regionGrammar:true,...none}).objects,[]);
});

test('territory and locality joins have a shared edge, a compatible kind and the same parent',()=>{
  const build=WorldObjects.createBuilder();
  build(2,320,240,{regionGrammar:true});
  const trace=build.capture();
  for (const key of ['region-grammar','subregion-grammar']) {
    const event=trace.events.find(e=>e.key===key);
    const {graph}=trace.replay(event.id).outputs;
    const g=Grammar.create(graph);
    const joins=graph.edges.filter(e=>e.type==='join');
    assert.ok(joins.length,key);
    for (const {from,to} of joins) {
      assert.ok(g.links(from,'border','both').some(e=>(e.from===to||e.to===to)&&e.length>0));
      for (const field of ['kind','parent','root']) assert.equal(g.node(from)[field],g.node(to)[field]);
    }
  }
});

test('grammar ownership covers isolated diagonal pieces within their own host',()=>{
  for (const [seed,w,options] of [[10,320,{regionInfluence:50,straightness:64,regionSize:1.32,subregionSize:1.2}],
       [7,160,{islandiness:95,straightness:95}],[3,80,{regionSize:4,subregionSize:4}]]) {
    const {map}=TD.generateMap(seed,w,w*0.75,{regionGrammar:true,...options});
    const {grid:{regionTriangles:r,subTriangles:s},shapes:{material},regions,subs}=map;
    const regionIds=new Set(r),subIds=new Set(s),names=new Set();
    for (let j=0;j<r.length;j++) if (material[j]) {
      assert.ok(r[j]>=0);
      assert.equal(subs[s[j]]?.region,r[j]);
    }
    for (const a of regions) assert.ok(regionIds.has(a.id));
    for (const a of subs) {
      assert.ok(subIds.has(a.id));
      const key=a.region+':'+a.name;
      assert.ok(!names.has(key),key);
      names.add(key);
    }
  }
});

test('region grammar is optional, reproducible and invalidates only dependent generation passes',()=>{
  const build=TD.createAtlasBuilder();
  const original=build(2,160,120).map;
  const borders=original.grid.regionTriangles;
  const terrain=original.shapes;
  for (const [regionGrammar,regionInfluence,subregionSize,stage] of [
    [false,0,1,'none'],[true,0,1,'regions'],[true,0,1,'none'],[true,0,2,'subregions'],
    [false,0,1,'regions'],[false,60,1,'terrain'],[true,60,1,'terrain'],[false,60,1,'terrain']
  ]) {
    const opts={regionGrammar,regionInfluence,subregionSize};
    const {map,changed}=build(2,160,120,opts);
    assert.equal(changed,stage);
    if (!regionInfluence) {
      assert.equal(map.shapes,terrain);
      if (regionGrammar) assert.notDeepEqual(map.grid.regionTriangles,borders);
      else assert.deepEqual(map.grid.regionTriangles,borders);
    }
    const fresh=TD.generateMap(2,160,120,opts).map;
    for (const key of ['grid','regions','subs','shapes','features']) assert.deepEqual(map[key],fresh[key],key);
  }
  assert.throws(()=>build(2,160,120,{regionGrammar:'false'}),TypeError);
});
