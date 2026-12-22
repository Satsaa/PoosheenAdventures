'use strict';

const test=require('node:test');
const assert=require('node:assert/strict');
const Interiors=require('./interiors.js');
const WorldObjects=require('./objects.js');

function checkMap(m) {
  const {w,h,exits}=m;
  for (const loop of [...m.walls,...(m.layers||[]).map(l=>l.loop)]) {
    const inner=Interiors.contour(loop,-1),outer=Interiors.contour(loop,1);
    for(let i=0;i<loop.length;i++) {
      const [x,y]=loop.at(i-1),[u,v]=loop[i],dx=Math.sign(u-x),dy=Math.sign(v-y);
      assert.ok(dx||dy);
      for(const [side,c] of [[-1,inner],[1,outer]]) {
        const [l,t]=c.at(i-1),[r,z]=c[i];
        assert.ok(Number.isInteger(l)&&Number.isInteger(t)&&l>=0&&t>=0&&l<w&&t<h);
        assert.equal(Math.sign(r-l),dx);
        assert.equal(Math.sign(z-t),dy);
        assert.equal(dx*(z-t)-dy*(r-l),0);
        // Both sides stay one native unit from the shared centre trace,
        // even at diagonal turns and the inside corners of rock islands.
        assert.equal((l-x)*dy-(t-y)*dx,side);
        assert.equal((r-u)*dy-(z-v)*dx,side);
      }
    }
  }
  const mask=Interiors.floor(m);
  assert.ok(!('props' in m));
  const start=exits[0].y*w+exits[0].x;
  assert.equal(new Set(exits.map(e=>e.y*w+e.x)).size,exits.length);
  for(const e of exits) {
    assert.equal(mask[e.y*w+e.x],15);
    if(e.form==='wall'||e.form==='door') {
      assert.equal(e.facing,'S');
      assert.equal(mask[e.y*w+e.x+w],0);
    }
  }
  const offsets=[-w,1,w,-1],seen=new Set([start]);
  for (const i of seen) for (let k=0;k<4;k++) {
    const j=i+offsets[k];
    if ((mask[i]&(1<<k)) && (mask[j]&(1<<(k^2)))) seen.add(j);
  }
  assert.equal(seen.size,mask.reduce((n,t)=>n+Number(t!==0),0));
}

test('two-tile cave mitres and unfurnished passages stay connected across varied layouts',()=>{
  let angled=false,loops=false;
  for(let seed=0;seed<20;seed++) {
    const objects=Array.from({length:24},(_,i)=>({id:i,kind:i%2?'cave':'dungeon',
      embedded:true,door:[i*2,i*3],ports:[[i*2,i*3+1]]}));
    for (const m of Interiors.generate(objects,seed)) {
      checkMap(m);
      if (m.kind==='cave') angled ||= Interiors.floor(m).some(t=>t && t!==15);
      loops ||= m.edges.length>=m.rooms.length;
    }
  }
  assert.ok(angled && loops);
});

test('each doorway has one destination and house shafts have matching landings',()=>{
  const build=WorldObjects.createBuilder();
  const {objects,interiors}=build(6,320,240);
  const surface=new Set(),forms=new Set();
  let shafts=0;
  for(const m of interiors) {
    checkMap(m);
    for(const e of m.exits) {
      if (e.target!=null) {
        const other=interiors[e.target];
        assert.ok(other.exits.some(q=>q.target===m.id));
        if (e.form.startsWith('stairs-')) {
          const up=e.form==='stairs-up',back=other.exits.find(q=>q.target===m.id);
          assert.equal(other.story,m.story+(up?1:-1));
          assert.deepEqual([back.x,back.y,back.form],[e.x,e.y,up?'stairs-down':'stairs-up']);
          assert.deepEqual(other.walls,m.walls);
        }
        if (e.form==='down') {
          assert.equal(m.rooms[0].type,'house');
          assert.equal(other.kind,'dungeon');
          shafts++;
        }
        continue;
      }
      const o=objects[e.object],b=o.buildings?.[e.building];
      assert.deepEqual(e.door,(b||o).door);
      assert.deepEqual(e.front,b?b.front:o.ports[0]);
      const k=e.door.join(',');
      assert.ok(!surface.has(k));surface.add(k);
      if (m.kind==='dungeon') {
        if(o.variant==='dive') {
          assert.equal(e.form,'dive');
          assert.equal(e.returnVia,'swim');
          assert.ok(m.diving);
          continue;
        }
        assert.equal(e.form,o.embedded?'wall':'shaft');
        assert.equal(o.parts[0].kind,o.embedded?'entrance':'shaft');
        forms.add(e.form);
      }
    }
  }
  const settings={...Object.fromEntries(Object.keys(WorldObjects.settings).map(k=>[k,3])),
    regionGrammar:true,caves:2,villages:2};
  const rare=build(5,320,240,settings);
  const mouth=rare.objects.find(o=>o.kind==='dungeon' && o.embedded);
  const dungeon=rare.interiors.find(m=>m.kind==='dungeon' && m.exits.some(e=>e.object===mouth.id));
  assert.equal(mouth.parts[0].kind,'entrance');
  forms.add(dungeon.exits.find(e=>e.object===mouth.id).form);
  assert.deepEqual(forms,new Set(['wall','shaft']));
  assert.equal(surface.size,objects.reduce((n,o)=>n+(o.buildings?.filter(b=>b.door).length??Number(!!o.door)),0));
  assert.ok(shafts>0 && shafts<interiors.filter(m=>m.kind==='house').length);
  assert.ok(build(2,320,240,{dungeons:0}).interiors.every(m=>m.kind!=='dungeon' && m.exits.every(e=>e.target==null || e.form.startsWith('stairs-'))));
});

