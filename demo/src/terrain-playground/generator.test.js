import test from 'node:test';
import assert from 'node:assert/strict';
import {generateTerrain} from './generator.js';
import {compile,contains} from './geometry.js';
import {assignTiles} from './tileset.js';
import {checkWalls} from './wall-rules.js';

test('seed and relief settings reproduce the same terrain',()=>{
  const base=generateTerrain('poosheen');
  assert.deepEqual(generateTerrain('poosheen'),base);
  assert.notDeepEqual(generateTerrain('another seed').contours,base.contours);
  assert.notDeepEqual(generateTerrain('poosheen',{north:'off'}).contours,base.contours);
  assert.notDeepEqual(generateTerrain('poosheen',{relief:'gentle'}).contours,base.contours);
});

test('generated tiles pass the playground checker for every relief and northward rise setting',()=>{
  let foundBasin=false,foundTriple=false;
  for(const relief of ['gentle','varied','rugged']) for(const north of ['off','usual','strong']){
    for(let i=0;i<16;i++){
      const seed='terrain-'+i,scene=generateTerrain(seed,{relief,north});
      const model=compile(scene),tiles=assignTiles(model,new Map());
      const label=[seed,relief,north].join('/');
      assert.deepEqual(checkWalls(scene.w,scene.h,tiles),[],label);
      for(const {hole,crest,toe} of scene.contours){
        for(const path of [toe,crest]) for(let j=0;j<path.length;j++){
          const [x,y]=path[j];
          const prev=path[(j+path.length-1)%path.length],next=path[(j+1)%path.length];
          const dx=next[0]-x,dy=next[1]-y;
          assert.ok(Number.isInteger(x) && Number.isInteger(y),label);
          assert.ok(dx===0 || dy===0 || Math.abs(dx)===Math.abs(dy),label);
          assert.ok((x-prev[0])*dx+(y-prev[1])*dy>0,'sharp or collapsed contour: '+label);
        }
        foundBasin ||= hole && crest.every(([x,y])=>x>0 && x<scene.w && y>0 && y<scene.h);
      }
      foundTriple ||= tiles.some(t=>t.sectors.some(s=>s.joinedTop && s.joinedBottom));
    }
  }
  assert.ok(foundBasin,'the visible maps include an enclosed basin');
  assert.ok(foundTriple,'the visible maps include a continuous three-storey cliff');
});

test('no wall hides another strip underneath the assigned tile',()=>{
  for(const seed of ['poosheen','basin','cliff','shelf']){
    const scene=generateTerrain(seed,{relief:'rugged'}),model=compile(scene);
    const tiles=assignTiles(model,new Map());
    for(let i=0;i<tiles.length;i++){
      const samples=[[.5,.2],[.8,.5],[.5,.8],[.2,.5]];
      for(let k=0;k<4;k++){
        const [u,v]=samples[k],x=i%scene.w+u,y=Math.floor(i/scene.w)+v;
        const covering=model.cells[i].filter(strip=>contains(strip.quad,x,y));
        const sector=tiles[i].sectors[k];
        assert.equal(covering.length,Number(sector.kind==='wall'),seed+' tile '+i);
        if(covering.length) assert.equal(covering[0].level,sector.level);
      }
    }
  }
});

test('the height limit scales cliff geometry through six storeys',()=>{
  for(const levels of [1,2,3,4,5,6]){
    let highest=0;
    for(let i=0;i<6;i++){
      const scene=generateTerrain('limit-'+i,{levels,relief:'rugged'});
      const tiles=assignTiles(compile(scene),new Map());
      assert.deepEqual(checkWalls(scene.w,scene.h,tiles),[]);
      for(const tile of tiles) for(const sector of tile.sectors) highest=Math.max(highest,sector.level);
    }
    assert.equal(highest,levels);
  }
});

test('default heights favor the north across seeds and still allow higher southern terrain',()=>{
  let northHigher=0,southHigher=0;
  for(let i=0;i<64;i++){
    const scene=generateTerrain('sweep-'+i),tiles=assignTiles(compile(scene),new Map());
    const band=Math.floor(scene.h/3)*scene.w;
    const sum=(start)=>tiles.slice(start,start+band).reduce((total,tile)=>{
      const s=tile.sectors[0];
      return total+(s.kind==='wall'?s.level-1+(s.offset+.5*s.nx+.2*s.ny)/s.depth:s.level);
    },0);
    const difference=sum(0)-sum(tiles.length-band);
    if(difference>0) northHigher++;
    if(difference<0) southHigher++;
  }
  assert.ok(northHigher>32);
  assert.ok(southHigher>0);
});
