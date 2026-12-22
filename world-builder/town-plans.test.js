'use strict';

const test=require('node:test');
const assert=require('node:assert/strict');
const Towns=require('./town-plans.js');
const World=require('./objects.js');

const settings={cities:2,villages:1.5,regionSize:2};
const hosts=objects=>objects.filter(o=>o.buildings);
const shape=o=>[o.name,o.streets,o.buildings.map(b=>[b.kind,b.footprint,b.stories])];

test('abandonment can affect whole towns or just buildings without rerolling the physical plan',()=>{
  const build=World.createBuilder();
  const make=(a,b)=>build(10,320,240,{...settings,abandonedTowns:a,abandonedBuildings:b});
  const living=make(0,0),empty=make(100,0),vacant=make(0,100);
  assert.equal(empty.changed,'objects');
  assert.equal(empty.map,living.map);
  assert.ok(hosts(living.objects).length>1);
  for(const r of [empty,vacant,living]) {
    assert.deepEqual(hosts(r.objects).map(shape),hosts(living.objects).map(shape));
    for(const o of hosts(r.objects)) {
      assert.equal(o.abandoned,r===empty);
      assert.ok(o.buildings.every(b=>b.abandoned===(r!==living)));
    }
    for(const m of r.interiors) if(m.kind==='house') {
      assert.equal(m.abandoned,r!==living);
      assert.ok(!('props' in m));
    }
  }
  assert.deepEqual(make(0,0).objects,living.objects);
});

test('procedural materials, street preferences and south doors fit the lots',()=>{
  const build=World.createBuilder(),styles=new Set(),types=new Set();
  const materials=new Set(),plans=new Set();
  let towns=0,closed=0,entered=0;
  for(let seed=1;seed<=7;seed++) {
    const {objects,map,interiors}=build(seed,320,240,settings);
    const {cells}=build.connectivity();
    const doors=new Set(interiors.flatMap(m=>m.exits.filter(e=>e.form==='door'&&e.building!=null)
      .map(e=>[e.object,e.building].join(','))));
    for(const o of hosts(objects)) {
      towns++;
      materials.add(o.style.materials.wall+o.style.materials.road+o.style.roof.join(''));
      plans.add(JSON.stringify(o.style.plan));
      assert.ok(!('theme' in o.style));
      const occupied=new Set(o.buildings.flatMap(b=>b.footprint.map(([x,y])=>x+','+y)));
      const streets=new Set(o.streets.map(String));
      for(const [index,b] of o.buildings.entries()) {
        const roof=new Set();
        for(const p of b.roofs) for(let x=p.x;x<p.x+p.w;x++) for(let y=p.y;y<p.y+p.h;y++) {
          const key=x+','+y;
          assert.ok(!roof.has(key));
          roof.add(key);
        }
        assert.deepEqual(roof,new Set(b.footprint.map(([x,y])=>x+','+y)));
        assert.ok(streets.has(String(b.road)));
        assert.equal(doors.has([o.id,index].join(',')),!!b.door);
        if (b.door) {
          entered++;
          const [x,y]=b.door;
          assert.equal(b.facing,'S');
          assert.ok(b.footprint.some(([u,v,m])=>x===u&&y===v&&m===15));
          assert.deepEqual(b.front,[x,y+1]);
          assert.ok(!occupied.has(String(b.front)));
          assert.ok(cells[(y+1)*map.width+x]);
        } else {
          closed++;
          assert.ok(!b.front && !b.facing);
        }
        assert.ok(b.roof.every(c=>/^#[0-9a-f]{6}$/.test(c)));
        assert.ok(Towns.catalog.uses[b.kind]);
        types.add(b.kind);
        assert.ok(b.details.pitch>=0 && b.details.pitch<=1);
        styles.add(JSON.stringify(b.details));
        const start=b.footprint[0],queue=[start],seen=new Set([String(start)]);
        for(const [x,y,m] of queue) {
          for(const [a,c,k] of [[0,-1,1],[1,0,2],[0,1,4],[-1,0,8]]) {
            if(!(k&m)) continue;
            const q=b.footprint.find(([u,v])=>u===x+a&&v===y+c);
            if(q && !seen.has(String(q)) && (q[2]&(k>2?k>>2:k<<2))) {
              seen.add(String(q));
              queue.push(q);
            }
          }
        }
        assert.equal(seen.size,b.footprint.length);
      }
    }
  }
  assert.ok(towns>20 && entered>closed && closed>0);
  assert.equal(plans.size,towns);
  assert.equal(materials.size,towns);
  assert.ok(types.size>=15 && styles.size>towns);
  assert.ok(Object.values(Towns.catalog.uses).every(label=>typeof label==='string'));
  assert.ok(Object.values(Towns.catalog.wards).every(names=>names.every(name=>typeof name==='string')));
  assert.throws(()=>Towns.settings({abandonedTowns:101}),RangeError);
});

test('cave and shaft artwork, markers and hit areas stay inside one tile',()=>{
  const fs=require('node:fs'),vm=require('node:vm');
  const load=(path,name)=>vm.runInNewContext(fs.readFileSync(require.resolve(path),'utf8')+'\n'+name);
  const draw=load('./object-draw.js','drawWorldObjects');
  const interior=load('./interior-draw.js','InteriorDraw');
  for(const kind of ['cave','dungeon']) {
    const x=6,y=5,o={x,y,kind,w:1,h:1,variant:kind==='dungeon'?'shaft':'fissure'};
    for (const px of [1,3,7,8,14,24]) {
      let count=0;
      function check(a,b) {
        count++;
        assert.ok(a>=x*px && a<=(x+1)*px && b>=y*px && b<=(y+1)*px);
      }
      const noop=()=>{};
      const g={save:noop,restore:noop,beginPath:noop,closePath:noop,fill:noop,moveTo:check,lineTo:check,
        fillRect(a,b,c,d){check(a,b);check(a+c,b+d)}};
      draw(g,{objects:[o],rows:[]},px,{});
      assert.ok(count>0);
    }
    const map={kind,exits:[{door:[x,y]}]},at=interior.markerIndex([map]);
    assert.equal(at(x+.5,y+.5),map);
    for(const [a,b] of [[x-.01,y+.5],[x+1,y+.5],[x+.5,y-.01],[x+.5,y+1]]) assert.equal(at(a,b),undefined);
    let extent=0;
    const noop=()=>{};
    interior.overview({save:noop,restore:noop,scale:noop,translate:noop,
      rotate(r){assert.equal(r,Math.PI/4)},
      fillRect(u,v,w,h){extent=Math.max(extent,Math.hypot(w,h));}},[map],1);
    assert.ok(extent>0 && extent<=1);
  }
});