test('shared dungeon exits link distinct walking areas and replay stops at the selected map',()=>{
  const build=WorldObjects.createBuilder(),store=require('./steps.js').previews();
  const result=build(24,320,240);
  store.apply(structuredClone(result.previews));
  assert.ok(!('interiors' in store.read('objects')));
  assert.deepEqual(store.read('final').interiors,result.interiors);
  const graph=build.connectivity(),route=graph.options.find(o=>o.type==='dungeon' && o.oneWay);
  assert.ok(route && route.from!==route.to);
  const m=result.interiors[route.interior];
  assert.equal(m.kind,'dungeon');
  assert.deepEqual(new Set(m.exits.map(e=>graph.cells[e.front[1]*graph.width+e.front[0]])),new Set([route.from,route.to]));
  assert.ok(graph.links[route.link].sites.some(i=>graph.options[i]===route));
  const events=build.subgraph('final','interiors').events;
  const root=events.find(e=>e.key==='dungeon' && e.indicators.id===m.id);
  const read=id=>build.subgraph('final','interiors',root.id+'/'+id).result.data.interior;
  assert.deepEqual(read('walls').walls,m.walls);
  assert.deepEqual(read('walls').exits,[]);
  const landings=read('landings');
  assert.ok(landings.exits.every(e=>!('returnVia' in e)));
  assert.ok(landings.exits.filter(e=>e.form==='shaft').every(e=>!Interiors.departure(e)));
  assert.deepEqual(read('shaft-returns'),m);
  assert.ok(route.oneWay);
  assert.equal(graph.cells[m.exits.find(e=>e.returnVia==='drop').front[1]*graph.width+
    m.exits.find(e=>e.returnVia==='drop').front[0]],route.from);
  assert.ok(graph.areas[route.from-1].neighbors.includes(route.to));
  const alternatives=graph.options.some(o=>o.link!=null && (o.from===route.to && o.to===route.from ||
    !o.oneWay && o.from===route.from && o.to===route.to));
  assert.equal(graph.areas[route.to-1].neighbors.includes(route.from),alternatives);
  const cave=events.find(e=>e.key==='cave');
  const before=build.subgraph('final','interiors',cave.id+'/landings').result.data.interior;
  assert.ok(!('layers' in before));
  assert.deepEqual(build.subgraph('final','interiors',cave.id+'/relief').result.data.interior,result.interiors[cave.indicators.id]);
  assert.deepEqual(build.resume('interiors').ran,[]);
});

test('cave travel scales from its entrance without rerolling terrain or floor plans',()=>{
  const build=WorldObjects.createBuilder();
  const base=build(2,320,240);
  const scaled=build(2,320,240,{caveScale:8});
  assert.deepEqual(scaled.ran,['interiors','items','gameplay']);
  assert.equal(base.objects,scaled.objects);
  assert.ok(base.interiors.some(m=>m.kind==='cave'));
  for(const m of scaled.interiors) {
    const original=base.interiors[m.id];
    assert.deepEqual(m,m.kind==='cave'?{...original,scale:8}:original);
    if(m.kind!=='cave') continue;
    const {x,y,door}=m.exits[0];
    assert.deepEqual(Interiors.worldAt(m,x,y),door);
    assert.deepEqual(Interiors.worldAt(m,x+1,y-2),[door[0]+8,door[1]-16]);
  }
});

test('cave ledges have full landings, two-wide walls and rock above the highest floor',()=>{
  const objects=Array.from({length:120},(_,i)=>({id:i,kind:'cave',embedded:true,
    door:[3*i,4*i],ports:[[3*i,4*i+1]]}));
  const rises=new Set();
  for(const map of Interiors.generate(objects,4)) {
    const {mask,levels}=Interiors.terrain(map);
    const plain=Interiors.floor({...map,layers:[]}),w=map.w;
    for(let i=0;i<mask.length;i++) {
      if (mask[i]) assert.ok(levels[i]<=-2);
      if (mask[i]!==plain[i] || levels[i]!==map.z)
        for(const d of [0,1,-1,w,-w]) assert.equal(plain[i+d],15);
    }
    for(const layer of map.layers) {
      const [x,y]=layer.stair;
      rises.add(layer.rise);
      for(const i of [y*w+x,y*w+x+1]) {
        for(const d of [-w,0,w,2*w]) assert.equal(mask[i+d],15);
        assert.equal(levels[i-w]-levels[i+2*w],layer.rise);
        assert.equal(levels[i-w],map.z+layer.level);
      }
    }
  }
  assert.deepEqual(rises,new Set([1,-1]));
});

