import test from 'node:test';
import assert from 'node:assert/strict';
import {compile,scenes,sample,edgeVariation,jointWeight} from './geometry.js';
import {assignTiles,bakeTile,surfaceOf} from './tileset.js';

test('one tile ID per cell reproduces the reference surfaces and strata at every bake size',()=>{
  const catalog=new Map();
  for(const scene of scenes){
    const map=compile(scene), grid=assignTiles(map,catalog);
    assert.equal(grid.length,scene.w*scene.h);
    for(const size of [16,32,64]){
      for(let y=0;y<scene.h;y++) for(let x=0;x<scene.w;x++){
        const tile=grid[y*scene.w+x];
        for(let py=0;py<size;py++) for(let px=0;px<size;px++){
          const u=(px+.5)/size,v=(py+.5)/size;
          const ref=sample(map,x+u,y+v), actual=surfaceOf(tile,u,v);
          if(ref.kind!==actual.kind || ref.level!==actual.level || ref.facing!==actual.facing ||
            ref.joined!==actual.joined || ref.band!==actual.band){
            assert.fail(scene.name+' tile '+[x,y]+' texel '+[px,py]+' at '+size+': '+JSON.stringify({ref,actual}));
          }
        }
      }
    }
  }
});

test('straight wall cells reuse a texture, while south wall rows and middle joins use separate textures',()=>{
  const catalog=new Map(),map=compile(scenes[2]),grid=assignTiles(map,catalog);
  const tile=(x,y)=>grid[y*map.scene.w+x];
  const straight=t=>t.sectors.every(s=>s.kind==='wall' && s.facing===t.sectors[0].facing && s.facing.length===1);
  const runs=grid.filter(straight);
  assert.ok(new Set(runs).size<runs.length, 'repeated tile textures along straight walls');
  assert.notStrictEqual(tile(8,20),tile(8,21));
  assert.notStrictEqual(tile(8,20),tile(11,20));
  assert.notDeepEqual(bakeTile(tile(8,20),16,false),bakeTile(tile(11,20),16,false));
  const other=assignTiles(compile(scenes[0]),catalog);
  assert.ok(other.some(t=>straight(t) && runs.includes(t)), 'shared straight-wall texture across layouts');
  for(const size of [16,32,64]){
    assert.equal(bakeTile(tile(11,21),size,false).length,size*size*4);
  }
  assert.ok(catalog.size<grid.length/2);
});

test('the shared bed crosses all four contacts and turns around each endpoint',()=>{
  const map=compile(scenes[2]),grid=assignTiles(map,new Map()),at=(x,y)=>grid[y*map.scene.w+x];
  for(const seam of map.contacts){
    const sampleWeight=(along,across)=>{
      const [x,y]=seam.axis===0?[along,across]:[across,along];
      const tx=Math.floor(x),ty=Math.floor(y);
      return jointWeight(at(tx,ty),x-tx,y-ty);
    };
    for(const dir of [-1,1]){
      const mid=(seam.lo+seam.hi)/2;
      assert.ok(sampleWeight(mid,seam.line+dir*.01)>.99);
      const end=dir===1?seam.hi:seam.lo;
      // Use the supporting wall on the outside of the peak.
      const outward=seam.axis===0 ? Math.sign(seam.line-12) : Math.sign(seam.line-11.5);
      const weight=d=>sampleWeight(end+dir*d,seam.line+outward*.18);
      assert.ok(weight(.08)>weight(.45) && weight(.45)>weight(.9));
      assert.ok(Math.abs(weight(.08)-weight(-.08))<.03 && weight(.08)>.85);
      assert.equal(weight(1.3),0);
    }
  }
});

test('straight run variants share their edge profiles and vary along the lower rim',()=>{
  const grid=assignTiles(compile(scenes[2]),new Map());
  const tile=(x,y)=>grid[23*y+x];
  const variants=new Set();
  for(let x=7;x<15;x++){
    variants.add(tile(x,21).corners);
    for(const t of [0,.25,.5,.75,1]){
      assert.equal(edgeVariation(tile(x,21),1,t),edgeVariation(tile(x+1,21),0,t));
      assert.equal(edgeVariation(tile(x,20),t,1),edgeVariation(tile(x,21),t,0));
    }
  }
  assert.ok(variants.size>2);
});

test('the baked southern contact has no vertical palette step under either shelf endpoint',()=>{
  const map=compile(scenes[2]),grid=assignTiles(map,new Map());
  for(const size of [16,32,64]){
    let total=0,samples=0;
    for(const x of [11,12]){
      const left=bakeTile(grid[20*23+x-1],size,false), right=bakeTile(grid[20*23+x],size,false);
      for(let y=0;y<.35*size;y++){
        const end=(y*size+size-1)*4,start=y*size*4;
        total+=Math.abs(left[end]-right[start]);
        samples++;
      }
    }
    // Both sides are the same rock face. The former rectangular join
    // introduced a jump of about 30 on this 0–255 material ramp.
    assert.ok(total/samples<10, 'visible palette step at '+size+' px: '+total/samples);
  }
});
