import test from 'node:test';
import assert from 'node:assert/strict';
import {generateTerrain} from './generator.js';
import {compile} from './geometry.js';
import {assignTiles,bakeTile} from './tileset.js';
import {makeWatershed,neighbours,rideCurrent,WATER} from './watershed.js';
import {assignRegions,biomeColors} from './regions.js';
import {landscapeArt,paintLandscape} from './landscape-art.js';
import {defaults} from './settings.js';

function setup(seed,options){
  const scene=generateTerrain(seed,options),tiles=assignTiles(compile(scene),new Map());
  const before=JSON.stringify(scene);
  const water=makeWatershed(scene,tiles,seed,options),regions=assignRegions(water,seed,options);
  assert.equal(JSON.stringify(scene),before);
  return {scene,tiles,water,regions};
}

function verify({tiles,water:m,regions}){
  const {w,h,water,bed,flow,shelves}=m,n=w*h;
  // Independently compare both halves of each shared edge to the two cell centers.
  const sides=[[.5,0],[1,.5],[.5,1],[0,.5]];
  const edge=(i,k)=>{
    const s=tiles[i].sectors[k],[x,y]=sides[k];
    return s.kind==='wall'?s.level-1+(s.offset+s.nx*x+s.ny*y)/s.depth:s.level;
  };
  const reached=new Uint8Array(n),incoming=new Set();
  for(let i=0;i<n;i++){
    const j=flow[i];
    assert.equal(j>=0,water[i]>=WATER.river);
    if(j<0) continue;
    if(water[i]===WATER.falls){
      assert.ok(neighbours(i,w,n).some(p=>p>=0 && flow[p]===i),'a waterfall must have a wet upstream feed');
    }
    const k=neighbours(i,w,n).indexOf(j);
    assert.ok(k>=0 && water[j]);
    assert.ok(bed[i]>=edge(i,k) && edge(i,k)===edge(j,(k+2)%4) && edge(j,(k+2)%4)>=bed[j]);
    if(water[j]===WATER.hole) incoming.add(j);
    const visited=[];
    let at=i;
    while(flow[at]>=0 && reached[at]===0){
      visited.push(at);reached[at]=1;at=flow[at];
    }
    assert.ok(reached[at]===2 || [WATER.ocean,WATER.pond,WATER.hole].includes(water[at]),'water must reach an outlet');
    for(const p of visited) reached[p]=2;
  }
  for(const [i,t] of water.entries()) if(t===WATER.hole) assert.ok(incoming.has(i));
  for(let i=0;i<n;i++) if(shelves.mask[i]) assert.equal(water[i],0);
  for(const {path} of shelves.routes) for(const end of [path[0],path.at(-1)])
    for(let y=-2;y<=2;y++) for(let x=-2;x<=2;x++) assert.equal(water[end+y*w+x],0);
  // Flood each ID independently. Every ocean component must open onto the map edge.
  const seen=new Uint8Array(n),ids=new Set();
  for(let i=0;i<n;i++){
    if(seen[i]) continue;
    const r=regions.id[i],region=regions.list[r],queue=[i];
    assert.ok(region && !ids.has(r));
    seen[i]=1;ids.add(r);
    let touchesEdge=false;
    for(let p=0;p<queue.length;p++){
      const j=queue[p],adj=neighbours(j,w,n);
      assert.equal(region.water,Math.min(water[j],WATER.river));
      touchesEdge ||= adj.includes(-1);
      for(const to of adj) if(to>=0 && !seen[to] && regions.id[to]===r){seen[to]=1;queue.push(to);}
    }
    assert.equal(queue.length,region.size);
    if(region.water===WATER.ocean) assert.ok(touchesEdge);
    if(!region.water) assert.ok(region.biome in biomeColors);
  }
  assert.equal(ids.size,regions.list.length);
}

