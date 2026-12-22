'use strict';

const test=require('node:test');
const assert=require('node:assert/strict');
const WorldObjects=require('./objects.js');
const {TK}=require('./gen.js');
const C=require('./connectivity.js');

test('walking areas respect tiers and never join around row edges or across corners',()=>{
  const {areas,cells}=C.partition(5,3,[
    1,1,2,2,1,
    1,0,0,2,0,
    1,0,2,0,1
  ]);
  assert.deepEqual(areas.map(a=>[a.size,a.tier]),[[4,0],[3,1],[1,0],[1,1],[1,0]]);
  assert.deepEqual([...cells],[1,1,2,2,3,1,0,0,2,0,1,0,4,0,5]);
  assert.equal(C.partition(1,2,[1,1]).areas.length,1);
  assert.equal(C.partition(3,2,[0,0,1,1,0,0]).areas.length,2);
});

test('diagonal ledges join along both dry halves and stay separate through point contact',()=>{
  const masks=[15,12,0, 3,15,12, 0,3,15];
  const levels=masks.map(m=>m?2:0);
  const {areas,cells}=C.partition(3,3,levels,masks);
  assert.deepEqual([...cells],[1,1,0,1,1,1,0,1,1]);
  assert.equal(areas[0].size,5);
  const graph={width:3,height:3,masks,cells};
  assert.equal(C.areaAt(graph,1.1,0.8),1);
  assert.equal(C.areaAt(graph,1.8,0.1),0);
  assert.equal(C.partition(2,2,[1,1,1,1],[15,3,12,15]).areas.length,4);
  assert.equal(C.partition(2,2,[1,1,1,1],[6,15,15,9]).areas.length,1);
  assert.equal(C.partition(2,2,[1,2,2,1],[6,15,15,9]).areas.length,4);
});

test('one-tile neck requires a real separation and a second route removes it',()=>{
  const a=[1,1,0,1,1,1,1,1,1,1,1,1,0,1,1];
  const [area]=C.partition(5,3,a).areas;
  assert.deepEqual(area.necks.map(n=>n.size),[6,6]);
  a[2]=1;
  assert.deepEqual(C.partition(5,3,a).areas[0].necks,[]);
  assert.equal(C.partition(200,200,new Uint8Array(40000).fill(1)).areas[0].size,40000);
});

test('topology tracks overlapping roles, cut links, isolated nodes and disconnected groups',()=>{
  const areas=Array.from({length:7},(_,i)=>({id:i+1}));
  const links=[[1,2],[2,3],[3,1],[2,4],[5,6]].map(([a,b])=>({a,b}));
  assert.equal(C.topology(areas,links),3);
  assert.deepEqual(areas.map(a=>a.roles),[['Loop'],['Chokepoint','Hub','Loop'],['Loop'],['Dead end'],['Dead end'],['Dead end'],['Isolated']]);
  assert.deepEqual(links.map(e=>e.cut),[false,false,false,true,true]);
  assert.deepEqual(areas[1].neighbors,[1,3,4]);
  assert.ok(areas[4].group!==areas[0].group);
});

