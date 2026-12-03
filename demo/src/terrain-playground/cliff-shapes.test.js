import test from 'node:test';
import assert from 'node:assert/strict';
import {generateTerrain} from './generator.js';
import {terraceWrap,validWall} from './cliff-shapes.js';
import {compile} from './geometry.js';
import {assignTiles} from './tileset.js';
import {shelfRoutes} from './shelves.js';
import {checkWalls} from './wall-rules.js';

// Replay the settings used to record the tile coordinates in these fixtures.
const fixture=(seed,options)=>generateTerrain(seed,{levels:3,north:1.35,shelves:1,detail:1,...options});
const grid=scene=>assignTiles(compile(scene),new Map());
const flat=(tile,z)=>tile.sectors.every(s=>s.kind!=='wall' && s.level===z);

// Walk independently of the shelf classifier, closing just a cross-section
// of the passage and leaving the rest of the map available for a detour.
function connects(scene,tiles,z,from,to,closed=[]){
  const {w}=scene,i=([x,y])=>y*w+x,start=i(from),end=i(to);
  const seen=new Set(closed.map(i)),queue=[start];
  seen.add(start);
  for(let k=0;k<queue.length;k++){
    const n=queue[k];
    if(n===end) return true;
    for(const next of [n%w?n-1:-1,n%w<w-1?n+1:-1,n-w,n+w]){
      if(tiles[next] && !seen.has(next) && flat(tiles[next],z)){seen.add(next);queue.push(next);}
    }
  }
  return false;
}

test('the 24×20 wrap carries a two-tile-wide walk around the bend and has a four-row south cliff',()=>{
  const s=terraceWrap,t=grid(s),at=(x,y)=>t[y*s.w+x];
  assert.deepEqual([s.w,s.h],[24,20]);
  assert.ok(s.contours.every(validWall));
  assert.deepEqual(checkWalls(s.w,s.h,t),[]);
  assert.deepEqual(shelfRoutes(s,t),shelfRoutes(s));
  const {routes}=shelfRoutes(s,t);
  assert.equal(routes.length,1);
  const {path,level}=routes[0],ends=[path[0],path.at(-1)].map(i=>[i%s.w,Math.floor(i/s.w)]);
  assert.deepEqual(ends,[[4,2],[21,13]]);
  for(const [x,y] of ends) for(let u=-2;u<=2;u++) for(let v=-2;v<=2;v++) assert.ok(flat(at(x+u,y+v),level));
  assert.ok(connects(s,t,level,...ends));
  assert.ok(!connects(s,t,level,...ends,[[2,8],[3,8],[4,8]]));
  // A 2×2 square can move from landing to landing one cardinal step at a time.
  const clearance=t.map((tile,i)=>{
    const x=i%s.w,y=Math.floor(i/s.w);
    return x<s.w-1 && y<s.h-1 && [tile,at(x+1,y),at(x,y+1),at(x+1,y+1)].every(p=>flat(p,level))
      ?tile:{sectors:[{kind:'wall'}]};
  });
  assert.ok(connects(s,clearance,level,...ends));
  const south=[16,17,18,19].map(y=>at(12,y).sectors);
  assert.ok(south.every((ss,i)=>ss.every(p=>p.facing==='S' && p.level===(i<2?2:1))));
  let wallTiles=0;
  for(let y=8;y<18;y++) for(let x=0;x<15;x++) if(at(x,y).sectors.some(s=>s.kind==='wall')) wallTiles++;
  assert.ok(wallTiles>=45,'the bend occupies at least 30% of a 15×10 view');
});

test('screen-scale jogs alter the main cliffs even when small features and shelves are off',()=>{
  const opts={detail:'broad',shelves:'off'};
  const a=fixture('poosheen',{...opts,cliffRuns:'long'}),b=fixture('poosheen',opts);
  assert.deepEqual(a.contours.map(c=>[c.level,c.hole]),b.contours.map(c=>[c.level,c.hole]));
  const shortDiagonals=s=>s.contours.flatMap(c=>c.toe.filter(([x,y],i)=>{
    const [u,v]=c.toe[(i+1)%c.toe.length];
    return x>=0 && y>=0 && x<s.w && y<s.h && Math.abs(u-x)===Math.abs(v-y) && Math.abs(u-x)<=3;
  })).length;
  assert.ok(shortDiagonals(b)>shortDiagonals(a)+5);
});

test('local terraces work on the primary cliffs and reject short loops back onto the same plain',()=>{
  const s=fixture('run-5',{shelves:'frequent',detail:'broad'});
  assert.ok(shelfRoutes(s,grid(s)).routes.length>0);
  const old=fixture('poosheen',{cliffRuns:'long',terraces:'flanks',placement:'scattered'}),t=grid(old);
  const legacy=shelfRoutes(old,t),strict=shelfRoutes({...old,terraces:'local'},t);
  assert.ok(legacy.mask[15*old.w+34]);
  assert.equal(strict.mask[15*old.w+34],0);
  assert.ok(strict.mask[83*old.w+32]);
});

test('cliff clusters form a seven-tile chamber with a three-tile entrance on poosheen',()=>{
  const scene=fixture('poosheen'),tiles=grid(scene),at=(x,y)=>tiles[scene.w*y+x];
  for(let y=12;y<=16;y++) for(let x=30;x<=36;x++) assert.ok(flat(at(x,y),2));
  for(const x of [31,35]) assert.ok(at(x,8).sectors.some(s=>s.kind==='wall'));
  const entry=[[32,8],[33,8],[34,8]];
  assert.ok(connects(scene,tiles,2,[33,4],[33,14]));
  assert.ok(!connects(scene,tiles,2,[33,4],[33,14],entry));
  const scattered=grid(fixture('poosheen',{placement:'scattered'}));
  assert.ok(connects(scene,scattered,2,[33,4],[33,14],entry));
});

test('restoring an unused terrace beside a short edge preserves the original wall direction',()=>{
  const s=generateTerrain('shelf-301',{levels:2,ridges:'ranges',size:'large',variation:'natural',
    ridgeWidth:'broad',north:'strong',relief:'rugged',cliffRuns:'jogged',terraces:'local',
    placement:'scattered',detail:'mixed',shelves:'frequent'});
  assert.ok(s.contours.every(validWall));
  assert.deepEqual(checkWalls(s.w,s.h,grid(s)),[]);
});
