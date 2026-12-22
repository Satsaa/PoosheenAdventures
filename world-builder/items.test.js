'use strict';
const test=require('node:test');
const assert=require('node:assert/strict');
const Builder=require('./objects.js');
const I=require('./interiors.js');
const C=require('./connectivity.js');
const Routes=require('./item-routes.js');
const Items=require('./items.js');
const Steps=require('./steps.js');

const edge=(from,to,id=from+'-'+to,extra={})=>({id,from,to,site:id,...extra});
const slot=(node,x)=>({node,tile:[x,1],kind:'field'});
const tool=(id,node,...grants)=>({node,id,grants});
const gate=(id,...needs)=>({id,needs});
const survey={
  graph:{start:1,edges:[edge(1,2),edge(2,3)]},
  sites:[{id:'1-2',kind:'reef'},{id:'2-3',kind:'mill'}],
  slots:[slot(1,1),slot(1,2),slot(2,3)]
};
const catalog={
  items:{
    conch:{name:'Conch',grants:['call']},
    reed:{name:'Reed',grants:['breathe']},
    crank:{name:'Crank',grants:['turn']}
  },
  interactions:{
    dive:{name:'Dive',needs:[['call','breathe']],match:{kind:['reef']}},
    wheel:{name:'Wheel',needs:[['turn']],match:{kind:['mill']}}
  }
};

test('custom content composes two abilities then unlocks a third without code changes',()=>{
  const plan=Items.plan(survey,{itemCatalog:catalog,itemComplexity:2},()=>0);
  assert.deepEqual(plan.waves.map(w=>w.found),[['conch','reed'],['crank'],[]]);
  assert.deepEqual(plan.waves.map(w=>w.opened),[[],['1-2'],['2-3']]);
  assert.deepEqual(plan.pickups.map(t=>t.tile[0]),[1,2,3]);
  assert.deepEqual(plan.pickups[0].dependents,['crank']);
  assert.equal(plan.pickups[0].access,2);
  const fewer=Items.plan(survey,{itemCatalog:catalog,'interactions-wheel':0},()=>0);
  assert.deepEqual(fewer.pickups.map(t=>t.id),['conch','reed']);
  assert.deepEqual(Items.plan(survey,{itemCatalog:catalog,'items-reed':0},()=>0).gates.map(g=>g.id),['2-3']);
  const disabled=structuredClone(catalog);
  disabled.items.conch.weight=0;
  const reduced=Items.plan(survey,{itemCatalog:disabled},()=>0);
  assert.deepEqual(reduced.gates.map(g=>g.id),['2-3']);
  assert.throws(()=>Items.compile({...catalog,items:{bad:{grants:[]}}}),/Invalid item/);
});

test('multiple routes, alternate abilities, visit clauses and circular placements',()=>{
  const g={start:1,edges:[edge(1,2,'a'),edge(1,2,'b'),edge(2,3,'c',{requires:4}),edge(2,4,'d')]};
  const gates=[gate('a',['power']),gate('b',['fly'],['turn','light']),gate('d',['turn'])];
  const p=[tool('two',1,'turn','light'),tool('last',3,'power')];
  const result=Routes.solve(g,gates,p);
  assert.deepEqual(result.waves.map(w=>w.found),[['two'],['last'],[]]);
  assert.deepEqual([...result.seen],[1,2,4,3]);
  assert.deepEqual([...Routes.solve(g,gates,[{...p[0],node:2}]).seen],[1]);
  assert.deepEqual([...Routes.explore(g,gates,new Set(['fly']))],[1,2]);
});

test('directed drops retain an independent return in every inventory state',()=>{
  const graph={start:1,edges:[edge(1,2,'drop',{oneWay:true}),edge(2,3),edge(3,1),edge(1,4)]};
  const {reserved}=Routes.protect(graph);
  assert.deepEqual([...reserved].sort(),['2-3','3-1']);
  const p=Items.plan({...survey,graph,sites:graph.edges.map(e=>({id:e.id,kind:'mill'}))},
    {itemCatalog:catalog},()=>0);
  assert.ok(p.gates.every(g=>!reserved.has(g.id)));
  for (const abilities of [new Set(),new Set(['turn'])])
    assert.ok(Routes.explore({...p.graph,start:2},p.gates,abilities).has(1));
  graph.edges[1].requires=4;
  const guarded=Routes.protect(graph).graph;
  assert.ok(!Routes.explore(guarded,[gate('1-4',['turn'])],new Set()).has(2));
  assert.ok(Routes.explore(guarded,[],new Set()).has(2));
});

test('release infeasible barriers and prune superfluous grants',()=>{
  const p=Items.plan({...survey,slots:[]},{itemCatalog:catalog},()=>0);
  assert.deepEqual(p.pickups,[]);
  assert.deepEqual(p.gates,[]);
  const bypass={...survey,graph:{...survey.graph,edges:[...survey.graph.edges,edge(1,3)]}};
  assert.deepEqual(Items.plan(bypass,{itemCatalog:catalog},()=>0).pickups,[]);
});

