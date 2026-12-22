'use strict';

const test=require('node:test');
const assert=require('node:assert/strict');
const Steps=require('./steps.js');
const WorldObjects=require('./objects.js');

test('execution defines nested steps, repeated attempts, skipped work and failures',()=>{
  const completed=[];
  const trace=Steps.create({record:true,onStep:e=>completed.push(e.id)});
  const program=[
    {id:'sample',run(s) {
      s.run('attempt',()=>s.reject('Too small'));
      s.run('attempt',()=>s.indicator('area',48));
    }},
    {id:'optional',when:()=>false,reason:'Disabled',run:()=>assert.fail()},
    {id:'broken',run:()=>{throw new Error('Failure');}}
  ];
  assert.throws(()=>trace.sequence(program,trace),/Failure/);
  assert.deepEqual(trace.events.map(e=>[e.id,e.status]),[
    ['sample','complete'],['sample/attempt','rejected'],['sample/attempt#2','complete'],
    ['optional','skipped'],['broken','failed']
  ]);
  assert.equal(trace.events[2].parent,'sample');
  assert.equal(trace.events[2].indicators.area,48);
  assert.equal(trace.events[4].reason,'Failure');
  assert.deepEqual(completed,['sample/attempt','sample/attempt#2','sample','optional','broken']);
  trace.reset();
  assert.throws(()=>trace.run('sample',()=>trace.indicator('bad',new Uint8Array(10))),/scalar/);
  assert.equal(trace.events[0].id,'sample');
  assert.throws(()=>Steps.replay('missing',()=>{}),RangeError);
});

test('a new placement step is discoverable and replay stops at its output boundary',()=>{
  let called=0;
  const placements=[
    {id:'experimental',run({steps}) {
      const field=new Uint8Array([5,6]);
      steps.run('pick',()=>{
        steps.output('values',field);
        steps.mark('point',{x:3,y:7});
      });
      field[0]=99;
      called++;
    }}
  ];
  const build=WorldObjects.createBuilder({placements});
  assert.throws(()=>build.capture(),/Build a world/);
  build(1,80,60);
  const trace=build.capture({connectivity:true});
  assert.equal(called,2);
  const pick=trace.events.find(e=>e.key==='pick');
  assert.equal(pick.id,'objects/experimental/pick');
  assert.equal(pick.indicators.values,2);
  for (const e of trace.events) {
    assert.ok(e.ms>=0);
    assert.ok(!('outputs' in e || 'marks' in e));
  }
  const frame=trace.replay(pick.id);
  assert.equal(frame.step.order,pick.order);
  assert.deepEqual(frame.outputs.values,new Uint8Array([5,6]));
  assert.deepEqual(frame.marks,[{kind:'point',x:3,y:7}]);
  assert.equal(called,2);
  trace.replay('connectivity/partition');
  assert.equal(called,2,'connectivity replay should reuse finished objects');
  assert.throws(()=>trace.replay('unknown'),RangeError);
  build(2,80,60);
  assert.throws(()=>trace.replay(pick.id),/World changed/);
});

