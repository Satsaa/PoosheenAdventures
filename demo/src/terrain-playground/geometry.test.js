import test from 'node:test';
import assert from 'node:assert/strict';
import {compile,contains,sample,scenes} from './geometry.js';

test('isolated rise has a one-tile crown, one-tile sides and a two-tile south face',()=>{
  const map=compile(scenes[0]);
  const column=y=>sample(map,5.5,y).kind;
  assert.deepEqual(Array.from({length:9},(_,y)=>column(y+.5)),
    ['lower','wall','upper','upper','upper','wall','wall','lower','lower']);
  assert.deepEqual(Array.from({length:11},(_,x)=>sample(map,x+.5,3.5).kind),
    ['lower','lower','lower','wall','upper','upper','upper','wall','lower','lower','lower']);
  assert.equal(sample(map,3.1,2.1).kind,'lower');
  assert.equal(sample(map,3.9,2.9).kind,'wall');
  assert.equal(sample(map,5.5,5.01).band,15);
  assert.equal(sample(map,5.5,6.99).band,0);
});

for (const scene of scenes) test(scene.name+' joins form one band of native tiles',()=>{
  const m=compile(scene);
  for(const layer of m.layers) for(const path of [layer.toe,layer.crest]) path.forEach(([x,y],i)=>{
    assert.ok(Number.isInteger(x)&&Number.isInteger(y));
    if(!layer.closed && i===path.length-1) return;
    const [a,b]=path[(i+1)%path.length];
    assert.ok(x===a || y===b || Math.abs(a-x)===Math.abs(b-y));
  });
  const outlines=m.layers.map(layer=>layer.closed?layer.toe:[...layer.toe,[scene.w+2,25],[scene.w+2,-3]]);
  for(const size of [16,32,64]){
    for(let py=0;py<scene.h*size;py++) for(let px=0;px<scene.w*size;px++){
      const x=(px+.5)/size, y=(py+.5)/size;
      const cover=m.cells[Math.floor(y)*scene.w+Math.floor(x)].filter(s=>contains(s.quad,x,y)).length;
      let expected=0;
      for(let i=0;i<m.layers.length;i++) expected+=Number(contains(outlines[i],x,y))-Number(contains(m.layers[i].high,x,y));
      assert.ok(cover<=1);
      assert.equal(cover,expected,'wall coverage at '+x+','+y);
    }
  }
});

test('winding cliff reverses around the pocket and keeps the lower south face two rows deep',()=>{
  const map=compile(scenes[1]);
  const slice=(x,rows)=>rows.map(y=>sample(map,x,y+.5)).map(p=>p.facing??p.kind);
  assert.deepEqual(slice(5.5,[5,6,7]),['lower','N','upper']);
  assert.deepEqual(slice(8.5,[6,7,8]),['lower','N','upper']);
  assert.deepEqual(slice(5.5,[11,12,13,14]),['upper','S','S','lower']);
});

test('four separate level-two summits meet the four edges of the level-one mountain',()=>{
  const map=compile(scenes[2]);
  const at=(x,y)=>sample(map,x+.5,y+.5);
  assert.equal(at(11,11).level,1);
  assert.equal(at(1,11).level,0);
  const contacts=[
    ['N',[[11,2],[11,3]], [11,4]],
    ['E',[[20,11],[19,11]], [18,11]],
    ['S',[[11,21],[11,20],[11,19],[11,18]], [11,17]],
    ['W',[[2,11],[3,11]], [4,11]],
  ];
  for(const [facing,run,summit] of contacts){
    const wall=run.map(p=>at(...p));
    assert.ok(wall.every(p=>p.kind==='wall' && p.facing===facing && p.joined));
    assert.deepEqual(wall.map(p=>p.level),run.length===4?[1,1,2,2]:[1,2]);
    assert.deepEqual(at(...summit),{kind:'upper',level:2});
  }
  assert.equal(at(8,20).joined,false); // the southern shelf remains exposed beside the peak
  // Count cardinally connected summit caps in the same grid the viewer inspects.
  const unvisited=new Set();
  for(let y=0;y<map.scene.h;y++) for(let x=0;x<map.scene.w;x++){
    const p=at(x,y);
    if(p.kind==='upper' && p.level===2) unvisited.add(y*map.scene.w+x);
  }
  let caps=0;
  while(unvisited.size){
    const start=unvisited.values().next().value;
    unvisited.delete(start);
    const stack=[start]; caps++;
    while(stack.length){
      const i=stack.pop();
      for(const j of [i-1,i+1,i-map.scene.w,i+map.scene.w]) if(unvisited.delete(j)) stack.push(j);
    }
  }
  assert.equal(caps,4);
});