test('real rewards occupy clear native floor and every tool changes access from the start',()=>{
  const build=Builder.createBuilder();
  let indoors=0,outside=0;
  for (const [seed,w,h] of [[2,160,120],[3,160,120],[30,320,240]]) {
    const {map,objects,interiors,actual,itemPlan:p}=build(seed,w,h);
    const {levels,masks}=C.floors({...Builder.context(map),objects:objects.filter(o=>o.buildings||o.door)});
    const {cells}=C.partition(w,h,levels,masks);
    assert.ok(p.pickups.length);
    const result=Routes.solve(p.graph,p.gates,p.pickups);
    assert.deepEqual(result.waves,p.waves);
    const walking={...p.graph,edges:p.graph.edges.filter(e=>!e.action)};
    const physical=i=>p.graph.exposure?.parent[i]??i;
    assert.deepEqual(new Set([...Routes.explore(walking,[],result.abilities)].filter(Number.isInteger).map(physical)),new Set(actual.visits));
    assert.ok(actual.visits.every(a=>result.seen.has(a)));
    assert.equal(result.open.size,p.gates.length);
    for(const t of p.pickups) {
      const [x,y]=t.tile;
      if(t.interior!=null) {
        indoors++;
        const m=interiors[t.interior];
        assert.equal(I.floor(m)[y*m.w+x],15);
        assert.ok(!m.exits.some(e=>x===e.x && y===e.y));
      } else {
        outside++;
        assert.equal(masks[y*w+x],15);
        assert.equal(cells[y*w+x],physical(t.node));
        assert.ok(!objects.some(o=>o.tiles.some(([a,b])=>x===a && y===b)));
      }
      const rest=p.pickups.filter(q=>q!==t);
      const reduced=Routes.solve(p.graph,p.gates,rest);
      if(t.optional) {
        assert.ok(t.benefit>0);
        assert.ok(p.graph.edges.some(e=>e.action && e.needs &&
          Routes.allows(e.needs,result.abilities) && !Routes.allows(e.needs,reduced.abilities)));
      } else assert.ok(reduced.seen.size<result.seen.size);
    }
  }
  assert.ok(indoors && outside);
});

test('Item replay isolates previews and invalidates construction only for surface rules',()=>{
  const build=Builder.createBuilder(),store=Steps.previews();
  const first=build.to('interiors',2,160,120);
  store.apply(first.previews);
  assert.ok(!first.ran.includes('items'));
  const last=build.resume('final');
  store.apply(last.previews);
  assert.deepEqual(last.ran,['items','gameplay']);
  assert.ok(!('itemPlan' in store.read('interiors')));
  const plan=store.read('final').itemPlan;
  const trace=build.capture();
  assert.ok(trace.events.some(e=>e.id.startsWith('items/discoveries/') && e.indicators['weight.blade']!=null));
  assert.deepEqual(trace.replay('items').outputs.itemPlan,plan);
  const local=build(2,160,120,{'anchors-flower':0});
  assert.deepEqual(local.ran,['items','gameplay']);
  const updated=build(2,160,120,{itemDensity:0});
  assert.deepEqual(updated.ran,['objects','interiors','items','gameplay']);
  assert.deepEqual(updated.itemPlan.pickups,[]);
  assert.deepEqual(updated.itemPlan.gates,[]);
  assert.deepEqual(build(2,160,120).itemPlan,plan);
});

test('unavailable movement providers exclude unreachable obstacle sites and orphaned anchors',()=>{
  const graph={start:1,edges:[
    {from:1,to:2,action:'hook',anchor:'post',needs:[['turn']]},edge(2,3)
  ]};
  const p=Items.plan({...survey,anchors:[{id:'post'}],graph},{itemCatalog:catalog,'items-crank':0},()=>0);
  assert.deepEqual(p.gates,[]);
  assert.deepEqual(p.anchors,[]);
  assert.deepEqual(p.waves,[{reached:[1],opened:[],found:[]}]);
  assert.throws(()=>Items.compile({...catalog,interactions:{bad:{name:'bad',match:{fake:[1]},needs:[['call']]}}}),/Unknown match/);
  assert.throws(()=>Items.compile({...catalog,interactions:{bad:{name:'bad',match:{},needs:[['missing']]}}}),/Unknown ability/);
});

test('every equipment subset permits a way home after an enabled drop or ranged move',()=>{
  const {itemPlan:p,progression,actual}=Builder.createBuilder()(12,320,240);
  assert.ok(actual.edges.some(e=>e.oneWay) && actual.edges.some(e=>e.requires));
  const actions=p.graph.edges.filter(e=>e.action);
  assert.ok(actions.length);
  const keys=[...new Set(p.pickups.flatMap(p=>p.grants))];
  for(let subset=0;subset<2**keys.length;subset++) {
    const held=new Set(keys.filter((_,k)=>subset & 2**k));
    const seen=Routes.explore(p.graph,p.gates,held);
    // Reverse the traversable graph under this exact inventory and visit
    // history. Every reachable location must lead back to the start.
    const edges=p.graph.edges.filter(e=>e.requires==null || seen.has(e.requires)).map(e=>({
      ...e,from:e.to,to:e.from,requires:undefined
    }));
    const back=Routes.explore({...p.graph,edges},p.gates,held);
    for(const node of seen) assert.ok(back.has(node),'Cannot leave '+node+' with '+[...held]);
  }
  for(const goal of progression.dungeons) for(const route of goal.required) {
    const edges=p.graph.edges.filter(e=>e.id!==route);
    if(!route.startsWith('surface:')) continue;
    assert.ok(!Routes.explore({...p.graph,edges},[],new Set(keys)).has(goal.area));
  }
});
