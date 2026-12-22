'use strict';
const test=require('node:test');
const assert=require('node:assert/strict');
const Builder=require('./objects.js');
const Interiors=require('./interiors.js');
const Oxygen=require('./oxygen.js');
const Routes=require('./item-routes.js');
const Exposure=require('./exposure.js');
const Steps=require('./steps.js');

test('a climate strip divides a walking area even with the same mild land on both sides',()=>{
  const map={seed:4,width:7,grid:{pitch:1,cols:7,
    regionTriangles:Array(28).fill(0),subTriangles:[0,0,1,1,1,0,0].flatMap(id=>Array(4).fill(id)),
    temperature:[131,131,0,0,0,131,131]}};
  const walking={cells:Array(7).fill(1),masks:Array(7).fill(15)};
  const rule={id:'freeze',weight:10000,region:1,subregion:1,extreme:0,band:.3,ability:'warmth'};
  const {cells,edges,zones,owner}=Exposure.survey(map,walking,{x:0,y:0},1,{exposure:[rule]},Steps.idle);
  assert.deepEqual([...cells],[1,1,2,2,2,3,3]);
  const g=Exposure.apply({edges,start:1,exposure:{zones,owner}},[],Steps.idle);
  assert.deepEqual([...Routes.explore(g,[],new Set())],[1]);
  assert.deepEqual([...Routes.explore(g,[],new Set(['warmth']))],[1,2,3]);
});

test('both temperature scales and every alternate dungeon entrance require reachable gear',()=>{
  const build=Builder.createBuilder(),world=build(2,320,240);
  const {itemPlan:p,interiors,objects,map}=world;
  const {owner,zones}=p.graph.exposure;
  assert.deepEqual(new Set(Object.values(owner).map(z=>zones[z-1].scope)),new Set(['region','subregion']));
  const wet=interiors.find(m=>m.diving && m.exits.length>1);
  assert.ok(wet);
  const water=wet.exits.find(e=>e.form==='dive');
  const ctx=Builder.context(map);
  assert.ok(ctx.tile(...water.door).wet);
  assert.equal(ctx.tile(...water.front).kind,'ground');
  assert.equal(objects[water.object].variant,'dive');
  for(const key of ['warmth','cooling','dive']) {
    const held=new Set(p.pickups.flatMap(t=>t.grants).filter(k=>k!==key));
    const seen=Routes.explore(p.graph,[],held);
    const tool=p.pickups.find(t=>t.grants.includes(key));
    assert.ok(tool && seen.has(tool.node) && tool.access>0);
    for(const node of seen) {
      assert.notEqual(zones[owner[node]-1]?.ability,key);
      if(key==='dive') assert.ok(!String(node).startsWith('room:'+wet.id+':'));
    }
  }
  const {mask,links}=Interiors.parts(wet);
  assert.equal(wet.diving.costs.length,links.length);
  assert.ok(wet.diving.costs.every(n=>n>0 && n<=wet.diving.capacity));
  for(const exit of wet.exits) {
    const breath=Oxygen.reach(wet,mask,exit,false);
    const full=Oxygen.reach(wet,mask,exit);
    assert.ok(mask.some((t,i)=>t && breath[i]<0));
    assert.ok(mask.every((t,i)=>!t || full[i]>0));
    for(const {x,y} of wet.diving.pockets) {
      assert.equal(mask[y*wet.w+x],15);
      assert.equal(full[y*wet.w+x],wet.diving.capacity);
    }
  }
  const disabled=build(2,320,240,{'items-mask':0,'items-winterTunic':0,'items-desertTunic':0});
  assert.equal(disabled.map,map);
  assert.ok(!disabled.interiors.some(m=>m.diving));
  assert.ok(!disabled.objects.some(o=>o.variant==='dive'));
  assert.ok(!disabled.itemPlan.graph.exposure);
});

test('large buildings reserve real wings, a street entrance and connected storeys',()=>{
  const w=Builder.createBuilder()(6,320,240);
  const kinds=new Set();
  for(const o of w.objects) for(const b of o.buildings??[]) if(b.estate) {
    kinds.add(b.kind);
    assert.ok(b.stories>=2 && b.roofs.length>=2);
    assert.equal(b.divisions.length,b.roofs.length-1);
    assert.equal(b.facing,'S');
    assert.deepEqual(b.front,b.road);
    if(b.kind==='castle') assert.ok(b.roofs.some(r=>r.tower));
    const ground=w.interiors.find(m=>m.exits.some(e=>e.form==='door' && String(e.door)===String(b.door)));
    const floors=w.interiors.filter(m=>m.base===ground.base);
    assert.equal(floors.length,b.stories);
    for(const m of floors) {
      assert.ok(m.divisions.length && m.seams.length);
      const {pieces,links}=Interiors.parts(m);
      const seen=new Set([1]);
      for(const i of seen) for(const e of links) {
        if(i===e.from) seen.add(e.to);
        if(i===e.to) seen.add(e.from);
      }
      assert.equal(seen.size,pieces.length);
    }
  }
  assert.deepEqual(kinds,new Set(['palace','castle','abbey']));
  assert.ok(w.interiors.some(m=>m.diving && m.exits.every(e=>e.form!=='dive')));
});

test('a climate rule is withdrawn intact if every tunic location would be behind it',()=>{
  const graph={start:1,edges:[{id:'a',from:1,to:2},{id:'b',from:2,to:3}],
    exposure:{owner:{2:1,3:1},zones:[{ability:'warmth'}]}};
  const itemPlan=require('./items.js').plan({graph,slots:[{node:3,kind:'surface'}],sites:[]},{},()=>.5);
  assert.deepEqual(itemPlan.graph.exposure.owner,{});
  assert.equal(itemPlan.pickups.length,0);
  assert.deepEqual(itemPlan.waves[0].reached,[1,2,3]);
});