test('live events describe cache hits and partial rebuilds independently of a full capture',()=>{
  const live=[];
  const build=WorldObjects.createBuilder({onStep:e=>live.push(e)});
  const options={regionInfluence:50,cities:0,straightness:45};
  const {map}=build(4,160,120,options);
  const trace=build.capture();
  assert.equal(trace.events.find(e=>e.key==='cities').status,'skipped');
  assert.equal(trace.events.find(e=>e.key==='connectivity').status,'skipped');
  assert.ok(trace.events.some(e=>e.id==='atlas/terrain/draft/rivers'));
  assert.ok(trace.events.some(e=>e.id==='atlas/terrain/relief/rivers'));
  const flow=trace.replay('atlas/terrain/relief/rivers/flow');
  assert.deepEqual(flow.outputs.edges,map.rivers.edges);
  assert.equal(flow.marks.length,map.rivers.sources.length);
  const {outputs}=trace.replay('atlas/depth');
  assert.deepEqual(outputs.depthCorners,map.grid.depthCorners);
  outputs.depthCorners[0]^=1;
  assert.notEqual(outputs.depthCorners[0],map.grid.depthCorners[0]);
  live.length=0;
  assert.equal(build(4,160,120,options).changed,'none');
  assert.deepEqual(live.map(e=>[e.id,e.status]),[
    ['atlas','cached'],['objects','cached'],['interiors','cached'],['items','cached'],['gameplay','cached'],['connectivity','skipped']
  ]);
  live.length=0;
  options.waterDepth=1.5;
  assert.equal(build(4,160,120,options).changed,'depth');
  assert.ok(live.some(e=>e.id==='atlas/depth'));
  assert.ok(!live.some(e=>e.key==='rivers'));
});

test('real grammar choices and graph replay agree with the live world',()=>{
  const build=WorldObjects.createBuilder();
  const result=build(2,320,240);
  const graph=build.connectivity();
  const trace=build.capture({connectivity:true});
  const role=trace.events.find(e=>e.key==='choose-role');
  const selected=trace.replay(role.id);
  assert.deepEqual(selected.step.indicators,role.indicators);
  assert.ok(selected.outputs.rules.some(r=>r.id===role.indicators.role && r.weight>0));
  assert.equal(selected.marks[0].x,role.indicators.x);
  const rejected=trace.events.find(e=>e.key==='layout' && e.status==='rejected');
  assert.equal(trace.replay(rejected.id).step.reason,rejected.reason);
  assert.deepEqual(trace.replay('objects').outputs.objects,result.objects);
  assert.deepEqual(trace.replay('connectivity').outputs.graph,graph);
  assert.deepEqual(build.connectivity(),graph);
});

test('previews use the published step boundaries, including after worker serialization',()=>{
  const build=WorldObjects.createBuilder();
  const store=Steps.previews();
  const result=build(2,320,240);
  store.apply(structuredClone(result.previews));
  const trace=build.capture();
  const visible=store.views().map(v=>v.id);
  assert.deepEqual(visible,['base','climate','terrain','regions','subregions','depth','objects','interiors','items','gameplay','connectivity','final']);
  const published=trace.events.filter(e=>e.preview);
  assert.deepEqual(published.map(e=>e.preview),['base','climate','terrain','regions','subregions','depth','objects','interiors','items','gameplay']);
  const {map,objects}=result;
  assert.ok(objects.some(o=>o.kind==='city'));
  assert.ok(objects.some(o=>o.kind==='village'));
  const climate=store.read('climate'),terrain=store.read('terrain');
  const natural=store.read('regions'),local=store.read('subregions');
  assert.deepEqual(climate.baseClimate,map.grid.baseClimate);
  assert.ok(!('shapes' in climate));
  assert.deepEqual(terrain.shapes.material,map.shapes.material);
  assert.ok(!('depthCorners' in local));
  assert.deepEqual(store.read('depth').depthCorners,map.grid.depthCorners);
  assert.ok(!('regions' in terrain));
  assert.deepEqual(natural.regions,map.regions);
  assert.deepEqual(natural.regionTriangles,map.grid.regionTriangles);
  assert.ok(!('subs' in natural));
  assert.deepEqual(local.subs,map.subs);
  assert.deepEqual(local.subTriangles,map.grid.subTriangles);
  assert.ok(!('objects' in local));
  assert.deepEqual(store.read('objects').objects,objects);
  assert.deepEqual(store.pending('connectivity'),['connectivity']);
  assert.throws(()=>store.read('connectivity'),/Pending/);
  const event=published.find(e=>e.preview==='regions');
  const {outputs}=trace.replay(event.id);
  assert.deepEqual(outputs.preview,result.previews.find(p=>p.view.id===event.preview));
  assert.deepEqual(outputs.triangles,natural.regionTriangles);
  const after=store.apply([structuredClone(build.preview('connectivity'))]);
  assert.deepEqual([...after],['connectivity']);
  assert.ok(store.read('connectivity').graph.areas.length);
  assert.deepEqual(store.read('regions'),natural);
});