test('ground holes allow only directed drops or a light return at the landing',()=>{
  const {interiors}=WorldObjects.createBuilder()(24,320,240);
  const modes=new Set();
  for(const m of interiors.filter(m=>m.kind==='dungeon')) {
    const mask=Interiors.floor(m);
    assert.ok(m.exits.some(Interiors.departure));
    for (const e of m.exits) if (e.form==='shaft') {
      modes.add(e.returnVia);
      assert.equal(mask[e.y*m.w+e.x],15);
      assert.equal(Interiors.departure(e),e.returnVia==='drop'?undefined:e);
      assert.ok(!('ladder' in e));
    }
  }
  assert.deepEqual(modes,new Set(['light','drop']));
});

test('nearby, unplanned entrances stay independent',()=>{
  const shafts=Array.from({length:12},(_,id)=>({
    id,kind:'dungeon',embedded:false,tier:id%3,door:[id,0],ports:[[id,1]]}));
  const maps=Interiors.generate(shafts,4);
  assert.equal(maps.length,shafts.length);
  assert.ok(maps.every(m=>m.exits.length===1 && m.exits[0].returnVia==='light'));
});

test('purpose weights change structures, including temple and dungeon plans',()=>{
  function sample(kind,role) {
    const fixtures=Array.from({length:80},(_,id)=>({
      id,kind,embedded:true,door:[id,0],ports:[[id,1]],interiorSeed:id,
      portal:{complex:id,role,mode:'walk'}
    }));
    return Interiors.generate(fixtures,1);
  }
  const temple=sample('temple','side'),early=sample('dungeon','early'),deep=sample('dungeon','progression');
  const rooms=maps=>maps.reduce((n,m)=>n+m.rooms.length,0);
  assert.ok(rooms(deep)>rooms(early));
  assert.ok(temple.some((m,i)=>m.edges.length!==early[i].edges.length));
  assert.deepEqual(deep,sample('dungeon','progression'));
});

test('native chambers and masked connections agree, including stairs, gaps and partitions',()=>{
  const counts=new Set();
  for(const kind of ['cave','dungeon','temple']) {
    const fixtures=Array.from({length:56},(_,id)=>({
      id,kind,embedded:true,door:[id,0],ports:[[id,1]],interiorSeed:id
    }));
    // The projected centre of a ledge would otherwise cover a corridor.
    if(kind==='cave') fixtures.push({...fixtures[0],id:fixtures.length,interiorSeed:953});
    for(const m of Interiors.generate(fixtures,1)) verify(m);
  }
  const buildings=Array.from({length:20},(_,i)=>({
    door:[3,3],stories:3,tier:1,kind:'house',front:[3,4],
    footprint:Array.from({length:20},(_,j)=>[j%5,Math.floor(j/5),15])
  }));
  for (const m of Interiors.generate([{id:0,buildings}],2)) verify(m);
  for (const k of ['corridor','door','stairs','chasm','partition']) assert.ok(counts.has(k),k);
  function verify(m) {
    const {cells,pieces,links,mask,levels,chasm}=Interiors.parts(m);
    const seen=new Set([cells[m.exits[0].y*m.w+m.exits[0].x]]);
    for(const k of seen) for(const link of links) if(link.from===k || link.to===k) {
      seen.add(link.from);
      seen.add(link.to);
    }
    assert.equal(seen.size,pieces.length);
    assert.ok(!seen.has(0));
    assert.equal(links.filter(l=>l.kind==='stairs').length,m.layers?.length??0);
    assert.equal(links.filter(l=>l.kind!=='stairs').length,m.edges.length);
    assert.equal(pieces.length,m.rooms.length+(m.layers?.length??0));
    for (const r of m.rooms) {
      const p=pieces[cells[r.y*m.w+r.x]-1];
      assert.equal(p.level,m.z??0);
      assert.ok(p.rooms.includes(r.id));
    }
    if(m.kind==='house' && pieces.length>1) counts.add('partition');
    for (const {kind,from,to,ports} of links) {
      assert.deepEqual(ports.map(([x,y])=>cells[y*m.w+x]),[from,to]);
      assert.notEqual(from,to);
      assert.equal(Math.abs(pieces[from-1].level-pieces[to-1].level),kind==='stairs'?1:0);
      counts.add(kind);
    }
    for(let i=0;i<mask.length;i++) {
      if(chasm[i]) {
        assert.equal(cells[i],0);
        counts.add('chasm');
      }
      assert.equal(!!cells[i],!!mask[i]);
      if(!mask[i]) continue;
      assert.equal(pieces[cells[i]-1].level,levels[i]);
      for(const d of [1,2]) {
        const j=i+(d===1?1:m.w);
        if(cells[i]===cells[j] || !(mask[i]&(1<<d)) || !(mask[j]&(1<<(d^2)))) continue;
        assert.ok(links.some(l=>l.from===cells[i] && l.to===cells[j] ||
          l.from===cells[j] && l.to===cells[i]));
      }
    }
  }
});
