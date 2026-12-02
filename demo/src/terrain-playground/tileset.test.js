import test from 'node:test';
import assert from 'node:assert/strict';
import {compile,scenes,sample} from './geometry.js';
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
  assert.strictEqual(tile(7,20),tile(8,20));
  assert.notStrictEqual(tile(8,20),tile(8,21));
  assert.notStrictEqual(tile(8,20),tile(11,20));
  assert.notDeepEqual(bakeTile(tile(8,20),16,false),bakeTile(tile(11,20),16,false));
  const other=assignTiles(compile(scenes[0]),catalog);
  assert.strictEqual(tile(8,20),other[5*scenes[0].w+5]);
  for(const size of [16,32,64]){
    assert.equal(bakeTile(tile(11,21),size,false).length,size*size*4);
  }
  assert.ok(catalog.size<grid.length/2);
});