test('object changes preserve all upstream previews and invalidate the deferred analysis',()=>{
  const build=WorldObjects.createBuilder(),store=Steps.previews();
  const opts={regionGrammar:true,regionInfluence:50};
  const update=settings=>store.apply(structuredClone(build(2,160,120,settings).previews));
  update(opts);
  store.apply([build.preview('connectivity')]);
  const before=store.read('depth');
  const empty={...opts,...Object.fromEntries(Object.keys(WorldObjects.settings).map(k=>[k,0]))};
  assert.deepEqual(update(empty),new Set(['objects','interiors','items','gameplay','connectivity','final']));
  assert.deepEqual(store.read('objects').objects,[]);
  for (const [key,data] of Object.entries(before)) assert.equal(store.read('depth')[key],data);
  assert.deepEqual(store.pending('connectivity'),['connectivity']);
  store.apply([build.preview('connectivity')]);
  assert.equal(update(empty).size,0);
  assert.deepEqual(store.pending('connectivity'),[]);
  const changed=update({...empty,waterDepth:2});
  assert.deepEqual(changed,new Set(['depth','objects','interiors','items','gameplay','connectivity','final']));
  assert.equal(store.read('terrain').shapes,before.shapes);
  assert.notDeepEqual(store.read('depth').depthCorners,before.depthCorners);
});

test('adding a deferred preview only requires a step and an existing renderer',()=>{
  let calls=0;
  const analysisSteps=WorldObjects.analyses();
  analysisSteps.push({id:'settled',needs:['objects'],deferred:true,
    preview:{renderer:'objects',title:'Settlements',inputs:['subregions']},
    run({inputs:{objects:{objects}}}) {
      calls++;
      return {objects:objects.filter(o=>o.buildings)};
    }
  });
  const build=WorldObjects.createBuilder({analysisSteps}),store=Steps.previews();
  store.apply(build(2,160,120).previews);
  assert.equal(store.views().at(-2).title,'Settlements');
  assert.equal(calls,0);
  store.apply([build.preview('settled')]);
  assert.equal(calls,1);
  assert.ok(store.read('settled').objects.every(o=>o.buildings));
  assert.deepEqual(store.pending('connectivity'),['connectivity']);
  const trace=build.capture({request:'settled'});
  const selected=trace.replay('settled').outputs.preview;
  assert.deepEqual(selected.data.objects,store.read('settled').objects);
  assert.throws(()=>build.preview('unknown'),/Unknown deferred/);
});

test('preview declarations reject missing or circular inputs and accidental field overrides',()=>{
  const packet=(id,inputs)=>({view:{id,inputs},data:{owner:1}});
  assert.throws(()=>Steps.previews().apply([packet('a',['b'])]),/Missing/);
  assert.throws(()=>Steps.previews().apply([packet('a',['b']),packet('b',['a'])]),/Circular/);
  const store=Steps.previews();
  store.apply([packet('a'),packet('b',['a'])]);
  assert.throws(()=>store.read('b'),/Duplicate/);
});

