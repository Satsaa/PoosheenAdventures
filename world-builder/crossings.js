// Read-only survey. Supply a visitor to enumerate feasible sites or
// request weighted proposals for the grammar. Neither mode reserves tiles.
function surveyCrossings(ctx, visit, plan=false) {
  const {TD,map,width,height,seed,options={},tile,free}=ctx;
  const {steps}=ctx;
  const {pitch,cols,rows}=map.grid;
  const {faces,material,lakeBits,riverTiles}=map.shapes;
  const stride=cols*pitch;
  const {stairs=1,openings=1,bridges=1,docks=1}=options;
  const proposals=[];
  // Feasibility queries stream their results. Count those too, without
  // allocating a second copy of every crossing on the map.
  let feasible=0;
  function report(obj) {
    feasible++;
    if (steps.selected) steps.mark('crossing',{type:obj.kind,ports:obj.ports});
    visit(obj);
  }
  function reportSites(start) {
    if (visit) steps.indicator('feasible',feasible);
    else {
      steps.indicator('proposals',proposals.length-start);
      steps.snapshot('sites',()=>proposals.slice(start));
    }
  }
  const onStreet=(x,y)=>ctx.street.has(y*width+x);
  const ground=(x,y,t)=> {
    if (!free(x,y) && !onStreet(x,y)) return false;
    const p=tile(x,y);
    return p.kind==='ground' && p.tier===t;
  };
  // The axis points from the first approach through the object. Width
  // extends east on vertical runs and south on horizontal ones.
  function frame(x,y,f) {
    const [dx,dy]=TD.DIRS[f];
    if (dx && dy) return (s,k=0)=>[x+s*dx-k*dy,y+s*dy+k*dx];
    return (s,k=0)=>[x+s*dx+(dy ? k : 0),y+s*dy+(dx ? k : 0)];
  }
  // A diagonal run needs two half tiles between consecutive squares,
  // including the connections to land. Point contact is not walkable.
  // Reserve every touched tile, but expose only the covered halves.
  function deckFootprint(o) {
    if (!(o.f&1)) return true;
    const dock=o.kind==='dock',high=o.variant==='mountain';
    const water=dock && tile(o.x,o.y);
    const centers=new Set(o.tiles.map(([x,y])=>y*width+x));
    const [dx,dy]=TD.DIRS[o.f],front=(dx>0?2:8)|(dy>0?4:1);
    // Finish flush across the dry landing. The opposite half of
    // that tile stays available to the street or natural approach.
    o.aprons=[front];
    if (!dock) o.aprons.push(15^front);
    for (const [x,y] of o.ports) centers.add(y*width+x);
    const sides=new Map();
    function side(x,y,mask) {
      const i=y*width+x, prior=sides.get(i);
      if (prior) prior.mask|=mask;
      else sides.set(i,{x,y,mask});
    }
    for (const i of centers) {
      const x=i%width,y=Math.floor(i/width);
      for (const dx of [-1,1]) {
        if (x+dx<0 || x+dx>=width || !centers.has(i+width+dx)) continue;
        side(x+dx,y,dx>0 ? 12 : 6);
        side(x,y+1,dx>0 ? 3 : 9);
      }
    }
    o.masks=o.tiles.map(()=>15);
    for (const {x,y,mask} of sides.values()) {
      if (!free(x,y)) return false;
      const t=tile(x,y);
      const approach=o.ports.some(([u,v],k)=>(!dock || !k) && Math.abs(x-u)+Math.abs(y-v)===1);
      if (t.fall || t.maxTier>o.tier || (t.rock && !high)) return false;
      if (high) {
        if (t.wallTier===o.tier && t.wallFacing!==o.f && t.wallFacing!==(o.f+4)%8) return false;
      } else if (t.kind==='ground') {
        if (!approach || t.tier!==o.tier) return false;
      } else if (dock && (t.river || (!approach && (t.kind!==water.kind || t.tier!==water.tier)))) return false;
      o.tiles.push([x,y]);
      // Two branching halves meet on a full junction tile.
      o.masks.push([3,6,9,12].includes(mask) ? mask : 15);
    }
    return true;
  }
  // Avoid a landing trapped against a wall or an isolated dry tile.
  // Reserve one further exit, preferring to continue along the axis.
  function exit(at,s,step,w,tier) {
    for (let k=0;k<w;k++) {
      const ahead=at(s+step,k),[x,y]=at(s,k);
      if (x!==ahead[0] && y!==ahead[1])
        return [[ahead[0],y],[x,ahead[1]]].find(p=>ground(...p,tier));
      if (ground(...ahead,tier)) return ahead;
    }
    return [at(s,-1),at(s,w)].find(p=>ground(...p,tier));
  }
  function strip(kind,variant,x,y,f,length,w,tier) {
    const at=frame(x,y,f),tiles=[],clearance=[];
    const other=kind==='bridge' ? tier : tier-1;
    for (let k=0;k<w;k++) {
      const first=at(-1,k),last=at(length,k);
      if (!ground(...first,tier) || !ground(...last,other)) return;
      clearance.push(first,last);
      for (let s=0;s<length;s++) {
        const pos=at(s,k);
        if (!free(...pos)) return;
        tiles.push(pos);
      }
    }
    const back=exit(at,-1,-1,w,tier),forward=exit(at,length,1,w,other);
    if (!back || !forward) return;
    clearance.push(back,forward);
    const mid=Math.floor((w-1)/2);
    const obj={kind,x,y,f,width:w,length,tier,tiles,clearance,ports:[at(-1,mid),at(length,mid)]};
    if (variant) obj.variant=variant;
    if (!deckFootprint(obj)) return;
    if (visit) report(obj);
    else proposals.push(obj);
  }
  // Draw per native unit of available frontage. One feature's density
  // cannot reroll another feature's dimensions or location.
  function roll(x,y,tag) { return TD.hash2(x,y,seed+tag); }
  function draw(rate,x,y,tag) {
    return rate>0 && roll(x,y,tag)<-Math.expm1(-rate);
  }

  function flight(x,y,f,w,tier,gap) {
    const length=f===2 ? 2 : 1;
    // Keep an intact wall jamb at either end of the cut.
    for (let k=-1;k<=w;k++) for (let s=0;s<length;s++) {
      const v=y+s*TD.DIRS[f][1], p=tile(x+k,v);
      if (p.kind!=='wall' || p.f!==f || p.tier!==tier || p.fall || !free(x+k,v)) return;
    }
    strip(gap?'opening':'stairs',null,x,y,f,length,w,tier);
  }

  function ravine(x,y,f,tier) {
    const at=frame(x,y,f);
    if (!ground(...at(-1),tier)) return;
    let valley=false,opposite=false;
    for (let s=0;s<32;s++) {
      const pos=at(s);
      if (!free(...pos)) return;
      const p=tile(...pos);
      if (p.fall || p.maxTier>tier || p.tier>tier) return;
      if (p.kind==='ground' && p.tier===tier) {
        const distance=s*(f&1 ? Math.SQRT2 : 1);
        if (opposite && valley && (visit || plan || roll(x,y,819)<Math.exp(-distance/24)))
          strip('bridge','mountain',x,y,f,s,1,tier);
        return;
      }
      if ((f&1) ? p.wallTier===tier : p.kind==='wall' && p.tier===tier) {
        const facing=(f&1) ? p.wallFacing : p.f;
        if (facing===(f+4)%8) opposite=true;
        else if (facing!==f || valley || opposite) return;
      } else {
        if (!s || opposite || p.tier>=tier || (!(f&1) && p.kind==='mixed')) return;
        if (p.kind==='ground') valley=true;
      }
    }
  }

  // Native crest and toe overlap excludes diagonal corner mitres even
  // when a coarse survey cell contains several stacked walls.
  if (!(stairs || openings || bridges)) steps.skip('wall-sites','Wall crossings disabled');
  else steps.run('wall-sites',()=>{
    for (const {poly:[a,b,c,d],tier,f} of faces) {
      if ((f===1 || f===3) && bridges) {
        // Sample inside the diagonal crest. The first deck square is
        // half a step outward from an interior vertex of the upper rim.
        const dx=TD.DIRS[f][0];
        for (let y=Math.min(c[1],d[1])+1;y<Math.max(c[1],d[1]);y++) {
          const x=c[0]-(y-c[1])*dx+(dx<0 ? -1 : 0);
          if (visit || plan || draw(0.18*bridges,x,y,900+f)) ravine(x,y,f,tier);
        }
        continue;
      }
      if (f!==2 && f!==6 && !(f===0 && bridges)) continue;
      const axis=f===0 ? 1 : 0;
      const start=Math.max(Math.min(a[axis],b[axis]),Math.min(c[axis],d[axis]));
      const end=Math.min(Math.max(a[axis],b[axis]),Math.max(c[axis],d[axis]));
      for (let u=start+1;u<end-1;u++) {
        const x=axis ? d[0] : u, y=axis ? u : d[1]-(f===6 ? 1 : 0);
        if (visit) {
          if (f!==0) {
            flight(x,y,f,1,tier,false);
            if (f===2) flight(x,y,f,1,tier,true);
          }
          if (f!==6) ravine(x,y,f,tier);
          continue;
        }
        if (f!==0) {
          if (plan && stairs || draw(0.10*stairs,x,y,813)) {
            const w=u+2<end && roll(x,y,814)<0.56 ? 2 : 1;
            flight(x,y,f,w,tier,false);
            if(plan && w!==1) flight(x,y,f,1,tier,false);
          }
          if (f===2 && (plan && openings || draw(0.13*openings,x,y,815))) {
            // A narrow wall does not turn every two-wide proposal into a slit.
            // Wider cuts have a diminishing tail, limited by the actual face.
            const r=roll(x,y,816);
            const w=r<0.018 ? 1 : r<0.72 ? 2 :
              3+Math.floor(Math.log((1-r)/0.28)/Math.log(0.48));
            if (u+w<end) flight(x,y,f,w,tier,true);
            if(plan && w!==1) flight(x,y,f,1,tier,true);
          }
        }
        if (f!==6 && (plan && bridges || draw(0.16*bridges,x,y,817))) ravine(x,y,f,tier);
      }
    }
    reportSites(0);
  });

  function waterSpan(x,y,f) {
    const at=frame(x,y,f), start=at(-1);
    const tier=tile(...start).tier;
    if (!ground(...start,tier)) return;
    let river=false,wet=0,transverse=0;
    for (let s=0;s<24;s++) {
      const pos=at(s);
      if (!free(...pos)) return;
      const p=tile(...pos);
      if (p.kind==='ground') {
        // A reach flanked by dry ground along most of its length
        // would put a bridge lengthwise down the river.
        if (p.tier!==tier || wet<1 || (river && transverse*3<s*2) ||
            (!visit && !plan && roll(x,y,820+f)>Math.exp(-s*(f&1 ? Math.SQRT2 : 1)/17))) return;
        // A wider deck needs an equally clear second lane and its own
        // landings. Keep one lane where a diagonal shore staggers the ends.
        let w=1;
        if (!(f&1) && !visit && roll(x,y,824+f)<0.46 && ground(...at(-1,1),tier) && ground(...at(s,1),tier)) {
          let full=true;
          for (let j=0;j<s;j++) {
            const v=at(j,1),q=tile(...v);
            if (!free(...v) || !q.wet || q.rock || q.fall || q.tier>tier) {full=false;break;}
          }
          if (full) w=2;
        }
        strip('bridge',river?'river':'water',x,y,f,s,w,tier);
        return;
      }
      if (!p.wet || p.rock || p.fall || p.tier>tier || p.maxTier>tier) return;
      wet+=p.kind==='mixed' ? 0.5 : 1;
      river ||= p.river;
      if (tile(...at(s,-1)).wet || tile(...at(s,1)).wet) transverse++;
    }
  }

  function pier(x,y,f,local=true) {
    const at=frame(x,y,f), land=at(-1),source=tile(...land);
    if (source.kind!=='ground' || !ground(...land,source.tier)) return;
    const water=tile(x,y);
    if (water.kind!=='sea' && water.kind!=='water') return;
    // Even a street ending at an inland lake rarely needs a pier.
    if (!visit && water.kind==='water' && (!local || roll(x,y,878+f)>=(onStreet(...land)?0.006:0.025))) return;
    if (source.tier<water.tier || source.tier>water.tier+1 || water.river) return;
    const clear=(pos)=>{
      if (!free(...pos)) return false;
      const p=tile(...pos);
      return p.kind===water.kind && p.tier===water.tier && !p.river && !p.rock && !p.fall;
    };
    const back=exit(at,-1,-1,1,source.tier);
    if (!back) return;
    const tiles=[],clearance=[land,back];
    const target=visit ? 3 : 3+Math.floor(6*roll(x,y,832+f));
    for (let s=0;s<target && clear(at(s));s++) tiles.push(at(s));
    if (tiles.length<3) return;
    // Leave open water beyond the head and a navigable berth beside it.
    if (!clear(at(tiles.length))) tiles.pop();
    const length=tiles.length;
    if (length<3) return;
    if (f&1) {
      const [u,v]=at(length),[a,b]=at(length-1);
      if (!clear([u,b]) || !clear([a,v])) return;
      clearance.push([u,b],[a,v]);
    }
    const sign=roll(x,y,836+f)<0.5 ? -1 : 1;
    let side=sign;
    const berth=k=>[at(length-1,k),at(length-2,k),at(length,k)];
    if (!berth(side).every(clear)) side=-side;
    if (!berth(side).every(clear)) return;
    const obj={kind:'dock',x,y,f,width:1,length,tier:source.tier,ports:[land,at(length-1)],tiles,clearance};
    if (visit) {
      if (deckFootprint(obj)) report(obj);
      return;
    }
    if (!local || !draw(water.depth>2 ? 0.76 : 2.4,x,y,840+f)) {
      if(!plan || water.kind!=='sea') return;
      obj.voyageOnly=true;
    }
    let variant='simple';
    // Modules grow on the far side of the berth. Reject a blocked
    // finger as one piece, retaining a usable pier in a narrow cove.
    if (length>=4 && roll(x,y,844+f)<0.57) {
      const arm=[1,2,3].map(k=>at(length-2,-side*k));
      const finger=[at(length-1,-3*side),at(length,-3*side)];
      if (arm.every(clear) && finger.every(clear) && clear(at(length,-2*side))) {
        variant='complex';
        tiles.push(...arm,...finger);
        clearance.push(at(length,-2*side));
        if (length>=5 && roll(x,y,848+f)<0.65) {
          const back=[at(length-3,-3*side),at(length-4,-3*side)];
          if (back.every(clear)) tiles.push(...back);
        }
      }
    }
    clearance.push(at(length),...berth(side));
    obj.variant=variant;
    if (deckFootprint(obj)) proposals.push(obj);
  }

  // Visit only boundary survey cells and the sparse native river mask.
  // Nominate crossings in positive directions so a span has one draw.
  if (!(bridges || docks)) steps.skip('water-sites','Water crossings disabled');
  else steps.run('water-sites',()=>{
    feasible=0;
    const before=proposals.length;
    const wet=new Uint8Array(cols*rows),reserve=[];
    // Defer testing full deck footprints until we know which walking
    // areas have no nominated pier. Keep only the shore coordinates.
    for (let i=0;i<wet.length;i++) {
      let bits=lakeBits[i];
      for (let k=0;k<4;k++) if (!material[i*4+k]) bits|=1<<k;
      wet[i]=bits;
    }
    for (let i=0;i<wet.length;i++) {
      const shore=wet[i] && (wet[i]!==15 || wet[i-1]!==15 || wet[i+1]!==15 ||
        wet[i-cols]!==15 || wet[i+cols]!==15 || wet[i-cols-1]!==15 || wet[i-cols+1]!==15 ||
        wet[i+cols-1]!==15 || wet[i+cols+1]!==15);
      const x0=i%cols*pitch,y0=Math.floor(i/cols)*pitch;
      for (let y=y0;y<y0+pitch && y<height;y++) for (let x=x0;x<x0+pitch && x<width;x++) {
        const channel=riverTiles[y*stride+x];
        if (!shore && !channel) continue;
        if (bridges) for (let f=0;f<4;f++) {
          const bias=(f&1) ? 0.52 : 1;
          if (visit || plan || draw((channel ? 0.48 : 0.16)*bridges*bias,x,y,856+f)) waterSpan(x,y,f);
        }
        if (shore && !channel && docks) for (let f=0;f<8;f++) {
          const [dx,dy]=TD.DIRS[f];
          const near=onStreet(x-dx,y-dy);
          // Favor perpendicular launches on angled shores.
          const angled=(f&1) && tile(x-dx,y).wet && tile(x,y-dy).wet;
          const bias=(f&1) ? (angled ? 1.15 : 0.32) : 1;
          const local=visit || draw((near?1.8:0.021)*docks*bias,x,y,860+f);
          if(local) pier(x,y,f);
          else if(plan && plan.area && plan.area([x-dx,y-dy])) reserve.push(x,y,f);
        }
      }
    }
    if(reserve.length) {
      const covered=new Set();
      for(let i=before;i<proposals.length;i++) {
        const o=proposals[i];
        if(o.kind==='dock' && !o.voyageOnly && tile(o.x,o.y).kind==='sea') covered.add(plan.area(o.ports[0]));
      }
      for(let i=0;i<reserve.length;i+=3) {
        const x=reserve[i],y=reserve[i+1],f=reserve[i+2],[dx,dy]=TD.DIRS[f];
        if(!covered.has(plan.area([x-dx,y-dy]))) pier(x,y,f,false);
      }
    }
    reportSites(before);
  });

  return proposals;
}

