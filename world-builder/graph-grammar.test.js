'use strict';

const test=require('node:test');
const assert=require('node:assert/strict');
const Grammar=require('./graph-grammar.js');
const WorldObjects=require('./objects.js');
const Steps=require('./steps.js');

test('a rewrite can subdivide an edge and enable another rule with no fixed sequence',()=>{
  const graph=Grammar.create({
    nodes:[{id:'a',type:'entry'},{id:'b',type:'exit'}],
    edges:[{id:'ab',type:'path',from:'a',to:'b'}]
  });
  const steps=Steps.create({record:true});
  const rules=[
    {id:'decorate',at:'room',
      match:(g,n)=>g.links(n.id,'path').filter(e=>g.node(e.to).type==='exit'),
      replace:(g,n,e)=>({nodes:[{...n,type:'hall',destination:e.to}]})},
    {id:'split',at:'entry',
      match:(g,n)=>g.links(n.id,'path').filter(e=>g.node(e.to).type==='exit'),
      replace:(g,n,e)=>({
        nodes:[{id:'c',type:'room'}],
        edges:[{...e,to:'c'},{id:'cb',type:'path',from:'c',to:e.to}]
      })}
  ];
  assert.equal(Grammar.rewrite(graph,rules,{steps}),2);
  assert.equal(graph.node('c').destination,'b');
  assert.equal(graph.edge('ab').to,'c');
  assert.deepEqual(steps.events.filter(e=>e.key==='rewrite').map(e=>e.indicators.rule),['split','decorate']);
  assert.equal(Grammar.rewrite(graph,rules),0);
  graph.apply({dropNodes:['c']});
  assert.equal(graph.snapshot().edges.length,0);
});

test('relabeling wakes neighbours and a refused match can yield to another binding',()=>{
  const graph=Grammar.create({
    nodes:[{id:1,type:'waiting'},{id:2,type:'locked'}],
    edges:[{id:1,type:'gate',from:1,to:2},{id:2,type:'gate',from:1,to:2}]
  });
  const steps=Steps.create({record:true});
  const installed=[];
  const rules=[
    {id:'enter',at:'waiting',match:(g,n)=>g.links(n.id).filter(e=>g.node(e.to).type==='open'),
      replace:(g,n,e)=>e.id===1?null:{nodes:[{...n,type:'inside',via:e.id}]},
      commit:(g,n,e)=>installed.push(e.id)},
    {id:'unlock',at:'locked',replace:(g,n)=>({nodes:[{...n,type:'open'}]})}
  ];
  assert.equal(Grammar.rewrite(graph,rules,{steps,random:()=>0.5}),2);
  assert.equal(graph.node(1).via,2);
  assert.deepEqual(installed,[2]);
  assert.ok(steps.events.some(e=>e.key==='rewrite' && e.status==='rejected'));
});

test('invalid graph edits are atomic, and weighted matches respect zero and relative likelihood',()=>{
  const graph=Grammar.create({nodes:[{id:1,type:'seed'}]});
  const before=graph.snapshot();
  assert.throws(()=>graph.apply({dropNodes:[1],edges:[{id:1,type:'bad',from:1,to:2}]}),/Dangling/);
  assert.deepEqual(graph.snapshot(),before);
  const random=require('./gen.js').Rng(12).f;
  const rules=[0,1,3].map(weight=>({id:'branch-'+weight,at:'seed',weight,
    replace:()=>({nodes:[{id:1,type:'done',weight}]})}));
  let strong=0;
  for (let i=0;i<1000;i++) {
    graph.apply(before);
    Grammar.rewrite(graph,rules,{random});
    assert.notEqual(graph.node(1).weight,0);
    if (graph.node(1).weight===3) strong++;
  }
  assert.ok(strong>690 && strong<810);
});