test('a requested step stops execution, then resumes from applied settings without rerunning prerequisites',()=>{
  let placements=0;
  const live=[];
  const build=WorldObjects.createBuilder({onStep:e=>live.push(e),
    placements:[{id:'probe',run(){ placements++; }}]});
  const store=Steps.previews();
  const apply=result=>{
    store.apply(structuredClone(result.previews));
    return result.ran;
  };
  const opts={regionGrammar:false,regionInfluence:0,waterDepth:1};
  assert.deepEqual(apply(build.to('climate',2,160,120,opts)),['base','climate']);
  assert.deepEqual(live.filter(e=>e.parent==='atlas/terrain').map(e=>e.id),['atlas/terrain/base','atlas/terrain/climate']);
  assert.ok(live.some(e=>e.id==='atlas/terrain/base/fit-height-map'));
  assert.ok(!live.some(e=>e.key==='walls'||e.key==='rivers'||e.key==='regions'));
  assert.throws(()=>store.read('terrain'),/Pending/);
  opts.waterDepth=3;
  assert.deepEqual(apply(build.resume('terrain')),['terrain']);
  assert.ok(!live.some(e=>e.key==='regions'||e.key==='depth'||e.key==='objects'));
  assert.deepEqual(apply(build.resume('regions')),['regions']);
  const regions=store.read('regions');
  const capture=build.capture();
  assert.ok(!capture.events.some(e=>['subregions','depth','objects','connectivity'].includes(e.key)));
  assert.deepEqual(capture.replay('atlas/regions/territories').outputs.regions,regions.regions);
  assert.equal(build.views.find(v=>v.id==='subregions').parent,'regions');
  assert.throws(()=>store.read('subregions'),/Pending/);
  assert.deepEqual(apply(build.resume('subregions')),['subregions']);
  const grouped=build.capture().events.filter(e=>e.parent==='atlas/regions');
  assert.deepEqual(grouped.map(e=>e.preview),['regions','subregions']);
  assert.equal(store.read('subregions').regions,regions.regions);
  assert.ok(!('subs' in store.read('regions')));
  assert.deepEqual(apply(build.resume('terrain')),[]);
  assert.deepEqual(apply(build.resume('depth')),['depth']);
  assert.equal(placements,0);
  assert.equal(store.read('depth').regions,regions.regions);
  assert.deepEqual(store.read('depth').depthCorners,require('./gen.js').generateMap(2,160,120).map.grid.depthCorners);
  assert.deepEqual(apply(build.resume('objects')),['map','objects']);
  assert.deepEqual(apply(build.resume('connectivity')),['interiors','connectivity']);
  assert.deepEqual(apply(build.resume('connectivity')),[]);
  assert.equal(placements,1);
  // Changing the seed at an early stage must evict the entire later world.
  assert.deepEqual(apply(build.to('climate',3,160,120)),['base','climate']);
  assert.throws(()=>store.read('objects'),/Pending/);
  assert.equal(placements,1);
  apply(build.resume('regions'));
  assert.notDeepEqual(store.read('regions').regions,regions.regions);
  assert.equal(placements,1);
});

test('provisional plans never publish a later pass or alter an earlier checkpoint',()=>{
  const build=WorldObjects.createBuilder();
  const opts={regionInfluence:50,regionGrammar:true,regionSettings:{forest:{settings:{hilliness:2}}}};
  const preview=build.to('terrain',3,160,120,opts);
  assert.deepEqual(preview.ran,['base','climate','draft','influence','local-plan','terrain']);
  assert.deepEqual(preview.previews.filter(p=>p.data).map(p=>p.view.id),['base','climate','terrain']);
  const trace=build.capture();
  assert.ok(trace.events.some(e=>e.id==='atlas/terrain/local-plan/subregions'));
  assert.deepEqual(trace.events.filter(e=>e.preview).map(e=>e.id),['atlas/terrain/base','atlas/terrain/climate','atlas/terrain/relief']);
  const prior=preview.previews.find(p=>p.view.id==='terrain').data;
  const saved=structuredClone(prior);
  build.resume('connectivity');
  assert.deepEqual(prior,saved);
  assert.deepEqual(trace.replay('atlas/terrain/relief').outputs.preview.data,saved);
  const updated=build.to('regions',3,160,120,{...opts,waterDepth:2});
  assert.deepEqual(updated.ran,[]);
  assert.deepEqual(updated.previews.map(p=>p.view.id),['depth','objects','interiors','items','gameplay','connectivity','final']);
});