test('the fresh playground reproduces the chosen terrain preset, with varied relief',()=>{
  assert.equal(defaults.seed,'1pk9tes');
  const scene=generateTerrain();
  assert.deepEqual(scene,generateTerrain('1pk9tes',{relief:'varied',levels:6,north:'strong',shelves:'frequent',
    ridges:'off',ridgeWidth:'medium',variation:'natural',detail:'dense',cliffRuns:'jogged',terraces:'local',placement:'attached'}));
  const map=setup(defaults.seed);
  verify(map);
  const {water:m}=map,ends=new Set(),trunk=new Set();
  let joined=false;
  for(let i of m.sources){
    while(m.flow[i]>=0){joined ||= trunk.has(i);trunk.add(i);i=m.flow[i];}
    ends.add(m.water[i]);
  }
  assert.ok(joined && m.sources.length===7);
  assert.deepEqual(ends,new Set([WATER.ocean,WATER.hole,WATER.pond]));
  assert.ok(m.flow.some((next,i)=>next>=0 && !trunk.has(i)),'the river banks occupy additional flow-connected tiles');
  assert.equal(map.regions.list.filter(r=>!r.water).length,defaults.regions);
});

test('seeded watersheds and regions preserve wall elevations, connected outlets and dry walking routes',()=>{
  let south=0,north=0,beaches=0,marshes=0;
  for(let i=0;i<32;i++){
    const seed='geography-'+i,options={size:i%2?'compact':'standard',levels:1+i%6,relief:.58+i%3*.45};
    const m=setup(seed,options);verify(m);
    for(let x=0;x<m.water.w;x++){
      south+=Number(m.water.water[(m.water.h-1)*m.water.w+x]===WATER.ocean);
      north+=Number(m.water.water[x]===WATER.ocean);
    }
    beaches+=m.regions.list.filter(r=>r.biome==='beach').length;
    marshes+=m.regions.list.filter(r=>r.biome==='lake').length;
  }
  assert.ok(south>north && beaches>0 && marshes>0);
});

test('geography settings adjust water and biome weights independently of elevation',()=>{
  const seed='poosheen',{scene,tiles,water:m,regions}=setup(seed);
  const off=makeWatershed(scene,tiles,seed,{riverWeight:0,seaWeight:0});
  assert.deepEqual(m.bed,off.bed);
  assert.ok(off.water.every(k=>k===WATER.dry || k===WATER.pond));
  const fewer=makeWatershed(scene,tiles,seed,{riverWeight:.5});
  assert.ok(fewer.sources.length>0 && fewer.sources.length<m.sources.length);
  const disabled=assignRegions(m,seed,{beachWeight:0,marshWeight:0});
  assert.deepEqual(regions.id,disabled.id);
  assert.ok(disabled.list.every(r=>!['lake','beach'].includes(r.biome)));
  assert.ok(regions.list.some(r=>r.biome==='beach'));
  const sparse=assignRegions(m,seed,{regions:7});
  assert.ok(sparse.list.filter(r=>!r.water).length<regions.list.filter(r=>!r.water).length);
  assert.deepEqual(assignRegions(m,seed),regions);
});

test('riding the current requires gear, stops before rocks and resets to the actual entry at rapids',()=>{
  const {river:r,pond:p,rocks,rapids}=WATER;
  const m={water:[r,r,r,p],flow:[1,2,3,-1]};
  assert.deepEqual(rideCurrent(m,0),{path:[0,1,2,3],end:3,status:'Reached pond'});
  assert.equal(rideCurrent(m,1,false).status,'Flippers required');
  m.water[2]=rocks;
  assert.equal(rideCurrent(m,0).end,1);
  m.water[2]=rapids;
  assert.deepEqual(rideCurrent(m,1),{path:[1,2],end:1,status:'Rapids returned you to entry'});
});

test('water and biome colors are baked into the inspected square at every resolution',()=>{
  const {tiles,water,regions}=setup(defaults.seed);
  const art=landscapeArt(water,regions);
  for(const i of [water.water.indexOf(WATER.ocean),water.water.indexOf(WATER.falls),water.water.indexOf(WATER.dry)]){
    for(const size of [16,32,64]){
      const pixels=bakeTile(tiles[i],size,false),base=pixels.slice();
      for(const mode of ['Terrain','Regions','Rivers']){
        const image=pixels.slice();paintLandscape(image,size,tiles[i],art[i],mode);
        assert.equal(image.length,4*size*size);assert.notDeepEqual(image,base);
      }
    }
  }
});

