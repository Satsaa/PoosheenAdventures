'use strict';

const test=require('node:test');
const assert=require('node:assert/strict');
const TD=require('./gen.js');
const WorldObjects=require('./objects.js');
const surveyCrossings=require('./crossings.js');

function paved(sites,x,y) {
  const tile=sites.survey(x,y);
  return tile.surface==='street' || tile.underlyingSurface==='street';
}

function connected(points) {
  const keys=new Set(points.map(String));
  assert.equal(keys.size,points.length);
  const stack=[points[0]];
  while (stack.length) {
    const [x,y]=stack.pop();
    if (!keys.delete(x+','+y)) continue;
    stack.push([x+1,y],[x-1,y],[x,y+1],[x,y-1]);
  }
  assert.equal(keys.size,0);
}

// Traverse only shared sides. The center squares of a diagonal deck
// would pass an eight-neighbor flood even if the player fell between them.
function checkSurface(points,masks,sample,connections=[]) {
  const cells=new Map();
  for (const [j,[x,y]] of points.entries()) {
    const mask=masks[j];
    assert.ok([3,6,9,12,15].includes(mask));
    cells.set(x+','+y,mask);
    for (let k=0;k<4;k++) {
      const [dx,dy]=TD.DIRS[(6+k*2)%8];
      assert.equal(sample(x+0.5+dx/3,y+0.5+dy/3),!!(mask & (1<<k)));
    }
  }
  for(const p of connections) cells.set(String(p),15);
  const queue=[points[0]],seen=new Set([String(points[0])]);
  for (const [x,y] of queue) for (let k=0;k<4;k++) {
    if (!(cells.get(x+','+y) & (1<<k))) continue;
    const [dx,dy]=TD.DIRS[(6+k*2)%8],p=[x+dx,y+dy],key=String(p);
    if (!seen.has(key) && cells.get(key)&(1<<(k^2))) {
      queue.push(p);
      seen.add(key);
    }
  }
  assert.equal(seen.size,cells.size);
}

test('object settings are independent of hydrology and can leave the entire world empty',()=>{
  const build=WorldObjects.createBuilder(), args=[3,320,240];
  const initial=build(...args,{});
  const snapshot=structuredClone(initial.map.shapes);
  const none=Object.fromEntries(Object.keys(WorldObjects.settings).map(k=>[k,0]));
  const empty=build(...args,none);
  assert.equal(empty.changed,'objects');
  assert.deepEqual(empty.objects,[]);
  assert.equal(build(...args,none).changed,'none');
  const cities=build(...args,{...none,cities:1}).objects;
  assert.ok(cities.length>0);
  // Crossing settings now participate in planning cities. Unrelated
  // objects still cannot reroll sites or their required connections.
  assert.ok(cities.every(o=>o.kind==='city' && o.role==='Local' && !o.routes.length));
  const planned=build(...args,{villages:0,temples:0,dungeons:0,caves:0}).objects;
  const plans=objects=>objects.filter(o=>o.kind==='city'||o.requiredBy!=null);
  assert.deepEqual(plans(planned),plans(initial.objects));
  assert.ok(build(...args,{cities:0}).objects.every(o=>o.kind!=='city' && o.requiredBy==null));
  assert.ok(build(...args,{...none,villages:1}).objects.every(o=>o.kind==='village'));
  const restored=build(...args,{});
  assert.deepEqual(restored.objects,initial.objects);
  assert.deepEqual(restored.map.shapes,snapshot);
  assert.throws(()=>WorldObjects.generate(restored.map,{docks:NaN}),RangeError);
});

