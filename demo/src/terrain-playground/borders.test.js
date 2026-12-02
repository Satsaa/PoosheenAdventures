import test from 'node:test';
import assert from 'node:assert/strict';
import {compile,scenes} from './geometry.js';
import {assignTiles,surfaceOf} from './tileset.js';
import {assignBorders,bakeBorder} from './borders.js';

function setup(scene){
  const m=compile(scene),tiles=assignTiles(m,new Map()),borders=assignBorders(m,tiles,new Map());
  return (x,y,size,mode)=>{
    const i=y*scene.w+x;
    return bakeBorder(tiles[i],borders[i],size,mode);
  };
}
const opaque=pixels=>pixels.some((v,i)=>i%4===3 && v===255);
const pixel=(p,n,x,y)=>Array.from(p.subarray(4*(y*n+x),4*(y*n+x)+4));

test('top and bottom follow elevation for all facings and both south rows',()=>{
  const bake=setup(scenes[0]);
  for(const n of [16,32,64]){
    for(const [x,y,foot,crest] of [
      [5,1,[n/2,0],[n/2,n-1]], [3,3,[0,n/2],[n-1,n/2]],
      [7,3,[n-1,n/2],[0,n/2]]
    ]){
      const bottom=bake(x,y,n,'bottom'),top=bake(x,y,n,'top');
      const turf=pixel(bottom,n,...foot),sand=pixel(top,n,...crest);
      assert.ok(turf[1]>turf[0] && turf[3]===255);
      assert.ok(sand[0]>sand[1] && sand[3]===255);
      assert.equal(pixel(top,n,...foot)[3],0);
      assert.equal(pixel(bottom,n,...crest)[3],0);
    }
    assert.ok(opaque(bake(5,5,n,'top')));
    assert.ok(!opaque(bake(5,5,n,'bottom')));
    assert.ok(opaque(bake(5,6,n,'bottom')));
    assert.ok(!opaque(bake(5,6,n,'top')));
    const diagonal=bake(4,1,n,'bottom');
    assert.ok(opaque(diagonal),'45-degree foot');
    // A height mask makes the edge width vary along a straight lip.
    const bottom=bake(5,1,n,'bottom');
    const widths=Array.from({length:n},(_,x)=>Array.from({length:n},(_,y)=>pixel(bottom,n,x,y)[3]!==0).filter(Boolean).length);
    assert.ok(Math.max(...widths)>Math.min(...widths));
  }
});

test('exposed grass and sand contacts survive; the middle of a stacked cliff stays rock',()=>{
  const mountain=setup(scenes[2]),winding=setup(scenes[1]);
  for(const n of [16,32,64]){
    assert.ok(!opaque(mountain(11,20,n,'top')));
    assert.ok(!opaque(mountain(11,19,n,'bottom')));
    assert.ok(opaque(mountain(11,21,n,'bottom')));
    assert.ok(opaque(mountain(11,18,n,'top')));
    assert.ok(opaque(mountain(8,20,n,'top')));
    // The winding cliff descends onto sand rather than meadow.
    const sand=pixel(winding(5,6,n,'bottom'),n,n/2,0);
    assert.ok(sand[3]===255 && sand[0]>sand[1]);
  }
});

test('the combined overlay is the exact union of its independent edges',()=>{
  const scene=scenes[2],m=compile(scene),tiles=assignTiles(m,new Map());
  const borders=assignBorders(m,tiles,new Map()),checked=new Set();
  for(let i=0;i<tiles.length;i++){
    const tile=tiles[i],border=borders[i];
    const key=tile.id+'/'+border?.id;
    if(checked.has(key)) continue;
    checked.add(key);
    const [top,bottom,both,off]=['top','bottom','both','off'].map(mode=>bakeBorder(tile,border,16,mode));
    assert.ok(!opaque(off));
    for(let j=0;j<both.length;j+=4){
      assert.ok(!(top[j+3] && bottom[j+3]));
      const expected=top[j+3]?top:bottom;
      for(let k=0;k<4;k++) assert.equal(both[j+k],expected[j+k]);
      if(both[j+3]) assert.equal(surfaceOf(tile,((j/4%16)+.5)/16,(Math.floor(j/64)+.5)/16).kind,'wall');
    }
  }
});
