'use strict';

const Interiors=(()=>{
  const node=typeof module!=='undefined';
  const engine=node ? require('./gen.js') : TD;
  const Grammar=node ? require('./graph-grammar.js') : GraphGrammar;
  const directions=[[1,0],[0,1],[-1,0],[0,-1]];
  const key=(x,y)=>x+','+y;
  const seedAt=(seed,[x,y],salt)=>Math.floor(engine.hash2(x,y,seed+salt)*4294967296);

  // Stable surface positions keep unrelated entrance draws independent.
  function destinations(objects,seed,steps) {
    const plans=[],complexes=new Map();
    const shafts=[];
    function create(kind,site,building) {
      const plan={id:plans.length,kind,seed:building ? seedAt(seed,site.door,645) : site.interiorSeed ?? seedAt(seed,site.door,648),exits:[],building};
      plans.push(plan);
      return plan;
    }
    for (const o of objects) {
      if (o.door) {
        const site={object:o.id,door:o.door,front:o.ports[0],interiorSeed:o.interiorSeed,tier:o.tier,region:o.region,
          form:o.variant==='dive'?'dive':o.kind==='cave' || o.kind==='dungeon' && o.embedded?'wall':o.kind==='dungeon'?'shaft':'door'};
        if (o.kind==='dungeon') shafts.push({site,portal:o.portal});
        else create(o.kind,site).exits.push(site);
      }
      for (const [building,b] of (o.buildings||[]).entries()) {
        if (!b.door) continue;
        const site={object:o.id,building,door:b.door,front:b.front,form:'door',tier:b.tier ?? o.tier,region:o.region};
        const home=create('house',site,b);
        home.exits.push(site);
        if (b.portal) shafts.push({site:{...site,form:'shaft',target:home.id},portal:b.portal});
      }
    }
    // Only the exploration grammar can authorize a shared route.
    // Standalone fixtures without a contract are independent walk-outs.
    shafts.sort((a,b)=>(a.portal?.complex??Infinity)-(b.portal?.complex??Infinity));
    for (const {site,portal} of shafts) {
      let plan=portal && complexes.get(portal.complex);
      if (!plan) {
        plan=create('dungeon',site);
        plan.modes=[];
        if (portal) {
          plan.complex=portal.complex;
          plan.diving=portal.diving;
          plan.purpose=portal.role;
          plan.requires=portal.requires;
          complexes.set(portal.complex,plan);
        }
      }
      if (site.target!=null) plans[site.target].exits.push({...site,target:plan.id,form:'down'});
      plan.exits.push(site);
      plan.modes.push(portal?.mode ?? 'light');
    }
    steps.indicator('interiors',plans.length);
    steps.indicator('entrances',shafts.length);
    return plans;
  }

  // A purpose changes the relative costs of local growth moves. The
  // same productions still compete on every floor.
  function character(plan,rng) {
    const {kind,purpose,exits}=plan;
    const cave=kind==='cave',formal=kind==='temple';
    const approach=exits.length>1;
    const span=approach?Math.hypot(exits[0].door[0]-exits[1].door[0],exits[0].door[1]-exits[1].door[1]):0;
    const complexity=({early:.65,hidden:.85,progression:1.55,challenge:1.35,shortcut:.76,remote:1.13})[purpose]??1;
    const depth=purpose==='progression' || purpose==='passage';
    const shortcut=purpose==='shortcut';
    return {
      ambition:(cave?3.2:formal?5:7)*complexity*(.72+.65*rng.f())+Math.sqrt(span)*.34,
      straight:((formal||shortcut)?3.6:cave?.57:1.1)*(.6+rng.f()),
      advance:(depth?2.3:approach?1.4:cave?1:.4)*(.55+rng.f()),
      closure:(depth ? .12 : purpose==='challenge' ? .65 : formal || cave ? .52 : .32)*(.35+rng.f()),
      breadth:(cave ? .61 : formal ? .85 : .64)*(.8+rng.f()*.35),
      fracture:(cave ? .59 : formal ? .12 : .35)*(.5+rng.f())
    };
  }
  // Grow an embedded room graph. Each rewrite either attaches a room
  // along a vacant direction or closes the frontier. Loops use real
  // adjacent rooms, so corridors cannot cross a third chamber.
  function chambers(plan,style,rng,steps) {
    const {kind}=plan;
    const cave=kind==='cave',rooms=[],edges=[],occupied=new Map();
    const g=Grammar.create({nodes:[{id:'root',type:'frontier'}]});
    function* options() {
      if (!rooms.length) yield {x:0,y:0};
      for (const room of rooms) for (const [dx,dy] of directions) {
        const x=room.x+dx,y=room.y+dy;
        if (occupied.has(key(x,y))) continue;
        const axis=dx?0:1;
        const forward=room.axis==null || room.axis===axis;
        const weight=(forward?style.straight:1)*(1+style.advance*(room.depth+1)/rooms.length);
        yield {x,y,parent:room.id,axis,weight};
      }
    }
    const {ambition}=style;
    Grammar.rewrite(g,[
      {id:'Finish',at:'frontier',weight:()=>rooms.length>=plan.exits.length ?
        (rooms.length/ambition)**3*rooms.length:0,
        replace:()=>({nodes:[{id:'root',type:'complete'}]})},
      {id:'Expand',at:'frontier',match:options,
        weight:(_,n,b)=>b.weight??1,
        replace(_,n,{x,y,parent,axis}) {
          const id=rooms.length,room={id,x,y,axis,depth:parent==null?0:rooms[parent].depth+1,type:!id?'entry':rng.pick(cave?['gallery','grotto','grotto']:['hall','vault','gallery'])};
          const joins=[];
          for (const [dx,dy] of directions) {
            const from=occupied.get(key(x+dx,y+dy));
            if (from!=null && (from===parent || rng.chance(style.closure)))
              joins.push({id:from+'-'+id,from,to:id,type:'corridor',loop:from!==parent});
          }
          return {nodes:[room],edges:joins,wake:[n.id]};
        },
        commit(_,n,b,{nodes,edges:joins}) {
          const room=nodes[0];
          rooms.push(room);occupied.set(key(room.x,room.y),room.id);
          edges.push(...joins);
        }}
    ],{steps,random:rng.f,singleDraw:true});
    steps.indicator('rooms',rooms.length);
    steps.indicator('passages',edges.length);
    return {rooms,edges,style};
  }

  // The union is made BEFORE offsetting. Cancel shared edges, including
  // the seam between a house and its rear wing. Keep inner rock islands.
  function outline(cells,unit,bevel,rng,cuts) {
    const next=new Map();
    for (const [x,y] of cells.values()) {
      const corners=[[x,y],[x+1,y],[x+1,y+1],[x,y+1]];
      for (let i=0;i<4;i++) {
        const [dx,dy]=directions[(i+3)%4];
        if (!cells.has(key(x+dx,y+dy))) next.set(key(...corners[i]),corners[(i+1)%4]);
      }
    }
    const loops=[];
    while (next.size) {
      const start=next.keys().next().value,ring=[];
      let k=start;
      do {
        const point=next.get(k);
        next.delete(k);ring.push(point);k=key(...point);
      } while (k!==start);
      const turns=ring.filter(([x,y],i)=>{
        const [a,b]=ring.at(i-1),[c,d]=ring[(i+1)%ring.length];
        return a!==c && b!==d;
      });
      const loop=[];
      for (const [i,[x,y]] of turns.entries()) {
        const [a,b]=turns.at(i-1),[c,d]=turns[(i+1)%turns.length];
        const before=[Math.sign(y-b),Math.sign(a-x)],after=[Math.sign(d-y),Math.sign(x-c)];
        const X=x*unit,Y=y*unit;
        if (cuts?.has(key(x,y))) {
          loop.push([X+before[1]*unit,Y-before[0]*unit,...before],
                    [X-after[1]*unit,Y+after[0]*unit,...after]);
        } else if (bevel) {
          const length=unit*Math.min(Math.abs(a-x)+Math.abs(b-y),Math.abs(c-x)+Math.abs(d-y));
          const cut=rng.int(2,Math.min(6,Math.floor((length-1)/2)));
          loop.push([X+before[1]*cut,Y-before[0]*cut,...before],
                    [X-after[1]*cut,Y+after[0]*cut,...after]);
        } else loop.push([X,Y,before[0]+after[0],before[1]+after[1]]);
      }
      loops.push(loop);
    }
    return loops;
  }

  function layout(plan,graph,rng) {
    const {kind,building}=plan,cells=new Map(),cave=kind==='cave';
    const unit=cave?8:5,cuts=new Set();
    function put(x,y) { cells.set(key(x,y),[x,y]); }
    const rooms=[],edges=graph?.edges||[];
    if (building) {
      for (const [x,y,mask] of building.footprint) {
        put(x,y);
        if (mask!==15) cuts.add(key(x+Number(!(mask&2)),y+Number(!(mask&4))));
      }
      const [x,y]=building.door;
      rooms.push({x:x+.5,y:y+.5,type:building.kind,id:0});
    } else {
      const stride=4;
      // Vary the separation between axes. Neighbours still agree on
      // the corridor axis, including when a later rewrite makes a loop.
      const axis=(v,salt)=>v*stride+Math.floor(v/2)+(engine.hash2(v,salt,plan.seed)>.5 && v%2===0 ? -1 : 0);
      for (const r of graph.rooms) {
        const x=axis(r.x,82),y=axis(r.y,83);
        rooms.push({...r,x:x+0.5,y:y+0.5});
        const ext=directions.map(()=>Number(rng.chance(graph.style.breadth*(r.type==='hall'?1.25:1))));
        if (!cave) { ext[rng.pick([0,2])]=1;ext[rng.pick([1,3])]=1; }
        for (let i=-ext[2];i<=ext[0];i++) for(let j=-ext[3];j<=ext[1];j++)
          if (!cave || !i || !j || rng.chance(0.52)) put(x+i,y+j);
      }
      for (const e of edges) {
        const a=rooms[e.from],b=rooms[e.to],dx=b.x-a.x,dy=b.y-a.y;
        for(let i=1;i<Math.abs(dx)+Math.abs(dy);i++)
          put(a.x-.5+Math.sign(dx)*i,a.y-.5+Math.sign(dy)*i);
      }
    }
    const points=[...cells.values()],xs=points.map(p=>p[0]),ys=points.map(p=>p[1]);
    const left=Math.min(...xs),top=Math.min(...ys);
    const w=(Math.max(...xs)+1-left)*unit+6,h=(Math.max(...ys)+1-top)*unit+6;
    const X=x=>(x-left)*unit+3,Y=y=>(y-top)*unit+3;
    for (const r of rooms) { r.x=Math.floor(X(r.x));r.y=Math.floor(Y(r.y)); }
    const walls=outline(cells,unit,cave,rng,cuts);
    for (const loop of walls) for (const p of loop) {p[0]+=X(0);p[1]+=Y(0);}
    const door=building && [Math.floor(X(building.door[0]+0.5)),Math.floor(Y(building.door[1]+0.5))];
    return {id:plan.id,kind,seed:plan.seed,w,h,walls,rooms,edges,door,exits:[]};
  }

  // The centre trace is authoritative. Both sides of a two-tile wall
  // meet at the same mitre, one native tile in either direction. On a
  // diagonal the offset is measured in tile rows/columns, as outdoors.
  function contour(loop,side) {
    return loop.map(([x,y,dx,dy])=>[x+side*dx,y+side*dy]);
  }
  function raster(map,side=-1) {
    const {w,h,walls}=map,rows=Array.from({length:h},()=>[]),mask=new Uint8Array(w*h);
    for (const loop of walls) {
      const ring=contour(loop,side);
      for (let i=0;i<ring.length;i++) {
        const [x,y]=ring.at(i-1),[u,v]=ring[i];
        if (y===v) continue;
        const slope=(u-x)/(v-y);
        for(let b=Math.min(y,v);b<Math.max(y,v);b++) rows[b].push([x+(b+0.5-y)*slope,slope]);
      }
    }
    for(const [y,row] of rows.entries()) {
      row.sort((a,b)=>a[0]-b[0]);
      for(let j=0;j<row.length;j+=2) {
        const [l,a]=row[j],[r,b]=row[j+1];
        mask.fill(15,y*w+Math.ceil(l),y*w+Math.floor(r));
        if (a) mask[y*w+Math.floor(l)]=a>0?3:6;
        if (b) mask[y*w+Math.floor(r)]=b>0?12:9;
      }
    }
    return mask;
  }

  // Distance through the floor from the nearest landing. A wall between
  // two nearby chambers may require traversing several other rooms.
  function distances(w,mask,starts) {
    const dist=new Int32Array(mask.length).fill(-1),q=new Int32Array(mask.length);
    const offsets=[-w,1,w,-1];
    let tail=0;
    for (const {x,y} of starts) {
      q[tail++]=y*w+x;
      dist[y*w+x]=0;
    }
    for (let head=0;head<tail;head++) {
      const i=q[head];
      for (let d=0;d<4;d++) {
        const j=i+offsets[d];
        if (dist[j]!==-1 || !(mask[i]&(1<<d)) || !(mask[j]&(1<<(d^2)))) continue;
        dist[j]=dist[i]+1;
        q[tail++]=j;
      }
    }
    return dist;
  }

  function exits(map,plan,mask,maps) {
    const {w,rooms}=map;
    const available=rooms.slice();
    for (const [k,site] of plan.exits.entries()) {
      // Spread entrances through the complex. Resolve even a small single
      // room with multiple entrances by considering its other floor tiles.
      const candidates=available.length ? available : rooms;
      let best=candidates[0];
      if (k && candidates.length>1) {
        const distance=distances(w,mask,map.exits);
        const power=plan.purpose==='shortcut' ? -1 : 2;
        let score=Infinity;
        for (const room of candidates) {
          const d=distance[room.y*w+room.x];
          if(d<0) continue;
          const cost=-Math.log1p(-engine.hash2(room.id,k,map.seed+12743))/(d+1)**power;
          if (cost<score) {score=cost;best=room;}
        }
      }
      if (available.length) available.splice(available.indexOf(best),1);
      const [u,v]=map.door && !k ? map.door : [best.x,best.y];
      let x,y,price=Infinity;
      function consider(a,b) {
        if (mask[b*w+a]!==15) return;
        // Internal stairs and shafts need floor beneath their entire sign.
        if (site.form!=='wall' && site.form!=='door' && site.form!=='stairs-down') {
          for(const d of [-w,0,w]) for(let u=-1;u<=1;u++) if(mask[b*w+a+d+u]!==15) return;
        }
        const distance=map.exits.reduce((min,e)=>Math.min(min,Math.hypot(e.x-a,e.y-b)),Infinity);
        if (!distance || site.form==='stairs-up' && map.exits.some(e=>e.form==='down' && Math.max(Math.abs(e.x-a),Math.abs(e.y-b))<2)) return;
        const cost=(site.form==='stairs-up' || site.form==='down' ? .4 : 1)*Math.hypot(a-u,b-v)+Math.max(0,6-distance)*10;
        if (cost<price) {price=cost;x=a;y=b;}
      }
      if (site.form==='stairs-down') {
        const up=maps[site.target].exits.find(e=>e.target===map.id);
        consider(up.x,up.y);
      } else if (site.form==='door'||site.form==='wall') {
        // South-facing bays run west along the inner wall contour.
        for (const loop of map.walls) {
          const ring=contour(loop,-1);
          for (const [i,[left,y]] of ring.entries()) {
            const [right,top]=ring.at(i-1);
            if (top!==y || left>=right) continue;
            const margin=right-left>2 ? 1 : 0;
            for (let x=right-margin-1;x>=left+margin;x--)
              if (mask[(y-2)*w+x]===15) consider(x,y-1);
          }
        }
      } else {
        for(let i=0;i<mask.length;i++) if (mask[i]===15) consider(i%w,Math.floor(i/w));
      }
      if (!Number.isFinite(price)) throw new Error('No landing for '+map.title);
      map.exits.push({...site,x,y,facing:'S'});
    }
  }

  function departure(e) {
    if (e.form==='shaft' && e.returnVia!=='light') return;
    return e;
  }

  // One map per floor. Keep the two ends of each flight in register.
  function stories(plans) {
    const all=plans.slice();
    for(const plan of plans) if (plan.building) {
      plan.story=1;
      let lower=plan;
      for(let story=2;story<=plan.building.stories;story++) {
        const upper={...plan,story,id:all.length,exits:[]};
        const site=plan.exits[0];
        lower.exits.push({...site,form:'stairs-up',target:upper.id});
        upper.exits.push({...site,form:'stairs-down',target:lower.id});
        all.push(upper);
        lower=upper;
      }
    }
    return all;
  }

  // Closed ledges live wholly inside dry floor. The two sides of each
  // wall use the same mitres as the cavern perimeter. A two-row flight
  // reconnects the upper and lower surfaces at a straight bay.
  function relief(map,mask,rng) {
    const {w,h}=map,used=new Set();
    const layers=[];
    for (const seam of map.seams) footprint(seam,w,i=>used.add(i));
    for(const room of map.rooms) {
      if (!rng.chance(.62)) continue;
      const candidates=[];
      for(let y=room.y-6;y<=room.y+6;y++) for(let x=room.x-6;x<=room.x+6;x++) {
        if (x<5||x>w-5||y<5||y>h-5) continue;
        let size=0;
        outer:for (let r=1;;r++) {
          if (x-r<0||y-r<0||x+r>w||y+r>h) break;
          for(let a=-r;a<r;a++) {
            for(const i of [(y-r)*w+x+a,(y+r-1)*w+x+a,(y+a)*w+x-r,(y+a)*w+x+r-1]) {
              if (mask[i]!==15 || used.has(i)) break outer;
            }
          }
          size=r;
        }
        if (size>=5 && map.exits.every(e=>Math.max(Math.abs(x-e.x-.5),Math.abs(y-e.y-.5))>size))
          candidates.push({x,y,size,weight:size+rng.f()*2});
      }
      if (!candidates.length) continue;
      const {x,y,size}=candidates.sort((a,b)=>b.weight-a.weight)[0];
      const rise=rng.chance(.64)?1:-1;
      const span=()=>size-2-Math.floor((size-4)*rng.f()**2);
      let left=span(),right=span(),top=span(),bottom=span();
      for(let v=y-top-2;v<y+bottom+2;v++) for(let u=x-left-2;u<x+right+2;u++) used.add(v*w+u);
      // A wide ledge can rise or fall again. Each inset leaves room for
      // both wall faces and a walkable strip, including at the mitres.
      const cut=(a,b)=>rng.int(2,Math.min(4,a-1,b-1));
      for(let level=rise;;level+=rise) {
        const nw=cut(left,top),ne=cut(right,top),sw=cut(left,bottom),se=cut(right,bottom);
        const loop=[[x-left+nw,y-top,0,-1],[x+right-ne,y-top,0,-1],[x+right,y-top+ne,1,0],
          [x+right,y+bottom-se,1,0],[x+right-se,y+bottom,0,1],[x-left+sw,y+bottom,0,1],
          [x-left,y+bottom-sw,-1,0],[x-left,y-top+nw,-1,0]];
        const stair=[rng.int(x-left+sw,x+right-se-2),y+bottom-1];
        layers.push({loop,rise,level,stair});
        if (Math.min(left,right,top,bottom)<6 || !rng.chance(.52)) break;
        left-=3;right-=3;top-=3;bottom-=3;
      }
    }
    return layers;
  }

  // Keep the representative tile of each chamber on its original level.
  // A ledge may occupy the geometric centre without replacing the room.
  function alignChambers(map) {
    if (!map.layers.length) return;
    const {w,z}=map,{mask,levels}=terrain(map);
    const moved=map.rooms.filter(r=>mask[r.y*w+r.x]!==15 || levels[r.y*w+r.x]!==z);
    if (!moved.length) return;
    const {cells}=parts({...map,layers:[]});
    const near=new Map(moved.map(r=>[cells[r.y*w+r.x],{room:r,d:Infinity}]));
    for(let i=0;i<mask.length;i++) if (mask[i]===15 && levels[i]===z) {
      const target=near.get(cells[i]);
      if (!target) continue;
      const x=i%w,y=Math.floor(i/w),d=(target.room.x-x)**2+(target.room.y-y)**2;
      if(d<target.d) Object.assign(target,{x,y,d});
    }
    for(const {room,x,y} of near.values()) {
      if(x==null) throw new Error('No dry tile beside cave ledge');
      map.rooms[room.id]={...room,x,y};
    }
  }

  // Seams run across a corridor, between adjacent rows or columns of tiles.
  // The same description drives collision, drawing and room connectivity.
  function cross(s,lane,step=0) {
    return s.alongX ? [s.x+step,s.y+lane] : [s.x+lane,s.y+step];
  }
  function footprint(s,w,visit) {
    for(let i=0;i<s.span;i++) for(let j=0;j<2;j++) {
      const [x,y]=cross(s,i,j);
      visit(y*w+x,i,j);
    }
  }
  function divide(s,w,mask) {
    footprint(s,w,(i,k)=>{if(k<s.off || k>=s.off+s.width) mask[i]=0;});
  }
  function passages(map,mask,style,rng) {
    const {w,h,rooms,edges,exits}=map;
    const seams=map.seams=[],chasms=map.chasms=[];
    const protectedCells=new Uint8Array(mask.length);
    function reserve(x,y) {
      for(let a=y-1;a<=y+1;a++) for(let b=x-1;b<=x+1;b++) protectedCells[a*w+b]=1;
    }
    for (const e of exits) reserve(e.x,e.y);
    // Compare the entire cross section, reserving clear floor on each
    // side and rejecting short slices that end against an angled face.
    function bay(x,y,alongX,margin) {
      const normal=alongX?1:w,tangent=alongX?w:1;
      const i=y*w+x;
      if(mask[i]!==15) return;
      let first=i,last=i;
      while(mask[first-tangent]) first-=tangent;
      while(mask[last+tangent]) last+=tangent;
      if(mask[first-tangent+normal] || mask[last+tangent+normal]) return;
      for(let k=first;k<=last;k+=tangent) {
        if (protectedCells[k] || protectedCells[k+normal]) return;
        for(let d=-margin;d<=1+margin;d++) if(mask[k+d*normal]!==15) return;
      }
      const span=(last-first)/tangent+1;
      return {x:first%w,y:Math.floor(first/w),alongX,span,width:span,off:0};
    }
    function door(s) {
      s.width=rng.int(1,Math.min(3,s.span-2));
      s.off=rng.int(1,s.span-1-s.width);
      s.kind='door';
      divide(s,w,mask);
      footprint(s,w,(i,k)=>{
        if (k>=s.off && k<s.off+s.width) reserve(i%w,Math.floor(i/w));
      });
      seams.push(s);
    }
    if(map.kind==='house') {
      // Preserve divisions between the ranges of a large building on
      // each floor, shifting a doorway wall to clear stairs if needed.
      for(const {alongX,x,y} of map.divisions||[]) {
        for(const d of [0,-1,1,-2,2]) {
          const s=bay(x+(alongX?d:0),y+(alongX?0:d),alongX,2);
          if(!s || s.span<5) continue;
          door(s);break;
        }
      }
      // Split only full-depth bays with enough floor for rooms on
      // both sides. A later partition may start on a previous wall.
      let area=mask.reduce((n,q)=>n+Number(q===15),0);
      while(area && rng.chance(area/(area+72))) {
        const choices=[];
        for(const alongX of [true,false]) {
          const t=alongX?w:1;
          for(let i=0;i<mask.length;i++) if(mask[i] && !mask[i-t]) {
            const b=bay(i%w,Math.floor(i/w),alongX,3);
            if(!b || b.span<5) continue;
            const balance=alongX?Math.min(b.x,w-b.x-2):Math.min(b.y,h-b.y-2);
            choices.push({b,score:(.25+rng.f())*balance/Math.sqrt(b.span)});
          }
        }
        if(!choices.length) break;
        const {b}=choices.sort((a,b)=>b.score-a.score)[0];
        door(b);
        area-=Math.min(area,b.span*5);
      }
      if(seams.length) houseRooms(map);
      return;
    }
    const cut=new Set();
    for (const edge of edges) {
      const a=rooms[edge.from],b=rooms[edge.to],alongX=a.x!==b.x;
      // Search from the middle towards the shoulders. Stop before either
      // room centre so the whole passage remains bound to its own edge.
      const distance=Math.abs(a.x-b.x)+Math.abs(a.y-b.y);
      let best,score=Infinity;
      for(let i=2;i<distance-2;i++){
        const s=bay(Math.min(a.x,b.x)+(alongX?i:0),Math.min(a.y,b.y)+(alongX?0:i),alongX,1);
        if(!s) continue;
        const price=Math.abs(2*i+1-distance)+s.span*2;
        if(price<score) {score=price;best=s;}
      }
      if(!best) continue;
      const s=best;
      s.edge=edge.id;
      // One chance per added loop. The original growth tree preserves a
      // dry route while an ability can shortcut the gap between its banks.
      if(edge.loop && rng.chance(style.fracture)) {
        footprint(s,w,i=>{mask[i]=0;reserve(i%w,Math.floor(i/w));});
        cut.add(edge);chasms.push(s);
      } else if(map.kind!=='cave' && s.span>=3 && rng.chance(style.breadth)) door(s);
      else {
        s.kind='corridor';
        seams.push(s);
      }
    }
    // Keep the dry graph aligned with the realized geometry. The missing
    // links are represented by the banks on map.chasms instead.
    if(cut.size) map.edges=edges.filter(e=>!cut.has(e));
  }

  function houseRooms(map) {
    const {w}=map,entry=map.exits[0];
    const {cells,pieces,links,mask}=parts(map);
    const arrival=cells[entry.y*w+entry.x];
    const centres=pieces.map(p=>({x:0,y:0,n:0,d:Infinity}));
    for(let i=0;i<cells.length;i++) if(mask[i]===15) {
      const c=centres[cells[i]-1];
      c.x+=i%w;c.y+=Math.floor(i/w);c.n++;
    }
    // Keep the seed room at the arrival. Centroids of a non-convex floor
    // can lie in a wall, so select a real tile nearest to each centroid.
    const rooms=[arrival,...pieces.map(p=>p.id).filter(i=>i!==arrival)];
    const index=new Map(rooms.map((p,id)=>[p,id]));
    const type=map.rooms[0].type;
    map.rooms=rooms.map((_,id)=>({id,type}));
    for(let i=0;i<cells.length;i++) if(mask[i]===15) {
      const id=cells[i],c=centres[id-1];
      const x=i%w,y=Math.floor(i/w),d=(x-c.x/c.n)**2+(y-c.y/c.n)**2;
      if (d>=c.d) continue;
      Object.assign(map.rooms[index.get(id)],{x,y});
      c.d=d;
    }
    map.edges=links.map(({from,to,kind},id)=>({id,type:kind,from:index.get(from),to:index.get(to)}));
  }

  // Flood the native tile masks without crossing connector seams. The
  // two sides of each stair share their respective landings' levels.
  function parts(map) {
    const {w,h}=map,{mask,levels,chasm}=terrain(map),links=[],pieces=[];
    const open=mask.slice(),cells=new Int32Array(w*h),queue=new Int32Array(w*h);
    const seams=[...(map.seams||[])];
    for(const {stair:[x,y]} of map.layers||[]) seams.push({x,y,alongX:false,span:2,width:2,off:0,kind:'stairs'});
    for(const s of seams) for(let j=0;j<s.width;j++){
      const [x,y]=cross(s,s.off+j),i=y*w+x,d=s.alongX?1:2;
      open[i]&=~(1<<d);
      open[i+(s.alongX?1:w)]&=~(1<<(d^2));
    }
    const offsets=[-w,1,w,-1];
    for(let i=0;i<mask.length;i++) if(mask[i] && !cells[i]) {
      const id=pieces.length+1;
      let size=1;
      cells[i]=id;queue[0]=i;
      for(let u=0;u<size;u++) {
        const k=queue[u];
        for(let d=0;d<4;d++) if(open[k]&(1<<d)) {
          const j=k+offsets[d];
          if (cells[j] || !(open[j]&(1<<(d^2))) || levels[j]!==levels[k]) continue;
          queue[size++]=j;cells[j]=id;
        }
      }
      pieces.push({id,size,level:levels[i],kind:levels[i]===(map.z??0)?map.kind:'ledge',rooms:[]});
    }
    for(const r of map.rooms) {
      const p=pieces[cells[r.y*w+r.x]-1];
      if(p) p.rooms.push(r.id);
    }
    for(const s of seams) {
      const lane=s.off+Math.floor(s.width/2);
      const ports=[cross(s,lane),cross(s,lane,1)];
      const [from,to]=ports.map(([x,y])=>cells[y*w+x]);
      if(!from || !to || from===to) continue;
      links.push({from,to,kind:s.kind,point:ports[0],ports,width:s.width,edge:s.edge});
    }
    return {mask,levels,chasm,cells,pieces,links};
  }

  function terrain(map) {
    const mask=raster(map),levels=new Int16Array(mask.length);
    levels.fill(map.z ?? 0);
    const chasm=new Uint8Array(mask.length);
    for(const s of map.seams||[]) if (s.kind==='door') divide(s,map.w,mask);
    for(const s of map.chasms||[]) footprint(s,map.w,i=>{mask[i]=0;chasm[i]=1;});
    for(const {loop,rise,stair:[x,y]} of map.layers||[]) {
      const area={w:map.w,h:map.h,walls:[loop]};
      const inside=raster(area),outside=raster(area,1);
      for(let i=0;i<mask.length;i++) if (outside[i]) {
        mask[i]=inside[i] || (15^outside[i]);
        if (inside[i]) levels[i]+=rise;
      }
      for(let i=y;i<y+2;i++) mask.fill(15,i*map.w+x,i*map.w+x+2);
      for(let i=y*map.w+x;i<=y*map.w+x+1;i++) {
        levels[i]=levels[i-map.w];
        levels[i+map.w]=levels[i+2*map.w];
      }
    }
    return {mask,levels,chasm};
  }
  function floor(map) {return terrain(map).mask;}
  function worldAt(map,x,y) {
    const origin=map.exits[0],scale=map.scale ?? 1;
    return [origin.door[0]+(x-origin.x)*scale,origin.door[1]+(y-origin.y)*scale];
  }

  function generate(objects,seed,dungeons=1,steps=engine.Steps.idle,caveScale=1) {
    if (!Number.isFinite(caveScale)||caveScale<=0) throw new RangeError('Invalid cave scale');
    const sites=steps.value('destinations',()=>destinations(objects,seed,steps));
    const plans=steps.value('storeys',()=>stories(sites));
    const counts={},maps=[];
    for(const plan of plans) steps.run(plan.kind,()=>{
      const rng=engine.Rng(plan.seed),kind=plan.kind;
      const role=plan.building?.kind || kind;
      const use=plan.building && (node ? require('./town-plans.js') : TownPlans).catalog.uses[role];
      const label=plan.diving?'Water dungeon':use || role[0].toUpperCase()+role.slice(1);
      const base=plan.story>1 ? maps[plan.exits[0].target].base :
        (plan.building?.abandoned?'Abandoned ':'')+label+' '+(counts[role]=(counts[role]||0)+1);
      const title=plan.building?.stories>1 ? base+' · Floor '+plan.story : base;
      steps.indicator('map',title);
      steps.indicator('id',plan.id);
      const style=steps.value('structure',()=>character(plan,engine.Rng(plan.seed+46711)));
      const graph=!plan.building && steps.value('rooms',()=>chambers(plan,style,rng,steps));
      const show=map=>steps.result('interior',()=>({interior:map}));
      const map=steps.value('walls',()=>{
        const result={...layout(plan,graph,rng),title,base,story:plan.story};
        if (plan.purpose) Object.assign(result,{purpose:plan.purpose,complex:plan.complex,requires:plan.requires});
        if (plan.building) {
          const {wear,abandoned}=plan.building;
          const materials=objects[plan.exits[0].object].style?.materials;
          Object.assign(result,{materials,wear,abandoned});
          const b=plan.building;
          if(b.divisions) result.divisions=b.divisions.map(({axis,at,x,y})=>({
            alongX:axis==='w',x:3+5*((axis==='w'?at:x)-b.x)+(axis==='w'?-1:2),
            y:3+5*((axis==='h'?at:y)-b.y)+(axis==='h'?-1:2)
          }));
        }
        show(result);
        return result;
      });
      const mask=raster(map);
      steps.run('landings',()=>{
        exits(map,plan,mask,maps);
        steps.output('exits',map.exits);
        show(map);
      });
      steps.run('passages',()=>{
        passages(map,mask,plan.diving?{...style,fracture:0}:style,engine.Rng(map.seed+8761+(map.story||0)*513));
        steps.output('seams',map.seams);
        steps.output('chasms',map.chasms);
        show(map);
      });
      if(plan.diving) steps.run('oxygen',()=>{
        map.diving=steps.output('supply',(node?require('./oxygen.js'):Oxygen).fit(map,parts(map),plan.diving,steps));
        show(map);
      });
      if (kind==='dungeon') steps.run('shaft-returns',()=>{
        for (const [k,e] of map.exits.entries()) if (e.form==='shaft' || e.form==='dive') e.returnVia=plan.modes[k];
        steps.output('exits',map.exits);
        show(map);
      });
      if (kind==='cave') steps.run('relief',()=>{
        map.scale=caveScale;
        map.layers=relief(map,mask,rng);
        // Keep a solid tier of rock above the highest underground floor.
        map.z=-2-Math.max(0,...map.layers.map(l=>l.level));
        alignChambers(map);
        steps.indicator('scale',map.scale);
        steps.output('layers',map.layers);
        show(map);
      });
      show(map);
      maps.push(steps.output('interior',map));
    });
    return maps;
  }
  const step={id:'interiors',needs:['objects','map'],preview:{title:'Interiors',renderer:'interiors'},
    key:c=>c.sizes.caveScale ?? 1,
    project:({interiors,actual})=>({interiors,actual}),
    run({config,inputs,steps}) {
      const {objects,progression}=inputs.objects;
      const interiors=steps.output('interiors',generate(objects,config.seed,config.sizes.dungeons,steps,config.sizes.caveScale));
      const walking={};
      const actual=progression && steps.run('validation',()=>(node?require('./progression.js'):Progression)
        .validate(inputs.map,objects,interiors,progression,steps,walking));
      return {interiors,actual,walking};
    }};
  return {generate,step,contour,floor,terrain,parts,worldAt,departure};
})();
if (typeof module!=='undefined') module.exports=Interiors;