test('analysis matches every native ground footprint, preserves placements and separates alternatives',()=>{
  for (const [seed,w,h] of [[3,160,120],[3,320,240],[7,1410,180]]) {
    const {map,objects}=WorldObjects.createBuilder()(seed,w,h,{});
    const snapshot=structuredClone(objects);
    const graph=C.analyze(map,objects);
    const {areas,links,options,cells}=graph;
    assert.deepEqual(objects,snapshot);
    const occupied=new Map();
    const spanIds=[];
    for(const o of objects) {
      if (o.buildings) {
        for(const b of o.buildings) for(const [u,v,mask] of b.footprint) occupied.set(v*w+u,mask);
      } else if (o.door) for (const [u,v] of o.tiles) occupied.set(v*w+u,15);
      else spanIds.push(o.id);
    }
    // Independent reference: walk the four triangles of every native tile,
    // crossing internal edges or the matching outer edge at equal height.
    const triangles=new Uint8Array(4*w*h),seen=new Uint8Array(4*w*h);
    const offsets=[[0.5,1/6],[5/6,0.5],[0.5,5/6],[1/6,0.5]];
    for (let i=0;i<cells.length;i++) {
      for (let k=0;k<4;k++) {
        const [u,v]=offsets[k],x=i%w+u,y=Math.floor(i/w)+v;
        const t=map.survey(x,y),id=C.areaAt(graph,x,y);
        if(t.kind===TK.GROUND && !(occupied.get(i)&(1<<k))) {
          triangles[4*i+k]=t.tier+1;
          assert.ok(id);
          assert.equal(areas[id-1].tier,t.tier);
        } else assert.equal(id,0);
      }
    }
    const ids=new Set();
    for(let root=0;root<triangles.length;root++) if(triangles[root]&&!seen[root]) {
      const id=cells[root>>2],queue=[root];
      assert.ok(!ids.has(id),'disconnected pieces shared area '+id);
      ids.add(id);
      seen[root]=1;
      for(let j=0;j<queue.length;j++) {
        const index=queue[j],i=index>>2,k=index&3;
        assert.equal(cells[i],id);
        const push=v=>{
          if (!seen[v] && triangles[v]===triangles[root]) {seen[v]=1;queue.push(v);}
        };
        push(i*4+((k+1)%4));
        push(i*4+((k+3)%4));
        if ((k===1&&i%w===w-1)||(k===3&&i%w===0)) continue;
        push(4*(i+[-w,1,w,-1][k])+(k^2));
      }
      assert.equal(areas[id-1].size,queue.length/4);
    }
    assert.equal(ids.size,areas.length);
    assert.deepEqual(options.filter(o=>o.object!=null).map(o=>o.object).sort((a,b)=>a-b),spanIds);
    assert.ok(areas.some(a=>a.regions.length>1));
    assert.ok(graph.potential.links.length>links.length);
    assert.ok(links.every(e=>e.sites.length===1 && e.built===1));
    for(const [i,o] of options.entries()) {
      if (o.type==='dock'||o.from===o.to) {
        assert.equal(o.link,undefined);
        continue;
      }
      assert.deepEqual(graph.potential.links[o.potentialLink].sites,[i]);
      if (o.object==null) {
        assert.equal(o.link,undefined);
        continue;
      }
      const e=links[o.link];
      assert.ok(e.sites.includes(i));
      assert.equal(e.a,Math.min(o.from,o.to));
      assert.equal(e.b,Math.max(o.from,o.to));
      assert.ok(areas[e.a-1].neighbors.includes(e.b));
    }
    const empty=C.analyze(map,objects.filter(o=>o.buildings||o.door));
    assert.deepEqual(empty.cells,cells);
    assert.deepEqual(empty.links,[]);
    assert.ok(empty.areas.every(a=>!a.neighbors.length && !a.choke));
    assert.ok(empty.options.length && empty.options.every(o=>o.object==null));
  }
});

