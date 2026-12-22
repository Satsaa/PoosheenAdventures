'use strict';
// Keep an independent reference instance in this test process. Compare
// complete arrays and ordered graph outputs, not just component counts.
const test=require('node:test');
const assert=require('node:assert/strict');

function implementation(js) {
  const saved=process.env.WORLD_BUILDER_JS;
  process.env.WORLD_BUILDER_JS=js?'1':'0';
  try {
    for(const file of ['./rust-core.js','./gen.js','./connectivity.js','./item-routes.js']) delete require.cache[require.resolve(file)];
    // connectivity.js also uses require at call time, so test its JS path
    // using regular array input for the reference partition.
    const core=require('./rust-core.js'),engine=require('./gen.js');
    return {core,engine,items:require('./item-routes.js')};
  } finally {
    if(saved===undefined) delete process.env.WORLD_BUILDER_JS;
    else process.env.WORLD_BUILDER_JS=saved;
  }
}
const js=implementation(true),rust=implementation(false);
const C=require('./connectivity.js');

test('Rust WebAssembly kernels load with a separate JavaScript fallback',()=>{
  assert.equal(rust.core.active,true);
  assert.equal(js.core.active,false);
});

test('targeting shapes and all supercover paths agree with JavaScript',()=>{
  for(const [shape,range,cardinal] of [['disc',5],['disc',12],['rays',13,true],['rays',9,false]]) {
    const points=rust.core.offsets(shape,range,cardinal);
    assert.deepEqual(points,js.core.offsets(shape,range,cardinal));
    for(const [x,y] of points) assert.deepEqual(rust.core.path(x,y),js.core.path(x,y));
  }
});

test('native tile masks, discovery order and every bottleneck agree',()=>{
  const rng=rust.engine.Rng(725);
  for(const [w,h] of [[1,1],[1,122],[300,1],[160,120],[89,76],[231,39]]) {
    const levels=Uint8Array.from({length:w*h},()=>rng.f()<0.8 ? 1 : rng.int(0,4));
    const masks=Uint8Array.from(levels,()=>rng.f()<0.7?15:rng.int(0,15));
    const reference=C.partition(w,h,Array.from(levels),masks);
    assert.deepEqual(rust.core.partition(w,h,levels,masks),reference);
    levels.fill(1);
    masks.fill(15);
    assert.deepEqual(C.partition(w,h,levels,masks),C.partition(w,h,Array.from(levels),masks));
  }
});

test('directed edges preserve order, parallel links and cyclic visit conditions',()=>{
  const rng=rust.engine.Rng(308);
  for(let n=1;n<80;n++) {
    const id=()=>rng.int(0,n-1),start=id();
    const edges=Array.from({length:n*3},()=>({from:id(),to:id(),oneWay:rng.chance(0.7),
      requires:rng.chance(0.6)?id():undefined}));
    assert.deepEqual(rust.core.reachable(start,n,edges),js.core.reachable(start,n,edges));
  }
});

test('Wasm atlas matches JS climate, relief, water depth and region ownership',()=>{
  const native=rust.engine.createAtlasBuilder(),reference=js.engine.createAtlasBuilder();
  for(const args of [[5,160,120,{}],[30,223,191,{regionInfluence:70,islandiness:65,regionGrammar:true}],
     [22,1411,69,{waterDepth:2,straightness:100,regionSizeVariability:0.6}]]) {
    const a=native(...args).map,b=reference(...args).map;
    assert.deepEqual(a.grid,b.grid);
    assert.deepEqual(a.shapes,b.shapes);
    assert.deepEqual(a.regions,b.regions);
    assert.deepEqual(a.subs,b.subs);
  }
});

test('multi-source expansion selects the cheapest detour and stable parent on ties',()=>{
  const links=[{a:1,b:2,cost:12},{a:3,b:2,cost:2},{a:1,b:3,cost:1},
    {a:4,b:2,cost:2},{a:5,b:4,cost:1}];
  const expected={order:[1,5,3,4,2],parent:Int32Array.from([-1,-1,3,1,5,-1,-1])};
  for(const core of [js.core,rust.core]) {
    assert.deepEqual(core.expansion(7,[5,1],links),expected);
    assert.deepEqual(core.expansion(7,[1,5,1],links.toReversed()),expected);
    assert.throws(()=>core.expansion(3,[1],[{a:0,b:1,cost:-1}]),/Invalid expansion/);
  }
  const rng=rust.engine.Rng(41);
  for(let n=1;n<80;n++) {
    const id=()=>rng.int(0,n-1),roots=[id(),id()];
    const graph=Array.from({length:5*n},()=>({a:id(),b:id(),cost:rng.int(1,8)/3}));
    assert.deepEqual(rust.core.expansion(n,roots,graph),js.core.expansion(n,roots,graph));
  }
});

test('inventory waves match with directed moves, visits and arbitrary ability sets',()=>{
  assert.equal(typeof rust.core.inventory,'function');
  const rng=rust.engine.Rng(307);
  for(let n=1;n<80;n++) {
    const name=i=>i%2?'room:'+i:i;
    const id=()=>name(rng.int(0,n-1));
    const key=()=>'ability:'+rng.int(0,n-1);
    const needs=()=>[[key(),key()],[key()]];
    const gates=Array.from({length:n},(_,i)=>({id:i,needs:needs()}));
    const edges=Array.from({length:n*5},()=>({from:id(),to:id(),oneWay:rng.chance(0.65),
      requires:rng.chance(0.3)?id():undefined,site:rng.chance(0.5)?rng.int(0,n-1):undefined,
      needs:rng.chance(0.25)?needs():undefined}));
    const pickups=Array.from({length:n},(_,i)=>({node:i%5?id():0,id:i,grants:[key(),'ability:'+i]}));
    const args=[{start:0,edges},gates,pickups];
    assert.deepEqual(rust.items.solve(...args),js.items.solve(...args));
  }
});
