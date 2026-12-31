'use strict'
const el = id => document.getElementById(id)
const shapes = [...document.querySelectorAll('nav button')]
const screenCanvas = el('screen'), ctx = screenCanvas.getContext('2d')
const image = el('native'), nativeCtx = image.getContext('2d')
const params = new URLSearchParams(location.search)
const revision = new URL(document.currentScript.src).searchParams.get('v') || 'local'
const state = {}, inputs = {}
const toggles = ['ink','diff','edge','grid','join','area','trim','balance','local','directions']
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
control('dims','span','Guard','px',1,48,0.25,14)
control('dims','thick','Thickness','px',1,12,0.25,2)
control('dims','depth','Depth','px',-8,8,0.25,0)
control('shift','x','X','px',-1,1,0.01,0)
control('shift','y','Y','px',-1,1,0.01,0)
function select(k) {
  kind = k
  shapes.forEach((b,i)=>b.setAttribute('aria-pressed',String(i===k)))
  inputs.width.row.hidden = k!==3 && k!==6
  for(const id of ['span','thick','depth'])inputs[id].row.hidden=k!==6
  inputs.sides.row.hidden = ![2,4,5].includes(k)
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
      // A projected 3D edge can contain several coplanar vertices. A
      // float-sized deviation from the line is not a second corner.
      while(stack.length>=2){
        const a=stack.at(-2),b=stack.at(-1)
        if(cross(a,b,p)>1e-5*Math.hypot(p[0]-a[0],p[1]-a[1]))break
        stack.pop()
      }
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
  return (i,j)=>containsCentre(polygon,i,j)
}
function containsCentre(polygon,i,j){
  const point=[i+0.00002,j+0.00001]
  return polygon.every((a,k)=>cross(a,polygon[(k+1)%polygon.length],point)>=0)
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
// A cap terminates a constant-width strip. Its two adjoining edges
// extend into the part in parallel. A shallow slope alone says nothing
// about that topology. Compare directions in projected pixel space.
function capsStrip(poly,i){
  const a=poly[i],b=poly[(i+1)%poly.length]
  const p=poly[(i+poly.length-1)%poly.length],q=poly[(i+2)%poly.length]
  const ux=p[0]-a[0],uy=p[1]-a[1],vx=q[0]-b[0],vy=q[1]-b[1]
  const length=Math.hypot(ux,uy)*Math.hypot(vx,vy)
  return ux*vx+uy*vy>0&&Math.abs(ux*vy-uy*vx)<=1e-5*length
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
    if(width<1.5||hi-lo>=1||max-min<2||!capsStrip(polygon,i))continue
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
  return {delta,inward,min,max}
}
// Two distant straight boundaries must not trade pixels as the other
// edge moves across the grid. Pool across a taper only where both edges
// trace back to the same acute corner. Stop at the first shoulder.
function taperStrips(polygon,n,across){
  const axis=across===1?1:0
  const taper=new Uint8Array(n)
  polygon.forEach((v,i)=>{
    const a=polygon[(i+polygon.length-1)%polygon.length],b=polygon[(i+1)%polygon.length]
    const dot=(a[0]-v[0])*(b[0]-v[0])+(a[1]-v[1])*(b[1]-v[1])
    const da=a[axis]-v[axis],db=b[axis]-v[axis]
    const scale=Math.hypot(a[0]-v[0],a[1]-v[1])*Math.hypot(b[0]-v[0],b[1]-v[1])
    if(dot<=1e-6*scale||da*db<=0)return
    const base=Math.abs(da)<Math.abs(db)?a[axis]:b[axis]
    const lo=Math.floor(Math.min(v[axis],base)),hi=Math.ceil(Math.max(v[axis],base))
    taper.fill(1,lo+n/2,hi+n/2)
  })
  return taper
}
// A convex face cuts a single span in each strip. Round its integrated
// area once, then choose the contiguous run with the greatest overlap.
// All decisions use this pose alone, including ties on a grid boundary.
function balanceSpans(f,n,across,polygon){
  const {delta,inward,min,max}=endCorrections(polygon,n,across)
  const taper=taperStrips(polygon,n,across)
  const mask=new Uint8Array(n*n)
  const along=across===1?n:1
  for(let row=0;row<n;row++){
    const start=row*along
    let total=0,lo=n,hi=0,covered=false
    for(let i=0,k=start;i<n;i++,k+=across){
      if(f[k]<=0)continue
      lo=Math.min(lo,i)
      hi=i+1
      total+=f[k]
      if(f[k]>.5000001)covered=true
    }
    // Distinct, already-covered cells are independent edge samples.
    // Balance a split subpixel stroke, a taper or the depth of a flat end.
    // A stroke continues through the strip. Two fragments at an extremal
    // vertex alone do not constitute a stroke.
    const split=!covered&&hi-lo===2&&row-n/2>=min&&row-n/2+1<=max
    if(!split&&!taper[row]&&!inward[row]&&!delta[row]){
      for(let j=lo,k=start+j*across;j<hi;j++,k+=across)mask[k]=+(f[k]>.5000001)
      continue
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
function supportedMask(raw,n,across,f){
  const kept=raw.slice(),side=across===1?n:1
  for(let k=0;k<raw.length;k++){
    const bit=raw[k]
    if(!bit||f?.[k]>=1-1e-6||(bit&(bit-1))||raw[k-side]||raw[k+side])continue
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
function spanOffsets(mask,coverage,polygon,n,offsets){
  offsets.fill(0)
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
}
// Vertex ranges come from the same posed solids
// that the baker traces. Never take a single hull around a concave assembly.
function partsFrom(buffer,start,earlier){
  const view=new DataView(buffer,start)
  const count=view.getUint32(0,true)
  const table=4+count*8
  const many=earlier?1:view.getUint32(table,true)
  const parts=[]
  let cursor=4
  for(let s=0;s<many;s++){
    const p=table+4+4*s
    const length=earlier?count:view.getUint32(p,true)
    const points=[]
    for(let i=0;i<length;i++,cursor+=8){
      points.push([view.getFloat32(cursor,true),view.getFloat32(cursor+4,true)])
    }
    parts.push({polygon:hull(points)})
  }
  return parts
}
// Compare projected second moments about the centroid. This is the
// dominant screen axis of the face, independent of vertex count/order.
function spanDirection({polygon},n){
  let area=0,mx=0,my=0,xx=0,yy=0
  for(let i=0;i<polygon.length;i++){
    const [x,y]=polygon[i],[u,v]=polygon[(i+1)%polygon.length]
    const w=x*v-y*u
    area+=w
    mx+=(x+u)*w
    my+=(y+v)*w
    xx+=(x*x+x*u+u*u)*w
    yy+=(y*y+y*v+v*v)*w
  }
  if(Math.abs(area)<1e-8)return 1
  const varianceX=xx/(6*area)-(mx/(3*area))**2
  const varianceY=yy/(6*area)-(my/(3*area))**2
  // Equal axes are common on regular faces. Ignore roundoff in the
  // projected vertices so it cannot change the trim direction.
  return varianceY>=varianceX-1e-5*(varianceX+varianceY)?1:n
}
// The analytic baker has no mesh diagonals. At each silhouette vertex
// the previous and next projected vertices define its local triangle.
// The median points from that corner through the middle of the far edge.
function cornerDirections(polygon,n,fallback){
  return polygon.map(([x,y],i)=>{
    const a=polygon[(i+polygon.length-1)%polygon.length],b=polygon[(i+1)%polygon.length]
    const dx=(a[0]+b[0])/2-x,dy=(a[1]+b[1])/2-y
    const length=Math.hypot(dx,dy)
    const across=Math.abs(Math.abs(dy)-Math.abs(dx))<1e-6?fallback:Math.abs(dy)>Math.abs(dx)?1:n
    return {x,y,dx:dx/(length||1),dy:dy/(length||1),across}
  })
}
function closestCorner(corners,x,y){
  let nearest,dist=Infinity
  for(const p of corners){
    const d=(p.x-x)**2+(p.y-y)**2
    if(d<dist){dist=d;nearest=p}
  }
  return nearest
}
// Resolve disagreements between row and column sampling locally. Only
// move the ends of spans. A convex feature cannot split on either axis.
function vertexSpans(part,f,n,local){
  const {across,polygon,corners}=part
  const main=balanceSpans(f,n,across,polygon)
  if(!local||corners.every(c=>c.across===across))return main
  const other=balanceSpans(f,n,across===1?n:1,polygon)
  const rows=new Uint16Array(n),cols=new Uint16Array(n)
  for(let k=0;k<main.length;k++)if(main[k]){rows[Math.floor(k/n)]++;cols[k%n]++}
  for(let k=0;k<main.length;k++){
    if(main[k]===other[k])continue
    const i=k%n,j=Math.floor(k/n)
    if(closestCorner(corners,i+.5-n/2,j+.5-n/2).across===across)continue
    if(other[k]){
      if(rows[j]&&!main[k-1]&&!main[k+1]||cols[i]&&!main[k-n]&&!main[k+n])continue
      rows[j]++;cols[i]++
    }else{
      if(main[k-1]&&main[k+1]||main[k-n]&&main[k+n])continue
      rows[j]--;cols[i]--
    }
    main[k]=other[k]
  }
  return main
}
// Neighbouring convex pieces traverse a common edge in opposite directions.
// Require positive length: a point contact or depth overlap is not a seam.
function sharesSide(a,b){
  const eps=1e-5
  return a.some((p,i)=>{
    const q=a[(i+1)%a.length],dx=q[0]-p[0],dy=q[1]-p[1]
    const len=Math.hypot(dx,dy)
    if(len<=eps)return false
    const along=v=>((v[0]-p[0])*dx+(v[1]-p[1])*dy)/len
    return b.some((u,j)=>{
      const v=b[(j+1)%b.length]
      return Math.abs(cross(p,q,u))<=eps*len&&Math.abs(cross(p,q,v))<=eps*len&&
        Math.min(len,along(u))-Math.max(0,along(v))>eps
    })
  })
}
// Collect coverage only among neighbours touching the same cell. The
// depth test still sees every independent layer at a crossing.
function resolveSeams(parts,spans,balance,n){
  const adjacent=parts.map(()=>0)
  for(let i=0;i<parts.length;i++)for(let j=0;j<i;j++){
    if(!sharesSide(parts[i].polygon,parts[j].polygon))continue
    adjacent[i]|=1<<j
    adjacent[j]|=1<<i
  }
  if(!adjacent.some(Boolean))return
  const contacts=new Uint16Array(spans.length)
  parts.forEach(({fraction},s)=>{
    if(!adjacent[s])return
    for(let k=0;k<contacts.length;k++)if(fraction[k]>1e-6&&fraction[k]<1)contacts[k]|=1<<s
  })
  for(let k=0;k<contacts.length;k++){
    let left=contacts[k]
    while(left&(left-1)){
      let pending=left&-left,group=0,total=0,largest=0,owner=0
      while(pending){
        const bit=pending&-pending,s=31-Math.clz32(bit)
        left&=~bit
        group|=bit
        pending=(pending&~bit)|(left&adjacent[s])
        const amount=parts[s].fraction[k]
        total+=amount
        // Resolve equal coverage with the same biased centre ray as the
        // normal bake. Never let array order choose a shared diagonal.
        if(amount>largest+1e-7||Math.abs(amount-largest)<=1e-7&&
           containsCentre(parts[s].polygon,k%n-n/2+.5,Math.floor(k/n)-n/2+.5)){
          largest=amount;owner=bit
        }
      }
      if(!(group&(group-1)))continue
      if(balance)spans[k]=(spans[k]&~group)|(total>.5000001?owner:0)
      for(let s=0;s<parts.length;s++)if(group&(1<<s)){
        parts[s].selected[k]=+(!!(spans[k]&(1<<s)))
        parts[s].seam??=new Set()
        parts[s].seam.add(k)
      }
    }
  }
}
function sampleParts(parts,n,balance,trim,offsets,local){
  const strict=new Uint16Array(n*n),spans=new Uint16Array(n*n),mask=new Uint16Array(n*n)
  parts.forEach(({polygon},s)=>{
    const bit=1<<s
    const across=spanDirection(parts[s],n)
    const f=areas(polygon,n)
    parts[s].across=across
    parts[s].fraction=f
    parts[s].corners=cornerDirections(polygon,n,across)
    const selected=balance?vertexSpans(parts[s],f,n,local):new Uint8Array(n*n)
    for(let k=0;k<f.length;k++){
      if(f[k]>.5000001){
        strict[k]|=bit
        if(!balance)selected[k]=1
      }
      if(selected[k])spans[k]|=bit
    }
    parts[s].selected=selected
    parts[s].seam=null
  })
  resolveSeams(parts,spans,balance,n)
  parts.forEach(({selected,across,fraction,polygon,seam},s)=>{
    const bit=1<<s
    const kept=trim?supportedMask(selected,n,across,fraction):selected
    if(seam)for(const k of seam)kept[k]=selected[k]
    for(let k=0;k<kept.length;k++)if(kept[k])mask[k]|=bit
    if(balance)spanOffsets(kept,fraction,polygon,n,offsets.subarray(s*2*n*n,(s+1)*2*n*n))
  })
  return {strict,spans,mask}
}
let inspect, chosen
function probe(e){
  const box=screenCanvas.getBoundingClientRect()
  chosen=[(e.clientX-box.x)/box.width-.5,(e.clientY-box.y)/box.height-.5]
  inspect?.()
}
function draw() {
  if(!engine)return
  if(kind===3||kind===6){
    inputs.width.max=Math.min(18,state.size)
    for(const input of inputs.width.pair)input.max=inputs.width.max
    if(state.width>inputs.width.max)set('width',inputs.width.max)
  }
  const {turn,tilt,yaw,size,width,sides,x,y}=state
  const area=el('area').checked
  const balance=area&&el('balance').checked
  const local=balance&&el('local').checked
  el('corners').hidden=!balance
  el('directions').disabled=!local
  if(kind===6)engine.guard(state.span,state.thick,state.depth)
  el('refine').hidden=!area&&playing!=='rock'
  for(const id of ['trim','balance'])el(id).parentElement.hidden=!area
  el('earlier').disabled=kind===0 || kind===2 || kind>=4 || area
  el('area').disabled=el('earlier').checked
  const stride=engine.stride()
  const ink=el('ink').checked
  const bake = (connect,mask=area,outline=ink)=>engine.bake(kind,turn,tilt,yaw,size,width,sides,x,y,+outline,+connect,mask?(balance?2:1):0)
  const base=bake(false,false)
  const start=base+stride*stride*4
  const parts=partsFrom(engine.memory.buffer,start,el('earlier').checked)
  const polygons=parts.map(p=>p.polygon)
  const tests=polygons.map(poly=>coverage(kind,poly,turn,tilt,yaw,size,x,y))
  const offsets=balance?new Float32Array(engine.memory.buffer,engine.offsets(),parts.length*stride*stride*2):null
  const {strict,spans,mask}=sampleParts(parts,stride,balance,area&&el('trim').checked,offsets,local)
  if(area)new Uint16Array(engine.memory.buffer,engine.mask(),mask.length).set(mask)
  const name=s=>kind===6?['Blade','Guard'][s]:kind===4||kind===5?['Blue','Coral'][s]:'Part '+(s+1)
  const direction=p=>p.across===1?'rows':'columns'
  const rowCount=parts.reduce((sum,p)=>sum+p.corners.filter(v=>v.across===1).length,0)
  const axes=local?'Corners by scan direction · '+rowCount+' horizontal · '+(parts.reduce((sum,p)=>sum+p.corners.length,0)-rowCount)+' vertical':parts.length<=2?parts.map((p,s)=>(parts.length>1?name(s)+' ':'Balanced ')+direction(p)).join(' · '):
    parts.filter(p=>p.across===1).length+' along rows · '+parts.filter(p=>p.across!==1).length+' along columns'
  const read=ptr=>new Uint8Array(engine.memory.buffer,ptr,stride*stride*4)
  const join=el('join').checked&&!el('earlier').checked
  // An overlap outline can hide a filled cell. Test the actual uninked
  // depth result, independently of the visible outline and the PNG.
  const check=el('diff').checked
  const raw=check&&join?read(bake(false,area,false)).slice():null
  const clean=check&&ink?read(bake(join,area,false)).slice():null
  const data=read(join||area||clean?bake(join):base)
  const bladeRadius=Math.hypot(size,width*1.06)/2
  const guardRadius=Math.hypot(state.span/2,Math.abs(state.depth)+width*.175+.4,size*.24+state.thick/2)
  const radius=kind===6?Math.max(bladeRadius,guardRadius):kind===3?bladeRadius:size*(kind===1?.88:kind>=7?.62:.52)
  const half=Math.ceil(radius)+4
  inspect=()=>{
    if(!chosen){
      el('probe').textContent=balance?axes+' · Tap a pixel.':area?'Over 50% per shape · Tap to measure.':'Centre sample · Tap a pixel to measure coverage.'
      return
    }
    const [i,j]=chosen.map(v=>Math.floor(2*half*v))
    const k=(j+stride/2)*stride+i+stride/2
    const values=parts.flatMap(({fraction,corners},s)=>{
      if(parts.length>2&&!fraction[k])return []
      const dir=local&&fraction[k]?' '+direction(closestCorner(corners,i+.5,j+.5)):''
      return [(parts.length>1?name(s)+' ':'')+(100*fraction[k]).toFixed(2)+'%'+dir]
    })
    if(!values.length)values.push('0%')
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
    const fill=(clean||data)[p+3]===255
    const added=raw&&raw[p+3]!==255&&fill
    if(added)links++
    if(el('diff').checked){
      const inside=area?mask[p/4]!==0:tests.some(test=>test(i+.5,j+.5))
      if(added){color='#75ed9e'}
      else if(!inside&&fill){extra++;color='#ff668b'}
      if(inside&&!fill){missing++;color='#ffdf69'}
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
  if(local&&el('directions').checked){
    // Show the actual projected median. Colour encodes the scan direction.
    for(const {corners} of parts)for(let i=0;i<corners.length;i+=Math.ceil(corners.length/32)){
      const {x,y,dx,dy,across}=corners[i]
      const u=centre+x*cell,v=centre+y*cell
      const len=Math.min(1.7*cell,22*devicePixelRatio)
      ctx.beginPath()
      ctx.moveTo(u,v)
      ctx.lineTo(u+dx*len,v+dy*len)
      ctx.lineCap='round'
      const tint=across===1?'#99e3c2':'#ff8299'
      for(const [w,color] of [[4,'#191a32'],[2,tint]]){
        ctx.lineWidth=w*devicePixelRatio
        ctx.strokeStyle=color
        ctx.stroke()
      }
    }
  }
  el('rule').textContent=balance?'Balance spans combines coverage at tips, flat ends and split strokes.':area?'Each polygon must cover over half a pixel.':'The reference checks pixel centres with a top-left tie break.'
  el('overrides').hidden=!area
  const removed=mask.reduce((count,m,k)=>count+(!m&&!!spans[k]),0)
  el('overrides').textContent=(local?'Balance corners locally. Straight sides keep their own coverage.'+(el('directions').checked?' Mint marks rows, pink marks columns.':''):balance?(parts.length>1?'Balance each part separately, then resolve depth and ink.':'Balance each '+(parts[0].across===1?'row':'column')+' and keep flat ends straight.'):'Count a pixel only above half coverage.')+
    (removed?' Trimmed '+removed+(removed===1?' pixel.':' pixels.'):'')+
    (join?' Thin strokes can still be joined.':'')
  el('errors').hidden=!el('diff').checked
  el('info').hidden=el('diff').checked
  el('label').textContent=turn+'°'+([0,2,4,5].includes(kind)?' · 2D':kind>=6?' · '+parts.length+' parts':'')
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
  for(const id of toggles)el(id).checked=!['diff','area','balance','directions'].includes(id)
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