test('city rules bind real, distinct exits to uninterrupted streets on the finished map',()=>{
  const roles=new Set(),crossings=new Set();
  for (const [seed,w,h,settings] of [[2,320,240,{}],[2,320,240,{regionSize:2}],[1,480,360,{regionInfluence:100}],[3,320,240,{}],[3,480,360,{regionInfluence:100}],
      [7,1410,180,{}],[2,320,240,{bridges:0,openings:0,docks:0}]]) {
    const {map,objects}=WorldObjects.createBuilder()(seed,w,h,settings);
    const graph=C.analyze(map,objects);
    const routed=new Set();
    assert.equal(graph.cities.length,objects.filter(o=>o.kind==='city').length);
    for (const city of graph.cities) {
      const o=objects[city.object],home=graph.areas[city.area-1];
      const market=o.districts.find(d=>d.kind==='market');
      assert.ok(market && o.square.every(p=>market.tiles.some(t=>String(t)===String(p))));
      assert.ok(home.cities.includes(o.id));
      assert.equal(o.role,city.role);
      roles.add(city.role);
      const full=new Set(o.streets.filter((_,k)=>!o.streetMasks || o.streetMasks[k]===15).map(String));
      const targets=new Set(city.routes.map(r=>r.to));
      assert.equal(city.routes.length,o.routes.length);
      assert.equal(targets.size,city.routes.length);
      if (city.role==='Local') assert.equal(targets.size,0);
      if (city.role==='Gateway') assert.ok(targets.size===1 && !targets.has(0));
      if (city.role==='Junction') assert.ok(targets.size>=2 && !targets.has(0));
      if (city.role==='Port') assert.ok(targets.has(0));
      for (const [k,{path,port,crossing}] of o.routes.entries()) {
        const {option,to}=city.routes[k],q=graph.options[option],span=objects[crossing];
        assert.equal(q.object,crossing);
        assert.equal(span.requiredBy,o.id);
        assert.notEqual(settings[span.kind+'s'] ?? settings[span.kind],0);
        assert.ok(!routed.has(crossing));
        routed.add(crossing);
        crossings.add(span.kind);
        assert.ok(span.settlements.includes(o.id));
        assert.deepEqual(path[0],[o.x,o.y]);
        assert.deepEqual(path.at(-1),span.ports[port]);
        assert.ok(o.exits.some(p=>String(p)===String(path.at(-1))));
        for (const [j,[x,y]] of path.entries()) {
          assert.ok(full.has(x+','+y));
          assert.equal(graph.cells[y*w+x],city.area);
          if (j) assert.equal(Math.abs(x-path[j-1][0])+Math.abs(y-path[j-1][1]),1);
        }
        const [u,v]=span.ports[1-port];
        if (span.kind==='dock') assert.equal(to,0);
        else {
          assert.ok(to);
          assert.equal(graph.cells[v*w+u],to);
          if (to===city.area) {
            assert.equal(span.kind,'bridge');
            assert.equal(q.link,undefined);
            assert.ok(!home.neighbors.includes(to));
          } else assert.ok(graph.links[q.link].built);
        }
      }
    }
    assert.deepEqual(routed,new Set(objects.filter(o=>o.requiredBy!=null).map(o=>o.id)));
  }
  assert.deepEqual(roles,new Set(['Local','Gateway','Junction','Port']));
  assert.deepEqual(crossings,new Set(['bridge','opening','stairs','dock']));
});

test('a city can bind two bridges and a dock, including a shortcut without a topology loop',()=>{
  const build=WorldObjects.createBuilder();
  const {objects}=build(3,320,240,{});
  const graph=build.connectivity();
  const city=graph.cities.find(c=>c.routes.some(r=>r.to===c.area) &&
    c.routes.some(r=>r.to && r.to!==c.area) && c.routes.some(r=>!r.to));
  assert.ok(city);
  const spans=city.routes.map(r=>objects[graph.options[r.option].object]);
  assert.equal(spans.filter(o=>o.kind==='bridge').length,2);
  assert.ok(graph.links.every(link=>link.a!==link.b));
  const trace=build.capture();
  const step=trace.events.find(e=>e.key==='bridge-preferences');
  const marks=trace.replay(step.id).marks;
  assert.ok(marks.some(m=>m.lo===m.hi && m.detour>12 && m.weight>0));
  assert.ok(marks.some(m=>m.lo!==m.hi && m.detour===Infinity));
});

test('buildings leave a walkable passage to city ground along walls and banks',()=>{
  const build=WorldObjects.createBuilder();
  let checked=0;
  for (const seed of [4,10,13]) {
    const {map,objects}=build(seed,320,240,{cities:3,islandiness:seed===13 ? 40 : 0});
    const {cells}=C.analyze(map,objects);
    for (const city of objects) if (city.kind==='city') {
      const home=cells[city.y*map.width+city.x];
      assert.ok(home);
      for (const ward of city.districts) for (const [x,y,mask] of ward.yards || []) {
        const district=city.districts.indexOf(ward);
        const block=city.terraces?.find(t=>t.district===district);
        const landing=block && objects[block.crossing].ports.find(p=>ward.tiles.some(q=>String(p)===String(q)));
        const access=block?cells[landing[1]*map.width+landing[0]]:home;
        assert.ok(access);
        assert.equal(cells[y*map.width+x],access,city.name+' at '+x+','+y);
        let dry=0;
        for (const [k,[u,v]] of [[0.5,0.1],[0.9,0.5],[0.5,0.9],[0.1,0.5]].entries()) {
          const t=map.survey(x+u,y+v);
          if (t.kind===TK.GROUND && t.tier===ward.tier) dry|=1<<k;
        }
        assert.equal(mask & dry,mask);
        if (dry!==15) assert.equal(mask,dry);
        checked++;
      }
    }
  }
  assert.ok(checked>0);
});
