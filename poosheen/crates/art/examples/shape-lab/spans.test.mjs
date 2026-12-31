// node --test crates/art/examples/shape-lab/spans.test.mjs
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {test} from 'node:test'

// Load only the projection math, without the inspector's browser controls.
const source=readFileSync(new URL('./shapes.js',import.meta.url),'utf8')
const math=source.slice(source.indexOf('const cross ='),source.indexOf('let inspect'))
const {areas,balanceSpans,supportedMask,sampleParts}=new Function(math+';return {areas,balanceSpans,supportedMask,sampleParts}')()
const n=24
function blade(angle,tilt=0){
  const c=Math.cos(angle*Math.PI/180),s=Math.sin(angle*Math.PI/180)
  const cos=Math.cos(tilt*Math.PI/180),lip=.7*Math.sin(tilt*Math.PI/180)
  const base=9*cos+lip,shoulder=-5.4*cos-lip
  const polygon=[[-2,base],[-2,shoulder],[0,-9*cos],[2,shoulder],[2,base]]
    .map(([x,y])=>[x*c-y*s,x*s+y*c])
  const across=Math.abs(c)>=Math.abs(s)?1:n
  const raw=balanceSpans(areas(polygon,n),n,across,polygon)
  const {spans,mask}=sampleParts([{polygon}],n,true,true,new Float32Array(2*n*n),true)
  return [raw,supportedMask(raw,n,across),spans,mask]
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
    // The following two cells are only 46% and 31% covered. Neither
    // should borrow coverage from the opposite side of the pentagon.
    assert.deepEqual(mask,Uint8Array.from(areas(polygon,n),v=>+(v>.5)))
    assert.equal(strips(mask,n)[n/2+6].slice(n/2+1,n/2+6),'11000')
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

test('blade and guard cover the crossing independently and leave four open corners',()=>{
  const parts=[
    {polygon:[[-2,-6],[0,-10],[2,-6],[2,9],[-2,9]]},
    {polygon:[[-8,2],[8,2],[8,4],[-8,4]]}
  ]
  const {mask}=sampleParts(parts,n,true,true,new Float32Array(4*n*n),true)
  const at=(x,y)=>mask[(n/2+y)*n+n/2+x]
  assert.deepEqual(parts.map(p=>p.across),[1,n])
  assert.equal(at(0,3),3)
  assert.equal(at(0,-3),1)
  assert.equal(at(-5,3),2)
  for(const x of [-4,3])for(const y of [0,5])assert.equal(at(x,y),0)
})

test('triangle corners follow their medians and a shared diagonal has a single owner',()=>{
  const parts=[
    {polygon:[[-6,-6],[6,-6],[6,6]]},
    {polygon:[[-6,-6],[6,6],[-6,6]]}
  ]
  const {mask}=sampleParts(parts,n,true,true,new Float32Array(4*n*n),true)
  assert.deepEqual(parts[0].corners.map(v=>v.across),[n,1,1])
  for(let y=-6;y<6;y++)for(let x=-6;x<6;x++){
    const bit=mask[(n/2+y)*n+n/2+x]
    assert.ok(bit===1||bit===2)
  }
})

test('straight sides of the 44.7° box stay independent of the opposite edge',()=>{
  const size=64
  // Projected silhouette at 140.2° tilt, −13.1° yaw and offset (0.19, 0.38).
  const box=[[-24.034124,.962481],[-8.90274,-14.328195],[7.887068,-22.272459],
    [24.414125,-.202481],[9.28274,15.088195],[-7.507068,23.032457]]
  for(const shift of [0,.15,-.15]){
    const polygon=box.map(([x,y])=>[x>0?x+shift:x,y])
    const f=areas(polygon,size)
    for(const local of [false,true]){
      const {mask}=sampleParts([{polygon}],size,true,true,new Float32Array(2*size*size),local)
      for(let y=-15;y<=18;y++)for(let x=-25;x<-5;x++){
        const k=(y+size/2)*size+x+size/2
        assert.equal(mask[k],+(f[k]>.5),'left edge at '+[x,y,shift,local])
      }
    }
  }
})

test('broad oblique corners keep their own coverage through a full turn',()=>{
  const shape=[[0,0],[.792,-4.828],[6.010,-5.594],[8.444,-1.239],[4.729,2.218]]
  const offsets=new Float32Array(4*n*n)
  for(let turn=0;turn<360;turn++){
    const c=Math.cos(turn*Math.PI/180),s=Math.sin(turn*Math.PI/180)
    for(const [u,v] of [[0,0],[.19,.38]]){
      const parts=[1,-1].map(sign=>({polygon:shape.map(([x,y])=>[
        u+sign*(x*c-y*s),v+sign*(x*s+y*c)
      ])}))
      for(const local of [false,true]){
        const {spans,strict}=sampleParts(parts,n,true,false,offsets,local)
        assert.deepEqual(spans,strict,'turn '+[turn,u,v,local])
      }
    }
  }
})

test('subpixel strips stay connected when split evenly across a grid line',()=>{
  for(const swap of [false,true]){
    const polygon=[[-.36,-7],[.36,-7],[.36,7],[-.36,7]].map(([x,y])=>swap?[y,-x]:[x,y])
    const {mask,strict}=sampleParts([{polygon}],n,true,true,new Float32Array(2*n*n),true)
    assert.equal(strict.some(Boolean),false)
    const runs=strips(mask,swap?n:1).filter(row=>row.includes('1'))
    assert.equal(runs.length,14)
    assert.equal(new Set(runs).size,1)
    assert.equal(runs[0].replaceAll('0','').length,1)
  }
})

test('only shared edges pool coverage, preserving independent overlapping layers',()=>{
  const rect=(l,t,r,b)=>({polygon:[[l,t],[r,t],[r,b],[l,b]]})
  const parts=[rect(-4,-4,.4,4),rect(.4,0,4,.4),rect(.4,.4,4,4),
               rect(-2,-2,2,2),rect(4,4,6,6)]
  const {mask}=sampleParts(parts,n,true,true,new Float32Array(10*n*n),true)
  const k=n/2*(n+1)
  // Three adjoining pieces cover 40%, 24% and 36%. The independent
  // layer underneath still participates in the depth test.
  assert.equal(mask[k],1|8)
  for(const part of parts.slice(0,3))assert.ok(part.seam.has(k))
  assert.equal(parts[3].seam,null)
  assert.equal(parts[4].seam,null)
})

test('reversing part order keeps exactly half-covered seam pixels on the same side',()=>{
  const parts=[{polygon:[[-6,-6],[6,-6],[6,6]]},{polygon:[[-6,-6],[6,6],[-6,6]]}]
  for(const order of [parts,parts.slice().reverse()]){
    const {mask}=sampleParts(order,n,true,true,new Float32Array(4*n*n),true)
    for(let i=-6;i<6;i++)assert.equal(mask[(i+n/2)*(n+1)],1<<order.indexOf(parts[0]))
  }
})
