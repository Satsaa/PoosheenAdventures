// node --test crates/art/examples/shape-lab/spans.test.mjs
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {test} from 'node:test'

// Load only the projection math, without the inspector's browser controls.
const source=readFileSync(new URL('./shapes.js',import.meta.url),'utf8')
const math=source.slice(source.indexOf('const cross ='),source.indexOf('let inspect'))
const {areas,balanceSpans,supportedMask}=new Function(math+';return {areas,balanceSpans,supportedMask}')()
const n=24
function blade(angle){
  const c=Math.cos(angle*Math.PI/180),s=Math.sin(angle*Math.PI/180)
  const polygon=[[-2,9],[-2,-5.4],[0,-9],[2,-5.4],[2,9]].map(([x,y])=>[x*c-y*s,x*s+y*c])
  const across=Math.abs(c)>=Math.abs(s)?1:n
  const raw=balanceSpans(areas(polygon,n),n,across)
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