test('native footprints, districts, access and wall support survive different survey pitches',()=>{
  const seen=new Set(),docks=new Set(),stairs=new Set();
  // Include a valley with diagonal mountain crossing candidates.
  for (const [seed,w,h,influence] of [[3,160,120,0],[16,160,120,0],[3,320,240,0],[1,480,360,100],[7,1410,180,0]]) {
    const {map}=TD.generateMap(seed,w,h,{regionInfluence:influence});
    const objects=WorldObjects.generate(map);
    const installed=WorldObjects.index(map,objects);
    const ctx=WorldObjects.context(map),{tile}=ctx;
    const proposals=surveyCrossings(ctx);
    assert.deepEqual(ctx.objects,[]);
    const taken=new Set();
    // Alternatives can overlap. Exercise each one's native deck geometry
    // in isolation as well as all the installed objects together.
    for (const o of [...objects,...proposals]) {
      const proposed=o.id==null;
      const sites=proposed ? WorldObjects.index(map,[{...o,id:0}]) : installed;
      const occupied=proposed ? new Set() : taken;
      seen.add(o.kind);
      const transfers=(o.terraces||[]).flatMap(t=>objects[t.crossing].tiles);
      connected([...o.tiles,...transfers]);
      const samples=o.tiles.map(([x,y])=>{
        assert.ok(x>=0 && x<w && y>=0 && y<h);
        assert.ok(!occupied.has(x+','+y));
        occupied.add(x+','+y);
        return tile(x,y);
      });
      if (o.f&1 && ['dock','bridge'].includes(o.kind)) {
        assert.equal(o.masks.length,o.tiles.length);
        const ports=o.ports.slice(0,o.aprons.length);
        checkSurface([...o.tiles,...ports],[...o.masks,...o.aprons],(x,y)=>sites.at(x,y)?.object===(o.id??0));
        assert.ok(samples.every(p=>!p.fall && p.maxTier<=o.tier));
        seen.add('diagonal '+o.variant);
      }
      if (o.buildings) {
        const streets=new Set(o.streets.map(String));
        connected([...o.streets,...transfers]);
        if (o.streetMasks) {
          assert.equal(o.kind,'city');
          checkSurface(o.streets,o.streetMasks,(x,y)=>paved(sites,x,y),(o.terraces||[]).flatMap(t=>objects[t.crossing].tiles));
          seen.add('avenue');
        }
        if (o.kind==='city') assert.ok(o.districts.length>1);
        else assert.ok(samples.every(t=>t.region===o.region));
        assert.ok(samples.every(t=>t.kind==='ground'));
        for(const [k,d] of o.districts.entries()) {
          const tier=o.terraces?.find(t=>t.district===k)?.tier ?? o.tier;
          for(const p of d.tiles) assert.equal(tile(...p).tier,tier);
        }
        const owners=new Map(),lots=new Set();
        for (const [i,d] of o.districts.entries()) {
          connected(d.tiles);
          for (const p of d.tiles) owners.set(String(p),i);
        }
        assert.equal(owners.size,o.tiles.length);
        for (const b of o.buildings) {
          assert.ok(streets.has(String(b.road)));
          if(b.door) {
            assert.equal(b.facing,'S');
            assert.deepEqual(b.front,[b.door[0],b.door[1]+1]);
            assert.ok(Math.abs(b.front[0]-b.road[0])+Math.abs(b.front[1]-b.road[1])<=1);
            assert.equal(tile(...b.door).tier,b.tier);
            assert.equal(Math.abs(b.front[0]-b.door[0])+Math.abs(b.front[1]-b.door[1]),1);
            const door=sites.survey(b.door[0]+0.5,b.door[1]+0.5);
            assert.equal(door.surface,'entrance');
            assert.equal(sites.subs[door.sub].region,door.region);
            if (o.kind==='city') assert.equal(sites.regions[door.region].kind,'city');
            else assert.equal(door.region,o.region);
            assert.equal(sites.subs[door.sub].name,o.districts[b.district].name);
          } else {
            assert.equal(b.front,undefined);
            assert.equal(b.facing,undefined);
          }
          for (const [x,y,mask] of b.footprint) {
            const k=x+','+y;
            assert.ok([b,b.wing].some(p=>p && x>=p.x && y>=p.y && x<p.x+p.w && y<p.y+p.h));
            assert.ok([3,6,9,12,15].includes(mask));
            assert.ok(!lots.has(k) && !streets.has(k));
            assert.equal(owners.get(k),b.district);
            lots.add(k);
          }
        }
        continue;
      }
      const a=tile(...o.ports[0]);
      assert.equal(a.kind,'ground');
      assert.equal(a.tier,o.tier);
      if (o.door) {
        assert.equal(sites.survey(o.door[0]+0.5,o.door[1]+0.5).surface,'entrance');
        assert.deepEqual(o.ports[0],[o.door[0],o.door[1]+1]);
        if (o.kind==='cave'||o.kind==='dungeon') {
          assert.deepEqual([o.w,o.h],[1,1]);
          assert.deepEqual(o.tiles,[o.door]);
          assert.deepEqual(o.parts.map(p=>[p.x,p.y,p.w,p.h]),[[...o.door,1,1]]);
        }
        if (o.embedded) {
          assert.ok(o.wallTiers>=(o.kind==='temple'?2:1));
          for (const [x,y] of o.tiles) {
            const t=tile(x,y);
            assert.equal(t.kind,'wall');
            assert.equal(t.f,2);
            assert.equal(t.tier,o.tier+1+Math.floor((o.door[1]-y)/2));
          }
          seen.add('embedded '+o.kind);
        } else if(o.variant==='dive') {
          assert.ok(o.portal.diving && samples.every(t=>['sea','water'].includes(t.kind) && !t.river && !t.rock));
          assert.equal(tile(...o.ports[0]).kind,'ground');
        } else assert.ok(samples.every(p=>p.kind==='ground' && p.tier===o.tier));
      } else if (o.kind==='dock') {
        assert.ok(samples.every((p,k)=>!p.river && !p.rock &&
          (['sea','water'].includes(p.kind) || (o.masks && k>=o.length && o.masks[k]!==15))));
        docks.add(o.f);
        seen.add(o.variant);
      } else {
        const b=tile(...o.ports[1]);
        assert.equal(b.kind,'ground');
        assert.equal(b.tier,o.kind==='bridge'?o.tier:o.tier-1);
        if (o.f&1) {
          assert.equal(o.tiles.length,3*o.length+2);
          assert.equal(o.masks.filter(m=>m===15).length,o.length);
        } else assert.equal(o.tiles.length,o.width*o.length);
        if (o.kind==='bridge') {
          seen.add(o.variant);
          assert.ok(samples.every(p=>!p.fall));
          if (o.variant==='mountain') assert.ok(samples.some(p=>p.tier<o.tier && p.kind==='ground'));
          else assert.ok(samples.every((p,k)=>!p.rock && (p.wet ||
            (o.masks && o.masks[k]!==15 && p.kind==='ground' && p.tier===o.tier))));
        } else {
          assert.ok(samples.every(p=>p.kind==='wall' && p.f===o.f && p.tier===o.tier));
          if (o.kind==='opening') assert.equal(o.f,2);
          else stairs.add(o.f);
          assert.equal(o.length,o.f===2?2:1);
        }
      }
    }
    if (influence) {
      const alt=WorldObjects.generate(map,{temples:0,dungeons:3});
      assert.ok(alt.some(o=>o.kind==='dungeon' && o.embedded));
      assert.ok(!alt.some(o=>o.kind==='temple'));
    }
  }
  for(const name of ['city','village','stairs','opening','cave','dungeon','temple','embedded temple',
    'water','river','mountain','simple','complex','avenue','diagonal water','diagonal river',
    'diagonal mountain','diagonal simple','diagonal complex']) assert.ok(seen.has(name),name);
  assert.deepEqual(stairs,new Set([2,6]));
  assert.deepEqual(docks,new Set([0,1,2,3,4,5,6,7]));
});

