'use strict'
const el = id => document.getElementById(id)
const shapes = [...document.querySelectorAll('nav button')]
const screenCanvas = el('screen'), ctx = screenCanvas.getContext('2d')
const image = el('native'), nativeCtx = image.getContext('2d')
const params = new URLSearchParams(location.search)
const revision = new URL(document.currentScript.src).searchParams.get('v') || 'local'
const state = {}, inputs = {}
const toggles = ['ink','diff','edge','grid','join','area','trim','balance']
let engine, drag, playing = false, previous, kind = 3
const number = (v,min,max) => Math.min(max,Math.max(min,v))
function control(group,id,label,unit,min,max,step,initial) {
  const row = document.createElement('label')
  row.innerHTML = label+'<input type="range"><input type="number"><span>'+unit+'</span>'
  const pair = [...row.querySelectorAll('input')]
  for (const input of pair) {
    Object.assign(input,{min,max,step})
    input.setAttribute('aria-label',label+(input.type==='range'?' slider':' value'))
    input.oninput = () => {
      if (!Number.isFinite(input.valueAsNumber)) return
      pause()
      set(id,input.valueAsNumber,input)
      draw()
    }
    input.onchange = () => set(id,state[id])
  }
  el(group).append(row)
  inputs[id] = {pair,row,min,max,initial,step}
  const value = Number(params.get(id) ?? initial)
  set(id,Number.isFinite(value)?value:initial)
}
function set(id,value,except) {
  const {pair,min,max,step} = inputs[id]
  const v = Number((Math.round(number(value,min,max)/step)*step).toFixed(2))
  state[id] = v
  for(const field of pair) if(field!==except)field.value=v
}
control('spin','turn','Turn','°',0,360,0.1,32)
control('three','tilt','Tilt','°',-180,180,0.1,0)
control('three','yaw','Yaw','°',-180,180,0.1,0)
control('dims','size','Size','px',2,48,0.25,18)
control('dims','width','Width','px',1,18,0.25,4)
control('dims','sides','Sides','',3,8,1,5)
control('shift','x','X','px',-1,1,0.01,0)
control('shift','y','Y','px',-1,1,0.01,0)
function select(k) {
  kind = k
  shapes.forEach((b,i)=>b.setAttribute('aria-pressed',String(i===k)))
  inputs.width.row.hidden = k!==3
  inputs.sides.row.hidden = k!==2 && k<4
  el('earlier').disabled = k===0 || k===2 || k>=4 || el('area').checked
  if((k===0 || k===2 || k>=4) && el('earlier').checked){el('earlier').checked=false;load();return}
  draw()
}
shapes.forEach((b,i)=>b.onclick=()=>select(i))
for(const id of toggles){
  if(params.has(id))el(id).checked=params.get(id)==='1'
  el(id).onchange=draw
}
const cross = (a,b,c) => (b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])
function hull(points) {
  const half = ps => {
    const stack = []
    for(const p of ps) {
      while(stack.length>=2 && cross(stack.at(-2),stack.at(-1),p)<=0)stack.pop()
      stack.push(p)
    }
    stack.pop()
    return stack
  }
  points.sort((a,b)=>a[0]-b[0]||a[1]-b[1])
  return half(points).concat(half(points.reverse()))
}
// A tilted circle projects to an ellipse, with no side wall.
function discTest(turn,tilt,yaw,size,x,y){
  const [a,t,z]=[turn,tilt,yaw].map(deg=>deg*Math.PI/180)
  const nx=-Math.sin(z)*Math.cos(a)+Math.cos(z)*Math.sin(t)*Math.sin(a)
  const ny=-Math.sin(z)*Math.sin(a)-Math.cos(z)*Math.sin(t)*Math.cos(a)
  const length=Math.hypot(nx,ny),r=size/2
  const ux=length>1e-10?nx/length:1,uy=length>1e-10?ny/length:0
  const depth=Math.abs(Math.cos(t)*Math.cos(z))
  return (i,j)=>{
    const across=(i-x)*uy-(j-y)*ux
    const along=(i-x)*ux+(j-y)*uy
    return Math.hypot(across,along/Math.max(depth,1e-12))<=r
  }
}
function coverage(kind,polygon,turn,tilt,yaw,size,x,y){
  if(kind===0)return discTest(turn,tilt,yaw,size,x,y)
  // Top and left are included, bottom and right excluded. Break an
  // exact boundary tie the same way for both sides of a one-pixel blade.
  return (i,j)=>{
    const point=[i+0.00002,j+0.00001]
    return polygon.every((a,k)=>cross(a,polygon[(k+1)%polygon.length],point)>=0)
  }
}
// Clip the convex projected face against the four sides of a pixel.
// Row clipping is shared across the scanline. No colour averaging.
function clip(poly,axis,at,sign){
  const out=[]
  let a=poly.at(-1)
  for(const b of poly){
    const u=(a[axis]-at)*sign,v=(b[axis]-at)*sign
    if((u>=0)!==(v>=0)){
      const t=u/(u-v)
      out.push([a[0]+t*(b[0]-a[0]),a[1]+t*(b[1]-a[1])])
    }
    if(v>=0)out.push(b)
    a=b
  }
  return out
}
function strip(poly,axis,at){
  return clip(clip(poly,axis,at,1),axis,at+1,-1)
}
function areaOf(poly){
  let twice=0
  for(let k=2;k<poly.length;k++)twice+=cross(poly[0],poly[k-1],poly[k])
  return Math.abs(twice)/2
}
function areas(poly,n){
  const out=new Float64Array(n*n)
  const bounds=(ps,a)=>[Math.floor(Math.min(...ps.map(p=>p[a]))),Math.ceil(Math.max(...ps.map(p=>p[a])))]
  const [y0,y1]=bounds(poly,1)
  for(let j=y0;j<y1;j++){
    const row=strip(poly,1,j)
    const [x0,x1]=bounds(row,0)
    for(let i=x0;i<x1;i++)out[(j+n/2)*n+i+n/2]=areaOf(strip(row,0,i))
  }
  return out
}
// A flat end can partly cover a whole row of cells. Rounding that area
// as a width tapers the end. When both corners are within one pixel in
// depth, round the depth of the edge as a unit and retain its width.
// The hull and the per-cell areas still determine which rays can hit.
function endCorrections(polygon,n,across){
  const depth=across===1?1:0,side=1-depth
  const delta=new Float64Array(n),inward=new Int8Array(n)
  let min=Infinity,max=-Infinity
  for(const p of polygon){
    min=Math.min(min,p[depth])
    max=Math.max(max,p[depth])
  }
  for(let i=0;i<polygon.length;i++){
    const a=polygon[i],b=polygon[(i+1)%polygon.length]
    const width=Math.abs(a[side]-b[side])
    const lo=Math.min(a[depth],b[depth]),hi=Math.max(a[depth],b[depth])
    if(width<1.5||hi-lo>=1||max-min<2)continue
    const sign=lo===min?-1:hi===max?1:0
    if(!sign)continue
    // Integrate the signed distance to the chosen pixel boundary. If the
    // edge straddles it, the two triangular areas belong to different strips.
    const mid=(lo+hi)/2,edge=Math.round(mid)
    // Rank competing runs at the continuing face, where the edge
    // has full support instead of favouring the more exposed corner.
    inward[n/2+edge-(sign>0?1:0)]=-sign
    if(lo<edge&&hi>edge){
      const scale=sign*width/(2*(hi-lo))
      delta[n/2+edge-1]+=scale*(edge-lo)**2
      delta[n/2+edge]-=scale*(hi-edge)**2
    }else{
      delta[n/2+Math.floor(mid)]+=sign*width*(edge-mid)
    }
  }
  return {delta,inward}
}
// A convex face cuts a single span in each strip. Round its integrated
// area once, then choose the contiguous run with the greatest overlap.
// All decisions use this pose alone, including ties on a grid boundary.
function balanceSpans(f,n,across,polygon){
  const {delta,inward}=endCorrections(polygon,n,across)
  const mask=new Uint8Array(n*n)
  const along=across===1?n:1
  for(let row=0;row<n;row++){
    const start=row*along
    let total=0,lo=n,hi=0
    for(let i=0,k=start;i<n;i++,k+=across){
      if(f[k]<=0)continue
      lo=Math.min(lo,i)
      hi=i+1
      total+=f[k]
    }
    const count=Math.min(hi-lo,Math.ceil(total+delta[row]-.5000001))
    if(count<=0)continue
    const support=start+inward[row]*along
    let first=lo,sum=0
    for(let j=lo;j<lo+count;j++)sum+=f[support+j*across]
    let best=sum
    for(let j=lo+count;j<hi;j++){
      sum+=f[support+j*across]-f[support+(j-count)*across]
      if(sum>best+1e-6){best=sum;first=j+1-count}
    }
    for(let j=first;j<first+count;j++)mask[start+j*across]=1
  }
  // Rounding adjacent strips independently can split a shallow edge in
  // the other direction. A convex projection has one run on BOTH axes.
  // Reassign the same number of samples within the split run. Protect
  // the last pixel of a strip and never cut through its interior.
  for(let col=0;col<n;col++){
    const start=col*across
    let lo=n,hi=0,count=0,firstAnchor=n,lastAnchor=-1
    for(let i=0,k=start;i<n;i++,k+=along){
      if(!mask[k])continue
      lo=Math.min(lo,i)
      hi=i+1
      count++
      if(mask[k-across]===mask[k+across]){
        firstAnchor=Math.min(firstAnchor,i)
        lastAnchor=i
      }
    }
    if(hi-lo<=count)continue
    count=Math.max(count,lastAnchor-firstAnchor+1)
    let first=-1,best=-1
    for(let i=Math.max(lo,lastAnchor-count+1);i<=Math.min(hi-count,firstAnchor);i++){
      let score=0
      for(let j=i;j<i+count;j++){
        const k=start+j*along
        if(!mask[k]&&(!f[k]||!(mask[k-across]||mask[k+across]))){
          score=-1
          break
        }
        score+=f[k]
      }
      if(score>best+1e-6){first=i;best=score}
    }
    if(first>=0){
      for(let i=lo;i<hi;i++)mask[start+i*along]=+(i>=first&&i<first+count)
    }
  }
  return mask
}
// Read the original mask throughout. Only trim a lone lateral overhang
// off a solid 2×2 patch. Protect diagonals, narrow lines and colour joins.
function supportedMask(raw,n,across){
  const kept=raw.slice(),side=across===1?n:1
  for(let k=0;k<raw.length;k++){
    const bit=raw[k]
    if(!bit||(bit&(bit-1))||raw[k-side]||raw[k+side])continue
    for(const d of [across,-across]){
      if(raw[k+d]!==bit||raw[k+2*d]!==bit||raw[k-d]||raw[k-d-side]||raw[k-d+side])continue
      const upper=raw[k+d-side],lower=raw[k+d+side]
      if((upper===bit&&raw[k+2*d-side]===bit&&!lower)||
         (lower===bit&&raw[k+2*d+side]===bit&&!upper))kept[k]=0
    }
  }
  return kept
}
// The middle of a selected cell can miss the solid. Trace a ray through
// the centroid of its actual covered portion, before lighting and ink.
function spanOffsets(mask,coverage,polygon,n){
  const offsets=new Float32Array(2*n*n)
  mask.forEach((v,k)=>{
    // A half-covered cell can put the centre within the ray tracer's
    // top-left bias. Use an interior sample there too.
    if(!v||coverage[k]>.5001)return
    const x=k%n-n/2,y=Math.floor(k/n)-n/2
    const face=strip(strip(polygon,1,y),0,x)
    let weight=0,cx=0,cy=0
    for(let i=2;i<face.length;i++){
      const a=face[0],b=face[i-1],c=face[i],w=cross(a,b,c)
      weight+=w
      cx+=w*(a[0]+b[0]+c[0])
      cy+=w*(a[1]+b[1]+c[1])
    }
    if(weight){
      offsets[2*k]=cx/(3*weight)-x-.5
      offsets[2*k+1]=cy/(3*weight)-y-.5
    }
  })
  return offsets
}
let inspect, chosen
function probe(e){
  const box=screenCanvas.getBoundingClientRect()
  chosen=[(e.clientX-box.x)/box.width-.5,(e.clientY-box.y)/box.height-.5]
  inspect?.()
}
function draw() {
  if(!engine)return
  if(kind===3){
    inputs.width.max=Math.min(18,state.size)
    for(const input of inputs.width.pair)input.max=inputs.width.max
    if(state.width>inputs.width.max)set('width',inputs.width.max)
  }
  const {turn,tilt,yaw,size,width,sides,x,y}=state
  const area=el('area').checked
  const balance=area&&kind<4&&el('balance').checked
  el('refine').hidden=!area&&playing!=='rock'
  for(const id of ['trim','balance'])el(id).parentElement.hidden=!area
  el('balance').disabled=kind>=4
  el('earlier').disabled=kind===0 || kind===2 || kind>=4 || area
  el('area').disabled=el('earlier').checked
  const stride=engine.stride()
  const bake = (connect,mask=area)=>engine.bake(kind,turn,tilt,yaw,size,width,sides,x,y,+el('ink').checked,+connect,mask?(balance?2:1):0)
  const base=bake(false,false)
  const start=base+stride*stride*4
  const count=new Uint32Array(engine.memory.buffer,start,1)[0]
  const verts=new Float32Array(engine.memory.buffer,start+4,2*count)
  const vertices=Array.from({length:count},(_,i)=>[verts[2*i],verts[2*i+1]])
  const polygons=kind<4?[hull(vertices)]:[hull(vertices.slice(0,count/2)),hull(vertices.slice(count/2))]
  const tests=polygons.map(poly=>coverage(kind,poly,turn,tilt,yaw,size,x,y))
  const fractions=polygons.map(poly=>areas(poly,stride))
  const strict=new Uint8Array(stride*stride)
  // Discard floating point noise at an exact half-pixel tie.
  fractions.forEach((f,s)=>f.forEach((v,i)=>{if(v>0.5000001)strict[i]|=1<<s}))
  const extent=axis=>{
    const values=vertices.map(v=>v[axis])
    return Math.max(...values)-Math.min(...values)
  }
  const across=extent(1)>=extent(0)?1:stride
  const spans=balance?balanceSpans(fractions[0],stride,across,polygons[0]):strict
  const mask=area&&el('trim').checked?supportedMask(spans,stride,across):spans
  if(area)new Uint8Array(engine.memory.buffer,engine.mask(),mask.length).set(mask)
  if(balance){
    const offsets=spanOffsets(mask,fractions[0],polygons[0],stride)
    new Float32Array(engine.memory.buffer,engine.offsets(),offsets.length).set(offsets)
  }
  const read=ptr=>new Uint8Array(engine.memory.buffer,ptr,stride*stride*4)
  const join=el('join').checked&&!el('earlier').checked
  const raw=el('diff').checked&&join?read(area?bake(false):base).slice():null
  const data=read(join||area?bake(join):base)
  const half = Math.ceil(size*(kind===1?0.88:kind===3?0.5*Math.hypot(1,Math.min(width/size,1)*1.06):0.52))+4
  inspect=()=>{
    if(!chosen){
      el('probe').textContent=balance?'Balanced '+(across===1?'rows':'columns')+' · Tap a pixel to measure.':area?'Over 50% per shape · Tap to measure.':'Centre sample · Tap a pixel to measure coverage.'
      return
    }
    const [i,j]=chosen.map(v=>Math.floor(2*half*v))
    const k=(j+stride/2)*stride+i+stride/2
    const values=fractions.map((f,s)=>(fractions.length>1?(s?'Coral ':'Blue '):'')+(100*f[k]).toFixed(2)+'%')
    el('probe').textContent='('+i+', '+j+')  '+values.join(' · ')+(mask[k]!==spans[k]?' · trimmed':strict[k]!==spans[k]?(spans[k]?' · span added':' · span removed'):'')
  }
  inspect()
  const cell = Math.max(1,Math.floor(screenCanvas.clientWidth*devicePixelRatio/(2*half)))
  const dim = 2*half*cell, centre=dim/2
  if(screenCanvas.width!==dim) screenCanvas.width=screenCanvas.height=dim
  ctx.fillStyle='#35354f'
  ctx.fillRect(0,0,dim,dim)
  const pixels=nativeCtx.createImageData(half*2,half*2)
  let full=0, lines=0, extra=0, missing=0, links=0
  let left=half,right=-half,top=half,bottom=-half
  for(let j=-half;j<half;j++)for(let i=-half;i<half;i++){
    const p=((stride/2+j)*stride+i+stride/2)*4, cover=data[p+3]
    let color
    if(cover){
      const rgb=data.subarray(p,p+3)
      color='rgb('+rgb.join(',')+')'
      const t=((j+half)*half*2+i+half)*4
      pixels.data.set(rgb,t)
      pixels.data[t+3]=255
      if(cover===255){
        full++
        left=Math.min(i,left)
        right=Math.max(i,right)
        top=Math.min(j,top)
        bottom=Math.max(j,bottom)
      }else lines++
    }
    const added=raw&&raw[p+3]!==255&&cover===255
    if(added)links++
    if(el('diff').checked){
      const inside=area?mask[p/4]!==0:tests.some(test=>test(i+.5,j+.5))
      if(added){color='#75ed9e'}
      else if(!inside&&cover===255){extra++;color='#ff668b'}
      if(inside&&cover!==255){missing++;color='#ffdf69'}
    }
    if(color){
      ctx.fillStyle=color
      ctx.fillRect(centre+i*cell,centre+j*cell,cell,cell)
    }
  }
  if(image.width!==pixels.width)image.width=image.height=pixels.width
  nativeCtx.putImageData(pixels,0,0)
  if(el('grid').checked){
    ctx.fillStyle='rgba(12,13,35,.29)'
    for(let i=0;i<dim;i+=cell){
      ctx.fillRect(i,0,1,dim)
      ctx.fillRect(0,i,dim,1)
    }
  }
  if(el('edge').checked){
    ctx.beginPath()
    for(const polygon of polygons){
      polygon.forEach(([u,v],k)=>k?ctx.lineTo(centre+u*cell,centre+v*cell):ctx.moveTo(centre+u*cell,centre+v*cell))
      ctx.closePath()
    }
    ctx.lineJoin='round'
    ctx.lineWidth=3*devicePixelRatio
    ctx.strokeStyle='#321e3999'
    ctx.stroke()
    ctx.lineWidth=1.5*devicePixelRatio
    ctx.strokeStyle='#ffce85'
    ctx.stroke()
  }
  el('rule').textContent=balance?'The reference balances coverage per span and preserves flat ends.':area?'Each polygon must cover over half a pixel.':'The reference checks pixel centres with a top-left tie break.'
  el('overrides').hidden=!area
  const removed=mask===spans?0:mask.reduce((count,m,k)=>count+(m!==spans[k]),0)
  el('overrides').textContent=(balance?'Balance each '+(across===1?'row':'column')+' and keep flat ends straight.':'Count a pixel only above half coverage.')+
    (kind>=4?' Span balancing needs a single solid.':'')+
    (removed?' Trimmed '+removed+(removed===1?' pixel.':' pixels.'):'')+
    (join?' Thin strokes can still be joined.':'')
  el('errors').hidden=!el('diff').checked
  el('info').hidden=el('diff').checked
  el('label').textContent=turn+'°'+(kind===0||kind===2||kind>=4?' · 2D':'')
  const bounds=full?(right-left+1)+'×'+(bottom-top+1)+' px · ':''
  el('measure').textContent=el('diff').checked?extra+' extra · '+missing+' missing'+(links?' · '+links+' joined':''):bounds+full+' fill · '+lines+' ink'
}
function pause(){
  cancelAnimationFrame(animation)
  playing=false
  el('play').textContent='▶ Spin'
  el('rock').textContent='Rock ±3°'
  el('refine').hidden=!el('area').checked
}
let rockStart,axis,animation
function tick(t){
  if(!playing)return
  if(playing==='rock'){
    rockStart??=t
    set('turn',(360+axis+3*Math.sin((t-rockStart)*Math.PI/1200))%360)
  }else if(previous!==undefined)set('turn',(state.turn+Math.min(t-previous,80)*0.024)%360)
  previous=t
  draw()
  animation=requestAnimationFrame(tick)
}
for(const mode of ['play','rock'])el(mode).onclick=()=>{
  const active=playing
  pause()
  if(active===mode)return
  playing=mode
  previous=rockStart=undefined
  axis=Math.round(state.turn/90)*90
  el(mode).textContent='Pause'
  animation=requestAnimationFrame(tick)
}
function move(value){
  pause()
  set('turn',((value%360)+360)%360)
  draw()
}
screenCanvas.onpointerdown=e=>{
  pause()
  probe(e)
  screenCanvas.setPointerCapture(e.pointerId)
  drag={id:e.pointerId,x:e.clientX,y:e.clientY,turn:state.turn,tilt:state.tilt}
}
screenCanvas.onlostpointercapture=()=>{drag=undefined}
screenCanvas.onpointermove=e=>{
  probe(e)
  if(drag?.id!==e.pointerId)return
  const factor=180/screenCanvas.clientWidth
  set('tilt',drag.tilt+(e.clientY-drag.y)*factor)
  move(drag.turn+(e.clientX-drag.x)*factor)
}
screenCanvas.onkeydown=e=>{
  if(!e.key.startsWith('Arrow'))return
  e.preventDefault()
  const by=(e.shiftKey?0.1:1)*(['ArrowLeft','ArrowUp'].includes(e.key)?-1:1)
  if(['ArrowLeft','ArrowRight'].includes(e.key))move(state.turn+by)
  else {pause();set('tilt',state.tilt+by);draw()}
}
for(const button of document.querySelectorAll('.stops button')){
  button.onclick=()=>move(button.dataset.a!==undefined?+button.dataset.a:state.turn+Number(button.dataset.d))
}
el('reset').onclick=()=>{
  pause()
  for(const [id,item] of Object.entries(inputs))set(id,id==='turn'?0:item.initial)
  for(const id of toggles)el(id).checked=!['diff','area','balance'].includes(id)
  draw()
}
el('save').onclick=()=>{
  if(!engine)return
  const a=document.createElement('a')
  a.href=image.toDataURL()
  a.download=shapes[kind].textContent+'-'+state.turn+'.png'
  a.click()
}
el('copy').onclick=async()=>{
  const url = new URL(location.href)
  url.search=new URLSearchParams({...state,kind,v:revision})
  for(const id of toggles)url.searchParams.set(id,+el(id).checked)
  history.replaceState(null,'',url)
  try {
    await navigator.clipboard.writeText(url.href)
    el('copy').textContent='Link copied'
  } catch {el('copy').textContent='Pose saved in the address bar'}
  setTimeout(()=>el('copy').textContent='Copy link to this pose',2200)
}
select(shapes[Number(params.get('kind')??3)]?Number(params.get('kind')??3):3)
window.addEventListener('resize',draw)
async function load(){
  const url=el('earlier').checked?'earlier.wasm':'shape_lab.wasm?v='+revision
  const response=await fetch(url)
  if(!response.ok)throw Error('Missing baker')
  const result=await WebAssembly.instantiate(await response.arrayBuffer())
  if(el('earlier').checked!==(url==='earlier.wasm'))return
  el('join').disabled=el('earlier').checked
  engine=result.instance.exports
  draw()
}
const earlier=el('earlier')
if(document.body.hasAttribute('data-compare')){
  earlier.parentElement.hidden=false
  earlier.onchange=()=>{pause();load().catch(()=>{el('label').textContent='Earlier bake unavailable'})}
}
load().catch(error=>{el('label').textContent='Baker failed to load';console.error(error)})