test('dependencies schedule out of order definitions, isolate branches, and survive a failed request',()=>{
  const calls=[];
  let fail=true;
  const pipeline=Steps.program([
    {id:'result',needs:['left'],run({inputs}) {
      calls.push('result');
      assert.deepEqual(Object.keys(inputs),['left']);
      if (fail) throw new Error('Try again');
      return inputs.left*2;
    }},
    {id:'right',needs:['source'],run(){ calls.push('right'); }},
    {id:'left',needs:['source'],run({inputs}){ calls.push('left'); return inputs.source.value; }},
    {id:'source',preview:{renderer:'value'},key:c=>c.value,
      run({config}){ calls.push('source'); return {value:config.value}; }}
  ]);
  pipeline.configure({value:5});
  assert.throws(()=>pipeline.run(Steps.idle,['result']),/Try again/);
  assert.deepEqual(calls,['source','left','result']);
  assert.equal(pipeline.read('left'),undefined);
  fail=false;
  const result=pipeline.run(Steps.idle,['result']);
  assert.deepEqual(result.ran,['source','left','result']);
  assert.equal(result.previews[0].data.value,5);
  assert.equal(pipeline.read('result'),10);
  assert.deepEqual(pipeline.run(Steps.idle,['right']).ran,['right']);
  assert.throws(()=>Steps.program([{id:'a',needs:['b']},{id:'b',needs:['a']}]),/Circular/);
  assert.throws(()=>Steps.program([{id:'a',needs:['b']}]),/Missing/);
  assert.throws(()=>Steps.program([{id:'a'},{id:'a'}]),/duplicate/);
});

test('a locality size edit leaves climate, relief and regions in place without local terrain overrides',()=>{
  const build=WorldObjects.createBuilder();
  const opts={regionGrammar:true,regionInfluence:50};
  build.to('objects',2,160,120,opts);
  const local={...opts,regionSettings:{forest:{settings:{subregionSize:2}}}};
  const update=build.to('subregions',2,160,120,local);
  assert.deepEqual(update.ran,['subregions']);
  const expected=require('./gen.js').generateMap(2,160,120,local).map;
  const {data}=update.previews.find(p=>p.view.id==='subregions');
  assert.deepEqual(data.subTriangles,expected.grid.subTriangles);
  assert.deepEqual(build.resume('objects').ran,['depth','map','objects']);
});

test('climate samples the fitted coast, responds to land shape and ignores subsequent terrain settings',()=>{
  const TD=require('./gen.js'),build=WorldObjects.createBuilder();
  const start=opts=>build.to('climate',4,320,240,opts);
  const previews=Steps.previews();
  const field=result=>{
    previews.apply(result.previews);
    return previews.read('climate');
  };
  const mainland=field(start({}));
  const islands={islandiness:95};
  const sampled=field(start(islands));
  const {baseClimate,cols,coast}=sampled;
  assert.notDeepEqual(coast.a,mainland.coast.a);
  // Compare cells that are land in both runs. Masking an unchanged
  // rectangle of temperature values would fail this check.
  assert.ok(baseClimate.some((value,i)=>value!==mainland.baseClimate[i] &&
    TD.tileN(coast,i%cols,Math.floor(i/cols))===4 &&
    TD.tileN(mainland.coast,i%cols,Math.floor(i/cols))===4));
  const capture=build.capture();
  const {step,marks}=capture.replay('atlas/terrain/climate/air-masses');
  assert.ok(marks.length>0);
  assert.equal(marks.length,step.indicators.anchored);
  for (const {x,y} of marks) assert.ok(TD.tileN(coast,Math.floor(x),Math.floor(y))>=3);
  assert.deepEqual(start({...islands,hilliness:2,regionGrammar:true,regionInfluence:75,rivers:0}).ran,[]);
  const terrain=build.resume('terrain').previews.find(p=>p.view.id==='terrain').data;
  for (const [j,m] of terrain.shapes.material.entries()) {
    const i=j>>2;
    assert.equal(!!m,!!TD.triIn(coast,i%cols,Math.floor(i/cols),j&3));
  }
  assert.deepEqual(start({...islands,straightness:75}).ran,['base','climate']);
});