test('bridge savings measure a walk around the bank, including an existing crossing',()=>{
  const {walkingDetour}=require('./crossings.js');
  const span={ports:[[3,6],[9,6]],length:5};
  const banks=(x,y)=>x<=3 || x>=9 ? 15 : 0;
  assert.equal(walkingDetour(span,14,15,(x,y)=>banks(x,y)||y<6?15:0),2);
  assert.equal(walkingDetour(span,14,15,banks),Infinity);
  assert.equal(walkingDetour(span,14,15,(x,y)=>banks(x,y)||y===10?15:0),8);
  assert.equal(walkingDetour(span,14,15,(x,y)=>banks(x,y)||y===10&&x!==7?15:0),Infinity);
});

test('bridge detours use open sides of diagonal banks without passing through their wet halves',()=>{
  const {walkingDetour}=require('./crossings.js');
  const span={ports:[[0,1],[2,1]],length:1};
  const dry=[6,15,12, 15,0,15];
  const route=()=>walkingDetour(span,3,2,(x,y)=>dry[y*3+x]);
  assert.equal(route(),2);
  dry[0]=9;
  assert.equal(route(),Infinity);
});

test('a diagonal span gives no savings over a walk with the same number of shared sides',()=>{
  const {walkingDetour}=require('./crossings.js');
  const span={ports:[[1,1],[9,9]],length:7,f:1};
  assert.equal(walkingDetour(span,12,12,(x,y)=>x===1 || y===9 ? 15 : 0),0);
  assert.equal(walkingDetour(span,12,12,(x,y)=>x===1 || y===10 ? 15 : 0),2);
});

