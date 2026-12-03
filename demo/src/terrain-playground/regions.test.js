import test from 'node:test';
import assert from 'node:assert/strict';
import {generateTerrain} from './generator.js';
import {compile} from './geometry.js';
import {assignTiles} from './tileset.js';
import {makeWatershed,neighbours,WATER} from './watershed.js';
import {assignRegions} from './regions.js';

function watershed(seed,options){
  const scene=generateTerrain(seed,options);
  return makeWatershed(scene,assignTiles(compile(scene),new Map()),seed,options);
}

test('changing region targets and biome weights preserves the complete terrain and drainage',()=>{
  const seed='1pk9tes',map=watershed(seed),before=structuredClone(map);
  const original=assignRegions(map,seed);
  assert.deepEqual(original.id,assignRegions(map,seed,{beachWeight:0,marshWeight:4}).id);
  for(const regions of [1,8,32,64]){
    const result=assignRegions(map,seed,{regions});
    assert.ok(result.list.filter(r=>!r.water).length>=regions);
  }
  assert.deepEqual(map,before);
});

test('the default region borders follow cliffs and keep ordinary plateaus whole',()=>{
  const seed='1pk9tes',m=watershed(seed),{id,list}=assignRegions(m,seed);
  const {w,bed,flat,water}=m,n=water.length;
  const land=list.filter(r=>!r.water),area=land.reduce((sum,r)=>sum+r.size,0)/land.length;
  let edges=0,arbitrary=0,flatCells=0,majority=0;
  const seen=new Uint8Array(n);
  for(let i=0;i<n;i++){
    if(water[i]) continue;
    for(const j of [i%w<w-1?i+1:-1,i+w]){
      if(j<0 || j>=n || water[j] || id[i]===id[j]) continue;
      edges++;
      if(flat[i] && flat[j] && bed[i]===bed[j] || !flat[i] && !flat[j] && Math.abs(bed[i]-bed[j])<.2) arbitrary++;
    }
    if(!flat[i] || seen[i]) continue;
    const floor=[i],owners=new Map();
    seen[i]=1;
    for(let k=0;k<floor.length;k++){
      const p=floor[k];owners.set(id[p],(owners.get(id[p])??0)+1);
      for(const j of neighbours(p,w,n)) if(j>=0 && !seen[j] && !water[j] && flat[j] && bed[j]===bed[i]){
        seen[j]=1;floor.push(j);
      }
    }
    flatCells+=floor.length;majority+=Math.max(...owners.values());
    if(floor.length<1.5*area) assert.equal(owners.size,1);
  }
  assert.equal(land.length,18);
  assert.ok(edges>0 && arbitrary<=edges*.15);
  assert.ok(majority>=flatCells*.85);
});

test('shelves keep both landings and small islands retain a connected region',()=>{
  for(let n=0;n<32;n++){
    const seed='geography-'+n,options={size:n%2?'compact':'standard',levels:1+n%6,relief:.58+n%3*.45};
    const m=watershed(seed,options),{id,list}=assignRegions(m,seed);
    const land=list.filter(r=>!r.water),area=land.reduce((a,r)=>a+r.size,0)/land.length;
    for(const {path} of m.shelves.routes){
      for(const i of path) assert.equal(id[i],id[path[0]]);
      for(const end of [path[0],path.at(-1)]) for(let y=-2;y<=2;y++) for(let x=-2;x<=2;x++){
        assert.equal(id[end+y*m.w+x],id[end]);
      }
    }
    for(let i=0;i<id.length;i++){
      if(m.water[i]) continue;
      const r=list[id[i]],adj=neighbours(i,m.w,id.length).filter(j=>j>=0 && !m.water[j]);
      if(r.size<.15*area) assert.ok(adj.every(j=>id[j]===id[i]),'unexpected sliver on '+seed);
      if(!m.flat[i] && adj.length) assert.ok(adj.some(j=>id[j]===id[i]),'isolated cliff tile on '+seed);
    }
  }
});

test('a level plain supports multiple connected regions, including a one-region target',()=>{
  const w=60,n=w*40;
  const m={w,h:40,bed:new Float32Array(n).fill(1),flat:new Uint8Array(n).fill(1),water:new Uint8Array(n),
    shelves:{routes:[],mask:new Uint8Array(n)}};
  for(const regions of [1,7,18,64]){
    const {id,list}=assignRegions(m,'plain',{regions});
    assert.equal(list.length,regions);
    const seen=new Uint8Array(n),labels=new Set();
    for(let i=0;i<n;i++){
      if(seen[i]) continue;
      const cells=[i];seen[i]=1;
      assert.ok(!labels.has(id[i]));labels.add(id[i]);
      for(let k=0;k<cells.length;k++) for(const j of neighbours(cells[k],w,n)){
        if(j>=0 && !seen[j] && id[j]===id[i]){seen[j]=1;cells.push(j);}
      }
      assert.equal(cells.length,list[id[i]].size);
    }
  }
});

test('two broad plains joined by a three-tile isthmus divide at the isthmus',()=>{
  const w=61,h=35,n=w*h;
  const water=Uint8Array.from({length:n},(_,i)=>{
    const x=i%w,y=Math.floor(i/w);
    return x>21 && x<39 && (y<16 || y>18)?WATER.pond:WATER.dry;
  });
  const map={w,h,water,flat:new Uint8Array(n).fill(1),bed:new Float32Array(n).fill(1),
    shelves:{routes:[],mask:new Uint8Array(n)}};
  for(const seed of ['neck','one','two']){
    const {id}=assignRegions(map,seed,{regions:2});
    const left=id[0],right=id[w-1];
    assert.notEqual(left,right);
    for(let i=0;i<n;i++){
      if(i%w<=21) assert.equal(id[i],left);
      if(i%w>=39) assert.equal(id[i],right);
    }
    for(const y of [16,17,18]){
      const row=id.slice(y*w,(y+1)*w);
      assert.equal(row.reduce((n,x,i)=>n+Number(i>0 && x!==row[i-1]),0),1);
    }
  }
});