// Count shared tile sides on both routes, including two per diagonal
// step. Crossings are weighted port-to-port edges so a ravine deck can
// never connect to the valley underneath. Stop beyond useful savings.
function walkingDetour(span,width,height,openSides,transfers,cells) {
  const [[ax,ay],[bx,by]]=span.ports;
  const direct=Math.abs(ax-bx)+Math.abs(ay-by),limit=direct+36+span.length;
  // Both landings are confirmed full ground by the footprint survey.
  const start=ay*width+ax,goal=by*width+bx;
  const best=new Map([[start,0]]),buckets=[[start]];
  function offer(i,cost) {
    if (cost+Math.abs(i%width-bx)+Math.abs(Math.floor(i/width)-by)>limit ||
        cost>=(best.get(i) ?? Infinity)) return;
    best.set(i,cost);
    (buckets[cost] ||= []).push(i);
  }
  for (let cost=0;cost<buckets.length;cost++) for (const i of buckets[cost] || []) {
    if (i===goal) return cost-direct;
    if (best.get(i)!==cost) continue;
    const x=i%width,y=Math.floor(i/width),mask=i===start ? 15 : openSides(x,y);
    for (let d=0;d<4;d++) {
      if (!(mask & (1<<d))) continue;
      const u=x+(d===1?1:d===3?-1:0),v=y+(d===2?1:d===0?-1:0);
      if (u<0 || v<0 || u>=width || v>=height) continue;
      const j=v*width+u;
      if (cells && cells[i]!==cells[j]) continue;
      if (j===goal || (openSides(u,v) & (1<<(d^2)))) offer(j,cost+1);
    }
    for (let jump=transfers?.get(i);jump;jump=jump.next) offer(jump.to,cost+jump.cost);
  }
  return Infinity;
}

