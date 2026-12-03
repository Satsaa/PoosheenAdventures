// Writes the JS reference for the terrain baker parity tests:
//   node rust/crates/terrain/tests/fixtures/make.mjs
// Every texture is hashed (FNV-1a over the RGBA bytes) per tile, blend mode and
// bake size, exactly as the playground composes it in the Terrain view, and
// on generated maps also in its Regions and Rivers views (no wall blend there).
// `node make.mjs dump <case> <x> <y> <size> <mode>` prints one texture's bytes.
import {writeFileSync} from 'node:fs';
import {dirname,join} from 'node:path';
import {fileURLToPath} from 'node:url';
const here=dirname(fileURLToPath(import.meta.url));
const src=join(here,'../../../../../demo/src/terrain-playground/');
const {scenes,compile}=await import(src+'geometry.js');
const {terraceWrap}=await import(src+'cliff-shapes.js');
const {assignTiles,bakeTile}=await import(src+'tileset.js');
const {assignBorders,bakeBorder}=await import(src+'borders.js');
const {generateTerrain}=await import(src+'generator.js');
const {defaults}=await import(src+'settings.js');
const {makeWatershed}=await import(src+'watershed.js');
const {assignRegions,biomeColors}=await import(src+'regions.js');
const {landscapeArt,paintLandscape}=await import(src+'landscape-art.js');
const {checkWalls}=await import(src+'wall-rules.js');

const MODES=['off','bottom','top','both'];
function fnv(bytes){
  let h=0x811c9dc5;
  for(let i=0;i<bytes.length;i++) h=Math.imul(h^bytes[i],16777619);
  return h>>>0;
}
// playground.js texture(), Terrain view.
function texture(tile,border,art,size,mode){
  const pixels=bakeTile(tile,size,0);
  if(mode==='Regions' || mode==='Rivers'){
    paintLandscape(pixels,size,tile,art,mode,undefined);
    return pixels;
  }
  let overlay;
  if(border && mode!=='off'){
    overlay=bakeBorder(tile,border,size,mode);
    for(let p=0;p<pixels.length;p+=4) if(overlay[p+3]) pixels.set(overlay.subarray(p,p+3),p);
  }
  if(art) paintLandscape(pixels,size,tile,art,'Terrain',overlay);
  return pixels;
}
const contour=c=>({level:c.level,hole:!!c.hole,closed:c.closed,toe:c.toe,crest:c.crest});
function handContours(scene){
  if(scene.contours) return scene.contours.map(contour);
  return [scene,...(scene.peaks??[])].map((c,i)=>contour({...c,level:i===0?1:2}));
}
const sector=s=>s.kind==='wall'
  ?[1,s.level,s.nx,s.ny,s.offset,s.depth,+s.joinedTop,+s.joinedBottom]
  :[0,s.level,0,0,0,0,0,0];

function prepare(name){
  const hand=[...scenes,terraceWrap].find(s=>s.name===name);
  if(hand){
    const tiles=assignTiles(compile(hand),new Map());
    return {scene:hand,tiles,borders:assignBorders(compile(hand),tiles,new Map()),art:null};
  }
  const [seed,extra]=name.split('|'),settings={...defaults,seed,...JSON.parse(extra??'{}')};
  const scene=generateTerrain(seed,settings),geometry=compile(scene),tiles=assignTiles(geometry,new Map());
  const issues=checkWalls(scene.w,scene.h,tiles);
  if(issues.length) throw new Error(name+': '+issues.length+' wall issues');
  const hydro=makeWatershed(scene,tiles,seed,settings),regions=assignRegions(hydro,seed,settings);
  return {scene,tiles,borders:assignBorders(geometry,tiles,new Map()),art:landscapeArt(hydro,regions),hydro,regions};
}

function record(name,sizes){
  const {scene,tiles,borders,art,hydro,regions}=prepare(name);
  const out={name,w:scene.w,h:scene.h,low:scene.low,contours:handContours(scene),sizes,hashes:[]};
  if(!art){
    out.tiles=tiles.map((t,i)=>({sectors:t.sectors.map(sector),low:t.low,variant:t.variant,corners:t.corners??0,
      contacts:(t.contacts??[]).map(c=>[c.axis,c.line,c.slope,c.level,c.lo,c.hi]),
      borders:(borders[i]?.edges??[]).map(e=>[e.ax,e.ay,e.dx,e.dy,e.side==='top'?1:0,e.level,e.material==='grass'?1:0])}));
  }else{
    const biomes=Object.keys(biomeColors);
    out.water=Array.from(hydro.water);out.flow=Array.from(hydro.flow);out.basinFloor=Array.from(hydro.basinFloor);
    out.regions=Array.from(regions.id);
    out.biome=out.regions.map((r,i)=>hydro.water[i]?0:biomes.indexOf(regions.list[r].biome));
  }
  const cache=new Map();
  for(let i=0;i<tiles.length;i++){
    const row=[];
    for(const size of sizes) for(const mode of art?[...MODES,'Regions','Rivers']:MODES){
      const key=tiles[i].id+'/'+(borders[i]?.id??'-')+'/'+(art?art[i].id:'-')+'/'+size+'/'+mode;
      if(!cache.has(key)) cache.set(key,fnv(texture(tiles[i],borders[i],art?.[i],size,mode)));
      row.push(cache.get(key));
    }
    out.hashes.push(row);
  }
  console.error(name,scene.w+'x'+scene.h,cache.size,'textures');
  return out;
}

export const CASES={
  'rise':['Isolated rise',[8,12,16,32,64]],
  'cliff':['Winding cliff',[8,12,16,32,64]],
  'mountain':['Two-depth mountain',[8,12,16,32,64]],
  'terrace':['Terrace wrap',[16,32]],
  'seed-default':[defaults.seed,[16,32]],
  'seed-flanks':['baker|{"terraces":"flanks","placement":"scattered","cliffRuns":"long","size":"compact"}',[16,24]],
};

if(process.argv[2]==='dump'){
  const [, , , key,x,y,size,mode]=process.argv;
  const {scene,tiles,borders,art}=prepare(CASES[key][0]),i=+y*scene.w+ +x;
  console.log(JSON.stringify(Array.from(texture(tiles[i],borders[i],art?.[i],+size,mode))));
}else{
  for(const [key,[name,sizes]] of Object.entries(CASES)){
    writeFileSync(join(here,key+'.json'),JSON.stringify(record(name,sizes)));
  }
}
