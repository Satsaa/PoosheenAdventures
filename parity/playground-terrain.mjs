// Regenerate the parity fixture that the normal Rust world entry point reads.
// Run from the repository root with Node 24+.
import {writeFileSync} from 'node:fs';
import {generateTerrain} from '../demo/src/terrain-playground/generator.js';
import {compile} from '../demo/src/terrain-playground/geometry.js';
import {assignTiles,bakeTile} from '../demo/src/terrain-playground/tileset.js';
import {assignBorders,bakeBorder} from '../demo/src/terrain-playground/borders.js';
import {makeWatershed} from '../demo/src/terrain-playground/watershed.js';
import {assignRegions} from '../demo/src/terrain-playground/regions.js';
import {landscapeArt,paintLandscape} from '../demo/src/terrain-playground/landscape-art.js';

const seed='1pk9tes',scene=generateTerrain(seed),geometry=compile(scene);
const tiles=assignTiles(geometry,new Map()),borders=assignBorders(geometry,tiles,new Map());
const map=makeWatershed(scene,tiles,seed),regions=assignRegions(map,seed),art=landscapeArt(map,regions);

function checksum(bytes){
  let h=2166136261;
  for(const byte of bytes) h=Math.imul(h^byte,16777619)>>>0;
  return h;
}

function bake(i,size,mode,view='Terrain'){
  const tile=tiles[i],pixels=bakeTile(tile,size,false);
  let overlay;
  if(borders[i] && mode!=='off'){
    overlay=bakeBorder(tile,borders[i],size,mode);
    for(let p=0;p<pixels.length;p+=4) if(overlay[p+3]) pixels.set(overlay.subarray(p,p+3),p);
  }
  paintLandscape(pixels,size,tile,art[i],view,overlay);
  return checksum(pixels);
}

const probes=new Map();
for(const [i,tile] of tiles.entries()){
  const walls=tile.sectors.filter(s=>s.kind==='wall');
  for(const s of walls){
    const facing=s.facing;
    const edge=s.joinedTop && s.joinedBottom?'middle':s.joinedTop?'upper join':s.joinedBottom?'lower join':'exposed';
    const turn=new Set(walls.map(s=>s.facing)).size>1?' turn':'';
    const key=facing+' '+edge+turn;
    if(!probes.has(key)) probes.set(key,i);
  }
}
for(const [name,x,y] of [['south falls',42,91],['waterfall foot',42,94],['waterfall side step',71,98],['three-lane landing',73,100],['basin',53,102],['forest cliff foot',90,44]]) probes.set(name,y*scene.w+x);
const shelf=map.shelves.routes[0].path;
probes.set('shelf',shelf[Math.floor(shelf.length/2)]);
for(let kind=0;kind<8;kind++) {
  const i=map.water.indexOf(kind);
  if(i>=0) probes.set('water '+kind,i);
}
const samples=Array.from(probes,([name,i])=>({
  name,x:i%scene.w,y:Math.floor(i/scene.w),
  inspection:Object.fromEntries(['Regions','Rivers'].map(view=>[view,bake(i,16,'off',view)])),
  pixels:[16,32,64,128].map(size=>['off','bottom','top','both'].map(mode=>bake(i,size,mode)))
}));
const fixture={seed,width:scene.w,height:scene.h,water:checksum(map.water),
  regions:checksum(Uint8Array.from(regions.id)),samples};
writeFileSync(new URL('../rust/crates/gen/tests/data/playground-terrain.json',import.meta.url),JSON.stringify(fixture)+'\n');