// Look up the actual directed reaches around a proposed deck. A river
// may flare into the sea beyond its final centreline tile.
function channelSurvey({grid:{pitch,cols,rows},shapes:{rivers}}) {
  const traces=new Map();
  function point(i) {
    if (!traces.has(i)) traces.set(i,{x:(i%cols+0.5)*pitch,y:(Math.floor(i/cols)+0.5)*pitch,edges:[]});
    return traces.get(i);
  }
  for (const e of rivers.edges) if (!e.reservoir) {
    const a=point(e.from),b=point(e.to);
    const dx=b.x-a.x,dy=b.y-a.y,len=Math.hypot(dx,dy);
    const edge={x:(a.x+b.x)/2,y:(a.y+b.y)/2,dx:dx/len,dy:dy/len};
    a.edges.push(edge);
    b.edges.push(edge);
    if (e.spill>=0) a.fall=b.fall=true;
  }
  for (const e of rivers.mouths) point(e.from).mouth=point(e.seaCell).mouth=true;
  for (const e of rivers.lakeInlets) point(e.from).mouth=point(e.to).mouth=true;
  for (const t of traces.values()) {
    const [a,b]=t.edges;
    t.junction=t.edges.length>2;
    t.turn=b && !t.junction && a.dx*b.dx+a.dy*b.dy<0.99;
  }
  return o=>{
    const [[ax,ay],[bx,by]]=o.ports;
    const dx=bx-ax,dy=by-ay,length=Math.hypot(dx,dy);
    const x=(ax+bx+1)/2,y=(ay+by+1)/2;
    let nearest=Infinity,alignment=1,bend=1,falls=1,mouth=1,junction=1;
    const reach=7+length/2+pitch;
    for (let v=Math.max(0,Math.floor((y-reach)/pitch));v<=Math.min(rows-1,(y+reach)/pitch);v++) {
      for (let u=Math.max(0,Math.floor((x-reach)/pitch));u<=Math.min(cols-1,(x+reach)/pitch);u++) {
        const t=traces.get(v*cols+u);
        if (!t) continue;
        // Distance to the entire deck matters for wide estuaries.
        const along=Math.max(-0.5,Math.min(0.5,((t.x-x)*dx+(t.y-y)*dy)/(length*length)));
        const d=Math.hypot(t.x-x-along*dx,t.y-y-along*dy);
        if (t.mouth) mouth=Math.min(mouth,d/7);
        if (t.fall) falls=Math.min(falls,d/5);
        if (t.junction) junction=Math.min(junction,d/5);
        if (t.turn) bend=Math.min(bend,d/3);
        if (o.variant!=='river') continue;
        for (const e of t.edges) {
          const dist=(e.x-x)**2+(e.y-y)**2;
          if (dist>=nearest) continue;
          nearest=dist;
          const dot=(dx*e.dx+dy*e.dy)/length;
          alignment=Math.exp(-5*dot*dot);
        }
      }
    }
    const margin=Math.min(mouth,falls,junction);
    const channel=(0.015+0.985*margin**2)*(0.28+0.72*bend)*alignment;
    return {alignment,bend,mouth,falls,junction,channel};
  };
}

