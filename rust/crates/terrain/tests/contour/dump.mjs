// Reference contours for the Rust port (`tests/contour_parity.rs`): runs the playground's
// `generateTerrain` (demo/src/terrain-playground/generator.js) on each case and prints the
// contours as text, one block per case. The generator only knows the three named sizes, so it is
// loaded with that one line taught to take `options.dims`; nothing else changes.
//
//   node dump.mjs cases.json > golden.txt      (all cases)
//   node dump.mjs cases.json 3                 (case 3 only)
import {readFileSync} from 'node:fs';
import {fileURLToPath,pathToFileURL} from 'node:url';
import {dirname,resolve} from 'node:path';

const here=dirname(fileURLToPath(import.meta.url));
const dir=resolve(here,'../../../../../demo/src/terrain-playground');
const sizeLine="const [w,h]=({compact:[104,80],standard:[176,132],large:[224,168]})[size]??[176,132];";
let src=readFileSync(resolve(dir,'generator.js'),'utf8');
if(!src.includes(sizeLine)) throw new Error('generator.js no longer sizes maps as dump.mjs expects');
src=src.replace(sizeLine,sizeLine.replace('const [w,h]=','const [w,h]=options.dims??'));
src=src.replace(/from '(\.\.?\/[^']+)'/g,(_,p)=>`from '${pathToFileURL(resolve(dir,p)).href}'`);
const {generateTerrain}=await import('data:text/javascript,'+encodeURIComponent(src));

export function settings(c){
  const o=c.options;
  return {levels:o.levels,relief:o.relief,north:o.north,shelves:o.shelves,ridges:o.ridges,
    ridgeWidth:o.ridge_width,variation:o.variation,detail:o.detail,
    cliffRuns:o.jogged?'jogged':'long',terraces:o.local_terraces?'local':'flanks',
    placement:o.attached?'attached':'scattered',dims:[c.w,c.h]};
}

export function dump(c){
  const scene=generateTerrain(c.seed,settings(c));
  const lines=[`case ${c.seed} ${scene.w}x${scene.h} ${scene.terraces==='local'?'local':'flanks'} ${scene.contours.length}`];
  for(const {level,hole,toe,crest} of scene.contours){
    const path=p=>p.map(([x,y])=>x+','+y).join(' ');
    lines.push(`${level} ${hole?1:0} | ${path(toe)} | ${path(crest)}`);
  }
  return lines.join('\n');
}

const cases=JSON.parse(readFileSync(process.argv[2],'utf8'));
const only=process.argv[3];
for(const [i,c] of cases.entries()) if(only===undefined || Number(only)===i) console.log(dump(c));