test('the 1pk9tes receiving basin floods its full floor and retains its enclosing cliffs',()=>{
  const {water:m,tiles,regions}=setup(defaults.seed),floor=[97*m.w+52],seen=new Set(floor);
  for(const i of floor) for(const j of neighbours(i,m.w,m.water.length)){
    if(j>=0 && m.flat[j] && m.bed[j]===2 && !seen.has(j)){seen.add(j);floor.push(j);}
  }
  assert.equal(floor.length,36);
  for(const i of floor){
    assert.equal(m.water[i],WATER.pond);
    assert.equal(m.flow[i],-1);
  }
  const art=landscapeArt(m,regions);
  for(const i of floor) for(const j of neighbours(i,m.w,m.water.length)){
    if(j<0 || seen.has(j)) continue;
    assert.notEqual(m.water[j],WATER.pond);
    if(!m.flat[j] && tiles[j].sectors.some(s=>s.kind!=='wall' && s.level===2)){
      assert.ok(art[j].pool & 1<<2,'the diagonal toe meets the water at level two');
    }
  }
  const open=setup('open plain',{levels:1,relief:0,north:0,ridges:0,detail:0,shelves:0,seaWeight:0});
  assert.ok(open.water.basinFloor.every(v=>!v),'the map edge is not a basin wall');
});

test('both lanes of the south waterfall cross all six face tiles and reach the lower river',()=>{
  const {water:m,tiles,regions}=setup(defaults.seed),art=landscapeArt(m,regions);
  for(const x of [42,43]){
    for(let y=87;y<94;y++){
      const i=y*m.w+x;
      if(y>87) assert.equal(m.water[i],WATER.falls);
      assert.equal(m.flow[i],i+m.w);
    }
    const foot=94*m.w+x;
    assert.ok(art[foot].impact & 1,'foam is baked on the receiving bank');
    for(const size of [16,32,64]){
      const bake=a=>{
        const pixels=bakeTile(tiles[foot],size,false);
        paintLandscape(pixels,size,tiles[foot],a,'Terrain');return pixels;
      };
      assert.notDeepEqual(bake(art[foot]),bake({...art[foot],impact:0}));
    }
  }
  for(const y of [97,98]){
    const i=y*m.w+51;
    assert.equal(m.water[i],WATER.falls);
    assert.equal(m.flow[i],i+1);
    assert.equal(m.water[i+1],WATER.pond);
  }
});

test('the four-lane fall keeps its downhill axis where the western lane turns into its neighbour',()=>{
  const {water:m,regions}=setup(defaults.seed),art=landscapeArt(m,regions),at=(x,y)=>y*m.w+x;
  assert.notEqual(m.flow[at(68,88)],at(68,89),'the outer bank drains sideways to the channel');
  for(let y=88;y<=90;y++) for(let x=68;x<=74;x++)
    assert.equal(m.surfaceCurrent[at(x,y)],3,'all seven lanes of surface water run south');
  assert.equal(m.flow[at(71,98)],at(72,98),'the routing step is sideways');
  for(let y=92;y<100;y++) for(let x=71;x<=74;x++){
    const i=at(x,y);
    if(m.water[i]===WATER.falls){
      assert.equal(art[i].dir,2,'the sheet pours south');
      assert.equal(art[i].impact,0);
    }
  }
  for(const x of [72,73,74]) assert.equal(art[at(x,100)].impact,1);
  assert.equal(art[at(71,99)].impact,0,'no foam on the exposed ledge');
});

test('foam spans the lowest receiving edge and skips short shelves and shallow steps',()=>{
  const {river:r,falls:f,pond:p}=WATER;
  function sheet(w,water,bed,flow){
    const map={w,h:water.length/w,water,bed,flow,flat:water.map(k=>k!==f),basinFloor:water.map(()=>0)};
    const regions={list:[{biome:'plains'}],id:water.map(()=>0)};
    return landscapeArt(map,regions);
  }
  // The middle lane drains sideways but touches the same receiving pool as its two neighbours.
  const wide=sheet(3,[r,r,r,f,f,f,p,p,p],[3,3,3,2.4,2.5,2.4,2,2,2],[3,4,5,6,3,8,-1,-1,-1]);
  assert.deepEqual(wide.slice(6).map(a=>a.impact),[1,1,1]);
  const terraced=sheet(1,[r,f,r,f,p],[3,2.5,2,1.5,1],[1,2,3,4,-1]);
  assert.equal(terraced[2].impact,0);
  assert.equal(terraced[4].impact,1);
  const shallow=sheet(1,[r,f,p],[2,1.875,1.75],[1,2,-1]);
  assert.equal(shallow[2].impact,0);
});