test('terrain checkpoints are isolated and Final combines existing outputs without running analysis',()=>{
  const build=WorldObjects.createBuilder(),store=Steps.previews();
  const apply=result=>{store.apply(structuredClone(result.previews));return result.ran;};
  const options={regionInfluence:80,regionGrammar:true};
  assert.deepEqual(apply(build.to('base',3,160,120,options)),['base']);
  const base=structuredClone(store.read('base'));
  assert.deepEqual(Object.keys(base).sort(),['altitude','coast','cols','pitch','rows']);
  assert.deepEqual(store.views().filter(v=>v.parent==='terrain').map(v=>v.id),['base','climate']);
  assert.deepEqual(apply(build.resume('climate')),['climate']);
  const climate=structuredClone(store.read('climate'));
  assert.deepEqual(Object.keys(climate).sort(),['altitude','baseClimate','coast','cols','pitch','rows']);
  assert.deepEqual(apply(build.resume('terrain')),['draft','influence','terrain']);
  const terrain=structuredClone(store.read('terrain'));
  for (const field of ['regions','subs','owner','regionTriangles','depthCorners','objects','graph'])
    assert.ok(!(field in terrain));
  assert.throws(()=>store.read('final'),/Pending/);
  assert.deepEqual(apply(build.resume('final')),['regions','subregions','depth','map','objects','interiors','items','gameplay']);
  const final=store.read('final');
  assert.equal(final.objects,store.read('objects').objects);
  assert.equal(final.shapes,store.read('terrain').shapes);
  assert.equal(final.regionTriangles,store.read('regions').regionTriangles);
  assert.equal(final.depthCorners,store.read('depth').depthCorners);
  assert.ok(!('graph' in final));
  assert.deepEqual(store.pending('connectivity'),['connectivity']);
  assert.deepEqual(apply(build.resume('connectivity')),['connectivity']);
  assert.deepEqual(apply(build.resume('final')),[]);
  assert.deepEqual(store.read('base'),base);
  assert.deepEqual(store.read('climate'),climate);
  assert.deepEqual(store.read('terrain'),terrain);
  assert.deepEqual(store.read('final'),final);
  apply(build.to('terrain',4,160,120,options));
  assert.throws(()=>store.read('final'),/Pending/);
});

test('preview declarations cannot add future or unrelated generation work',()=>{
  const later={id:'later',needs:['early'],run:()=>({b:2}),preview:{renderer:'layers'}};
  const sibling={id:'sibling',run:()=>({c:3}),preview:{renderer:'layers'}};
  for (const input of ['later','sibling','early']) {
    const early={id:'early',run:()=>({a:1}),preview:{renderer:'layers',inputs:[input]}};
    assert.throws(()=>Steps.program([early,later,sibling]),/cannot read non-ancestor/);
  }
  assert.throws(()=>Steps.program([{id:'combined',composite:{inputs:['sibling']}},
    {id:'early',needs:['combined'],run:()=>({})},sibling]),/cannot depend on a composite/);
});

