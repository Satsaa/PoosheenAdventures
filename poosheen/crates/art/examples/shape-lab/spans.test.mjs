// node --test crates/art/examples/shape-lab/spans.test.mjs
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {test} from 'node:test'

// Load only the projection math, without the inspector's browser controls.
const source=readFileSync(new URL('./shapes.js',import.meta.url),'utf8')
const math=source.slice(source.indexOf('const cross ='),source.indexOf('let inspect'))
const {areas,balanceSpans,supportedMask}=new Function(math+';return {areas,balanceSpans,supportedMask}')()
const n=24
function blade(angle,tilt=0){
  const c=Math.cos(angle*Math.PI/180),s=Math.sin(angle*Math.PI/180)
  const cos=Math.cos(tilt*Math.PI/180),lip=.7*Math.sin(tilt*Math.PI/180)
  const base=9*cos+lip,shoulder=-5.4*cos-lip
  const polygon=[[-2,base],[-2,shoulder],[0,-9*cos],[2,shoulder],[2,base]]
    .map(([x,y])=>[x*c-y*s,x*s+y*c])
  const across=Math.abs(c)>=Math.abs(s)?1:n
  const raw=balanceSpans(areas(polygon,n),n,across,polygon)
  return [raw,supportedMask(raw,n,across)]
}
function strips(mask,step){
  return Array.from({length:n},(_,i)=>
    Array.from({length:n},(_,j)=>mask[i*(n/step)+j*step]).join(''))
}

test('the shallow edge stays in one piece without losing the point',()=>{
  for(const mask of blade(60.5))assert.equal(strips(mask,1)[7].slice(17,21),'0110')
  for(let turn=0;turn<360;turn+=90)for(const sign of [-1,1])for(let i=590;i<=620;i++){
    const angle=turn+sign*i/10
    for(const mask of blade(angle))for(const step of [1,n]){
      for(const row of strips(mask,step))assert.doesNotMatch(row,/10+1/,'gap at '+angle+'°')
    }
  }
})

test('crossing vertical keeps the blade length and taper',()=>{
  for(let i=-30;i<=30;i++)for(const mask of blade(i/10)){
    const rows=strips(mask,1).filter(row=>row.includes('1'))
    assert.equal(rows.length,18)
    assert.deepEqual(rows.slice(0,4).map(row=>row.replaceAll('0','').length),[1,2,3,4])
  }
})

test('the 244.6° pentagon keeps the last column together at 157.4° tilt',()=>{
  // Projected vertices from the 18 px planar pentagon in the WebAssembly bake.
  const polygon=[[-8.341347,-1.895388],[-1.352080,-8.833435],[7.505715,-3.563974],
    [5.990865,6.630779],[-3.803155,7.662022]]
  const raw=balanceSpans(areas(polygon,n),n,1,polygon)
  for(const mask of [raw,supportedMask(raw,n,1)]){
    assert.equal(mask.reduce((a,b)=>a+b),178)
    assert.equal(strips(mask,n)[n/2+6].slice(n/2+2,n/2+6),'1100')
    for(const step of [1,n]){
      for(const row of strips(mask,step))assert.doesNotMatch(row,/10+1/)
    }
  }
})

test('a partially covered straight end retains both corners as it turns',()=>{
  // The 157.4° tilt is equivalent in silhouette to 22.6° viewed from the other side.
  for(const axis of [0,90,180,270])for(let i=-60;i<=60;i++){
    const angle=axis+i/10
    for(const mask of blade(angle,22.6)){
      const runs=strips(mask,axis%180===0?1:n).filter(row=>row.includes('1'))
      const end=axis===0||axis===270?runs.at(-1):runs[0]
      assert.equal(end.replaceAll('0','').length,4,'flat end at '+angle+'°')
      assert.match(end,/1111/)
    }
  }
})
