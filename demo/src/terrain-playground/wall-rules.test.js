import test from 'node:test';
import assert from 'node:assert/strict';
import {compile,scenes} from './geometry.js';
import {assignTiles} from './tileset.js';
import {checkWalls} from './wall-rules.js';

const grid=scene=>assignTiles(compile(scene),new Map());
const flat=level=>({kind:'upper',level});
const east=(level,joined=false)=>({kind:'wall',level,nx:-1,ny:0,depth:1,offset:1,facing:'E',joined});
const south=(level,offset,joined=false)=>({kind:'wall',level,nx:0,ny:-1,depth:2,offset,facing:'S',joined});
const cell=s=>({sectors:[s,s,s,s]});
const rules=(w,h,tiles)=>new Set(checkWalls(w,h,tiles).map(i=>i.rule));

for(const scene of scenes){
  test(scene.name+' passes the same wall stencils',()=>{
    assert.deepEqual(checkWalls(scene.w,scene.h,grid(scene)),[]);
  });
  test(scene.name+' detects a missing lower row on a south wall',()=>{
    const tiles=grid(scene);
    const i=tiles.findIndex(tile=>tile.sectors.every(s=>s.facing==='S' && s.offset===1));
    assert.ok(i>=0,'fixture has a full lower south-wall tile');
    tiles[i]=cell(flat(tiles[i].sectors[0].level-1));
    const x=i%scene.w,y=Math.floor(i/scene.w);
    assert.ok(checkWalls(scene.w,scene.h,tiles).some(error=>error.rule==='edge-profile' &&
      ((error.x===x && error.y===y) || (error.other[0]===x && error.other[1]===y))));
  });
}

test('flat edge steps and incomplete two-row south walls report the broken seam',()=>{
  assert.deepEqual(checkWalls(2,1,[cell(flat(2)),cell(flat(1))]),[
    {rule:'flat-step',x:0,y:0,sector:1,other:[1,0,3]}
  ]);
  assert.deepEqual(rules(1,3,[cell(flat(1)),cell(south(1,2)),cell(flat(0))]),new Set(['edge-profile']));
  const stack=[flat(3),south(3,2,true),south(3,1,true),south(2,2,true),
    south(2,1,true),south(1,2,true),south(1,1,true),flat(0)].map(cell);
  assert.deepEqual(checkWalls(1,8,stack),[]);
  stack[3]=cell(south(2,2,false));
  assert.deepEqual(rules(1,8,stack),new Set(['stack-join']));
});

test('unit stencil rejects malformed planes, off-grid displacement and wrong face depth',()=>{
  const base=east(2);
  for(const [patch,rule] of [
    [{facing:'W'},'facing'],[{nx:2},'facing'],[{depth:2},'wall-depth'],
    [{offset:2},'storey-range'],[{offset:.25},'grid-alignment'],[{level:1.5},'level'],
  ]) assert.deepEqual(rules(1,1,[cell({...base,...patch})]),new Set([rule]));
  assert.deepEqual(rules(1,1,[{sectors:[flat(0)]}]),new Set(['sector']));
});

test('edge stencil compares both ends, including the diagonals inside a single tile',()=>{
  const west={...east(1),nx:1,offset:0,facing:'W'};
  // Across this horizontal seam the midpoint is 0.5 on both sides.
  assert.ok(rules(1,2,[cell(east(1)),cell(west)]).has('edge-profile'));
  const tiles=[{sectors:[west,east(1),east(1),east(1)]}];
  const errors=rules(1,1,tiles);
  assert.ok(errors.has('diagonal-run')); // a turn at the middle of the square
  assert.ok(errors.has('edge-profile')); // separated sheets inside that square
});

test('2×2 stencil rejects a corner pinch even though every shared edge matches',()=>{
  const {w}=scenes[0],tiles=grid(scenes[0]);
  const at=(x,y)=>tiles[y*w+x];
  // Two approved convex cliff tips meet at the central vertex. The north
  // and south slopes are separated by two wedges of lower ground.
  assert.deepEqual(rules(2,2,[at(5,6),at(6,6),at(4,1),at(5,1)]),new Set(['pinched-corner']));
});

test('a continuous contour may turn 45 degrees but cannot turn 90 degrees at one join',()=>{
  const north={kind:'wall',level:1,nx:0,ny:1,depth:1,offset:0,facing:'N'};
  const west={...north,nx:1,ny:0,facing:'W'};
  // Both planes have exactly the same heights along x=y. Test both sides
  // of the diagonal so that inward and outward square corners are covered.
  for(const [a,b] of [[north,west],[west,north]]){
    assert.deepEqual(rules(1,1,[{sectors:[a,a,b,b]}]),new Set(['sharp-turn']));
  }
  // A true north-to-northwest join at the vertical edge x=1. The
  // diagonal wall meets its upper flat on the second tile's other half.
  const nw={...north,nx:1,facing:'NW'};
  const join={sectors:[nw,flat(1),flat(1),nw]};
  assert.deepEqual(checkWalls(2,1,[cell(north),join]),[]);
});

test('opposing walls require a flat tile across either a ridge or a V-shaped trough',()=>{
  const west={...east(1),nx:1,offset:0,facing:'W'};
  for(const [left,right,landing] of [[west,east(1),1],[east(1),west,0]]){
    assert.deepEqual(rules(2,1,[cell(left),cell(right)]),new Set(['opposed-faces']));
    assert.deepEqual(checkWalls(3,1,[cell(left),cell(flat(landing)),cell(right)]),[]);
  }
});

// Turn a one-storey rise into a pit (h -> 1-h). Reflect north/south in
// the map as well, so each new south-facing wall still has two rows.
function invertRise(width,height,tiles){
  return tiles.map((_,i)=>{
    const row=height-1-Math.floor(i/width), source=tiles[row*width+i%width];
    return {sectors:[2,1,0,3].map(k=>{
      const s=source.sectors[k];
      if(s.kind!=='wall') return flat(1-s.level);
      return {...s,nx:-s.nx,offset:s.depth-s.offset-s.ny,
        facing:s.facing.replace(/[EW]/,side=>side==='W'?'E':'W')};
    })};
  });
}

test('enclosed summits and basin floors must contain at least one full flat tile',()=>{
  const summit={w:9,h:9,closed:true,low:'grass',
    toe:[[4,2],[6,4],[6,5],[4,7],[2,5],[2,4]],
    crest:[[4,3],[5,4],[5,4],[4,5],[3,4],[3,4]]};
  const tiles=grid(summit);
  assert.deepEqual(rules(9,9,tiles),new Set(['summit-footprint','sharp-turn']));
  assert.deepEqual(rules(9,9,invertRise(9,9,tiles)),new Set(['basin-footprint','sharp-turn']));
  assert.deepEqual(checkWalls(1,1,[tiles[3*9+4]]),[]);
  const peak={...summit,toe:[[4,3],[5,4],[5,5],[4,6],[3,5],[3,4]],crest:Array(6).fill([4,4])};
  assert.ok(rules(9,9,grid(peak)).has('point-extremum'));
  assert.ok(rules(9,9,invertRise(9,9,grid(peak))).has('point-extremum'));
  const rise=scenes[0];
  assert.deepEqual(checkWalls(rise.w,rise.h,invertRise(rise.w,rise.h,grid(rise))),[]);
});