test('crossings without cities require a committed walking area route and respect disabled settings',()=>{
  const build=WorldObjects.createBuilder();
  const settings={cities:0,villages:0,dungeons:0,bridges:3,docks:3,openings:3,stairs:3};
  const {objects}=build(3,160,120,settings);
  const graph=build.connectivity();
  const trace=build.capture();
  const before=trace.replay('objects/landmarks').outputs.objects;
  const installed=objects.slice(before.length);
  assert.deepEqual(objects.slice(0,before.length),before);
  assert.deepEqual(new Set(installed.map(o=>o.kind)),new Set(['opening','stairs','bridge','dock']));
  const routes=Grammar.create(trace.replay('objects').outputs.graph);
  const choices=graph.options.filter(o=>o.object!=null);
  assert.equal(choices.length,installed.length);
  for (const o of installed) {
    assert.equal(o.requiredBy,undefined);
    const option=choices.find(q=>q.object===o.id);
    const n=routes.snapshot().nodes.find(n=>n.object===o.id);
    assert.equal(n.type,o.kind);
    const [route]=routes.links(n.id,'route','in');
    const [end]=routes.links(n.id,'landing');
    assert.equal(route.from,'walk:'+option.from);
    if (o.kind==='dock') assert.equal(routes.node(end.to).type,'berth');
    else assert.equal(end.to,'walk:'+option.to);
  }
  assert.ok(trace.events.some(e=>e.key==='crossing-site' && e.indicators.rule==='Leave'));
  const off={...settings,bridges:0,docks:0,openings:0,stairs:0};
  assert.deepEqual(build(3,160,120,off).objects,before);
  assert.ok(build.connectivity().options.every(o=>o.object==null));
  assert.deepEqual(build(3,160,120,settings).objects,objects);
});

test('each city crossing realizes one grammar route, including after a failed layout',()=>{
  const build=WorldObjects.createBuilder();
  const {objects}=build(3,320,240,{regionSize:2,cities:3,bridges:2});
  const capture=build.capture();
  const selection=capture.events.find(e=>e.key==='rewrite' && e.indicators.rule==='Junction');
  const decision=capture.replay(selection.id).outputs;
  assert.equal(decision.anchor.type,'site');
  assert.equal(decision.patch.edges.filter(e=>e.type==='route').length,2);
  // Other sites may already have fitted. This site's edges still point
  // to unreserved destinations until its own Fit production commits.
  const provisional=Grammar.create(decision.graph);
  assert.equal(provisional.node(decision.anchor.id).object,undefined);
  assert.ok(provisional.links(decision.anchor.id,'route').every(e=>provisional.node(e.to).type==='area'));
  assert.ok(capture.events.some(e=>e.key==='rewrite' && e.indicators.rule==='Retry-local'));
  const frame=capture.replay(capture.events.find(e=>e.key==='grammar').id);
  const graph=Grammar.create(frame.outputs.graph);
  const crossings=objects.filter(o=>o.requiredBy!=null);
  assert.ok(crossings.length);
  assert.equal(frame.outputs.graph.edges.filter(e=>e.type==='landing').length,crossings.length);
  for (const o of crossings) {
    const n=graph.node('crossing:'+o.id);
    assert.equal(n.type,o.kind);
    const [route]=graph.links(n.id,'route','in');
    assert.equal(graph.node(route.from).object,o.requiredBy);
    assert.ok(objects[o.requiredBy].routes.some(r=>r.crossing===o.id));
    const [end]=graph.links(n.id,'landing');
    assert.equal(graph.node(end.to).type,o.kind==='dock'?'berth':'area');
  }
  const rejected=capture.events.find(e=>e.key==='layout' && e.status==='rejected');
  assert.ok(rejected);
  const retry=objects.find(o=>o.x===rejected.indicators.x && o.y===rejected.indicators.y && o.kind==='city');
  assert.equal(retry.role,'Local');
  assert.ok(!crossings.some(o=>o.requiredBy===retry.id));
});