test('bridge weights reward short spans and savings, with a gentler penalty for a new branch',()=>{
  const width=80,height=80;
  const cells=new Int32Array(width*height),masks=new Uint8Array(cells.length);
  // A central island with independent banks on opposite sides.
  for (let i=0;i<cells.length;i++) {
    const x=i%width;
    cells[i]=x<=25 ? 1 : x>=29 && x<=34 ? 2 : x>=38 ? 3 : 0;
    masks[i]=cells[i]?15:0;
  }
  const span=(x,y,n=3,f=0)=>({kind:'bridge',ports:[[x,y],[x+n+1,y+(f?n+1:0)]],length:n,f});
  const network=surveyCrossings.bridgeNetwork(width,height,cells,masks);
  const close=span(25,12),far=span(25,65),hub=span(34,12);
  const initial=network.measure(close);
  assert.ok(initial.weight>network.measure(span(25,12,3,1)).weight);
  assert.ok(initial.weight>network.measure(span(25,12,8)).weight);
  assert.ok(network.measure(span(25,12,8)).weight>0);
  network.install(span(25,10));
  const duplicate=network.measure(close),branch=network.measure(hub);
  assert.equal(duplicate.detour,4);
  assert.ok(duplicate.weight>0 && duplicate.weight<0.01*initial.weight);
  assert.ok(network.measure(span(25,21)).weight>duplicate.weight);
  assert.equal(network.measure(far).weight,initial.weight);
  assert.ok(branch.weight>initial.weight*0.5 && branch.weight<initial.weight);
  assert.equal(branch.detour,Infinity);
  network.install(span(25,30));
  assert.ok(network.measure(close).pressure>duplicate.pressure);
});

test('same-area shortcuts compete according to the actual dry route around a waterway',()=>{
  const width=11,height=48;
  const cells=new Int32Array(width*height),masks=new Uint8Array(cells.length);
  for (let i=0;i<cells.length;i++) if (i<width || i%width<4 || i%width>=7) {
    cells[i]=1;
    masks[i]=15;
  }
  const network=surveyCrossings.bridgeNetwork(width,height,cells,masks);
  const measure=y=>network.measure({ports:[[3,y],[7,y]],length:3,f:0});
  assert.equal(measure(1).detour,2);
  assert.equal(measure(14).detour,28);
  assert.ok(measure(14).weight>100*measure(1).weight);
  assert.ok(measure(1).weight>0);
  assert.ok(measure(40).weight>measure(14).weight);
});

test('city blocks can have diagonal avenues and keep the market in one district',()=>{
  const {map,objects}=WorldObjects.createBuilder()(2,320,240,{regionSize:2,cities:2,villages:1.5});
  const sites=WorldObjects.index(map,objects);
  const cities=objects.filter(o=>o.kind==='city');
  assert.ok(cities.some(o=>o.streetMasks));
  assert.ok(cities.some(o=>!o.streetMasks));
  for (const o of cities) {
    const market=sites.at(o.x+0.5,o.y+0.5).sub;
    assert.equal(sites.subs[market].kind,'market');
    for (const [x,y] of o.square) assert.equal(sites.at(x+0.5,y+0.5).sub,market);
    if (o.streetMasks) checkSurface(o.streets,o.streetMasks,(x,y)=>paved(sites,x,y),(o.terraces||[]).flatMap(t=>objects[t.crossing].tiles));
  }
});