test('detailed view follows only active dependencies of the selected output and respects checkpoints',()=>{
  let sourceRuns=0,branchRuns=0;
  const program=Steps.program([
    {id:'result',needs:['optional','source'],group:'world/plan',traceKey:'layout',
      preview:{title:'Layout',renderer:'terrain'},run({steps,inputs}) {
        branchRuns++;
        steps.run('pick',()=>steps.reject('Already claimed'));
        steps.run('pick',()=>steps.indicator('score',inputs.source.score));
        return {placed:1};
      }},
    {id:'optional',needs:['other'],when:c=>c.enabled,reason:'Inactive',run:()=>({})},
    {id:'source',run(){sourceRuns++;return {score:4};}},
    {id:'other',run:()=>({})},
    {id:'later',needs:['result'],run:()=>({})},
    {id:'compose',composite:{inputs:['result'],renderer:'terrain'}}
  ]);
  program.configure({enabled:false});
  program.run(Steps.idle,program.defaults);
  const {nodes}=program.subgraph('compose');
  assert.deepEqual(nodes.map(n=>n.id),['optional','source','result','compose']);
  assert.deepEqual(nodes.map(n=>n.inputs),[[],[],['optional','source'],['result']]);
  assert.equal(nodes[0].reason,'Inactive');
  assert.equal(nodes.at(-1).composite,true);
  assert.throws(()=>program.subgraph('result','later'),/outside/);
  assert.deepEqual([sourceRuns,branchRuns],[1,1]);
  const {events}=program.subgraph('compose','result');
  assert.deepEqual(events.map(e=>e.id),['world/plan/layout','world/plan/layout/pick','world/plan/layout/pick#2']);
  assert.equal(events[1].reason,'Already claimed');
  assert.equal(events[2].indicators.score,4);
  assert.deepEqual([sourceRuns,branchRuns],[1,2]);
  assert.deepEqual(program.run(Steps.idle,['result']).ran,[]);
  program.configure({enabled:true});
  assert.deepEqual(program.subgraph('result').nodes.map(n=>n.id),['other','optional','source','result']);
  assert.throws(()=>program.subgraph('result','result'),/Build/);
});

test('detailed view exposes all grammar attempts without leaking other passes or changing the world',()=>{
  const build=WorldObjects.createBuilder();
  const result=build.to('final',2,160,120,{regionGrammar:true});
  const store=Steps.previews();
  store.apply(result.previews);
  const original=structuredClone(store.read('final'));
  const all=build.capture({request:'final'}).events;
  const {nodes,events}=build.subgraph('final','objects');
  assert.ok(!nodes.some(n=>n.id==='connectivity'));
  assert.ok(events.some(e=>e.key==='rewrite'));
  const comparable=({id,status,reason,indicators})=>({id,status,reason,indicators});
  assert.deepEqual(events.map(comparable),
    all.filter(e=>e.id==='objects' || e.id.startsWith('objects/')).map(comparable));
  assert.deepEqual(build.subgraph('climate').nodes.map(n=>n.id),['base','climate']);
  assert.throws(()=>build.subgraph('regions','subregions'),/outside/);
  assert.deepEqual(build.resume('final').ran,[]);
  assert.deepEqual(store.read('final'),original);
});

test('detailed dependencies fold earlier categories without expanding siblings or later views',()=>{
  const build=WorldObjects.createBuilder();
  build.to('final',4,160,120,{regionInfluence:50});
  const nodes=target=>build.subgraph(target).nodes;
  assert.deepEqual(nodes('terrain').map(n=>n.id),['base','climate','draft','influence','local-plan','terrain']);
  assert.deepEqual(nodes('regions').map(n=>n.id),['terrain','regions']);
  const sub=nodes('subregions');
  assert.deepEqual(sub.map(n=>n.id),['terrain','regions','subregions']);
  assert.equal(sub[0].reference,true);
  assert.equal(sub[0].title,'Terrain');
  assert.deepEqual(sub[1].inputs,['terrain']);
  assert.deepEqual(sub[2].inputs,['terrain','regions']);
  const final=nodes('final');
  assert.deepEqual(final.filter(n=>n.reference).map(n=>n.title),['Terrain','Regions']);
  assert.deepEqual(final.find(n=>n.id==='depth').inputs,['terrain','regions']);
  assert.equal(final.at(-1).preview,'final');
  assert.ok(final.every((n,i)=>n.inputs.every(id=>final.slice(0,i).some(d=>d.id===id))));
});

