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
  for(const path of [scene.toe,scene.crest]) path.forEach(([x,y],i)=>{
    assert.ok(Number.isInteger(x)&&Number.isInteger(y));
    if(!scene.closed && i===path.length-1) return;
    const [a,b]=path[(i+1)%path.length];
    assert.ok(x===a || y===b || Math.abs(a-x)===Math.abs(b-y));
  });
  const outer=scene.closed?scene.toe:[...scene.toe,[scene.w+2,25],[scene.w+2,-3]];
  for(const size of [16,32,64]){
    for(let py=0;py<scene.h*size;py++) for(let px=0;px<scene.w*size;px++){
      const x=(px+.5)/size, y=(py+.5)/size;
      const cover=m.cells[Math.floor(y)*scene.w+Math.floor(x)].filter(s=>contains(s.quad,x,y)).length;
      assert.equal(cover,Number(contains(outer,x,y))-Number(contains(m.high,x,y)), 'wall coverage at '+x+','+y);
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
