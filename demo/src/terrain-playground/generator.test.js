import test from 'node:test';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {generateTerrain} from './generator.js';
import {compile,contains} from './geometry.js';
import {assignTiles} from './tileset.js';
import {walkableShelves} from './shelves.js';
import {checkWalls} from './wall-rules.js';

test('seed and relief settings reproduce the same terrain',()=>{
  const base=generateTerrain('poosheen');
  assert.deepEqual(generateTerrain('poosheen'),base);
  assert.notDeepEqual(generateTerrain('another seed').contours,base.contours);
  assert.notDeepEqual(generateTerrain('poosheen',{north:'off'}).contours,base.contours);
  assert.notDeepEqual(generateTerrain('poosheen',{relief:'gentle'}).contours,base.contours);
});

test('generated tiles pass the playground checker across terrain settings',()=>{
  let foundBasin=false,foundTriple=false;
  for(const relief of ['gentle','varied','rugged']) for(const north of ['off','usual','strong']){
    for(let i=0;i<16;i++){
      const seed='terrain-'+i;
      const options={relief,north,shelves:['varied','off','frequent'][Math.floor(i/2)%3],ridges:['off','one','ranges'][i%3],
        variation:['regular','natural','broken'][Math.floor(i/3)%3],
        ridgeWidth:['narrow','medium','broad'][(i+1)%3],
        size:['compact','standard','large'][Math.floor(i/2)%3]};
      const scene=generateTerrain(seed,options);
      const model=compile(scene),tiles=assignTiles(model,new Map());
      const label=seed+' '+JSON.stringify(options);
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

test('ridge controls change the elevation and preserve the original seed-link layout',()=>{
  const old=generateTerrain('poosheen',{legacyGrid:true,shelves:'off',ridges:'off',variation:'regular',size:'compact'});
  assert.equal(createHash('sha256').update(JSON.stringify(old)).digest('hex'),
    '327c917e7ba1c1e08db10a167fceadc90cca536b8080b01533628c8768968600');
  const one=generateTerrain('poosheen',{ridges:'one'});
  assert.notDeepEqual(one.contours,generateTerrain('poosheen',{ridges:'ranges'}).contours);
  assert.notDeepEqual(one.contours,generateTerrain('poosheen',{ridges:'one',ridgeWidth:'narrow'}).contours);
  assert.deepEqual(generateTerrain('poosheen',{ridges:'off',ridgeWidth:'narrow'}),
    generateTerrain('poosheen',{ridges:'off',ridgeWidth:'broad'}));
});

// A crest has lower ground on BOTH sides. Measure the longest visible run
// along the four tile axes, using actual tile heights and distances in tiles.
function longestCrest(scene){
  const {w,h}=scene;
  const z=assignTiles(compile(scene),new Map()).map(tile=>{
    const s=tile.sectors[0];
    return s.kind==='wall'?s.level-1+(s.offset+.5*s.nx+.5*s.ny)/s.depth:s.level;
  });
  let longest=0;
  for(const [vx,vy] of [[1,0],[0,1],[1,1],[-1,1]]){
    const step=Math.hypot(vx,vy),radius=Math.round(18/step),side=(vx*w-vy)*radius;
    const run=new Uint16Array(w*h);
    for(let y=radius;y<h-radius;y++) for(let x=radius;x<w-radius;x++){
      const i=y*w+x;
      if(z[i]<2 || z[i]-Math.max(z[i+side],z[i-side])<.9) continue;
      run[i]=1+run[i-vx-w*vy];
      longest=Math.max(longest,run[i]*step);
    }
  }
  return longest;
}
test('enabling ranges increases the typical length of a crest with two lower flanks',()=>{
  let off=0,on=0;
  for(let i=0;i<32;i++){
    const seed='range-'+i;
    off+=longestCrest(generateTerrain(seed,{ridges:'off'}));
    on+=longestCrest(generateTerrain(seed,{ridges:'ranges'}));
  }
  assert.ok(on>1.3*off,'mean crest length with ranges '+on/32+', without '+off/32);
});

test('variable contours produce more distinct cliff-run lengths at the same map size',()=>{
  const totals={regular:0,natural:0,broken:0};
  for(let i=0;i<16;i++) for(const variation of Object.keys(totals)){
    const scene=generateTerrain('variation-'+i,{variation,ridges:'off'});
    const lengths=new Set();
    for(const {toe} of scene.contours) for(let j=0;j<toe.length;j++){
      const [x,y]=toe[j],[a,b]=toe[(j+1)%toe.length];
      if(Math.min(x,a)<0 || Math.max(x,a)>scene.w || Math.min(y,b)<0 || Math.max(y,b)>scene.h) continue;
      lengths.add(Math.max(Math.abs(a-x),Math.abs(b-y)));
    }
    totals[variation]+=lengths.size;
  }
  assert.ok(totals.natural>totals.regular*1.25 && totals.broken>totals.regular*1.25);
});

test('shelf preferences increase connected, fully walkable ledges between two heights',()=>{
  const counts={off:0,varied:0,frequent:0};
  for(let i=0;i<32;i++) for(const shelves of Object.keys(counts)){
    const scene=generateTerrain(i===0?'poosheen':'bench-'+i,{shelves});
    const tiles=assignTiles(compile(scene),new Map()),mask=walkableShelves(scene,tiles);
    counts[shelves]+=mask.reduce((sum,n)=>sum+n,0);
    for(let j=0;j<mask.length;j++) if(mask[j]){
      assert.ok(tiles[j].sectors.every(s=>s.kind!=='wall' && s.level===tiles[j].sectors[0].level));
    }
  }
  assert.ok(counts.varied>counts.off*1.15 && counts.frequent>counts.varied,JSON.stringify(counts));
});

test('shelf inspection distinguishes a walkable ledge from a ridge or a short pocket',()=>{
  const w=17,h=16;
  const make=levels=>Array.from({length:w*h},(_,i)=>{
    const z=levels(i%w,Math.floor(i/w));
    return {sectors:Array(4).fill({kind:z?'upper':'lower',level:z})};
  });
  const marked=levels=>walkableShelves({w,h},make(levels));
  const ledge=marked(x=>x<7?0:x<10?1:2);
  assert.ok(ledge[8*w+8]);
  assert.ok(!marked(x=>x<7 || x>=10?0:1).some(Boolean));
  assert.ok(!marked((x,y)=>y>=6 && y<=8 && x>=6 && x<=10?(x<9?1:2):0).some(Boolean));
});