function bridgeNetwork(width,height,cells,masks) {
  const radius=32;
  // Local competition is strongest for two spans across the same divide.
  // A shared landing area with a new destination often makes a useful hub.
  function bridgePressure(a,b) {
    const proximity=Math.max(0,1-Math.hypot(a.x-b.x,a.y-b.y)/radius);
    const same=a.lo===b.lo && a.hi===b.hi;
    const hub=a.lo===b.lo || a.lo===b.hi || a.hi===b.lo || a.hi===b.hi;
    const duplicate=a.group==='bridge' && same;
    return proximity*proximity*(duplicate ? 68 : same ? 12 : hub ? 0.65 : 4);
  }

  const transfers=new Map(),exits=new Set(),nearby=new Map();
  const index=([x,y])=>y*width+x;
  const bucket=(x,y)=>Math.floor(x/radius)+','+Math.floor(y/radius);
  function location(o) {
    const [[x,y],[u,v]]=o.ports,a=cells[index(o.ports[0])],b=cells[index(o.ports[1])];
    if (o.kind==='dock') return {group:'dock',x,y,lo:a,hi:a};
    const group=o.kind==='opening' || o.kind==='stairs' ? 'wall' : 'bridge';
    return {group,x:(x+u)/2,y:(y+v)/2,lo:Math.min(a,b),hi:Math.max(a,b)};
  }
  // Count ground reachable within six shared sides on the same bank.
  // Area size alone misses a thin spur connected to a large mainland.
  function landing(port) {
    const start=index(port),seen=new Set([start]),queue=[start];
    let room=0,head=0;
    for (let step=0;step<=6;step++) {
      const end=queue.length;
      while (head<end) {
        const i=queue[head++],mask=masks[i];
        for (let k=0;k<4;k++) if (mask & (1<<k)) {
          room+=0.25;
          if (step===6 || (k===1 && i%width===width-1) || (k===3 && i%width===0)) continue;
          const j=i+(k===0?-width:k===1?1:k===2?width:-1);
          if (!seen.has(j) && cells[i]===cells[j] && masks[j] & (1<<(k^2))) {
            seen.add(j);
            queue.push(j);
          }
        }
      }
    }
    return 0.02+0.98*Math.min(1,room/36)**2;
  }
  const scores=new WeakMap();
  function compare(candidates,map,steps) {
    const bridges=candidates.filter(o=>o.kind==='bridge');
    if (!bridges.length) return;
    steps.run('bridge-sites',()=>{
      const survey=channelSurvey(map);
      const alternatives=new Map();
      for (const o of bridges) {
        const p=location(o),span=o.length*(o.f&1 ? Math.SQRT2 : 1);
        const room=Math.min(...o.ports.map(landing));
        const water=o.variant==='mountain'?{channel:1}:survey(o);
        const quality=room*water.channel;
        const score={...p,...water,room,quality,span};
        scores.set(o,score);
        const key=bucket(p.x,p.y);
        if (!alternatives.has(key)) alternatives.set(key,[]);
        alternatives.get(key).push(score);
      }
      // Only compete against nearby alternatives serving the same two
      // walking areas. A branch to a different bank keeps its own chance.
      for (const o of bridges) {
        const p=scores.get(o);
        let advantage=0;
        for (let dx=-radius;dx<=radius;dx+=radius) for (let dy=-radius;dy<=radius;dy+=radius) {
          for (const q of alternatives.get(bucket(p.x+dx,p.y+dy)) || []) {
            if (p===q || p.lo!==q.lo || p.hi!==q.hi) continue;
            const proximity=Math.max(0,1-Math.hypot(p.x-q.x,p.y-q.y)/16);
            const relative=(p.span+1)/(q.span+1);
            advantage=Math.max(advantage,proximity*(relative**2*q.quality-p.quality));
          }
        }
        p.competition=1/(1+4*advantage);
        if (steps.selected) steps.mark('bridge',{ports:o.ports,...p});
      }
      steps.indicator('candidates',bridges.length);
    });
  }
  function install(o) {
    const p=location(o),key=bucket(p.x,p.y);
    if (!nearby.has(key)) nearby.set(key,[]);
    nearby.get(key).push(p);
    if (o.kind==='dock') return;
    connect(o.ports);
  }
  function connect(ports,oneWay=false) {
    const [a,b]=ports.map(index);
    const cost=Math.abs(a%width-b%width)+Math.abs(Math.floor(a/width)-Math.floor(b/width));
    transfers.set(a,{to:b,cost,next:transfers.get(a)});
    if (!oneWay) transfers.set(b,{to:a,cost,next:transfers.get(b)});
    exits.add(cells[a]); exits.add(cells[b]);
  }
  function crowding(p) {
    let pressure=0;
    for (let dx=-radius;dx<=radius;dx+=radius) for (let dy=-radius;dy<=radius;dy+=radius) {
      for (const other of nearby.get(bucket(p.x+dx,p.y+dy)) || [])
        if (p.group===other.group) pressure+=bridgePressure(p,other);
    }
    return pressure;
  }
  function measure(o) {
    const p=location(o),span=o.length*(o.f&1 ? Math.SQRT2 : 1);
    const pressure=crowding(p);
    if (p.group==='dock') return {...p,span,pressure,weight:1/(1+2*pressure)};
    const shortcut=p.lo===p.hi;
    const detour=shortcut || (exits.has(p.lo) && exits.has(p.hi)) ?
      walkingDetour(o,width,height,(x,y)=>masks[y*width+x],transfers,cells) : Infinity;
    // A longer deck needs a larger saving to justify it. An unreachable
    // bank or a detour beyond the search budget earns full travel credit.
    const saving=1-Math.exp(-((detour/(12+span))**2));
    // Joining separate areas gets priority. A shortcut across the same
    // bank earns a smaller share, mainly when the walk is very long.
    const benefit=shortcut ? 0.18*saving*saving : saving;
    const site=scores.get(o);
    const suitability=site ? site.quality*site.competition : 1;
    const lengthCost=site ? 1+(span/6)**3 : 1+(span/9)**2;
    const weight=benefit*suitability/lengthCost/(1+pressure);
    return {...p,...site,span,detour,pressure,weight};
  }
  return {compare,install,connect,measure,pressure:bridgePressure};
}
if (typeof module !== 'undefined') module.exports = Object.assign(surveyCrossings,{walkingDetour,bridgeNetwork});