test('same frontage favors sea docks and two-wide openings while allowing other widths',()=>{
  const width=192,height=23,size=width*height;
  const faces=[{poly:[[0,7],[width,7],[width,5],[0,5]],tier:1,f:2}];
  const shapes={faces,material:new Uint8Array(size*4).fill(1),lakeBits:new Uint8Array(size),
    riverTiles:new Uint8Array(size)};
  const grid={pitch:1,cols:width,rows:height};
  const street=new Map(Array.from({length:width},(_,x)=>[10*width+x,0]));
  const widths=[],docks={sea:0,water:0};
  for (const kind of ['sea','water']) {
    shapes.material.fill(kind==='sea'?0:1,11*width*4);
    shapes.lakeBits.fill(kind==='water'?15:0,11*width);
    for(let seed=1;seed<=24;seed++){
      const ctx=WorldObjects.context({seed,width,height,grid,shelves:()=>shapes,shapes},
        {bridges:0,stairs:0,openings:kind==='sea'?1:0});
      for (const [i,id] of street) ctx.street.set(i,id);
      ctx.tile=(x,y)=>y>=11?{kind,tier:0,depth:1}:y>=5&&y<7?
        {kind:'wall',tier:1,f:2}:{kind:'ground',tier:y<5?1:0};
      const options=surveyCrossings(ctx);
      assert.deepEqual(ctx.objects,[]);
      for(const o of options) {
        if(o.kind==='dock') docks[kind]++;
        if(o.kind==='opening') widths.push(o.width);
      }
    }
  }
  assert.ok(docks.water>0 && docks.water<docks.sea/4);
  assert.ok(widths.includes(1) && widths.filter(w=>w===1).length<widths.length/10);
  assert.ok(widths.filter(w=>w===2).length>widths.length/2);
  assert.ok(widths.some(w=>w>3));
});

test('city edges claim dry wedges and enclosed shelves without extending into open land',()=>{
  const {fitCityEdges}=require('./settlements.js');
  const tiles=[];
  for (let x=5;x<15;x++) for (let y=6;y<10;y++) tiles.push([x,y]);
  const ward={tiles,kind:'market',name:'Market'};
  const city={id:0,x:10,y:8,kind:'city',tier:2,tiles,districts:[ward],buildings:[],streets:[]};
  const width=20,height=16;
  const tile=(x,y)=>{
    if (y===4) return {groundMask:0,groundTier:-1};
    if (y===5 && x===5) return {groundMask:6,groundTier:2};
    if (y===5 && x===14) return {groundMask:4,groundTier:2};
    if (x===15) return {groundMask:15,groundTier:3};
    return {groundMask:15,groundTier:2};
  };
  fitCityEdges({width,height,seed:1,TD,tile,objects:[city],yards:new Set()});
  const sites=WorldObjects.index({width,height,regions:[],subs:[]},[city]);
  for (let x=5;x<15;x++) assert.equal(sites.at(x+0.5,5.9)?.object,city.id);
  assert.equal(sites.at(5.1,5.5),undefined);
  assert.equal(sites.at(14.1,5.5),undefined);
  assert.equal(sites.at(14.9,5.5),undefined);
  assert.equal(sites.at(10.5,3.5),undefined);
  assert.equal(sites.at(15.5,7.5),undefined);
  assert.equal(sites.at(10.5,10.5),undefined);
  assert.equal(sites.at(4.5,7.5),undefined);
});

test('A junction city owns its northern shelf',()=>{
  const {map,objects}=WorldObjects.createBuilder()(2,320,240,{regionSize:2});
  const sites=WorldObjects.index(map,objects);
  const city=objects.find(o=>o.kind==='city' && o.x===199 && o.y===113);
  for (let y=102;y<=103;y++) for (let x=188;x<=193;x++) {
    const cell=sites.survey(x+0.5,y+0.8);
    assert.equal(cell.object,city.id);
    assert.equal(cell.surface,'yard');
  }
});

