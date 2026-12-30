'use strict'
const el = id => document.getElementById(id)
const shapes = [...document.querySelectorAll('nav button')]
const screenCanvas = el('screen'), ctx = screenCanvas.getContext('2d')
const image = el('native'), nativeCtx = image.getContext('2d')
const params = new URLSearchParams(location.search)
const state = {}, inputs = {}
const toggles = ['ink','diff','edge','grid','join']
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
  inputs.sides.row.hidden = k!==2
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
// Each end of a tilted disc projects to an ellipse. Between the two
// centres the silhouette has straight sides. Use the actual curve for the
// centre test, even when the path on the canvas is drawn as short chords.
function discTest(turn,tilt,yaw,size,x,y){
  const [a,t,z]=[turn,tilt,yaw].map(deg=>deg*Math.PI/180)
  const nx=-Math.sin(z)*Math.cos(a)+Math.cos(z)*Math.sin(t)*Math.sin(a)
  const ny=-Math.sin(z)*Math.sin(a)-Math.cos(z)*Math.sin(t)*Math.cos(a)
  const length=Math.hypot(nx,ny),r=size/2
  const ux=length>1e-10?nx/length:1,uy=length>1e-10?ny/length:0
  const cap=length*Math.max(0.65,r*0.12)
  const depth=Math.abs(Math.cos(t)*Math.cos(z))
  return (i,j)=>{
    const across=(i-x)*uy-(j-y)*ux
    const along=Math.max(0,Math.abs((i-x)*ux+(j-y)*uy)-cap)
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
function draw() {
  if(!engine)return
  if(kind===3){
    inputs.width.max=Math.min(18,state.size)
    for(const input of inputs.width.pair)input.max=inputs.width.max
    if(state.width>inputs.width.max)set('width',inputs.width.max)
  }
  const {turn,tilt,yaw,size,width,sides,x,y}=state
  const bake = connect=>engine.bake(kind,turn,tilt,yaw,size,width,sides,x,y,+el('ink').checked,+connect)
  // The comparison renders the very same pose without continuity. Copy
  // before the next bake reuses the WebAssembly output buffer.
  let raw
  if(el('diff').checked && el('join').checked && !el('earlier').checked){
    const ref=bake(false)
    raw=new Uint8Array(engine.memory.buffer,ref,engine.stride()**2*4).slice()
  }
  const offset=bake(el('join').checked)
  const buffer = engine.memory.buffer, stride = engine.stride()
  const data = new Uint8Array(buffer,offset,stride*stride*4)
  const count = new Uint32Array(buffer,offset+data.length,1)[0]
  const verts = new Float32Array(buffer,offset+data.length+4,2*count)
  const polygon = hull(Array.from({length:count},(_,i)=>[verts[2*i],verts[2*i+1]]))
  const test = coverage(kind,polygon,turn,tilt,yaw,size,x,y)
  const half = Math.ceil(size*(kind===1?0.88:kind===3?0.5*Math.hypot(1,Math.min(width/size,1)*1.06):0.52))+4
  const cell = Math.max(1,Math.floor(screenCanvas.clientWidth*devicePixelRatio/(2*half)))
  const dim = 2*half*cell, centre=dim/2
  if(screenCanvas.width!==dim) screenCanvas.width=screenCanvas.height=dim
  ctx.fillStyle='#35354f'
  ctx.fillRect(0,0,dim,dim)
  const pixels=nativeCtx.createImageData(half*2,half*2)
  let full=0, lines=0, extra=0, missing=0, links=0
  for(let j=-half;j<half;j++)for(let i=-half;i<half;i++){
    const p=((stride/2+j)*stride+i+stride/2)*4, cover=data[p+3]
    let color
    if(cover){
      const rgb=data.subarray(p,p+3)
      color='rgb('+rgb.join(',')+')'
      const t=((j+half)*half*2+i+half)*4
      pixels.data.set(rgb,t)
      pixels.data[t+3]=255
      if(cover===255)full++
      else lines++
    }
    if(el('diff').checked){
      const inside=test(i+.5,j+.5)
      if(raw&&raw[p+3]!==255&&cover===255){links++;color='#75ed9e'}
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
    for(const [u,v] of polygon)ctx.lineTo(centre+u*cell,centre+v*cell)
    ctx.closePath()
    ctx.lineJoin='round'
    ctx.lineWidth=3*devicePixelRatio
    ctx.strokeStyle='#321e3999'
    ctx.stroke()
    ctx.lineWidth=1.5*devicePixelRatio
    ctx.strokeStyle='#ffce85'
    ctx.stroke()
  }
  el('errors').hidden=!el('diff').checked
  el('info').hidden=el('diff').checked
  el('label').textContent=turn+'°'
  el('measure').textContent=el('diff').checked?extra+' extra · '+missing+' missing'+(links?' · '+links+' joined':''):full+' fill · '+lines+' ink'
}
function pause(){
  playing=false
  el('play').textContent='▶ Spin'
}
function tick(t){
  if(!playing)return
  if(previous!==undefined)set('turn',(state.turn+Math.min(t-previous,80)*0.024)%360)
  previous=t
  draw()
  requestAnimationFrame(tick)
}
el('play').onclick=()=>{
  if(playing)return pause()
  playing=true
  previous=undefined
  el('play').textContent='Pause'
  requestAnimationFrame(tick)
}
function move(value){
  pause()
  set('turn',((value%360)+360)%360)
  draw()
}
screenCanvas.onpointerdown=e=>{
  pause()
  screenCanvas.setPointerCapture(e.pointerId)
  drag={id:e.pointerId,x:e.clientX,y:e.clientY,turn:state.turn,tilt:state.tilt}
}
screenCanvas.onlostpointercapture=()=>{drag=undefined}
screenCanvas.onpointermove=e=>{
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
  for(const id of toggles)el(id).checked=id!=='diff'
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
  url.search=new URLSearchParams({...state,kind})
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
  const url=el('earlier').checked?'earlier.wasm':'shape_lab.wasm'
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
