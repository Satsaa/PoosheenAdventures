// Captures the TS playground's geography (shelves.js, watershed.js, regions.js, land-regions.js)
// for the Rust parity test `tests/geography.rs`. Run from the repository root:
//   node rust/crates/terrain/tests/fixtures/geography/capture.mjs
// Each case stores the tiles' sectors it starts from and what the TS makes of them.
import {writeFileSync} from 'node:fs';
import {dirname,join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {generateTerrain} from '../../../../../../demo/src/terrain-playground/generator.js';
import {compile} from '../../../../../../demo/src/terrain-playground/geometry.js';
import {assignTiles} from '../../../../../../demo/src/terrain-playground/tileset.js';
import {makeWatershed,neighbours} from '../../../../../../demo/src/terrain-playground/watershed.js';
import {assignRegions} from '../../../../../../demo/src/terrain-playground/regions.js';
import {hashStr} from '../../../../../../demo/src/core/rng.ts';

const here=dirname(fileURLToPath(import.meta.url));
// name, seed, terrain options, geography options (the playground passes one object to both)
const cases=[
  ['default','1pk9tes',{},{}],
  ['poosheen','poosheen',{},{}],
  ['poosheen-dry','poosheen',{},{riverWeight:0,seaWeight:0}],
  ['poosheen-sparse','poosheen',{},{riverWeight:.5,regions:7,beachWeight:0,marshWeight:0}],
  ...[1,2,3,4,5].map(i=>['geography-'+i,'geography-'+i,{size:i%2?'compact':'standard',levels:1+i%6,relief:.58+i%3*.45},{}]),
  ['legacy','legacy',{legacyGrid:true,size:'compact'},{}],
  ['wet','wet',{size:'compact'},{riverWeight:2.5,seaWeight:2,regions:30,beachWeight:4,marshWeight:4}],
  ['flanks','flanks',{size:'compact',terraces:'flanks',shelves:2},{regions:2}],
  // compact maps on varied settings, chosen to reach the shelf routes' rejections and the rarer
  // branches of the region split and merge
  ...['a','b','c','d','e','f','g','h'].flatMap((seed,i)=>[
    [seed+'-compact',seed,{size:'compact'},{regions:[18,40,6,25][i%4]}],
    [seed+'-terraces',seed,{size:'compact',terraces:i%2?'flanks':'local',shelves:2,levels:3},{}],
  ]),
  // shelf routes rejected for a short middle, and for a cheap way around the ledge
  ['s3-short','s3',{size:'compact'},{}],
  ['s0-short','s0',{size:'standard',shelves:2,levels:3},{}],
  ['s4-around','s4',{size:'standard',terraces:'flanks'},{}],
  ['s13-around','s13',{size:'standard',terraces:'flanks'},{}],
  // more regions asked for than floors can be cut into
  ['many','many',{size:'compact'},{regions:5000}],
  // a flat map the sea covers whole: no land at all
  ['all-sea','all-sea',null,{seaWeight:100}],
];

// A synthetic flat map for the cases without terrain options.
function flatMap(w,h,level){
  return {scene:{w,h,terraces:'local'},tiles:Array.from({length:w*h},()=>({sectors:Array(4).fill({kind:'upper',level})}))};
}

// Run-length encoding of small non-negative integers: `value*count` in base 36, comma separated.
function rle(values){
  const out=[];
  for(let i=0;i<values.length;){
    let j=i;
    while(j<values.length && values[j]===values[i]) j++;
    out.push(values[i].toString(36)+(j-i>1?'*'+(j-i).toString(36):''));
    i=j;
  }
  return out.join(',');
}

// FNV-1a over the bytes of the float32 values, as `tests/geography.rs` hashes them.
function fnv(floats){
  const bytes=new Uint8Array(Float32Array.from(floats).buffer);
  let h=0x811c9dc5;
  for(const b of bytes){h^=b;h=Math.imul(h,16777619)>>>0;}
  return h;
}

for(const [name,seed,terrain,geography] of cases){
  const options={...(terrain??{}),...geography};
  const {scene,tiles}=terrain?(s=>({scene:s,tiles:assignTiles(compile(s),new Map())}))(generateTerrain(seed,options)):flatMap(24,18,1);
  const map=makeWatershed(scene,tiles,seed,options),regions=assignRegions(map,seed,options);
  const {w,h}=scene,n=w*h;
  const sectors=[],sectorIds=new Map(),quads=[],quadIds=new Map(),grid=[];
  for(const t of tiles){
    const ids=t.sectors.map(s=>{
      const row=[s.kind==='wall'?1:0,s.level,s.nx??0,s.ny??0,s.offset??0,s.depth??0,s.joinedTop?1:0,s.joinedBottom?1:0];
      const key=row.join();
      if(!sectorIds.has(key)){sectorIds.set(key,sectors.length);sectors.push(row);}
      return sectorIds.get(key);
    });
    const key=ids.join();
    if(!quadIds.has(key)){quadIds.set(key,quads.length);quads.push(ids);}
    grid.push(quadIds.get(key));
  }
  const flow=Array.from(map.flow,(j,i)=>{
    if(j<0) return 0;
    const k=neighbours(i,w,n).indexOf(j);
    if(k<0) throw new Error(`${name}: tile ${i} flows to ${j}, not a neighbour`);
    return k+1;
  });
  const fixture={
    name,seed,hash:hashStr(String(seed)),w,h,local:scene.terraces==='local',
    options:{riverWeight:1,seaWeight:1,regions:18,beachWeight:2,marshWeight:.5,...geography},
    sectors,quads,tiles:rle(grid),
    expected:{
      bed:fnv(map.bed),flat:rle(Array.from(map.flat)),water:rle(Array.from(map.water)),flow:rle(flow),
      basinFloor:rle(Array.from(map.basinFloor)),sources:map.sources,
      shelfMask:rle(Array.from(map.shelves.mask)),routes:map.shelves.routes.map(r=>[r.level,...r.path]),
      region:rle(Array.from(regions.id)),
      biomes:regions.list.map(r=>r.biome??null),names:regions.list.map(r=>r.name),
      sizes:regions.list.map(r=>r.size),waters:regions.list.map(r=>r.water),
    },
  };
  writeFileSync(join(here,name+'.json'),JSON.stringify(fixture)+'\n');
  console.log(name,`${w}x${h}`,'routes',map.shelves.routes.length,'sources',map.sources.length,'regions',regions.list.length);
}