test('maps are materialized only for the selected operation, before any subsequent edits',()=>{
  let projections=0;
  const program=Steps.program([
    {id:'sample',run({steps}){
      const data=new Uint8Array([1]);
      steps.run('mask',()=>steps.result('height',()=>{projections++;return {data};}));
      steps.run('edit',()=>{data[0]=9;});
      steps.run('bad',()=>steps.result('height',()=>({}),'later'));
      return data;
    }},
    {id:'later',needs:['sample'],preview:{renderer:'height'},run:()=>({})}
  ]);
  program.configure({});
  program.run(Steps.idle,['later']);
  const {events}=program.subgraph('sample','sample');
  assert.equal(events[1].renderer,'height');
  assert.equal(events[2].renderer,undefined);
  assert.equal(projections,0);
  const {result}=program.subgraph('sample','sample','sample/mask');
  assert.equal(projections,1);
  assert.equal(result.data.data[0],1);
  assert.equal(program.read('sample')[0],9);
  assert.throws(()=>program.subgraph('sample','sample','sample/edit'),/no map/);
  assert.throws(()=>program.subgraph('sample','sample','sample/bad'),/outside step inputs/);
  assert.throws(()=>program.subgraph('sample','sample','later'),/outside selected step/);
});

test('detailed maps stop before rivers, later objects and travel analysis',()=>{
  const build=WorldObjects.createBuilder();
  build.to('connectivity',2,320,240,{regionSize:2});
  const read=(id,operation)=>build.subgraph(id,id,operation).result.data;
  const walls=read('terrain','atlas/terrain/relief/walls');
  assert.equal(walls.shapes.riverTiles,undefined);
  const channels=read('terrain','atlas/terrain/relief/rivers/channels');
  const rivers=read('terrain','atlas/terrain/relief/rivers');
  assert.deepEqual(channels.shapes.riverTiles,rivers.shapes.riverTiles);
  assert.equal(channels.shapes.channelShade,undefined);
  assert.ok(rivers.shapes.riverTiles);
  assert.equal(rivers.shapes.channelShade,undefined);
  const cities=read('objects','objects/settlements/cities');
  assert.ok(cities.objects.some(o=>o.kind==='bridge'));
  assert.ok(cities.objects.every(o=>o.kind==='city'||o.requiredBy!=null));
  const links=read('connectivity','connectivity/connections');
  assert.ok(links.graph.links.length);
  assert.ok(links.graph.links.every(e=>e.cut===undefined));
  assert.equal(links.graph.cities,undefined);
  const topology=read('connectivity','connectivity/topology');
  assert.ok(topology.graph.links.every(e=>typeof e.cut==='boolean'));
  assert.equal(topology.graph.cities,undefined);
  assert.deepEqual(build.resume('connectivity').ran,[]);
});

test('river step replay separates reach planning, bank geometry and junctions',()=>{
  const build=WorldObjects.createBuilder();
  build.to('terrain',4,160,120,{riverSize:2});
  const parent='atlas/terrain/relief/rivers/channels';
  const inspect=id=>build.subgraph('terrain','terrain',id);
  const runs=inspect().events.find(e=>e.id===parent+'/reaches');
  assert.ok(runs.indicators.reaches>0);
  assert.equal(runs.renderer,undefined);
  const banks=inspect(parent+'/banks').result.data.shapes;
  const joined=inspect(parent+'/junctions').result.data.shapes;
  const complete=inspect(parent).result.data.shapes;
  assert.ok(banks.riverTiles.some(Boolean));
  assert.ok(joined.riverTiles.some((m,i)=>m!==banks.riverTiles[i]));
  assert.ok(complete.riverTiles.some((m,i)=>m!==joined.riverTiles[i]));
  assert.equal(joined.channelShade,undefined);
  assert.deepEqual(inspect(parent+'/banks').result.data.shapes,banks);
});