test('A junction city owns the dry ground under its diagonal bridge',()=>{
  const {map,objects}=WorldObjects.createBuilder()(27,320,240,{regionSize:2,bridges:2,cities:3});
  const sites=WorldObjects.index(map,objects);
  const city=objects.find(o=>o.kind==='city' && o.x===106 && o.y===149);
  assert.equal(city.role,'Junction');
  const bank=sites.survey(117.5,135.9),deck=sites.survey(117.5,135.1);
  assert.equal(bank.surface,'yard');
  assert.equal(bank.object,city.id);
  assert.equal(deck.surface,'bridge');
  assert.equal(objects[deck.object].requiredBy,city.id);
  assert.equal(deck.sub,bank.sub);
  assert.equal(deck.region,bank.region);
});

test('city diagonals stay straight across streets, districts and two-tile offsets',()=>{
  const {fitCityEdges}=require('./settlements.js');
  const width=32,height=24,tiles=[],streets=[[17,9],[18,10]];
  const districts=['market','crafts'].map(kind=>({kind,tiles:[]}));
  // A two-row jog followed by a staircase through a street and a ward seam.
  for (let y=5;y<18;y++) {
    const end=y<7 ? 10 : Math.min(20,15+y-7);
    for (let x=4;x<=end;x++) {
      tiles.push([x,y]);
      districts[Number(x>=18)].tiles.push([x,y]);
    }
  }
  const city={id:0,x:8,y:10,kind:'city',tier:1,tiles,districts,buildings:[],streets};
  const tile=()=>({groundMask:15,groundTier:1});
  const yards=new Set();
  fitCityEdges({width,height,seed:1,TD,tile,objects:[city],yards});
  const sites=WorldObjects.index({width,height,regions:[],subs:[],survey:()=>({})},[city]);
  for (const [x,y] of [[11,5],[12,6],...[7,8,9,10,11].map(y=>[y+9,y])]) {
    assert.equal(sites.at(x+0.2,y+0.8)?.object,city.id);
    assert.equal(sites.at(x+0.8,y+0.2),undefined);
    assert.ok(yards.has(y*width+x));
  }
  for (const [x,y] of streets) assert.equal(sites.survey(x+0.9,y+0.1).surface,'street');
});

test('nearby villages leave the planned city diagonal intact',()=>{
  const build=WorldObjects.createBuilder();
  const {map,objects}=build(11,320,240,{});
  const sites=WorldObjects.index(map,objects);
  const city=objects.find(o=>o.kind==='city' && o.x===133 && o.y===63);
  const clean=build(11,320,240,{villages:0}).objects.find(o=>o.id===city.id);
  assert.deepEqual(city,clean);
  for (let y=53;y<=57;y++) {
    const x=y+89;
    assert.equal(sites.at(x+0.2,y+0.8)?.object,city.id);
    assert.notEqual(sites.at(x+0.8,y+0.2)?.object,city.id);
  }
});

test('bridge sites prefer perpendicular spans away from bends, mouths, forks and drops',()=>{
  const width=42,height=48;
  const cells=new Int32Array(width*height),masks=new Uint8Array(cells.length);
  for (let i=0;i<cells.length;i++) {
    const x=i%width;
    cells[i]=x<16?1:x>18?2:0;
    masks[i]=cells[i]?15:0;
  }
  const span={kind:'bridge',variant:'river',ports:[[15,20],[19,20]],length:3,f:0};
  const oblique={...span,ports:[[15,18],[19,22]],f:1};
  const at=(x,y)=>y*width+x;
  const upstream={from:at(17,19),to:at(17,20),spill:-1};
  const downstream={from:at(17,20),to:at(17,21),spill:-1};
  function rate(o,changes={}) {
    const rivers={edges:[upstream,downstream],mouths:[],lakeInlets:[],...changes};
    const network=surveyCrossings.bridgeNetwork(width,height,cells,masks);
    network.compare([o],{grid:{pitch:1,cols:width,rows:height},shapes:{rivers}},TD.Steps.idle);
    return network.measure(o).weight;
  }
  const good=rate(span);
  const poor=[rate(oblique),rate(span,{edges:[upstream,{...downstream,to:at(18,21)}]}),
    rate(span,{edges:[upstream,downstream,{...upstream,from:at(18,19)}]}),
    rate(span,{edges:[{...upstream,spill:0},downstream]}),
    rate(span,{mouths:[{from:at(17,20),seaCell:at(17,21)}]}),
    rate(span,{lakeInlets:[downstream]})];
  // Isolate one landing on a thin tongue while keeping the main bank
  // connected to it through a single walkable row.
  for (let x=10;x<=15;x++) for (let y=14;y<=26;y++) if (y!==20)
    masks[at(x,y)]=cells[at(x,y)]=0;
  poor.push(rate(span));
  for (const weight of poor) assert.ok(weight>0 && weight<good/3);
});

test('nearby alternatives compete only when they serve the same banks',()=>{
  const width=64,height=64;
  const cells=new Int32Array(width*height),masks=new Uint8Array(cells.length);
  for (let i=0;i<cells.length;i++) {
    const x=i%width,y=Math.floor(i/width);
    cells[i]=x<20?1:x>=(y<25?23:29)?2:0;
    masks[i]=cells[i]?15:0;
  }
  const span=(y,length)=>({kind:'bridge',variant:'water',ports:[[19,y],[20+length,y]],length,f:0});
  const short=span(22,3),long=span(28,9),far=span(51,9);
  const network=surveyCrossings.bridgeNetwork(width,height,cells,masks);
  const map={grid:{cols:width,rows:height,pitch:1},shapes:{rivers:{edges:[],mouths:[],lakeInlets:[]}}};
  network.compare([short,long,far],map,TD.Steps.idle);
  assert.equal(network.measure(short).competition,1);
  assert.ok(network.measure(long).competition<0.2);
  assert.equal(network.measure(far).competition,1);
  cells[22*width+23]=3;
  network.compare([short,long],map,TD.Steps.idle);
  assert.equal(network.measure(long).competition,1);
});

test('settlement expansion crosses real walls and connects buildings on both sides',()=>{
  const build=WorldObjects.createBuilder(),options={regionSize:2,cities:2,villages:1.5};
  const types=new Set(),crossings=new Set(),forms=new Set();
  let setbacks=0,angles=0,matched=0,count=0;
  for (const seed of [1,10]) {
    const {objects,map}=build(seed,320,240,options);
    const graph=build.connectivity(),sites=WorldObjects.index(map,objects);
    const area=([x,y])=>graph.cells[y*map.width+x];
    for(const host of objects) if(host.buildings) {
      const streets=new Set(host.streets.map(String));
      for (const t of host.terraces||[]) {
        const o=objects[t.crossing];
        types.add(host.kind);crossings.add(o.kind);
        assert.equal(o.internalTo??o.requiredBy,host.id);
        for(const p of o.ports) assert.ok(streets.has(String(p)) && area(p)>0);
        assert.notEqual(area(o.ports[0]),area(o.ports[1]));
        const annex=host.buildings.filter(b=>b.district===t.district);
        assert.ok(annex.length);
        for(const b of annex) {
          assert.equal(b.tier,t.tier);
          assert.ok(o.ports.map(area).includes(area(b.front||b.road)));
        }
      }
      for(const b of host.buildings) {
        count++;
        // Compare occupied cells after translation, independent of style labels.
        const cells=b.footprint.map(([x,y])=>[x-b.x,y-b.y].join(',')).sort();
        forms.add(cells.join('/'));
        if (b.roof===host.style.families[b.kind].roof) matched++;
        assert.ok(streets.has(String(b.road)) && area(b.road));
        if (b.front) assert.equal(area(b.front),area(b.road));
        if (b.setback) {
          setbacks++;
          for (const p of b.setback) assert.ok(!streets.has(String(p)));
        }
        for(const [x,y,mask] of b.footprint) if(mask!==15) {
          angles++;
          for (let k=0;k<4;k++) {
            const [a,c]=TD.DIRS[(6+k*2)%8];
            const lot=sites.buildingAt(x+.5+a/3,y+.5+c/3);
            assert.equal(lot!=null,!!(mask & (1<<k)));
          }
        }
      }
    }
  }
  assert.deepEqual(types,new Set(['city','village']));
  assert.deepEqual(crossings,new Set(['opening','stairs']));
  assert.ok(forms.size>20);
  assert.ok(setbacks && angles && angles<count/3 && matched>count/2 && matched<count);
  const flat=build(10,320,240,{...options,openings:0,stairs:0});
  assert.ok(!flat.objects.some(o=>o.terraces?.length));
});
