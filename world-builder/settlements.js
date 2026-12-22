'use strict';

// Settlements reserve a native patch after the natural territories have
// settled. Everything stays provisional until the whole patch fits.
function placeSettlements(ctx) {
  const {width:w,height:h,seed,map,options,TD}=ctx;
  const trace=ctx.steps;
  const design=typeof module!=='undefined' ? require('./architecture.js') : Architecture;
  const point=i=>[i%w,Math.floor(i/w)];
  const steps=[-w,1,w,-1];
  const occupiedNames=new Set();
  const stems=['Alder','Ash','Birch','Bracken','Briar','Brook','Cedar','Crow','Dale','Elm','Ever','Fern','Flint','Fox','Glen','Hazel','Holly','Juniper','Lark','Moss','Oak','Pine','Red','Rook','Sage','Stone','Thorn','West','Willow','Wind'];
  const suffixes=['barrow','borough','brook','bury','cross','dale','field','ford','gate','haven','hill','holme','mere','mill','moor','stead','ton','vale','wick','wood'];
  const town=typeof module!=='undefined' ? require('./town-plans.js') : TownPlans;
  const {wards:districtsCatalog}=town.catalog;

  // Rectangular building blocks with independently clipped corners.
  // Optional adjoining blocks let the footprint turn or widen on one side.
  function cityLimits(x,y,target,horizontal,rng) {
    const long=Math.round(Math.sqrt(target)*(1.02+0.46*rng.f()));
    const short=Math.round(target/long);
    const width=horizontal ? long : short,height=horizontal ? short : long;
    const left=x-Math.floor(width*(0.34+0.32*rng.f()));
    const top=y-Math.floor(height*(0.34+0.32*rng.f()));
    const blocks=[];
    function block(l,t,w,h) {
      const corners=steps.map(()=>rng.chance(0.69) ? rng.int(2,Math.max(2,Math.floor(Math.min(w,h)*0.4))) : 0);
      blocks.push((x,y)=>{
        const a=x-l,b=y-t,c=w-a-1,d=h-b-1;
        return Math.min(a,b,c,d)>=0 && a+b>=corners[0] && c+b>=corners[1] &&
          c+d>=corners[2] && a+d>=corners[3];
      });
    }
    block(left,top,width,height);
    for (const sign of [-1,1]) {
      if (!rng.chance(0.37)) continue;
      const span=rng.int(7,Math.max(7,Math.floor(long*0.72)));
      const start=rng.int(0,long-span),extra=rng.int(4,8);
      const side=sign<0 ? -extra : short-4;
      if (horizontal) block(left+start,top+side,span,extra+4);
      else block(left+side,top+start,extra+4,span);
    }
    return (u,v)=>blocks.some(inside=>inside(u,v));
  }

  // Split a ward along a through street, favoring useful frontage on
  // both sides. A cliff or inlet can make a proposed division invalid.
  function cityWards(cells,streets,square,site,rng) {
    const wards=[cells];
    function connected(part) {
      const reached=new Set([part.values().next().value]);
      for (const i of reached) for (const d of steps) if (part.has(i+d)) reached.add(i+d);
      return reached.size===part.size;
    }
    for (let k=0;k<wards.length;k++) {
      const area=wards[k];
      if (!rng.chance(-Math.expm1(-((area.size/175)**1.7)))) continue;
      const cuts=[];
      for (const dir of [1,w]) {
        const axis=i=>dir===1 ? i%w : Math.floor(i/w);
        const frontage=new Map();
        for (const i of area) if (streets.has(i) && streets.has(i+(dir===1?w:1))) {
          const u=axis(i);
          frontage.set(u,(frontage.get(u)||0)+1);
        }
        for (const [u,count] of frontage) {
          if (count<2) continue;
          const cut=u+(u>=axis(site)?1:0);
          const parts=[new Set(),new Set()];
          let market=-1,split=false;
          for (const i of area) {
            const side=Number(axis(i)>=cut);
            parts[side].add(i);
            if (square.has(i)) {
              if (market>=0 && market!==side) split=true;
              market=side;
            }
          }
          const smaller=Math.min(parts[0].size,parts[1].size);
          if (split || smaller<32) continue;
          cuts.push({parts,score:count*Math.sqrt(smaller)*(0.45+rng.f())});
        }
      }
      cuts.sort((a,b)=>b.score-a.score);
      const choice=cuts.find(c=>c.parts.every(connected));
      if (!choice) continue;
      wards[k--]=choice.parts[0];
      wards.push(choice.parts[1]);
    }
    return wards.sort((a,b)=>Number(b.has(site))-Number(a.has(site)) || b.size-a.size);
  }

  function survey(site,city,rng,extension) {
    const open=(x,y)=>ctx.buildable(x,y)||extension?.reserved.has(y*w+x);
    const [x,y]=point(site);
    trace.indicator('x',x);
    trace.indicator('y',y);
    if (trace.selected) trace.mark('point',{x,y});
    const center=ctx.tile(x,y);
    if (center.kind!=='ground' || center.region<0 || !open(x,y)) return trace.reject('Site unavailable');
    const {tier,region}=center;
    // Survey one connected block. The terrace grammar can extend this
    // settlement through a supported flight to a new block.
    const target=Math.round(ctx.towns.townSize*(city ? 310+740*rng.f()**1.5 : 76+191*rng.f()**1.5));
    const radius=Math.ceil(1.15*Math.sqrt(target));
    const horizontal=rng.chance(0.5), major=horizontal ? 1 : w, minor=horizontal ? w : 1;
    const stretch=rng.int(0,2);
    const inside=city && cityLimits(x,y,target,horizontal,rng);
    const cells=new Set([site]), seen=new Set([site]), waterfront=new Set();
    const queue=[[site]];
    for (let d=0;d<queue.length && (city || (d<radius*3 && cells.size<target));d++) {
      if (!queue[d]) continue;
      for (const i of queue[d]) {
        for (const step of steps) {
          const j=i+step;
          if (seen.has(j)) continue;
          seen.add(j);
          const [u,v]=point(j);
          if (u<=0 || v<=0 || u>=w-1 || v>=h-1 || !open(u,v)) continue;
          const p=ctx.tile(u,v);
          if (p.kind==='sea'||p.kind==='water') waterfront.add(i);
          if (p.kind!=='ground'||p.tier!==tier||(!city && extension?.host.kind!=='city' && p.region!==region)) continue;
          if (city && !inside(u,v)) continue;
          const cost=city ? d+1 : d+3+(Math.abs(step)===minor ? stretch : 0)+rng.int(0,2);
          if (cost>radius*3) continue;
          cells.add(j);
          (queue[cost] ||= []).push(j);
        }
      }
    }
    // A tile that cannot participate in any two-by-two lot is a
    // tendril. Keep the connected blocks around the market.
    if (city) {
      const keep=new Set();
      for (const i of cells) if (cells.has(i+1) && cells.has(i+w) && cells.has(i+w+1))
        for (const j of [i,i+1,i+w,i+w+1]) keep.add(j);
      if (!keep.has(site)) return;
      cells.clear();
      cells.add(site);
      for (const i of cells) for (const d of steps) if (keep.has(i+d)) cells.add(i+d);
      for (const i of waterfront) if (!cells.has(i)) waterfront.delete(i);
    }
    const room=Math.min(1,cells.size/target);
    trace.output('cells',cells);
    if (cells.size<(city ? 125 : 38)) return trace.reject('Terrace too small');
    const draft={site,x,y,tier,region,sub:center.sub,cells,waterfront,radius,major,minor,city,room};
    draft.extension=extension;
    draft.style=extension ? {...extension.host.style,families:{...extension.host.style.families}} :
      trace.value('local-style',()=>design.profile(ctx,draft));
    return draft;
  }

  // A row of lots can close the only way around a cliff or bank.
  // Add lots in proposal order. Every dry side exposed by a new lot
  // must still have a way around it to the street, including half tiles.
  function keepPassages(buildings,placed,tier) {
    const built=new Set();
    function ground(i) {
      if (built.has(i)) return 0;
      const t=ctx.tile(i%w,Math.floor(i/w));
      return t.groundTier===tier ? t.groundMask : 0;
    }
    function fits(b) {
      const lot=[],rim=new Set();
      for (const p of [b,b.wing]) if (p) {
        for (let v=p.y;v<p.y+p.h;v++) for (let u=p.x;u<p.x+p.w;u++) {
          lot.push(v*w+u);
          built.add(v*w+u);
        }
      }
      for (const i of lot) for (let k=0;k<4;k++) {
        const j=i+steps[k];
        if (ground(j)&(1<<(k^2))) rim.add(j);
      }
      const [x,y]=b.road,seen=new Set([y*w+x]);
      for (const i of seen) {
        rim.delete(i);
        if (!rim.size) return true;
        const mask=ground(i);
        for (let k=0;k<4;k++) if (mask & (1<<k)) {
          const j=i+steps[k];
          // A detour across town is not a local passage.
          if (seen.has(j) || Math.abs(j%w-x)>10 || Math.abs(Math.floor(j/w)-y)>10) continue;
          if (ground(j)&(1<<(k^2))) seen.add(j);
        }
      }
      for (const i of lot) built.delete(i);
      return false;
    }
    return buildings.filter(b=>{
      if (fits(b)) return true;
      if (b.wing) {
        delete b.wing;
        if (fits(b)) return true;
      }
      placed[b.district]--;
      return false;
    });
  }

  function layout(draft,role,routes,rng) {
    return trace.run('layout',()=>{
      trace.indicator('role',role);
      trace.indicator('x',draft.x);
      trace.indicator('y',draft.y);
      trace.indicator('routes',routes.length);
      return tryLayout(draft,role,routes,rng);
    });
  }
  function tryLayout(draft,role,routes,rng) {
    const {site,x,y,tier,region,waterfront,radius,major,minor,city}=draft;
    // Keep an unmodified site for a local retry if the graph rewrite
    // does not fit. A diagonal deck can use part of the old shoreline.
    const cells=new Set(draft.cells);
    for (const i of cells) if (!ctx.free(...point(i)) && !draft.extension?.reserved.has(i)) cells.delete(i);
    for (const {o} of routes) {
      for (const [u,v] of o.tiles) {
        if (!ctx.free(u,v)) return trace.reject('Route occupied');
        cells.delete(v*w+u);
      }
      for (const p of o.clearance) if (!ctx.free(...p)) return trace.reject('Approach occupied');
    }
    if (!cells.has(site)) return trace.reject('Centre occupied');
    if (cells.size!==draft.cells.size) {
      const connected=new Set([site]);
      for (const i of connected) for (const d of steps) if (cells.has(i+d)) connected.add(i+d);
      for (const i of cells) if (!connected.has(i)) cells.delete(i);
      if (cells.size<(city ? 125 : 38)) return trace.reject('Disconnected lots');
    }

    // A retry starts with the surveyed local tendencies and a fresh plan.
    if(!draft.extension) {
      const dice=TD.Rng(Math.floor(TD.hash2(x,y,seed+9413)*4294967296));
      const local=trace.value('character',()=>town.character(ctx,draft,role,dice));
      draft={...draft,style:{...draft.style,...local}};
    }
    const {style}=draft;
    const {plan}=style;
    const {green}=plan;
    const square=new Set([site]);
    trace.run('square',()=>{
      const halfX=city ? rng.int(1,2) : rng.int(0,1), halfY=city ? (green?2:1) : rng.int(0,1);
      for (const i of square) for (const step of steps) {
        const j=i+step;
        if (cells.has(j) && Math.abs(j%w-x)<=halfX && Math.abs(Math.floor(j/w)-y)<=halfY) square.add(j);
      }
      trace.output('square',square);
    });
    const exits=new Set();
    const {streets,main,link:connect}=trace.run('streets',()=>{
      const roads=town.streets(ctx,draft,cells,square,exits,rng);
      trace.output('streets',roads.streets);
      return roads;
    });
    const key=([u,v])=>v*w+u;
    for (const {o,port} of routes) {
      const landing=key(o.ports[port]);
      if (!connect(landing)) return trace.reject('Unreachable landing');
      exits.add(landing);
      for (const p of o.clearance) if (cells.has(key(p))) connect(key(p));
    }
    if (draft.extension) for(const p of draft.extension.o.clearance)
      if (cells.has(key(p)) && !connect(key(p))) return trace.reject('Blocked terrace approach');
    if (role!=='Port' && waterfront.size && rng.chance(city ? 0.9 : 0.6)) {
      const quay=rng.pick([...waterfront]);
      if (connect(quay)) exits.add(quay);
    }

    // Record a proof of access from the market along full street tiles.
    const paths=[];
    if (routes.length) {
      const parent=new Map([[site,null]]);
      for (const i of parent.keys()) for (const d of steps)
        if (streets.has(i+d) && !parent.has(i+d)) parent.set(i+d,i);
      for (const {o,port} of routes) {
        const landing=key(o.ports[port]),path=[];
        if (!parent.has(landing)) return trace.reject('No route to market');
        for (let i=landing;i!==null;i=parent.get(i)) path.push(point(i));
        paths.push({port,path:path.reverse()});
      }
    }

    // Keep room for rear yards while leaving distant, unserved land
    // beyond a bend or a cliff with its surrounding biome.
    if (city) {
      const served=new Set(streets);
      let front=[...streets];
      const reach=rng.int(4,6);
      for (let n=0;n<reach;n++) {
        const next=[];
        for (const i of front) for (const d of steps) if (cells.has(i+d) && !served.has(i+d)) {
          served.add(i+d);
          next.push(i+d);
        }
        front=next;
      }
      for (const i of cells) if (!served.has(i)) cells.delete(i);
    }
    const wards=trace.value('wards',()=>city ? cityWards(cells,streets,square,site,rng) : [cells]);
    if (city && wards.length<2) return trace.reject('Too few wards');
    const zone=typeof module!=='undefined' ? require('./settlement-grammar.js') : settlementGrammar;
    const owners=new Map();
    const quays=routes.filter(q=>q.o.kind==='dock').map(q=>key(q.o.ports[0]));
    const {kinds,frontage}=zone({Grammar:ctx.world.Grammar,trace,city,wards,owners,waterfront,quays,site,w,rng,
      style,districtsCatalog,main,square});

    // An angled avenue may cut across several blocks. Keep both halves
    // of every join, and retain full street tiles at intersections.
    const angles=new Map();
    if (city && rng.chance(plan.diagonal)) {
      const diagonal=rng.chance(0.5) ? 1 : -1;
      for (const sign of [-1,1]) {
        if (!rng.chance(0.84)) continue;
        const dx=sign*diagonal,dy=sign*w;
        const path=[];
        for (let i=site;cells.has(i+dx) && cells.has(i+dy) && cells.has(i+dx+dy);i+=dx+dy) path.push(i);
        if (path.length<5) continue;
        for (const i of path) {
          const join=(j,mask)=>{
            if (!streets.has(j)) angles.set(j,mask);
            streets.add(j);
          };
          join(i+dx,(dx>0?8:2)|(dy>0?4:1));
          join(i+dy,(dx>0?2:8)|(dy>0?1:4));
          streets.add(i+dx+dy);
        }
        exits.add(path.at(-1)+dx+dy);
      }
    }

    // Reserve frontage independently of anchor placement. A building
    // cannot straddle a ward or a cliff.

    const blocked=new Set(streets);
    if (city) for (const i of cells) {
      // Leave space for the city's bevels along angled block edges.
      if ((!cells.has(i-1) || !cells.has(i+1)) && (!cells.has(i-w) || !cells.has(i+w))) blocked.add(i);
    }
    // Give civic buildings first choice of the square and trade routes.
    // Grow each block along its street, leaving quieter lanes for homes.
    const rank=i=>square.has(i)?0:main.has(i)?1:2;
    const fronts=rng.shuffle([...streets].filter(i=>!angles.has(i))).sort((a,b)=>rank(a)-rank(b));
    const placed=kinds.map(()=>0);
    let buildings=trace.value('estates',()=>design.estates(ctx,draft,{fronts,owners,kinds,blocked,square,main,placed}));
    buildings=buildings.slice();
    trace.run('lots',()=>{
      for (const front of fronts) {
        const turn=rng.int(0,3);
        for (let k=0;k<4;k++) {
          const dir=(k+turn)%4, step=steps[dir], anchor=front+step;
          if (blocked.has(anchor)||!cells.has(anchor)) continue;
          const district=owners.get(anchor);
          frontage(anchor,front,district,use=>{
            const [dx,dy]=point(anchor);
            const along=dir%2 ? w : 1;
            const {width:baseWidth,depth:baseDepth}=design.family(ctx,draft,use);
            const ideal=baseWidth+(rng.chance(.26)?rng.pick([-1,1]):0);
            const deep=baseDepth+(rng.chance(.32)?rng.pick([-1,1]):0);
            // Enumerate the free rectangles containing this anchor. A bigger
            // parcel can win when there is room along a shared building line.
            const fits=[];
            for (let depth=2;depth<=Math.max(2,deep+1);depth++) {
              const clear=a=>{
                for(let b=0;b<depth;b++) {
                  const j=anchor+a*along+b*step;
                  if(owners.get(j)!==district || blocked.has(j)) return false;
                }
                return true;
              };
              if(!clear(0)) break;
              let l=0,r=0;
              while(clear(-l-1)) l++;
              while(clear(r+1)) r++;
              for(let breadth=2;breadth<=Math.min(l+r+1,ideal+1);breadth++) {
                for(let n=Math.max(0,breadth-r-1);n<=Math.min(l,breadth-1);n++) {
                  const corner=anchor-n*along;
                  let served=0;
                  for(let j=0;j<breadth;j++) if(streets.has(corner+j*along-step)) served++;
                  const score=1.2*served/breadth-.33*Math.abs(n-(breadth-1)/2)-
                    Math.abs(ideal-breadth)-.9*Math.abs(deep-depth)+rng.f()*1.3;
                  fits.push({corner,breadth,depth,score});
                }
              }
            }
            if(fits.length) {
              const {corner,breadth,depth}=fits.reduce((a,b)=>a.score>b.score?a:b);
              const lot=[];
              for(let a=0;a<breadth;a++) for(let b=0;b<depth;b++) lot.push(corner+a*along+b*step);
              const large=baseWidth>=4;
              const [u,v]=point(corner+Math.min(0,step*(depth-1)));
              buildings.push({x:u,y:v,w:dir%2 ? depth : breadth,h:dir%2 ? breadth : depth,
                anchor:[dx,dy],road:point(front),kind:use,district});
              // A rear wing shares a wall with the original lot. Keep it
              // within the same district and preserve every street and yard.
              if (breadth>2 && rng.chance(large ? 0.75 : 0.3)) {
                const size=rng.int(1,breadth-1),len=rng.int(1,2);
                const base=corner+step*depth+(rng.chance(0.5)?0:breadth-size)*along;
                const wing=[];
                for (let a=0;a<size;a++) for (let b=0;b<len;b++) wing.push(base+along*a+step*b);
                if (wing.every(j=>owners.get(j)===district && !blocked.has(j))) {
                  const [x,y]=point(base+Math.min(0,step*(len-1)));
                  buildings.at(-1).wing={x,y,w:dir%2?len:size,h:dir%2?size:len};
                  lot.push(...wing);
                }
              }
              placed[district]++;
              const yard=rng.chance((city ? .31 : .73)*style.spacing/Math.max(.25,ctx.towns.townDensity));
              for (const i of lot) {
                blocked.add(i);
                if (yard) for (const d of steps) blocked.add(i+d);
              }
              return true;
            }
            return false;
          });
        }
      }
      trace.output('buildings',buildings);
    });
    buildings=trace.value('passages',()=>keepPassages(buildings,placed,tier));
    if (buildings.length<(city ? 6 : 2) || (city && placed.filter(Boolean).length<2)) return trace.reject('Too few buildings');
    buildings=trace.value('architecture',()=>buildings.map(b=>design.shape(ctx,draft,b)));
    // Continue paving along an occupied frontage where the land is free.
    // The setback stays unpaved and the approach runs through the yard.
    trace.run('frontages',()=>{
      const privateLand=new Set();
      for (const b of buildings) {
        for (const [u,v] of b.footprint) privateLand.add(v*w+u);
        for(const p of b.setback||[]) privateLand.add(key(p));
      }
      for (const b of buildings) {
        const a=key(b.road),dir=b.anchor[0]===b.road[0]?1:w;
        if (TD.hash2(...b.road,seed+7427)>draft.style.alignment) continue;
        for (const sign of [-1,1]) for(let i=a+dir*sign;cells.has(i) && !privateLand.has(i);i+=dir*sign) {
          if (dir===1 ? i%w<b.x || i%w>=b.x+b.w :
              Math.floor(i/w)<b.y || Math.floor(i/w)>=b.y+b.h) break;
          streets.add(i);
          angles.delete(i);
        }
      }
      trace.output('streets',streets);
    });
    buildings=trace.value('entrances',()=>design.entrances(ctx,buildings,cells,streets,angles));
    // Absorb unbuilt fragments into a neighbouring occupied district.
    for (let k=0;k<kinds.length;k++) if (!placed[k]) {
      const borders=new Map();
      for (const [i,id] of owners) if (id===k) for (const step of steps) {
        const other=owners.get(i+step);
        if (placed[other]) borders.set(other,(borders.get(other)||0)+1);
      }
      if (!borders.size) return trace.reject('Ward isolated');
      const target=[...borders].sort((a,b)=>b[1]-a[1])[0][0];
      for (const [i,id] of owners) if (id===k) owners.set(i,target);
      // The public market is still active when its entire block is
      // paved. Keep it with the occupied ward that inherits the square.
      if (city && k===0) kinds[target]='market';
    }
    const stem=rng.pick(stems)+rng.pick(suffixes);
    let name=stem;
    for (let n=2;occupiedNames.has(name);n++) name=stem+' '+n;
    const districts=[], ids=[], used=new Set();
    kinds.forEach((kind,k)=>{
      if (!placed[k]) return;
      const names=districtsCatalog[kind];
      const pool=city && names.filter(n=>!used.has(n));
      const base=city ? rng.pick(pool.length ? pool : names) : name;
      let label=base;
      for (let n=2;used.has(label);n++) label=base+' '+n;
      used.add(label);
      ids[k]=districts.length;
      districts.push({kind,name:label,tier,tiles:[]});
    });
    for (const b of buildings) b.district=ids[b.district];
    const tiles=[];
    for (const [i,id] of owners) {
      const p=point(i);
      tiles.push(p);
      districts[ids[id]].tiles.push(p);
    }
    const obj={kind:city ? 'city' : 'village',name,x,y,region,tier,tiles,districts,style:draft.style,
      main:[...main].map(point),streets:[...streets].map(point),streetMasks:angles.size ? [...streets].map(i=>angles.get(i) ?? 15) : undefined,
      square:[...square].map(point),exits:[...exits].map(point),buildings};
    if (city) Object.assign(obj,{role,routes:paths});
    if (!draft.extension) occupiedNames.add(name);
    trace.output('settlement',obj);
    return obj;
  }

  function terraces(start) {
    const grow=typeof module!=='undefined'?require('./terraces.js'):extendTerraces;
    const settlements=ctx.objects.slice(start).filter(o=>o.buildings);
    trace.run('terraces',()=>grow(ctx,settlements,(host,o,port,rng)=>{
      const [x,y]=o.ports[1-port];
      const reserved=new Set(o.id==null?[]:o.clearance.map(([u,v])=>v*w+u));
      const draft=trace.run('survey',()=>survey(y*w+x,false,rng,{host,o,reserved}));
      if (!draft || host.kind==='village' && draft.region!==host.region) return;
      return layout(draft,'Terrace',[],rng);
    }));
  }

  // Poisson arrivals scale with native area. Separate streams prevent
  // village controls from changing cities. Ineligible sites are skipped.
  trace.sequence([
    {id:'cities',when:()=>options.cities,reason:'Cities disabled',run:()=>populate(true)},
    {id:'villages',when:()=>options.villages,reason:'Villages disabled',run:()=>populate(false)},
    {id:'condition',run:()=>{
      for(const o of ctx.objects) if(o.buildings)
        trace.run('settlement',()=>town.condition(ctx,o));
    }}
  ],ctx,ctx.showObjects);
  function populate(city) {
    const start=ctx.objects.length;
    const rate=(city ? options.cities : options.villages) ?? 1;
    trace.indicator('likelihood',rate);
    const tag=city ? 3001 : 3007,sites=[];
    const rng=TD.Rng(seed^tag);
    const interval=()=>-Math.log1p(-rng.f())*(city ? 6500 : 1700)/rate;
    for (let next=interval();next<w*h;next+=interval()) {
      const i=Math.floor(next);
      if (i%w<=0 || i%w>=w-1 || i<w || i>=w*(h-1)) continue;
      const random=TD.Rng(Math.floor(TD.hash2(i,seed,tag)*4294967296));
      const draft=trace.run('survey',()=>survey(i,city,random));
      if (!draft) continue;
      const {x,y,region,sub,room,waterfront}=draft;
      if (city && ctx.world.graph.node(i)) continue;
      const accepted=ctx.world.offer({
        id:city ? i : undefined,type:city?'city-site':'village-site',x,y,region,sub,
        traits:{room,waterfront:waterfront.size},roll:random.f(),
        weights(n,host,nearby) {
          const appeal=({meadow:1,coast:1,forest:0.87,hills:0.89,peak:0.56,marsh:0.67,desert:0.75})[host.kind] ?? 0.8;
          let chance=(0.42+0.58*n.room)*appeal+(n.waterfront ? 0.15 : 0);
          for (const {site,distance} of nearby) {
            if (site.type==='village') chance*=Math.min(1,(distance/21)**2);
            if (site.type==='city') chance*=distance<17 ? 0.65 : 1.15;
          }
          chance=Math.min(1,chance);
          const preference=ctx.bias?.(x,y,'settlements')??1;
          return {[city?'site':'village']:chance*preference,Leave:1-chance};
        },
        fit:city ? null : ()=>layout(draft,null,[],random)
      });
      if (city && accepted) sites.push({...draft,random});
    }
    if (!city) {
      terraces(start);
      const villages=ctx.objects.slice(start).filter(o=>o.kind==='village');
      trace.indicator('placed',villages.length);
      trace.snapshot('villages',()=>villages);
      return;
    }
    const plan=typeof module!=='undefined' ? require('./city-grammar.js') : planCities;
    const placed=trace.run('grammar',()=>{
      const count=plan(ctx,sites,layout);
      ctx.showObjects();
      return count;
    });
    terraces(start);
    trace.run('fit-edges',()=>{
      fitCityEdges(ctx);
      trace.output('objects',ctx.objects);
      ctx.showObjects();
    });
    trace.indicator('placed',placed);
    trace.snapshot('cities',()=>ctx.objects.slice(start).filter(o=>o.kind==='city'));
  }
}

// The building plan uses full squares. Fit only its unbuilt boundary to
// the dry triangles before a village or landmark can occupy the edge.
function fitCityEdges(ctx) {
  const {width:w,height:h,tile,objects,TD,seed}=ctx;
  const steps=[-w,1,w,-1],key=([x,y])=>y*w+x;
  const occupied=new Set();
  // Decks can overhang the shore. Keep the land underneath them.
  for (const o of objects) if (o.kind!=='bridge' && o.kind!=='dock')
    for (const p of o.tiles) occupied.add(key(p));

  for (const city of objects) if (city.kind==='city') {
    for(const tier of new Set(city.districts.map(d=>d.tier??city.tier))) fit(city,tier);
  }
  function fit(city,tier) {
    const core=new Map(),halo=new Map(),queue=[];
    function claim(i,ward,mask) {
      (city.districts[ward].yards ||= []).push([i%w,Math.floor(i/w),mask]);
      occupied.add(i);
      ctx.yards.add(i);
    }
    city.districts.forEach((ward,k)=>{
      if ((ward.tier??city.tier)===tier) for (const p of ward.tiles) core.set(key(p),k);
    });
    function ground(i) {
      if (i<0 || i>=w*h) return 0;
      const t=tile(i%w,Math.floor(i/w));
      return t.groundTier===tier ? t.groundMask : 0;
    }
    function adjacent(i,k) {
      if ((k===1 && i%w===w-1) || (k===3 && i%w===0)) return -1;
      return i+steps[k];
    }
    function offer(i,k,d) {
      const j=adjacent(i,k);
      if (core.has(j)) return 15;
      const mask=ground(j);
      if (!(mask & (1<<(k^2)))) return 0;
      if (!halo.has(j) && !occupied.has(j) && d<=5) {
        const cell={i:j,mask,d,links:[],bank:mask!==15,ward:core.get(i)};
        halo.set(j,cell);
        queue.push(cell);
      }
      return mask;
    }
    for (const i of core.keys()) for (let k=0;k<4;k++) offer(i,k,1);

    // Minimize the shared border with open land, balanced against
    // taking extra area. A wall or water edge is already a boundary.
    // More distant tiles become progressively less attractive.
    const source={links:[]},outside={links:[]};
    function link(a,b,cost,reverse=0) {
      const ab={to:b,left:cost},ba={to:a,left:reverse};
      ab.back=ba; ba.back=ab;
      a.links.push(ab); b.links.push(ba);
    }
    const scale=7+Math.floor(TD.hash2(city.x,city.y,seed+3137)*7);
    for (const p of queue) {
      let border=0,open=0;
      for (let k=0;k<4;k++) if (p.mask & (1<<k)) {
        const j=adjacent(p.i,k);
        if (core.has(j)) {border++;continue;}
        if (!offer(p.i,k,p.d+1)) {
          p.bank=true;
          continue;
        }
        const q=halo.get(j);
        if (!q) open++;
        else if (p.i<j) link(p,q,100,100);
      }
      p.open=open>0;
      if (border) link(source,p,100*border+(p.bank ? 16 : 0));
      link(p,outside,100*open+scale*p.d*p.d);
    }

    // Augment until the remaining source side is the minimum cut.
    // This is a local graph around the perimeter, independent of map size.
    let pass=0;
    for (;;) {
      const wave=[source];
      source.pass=++pass;
      for (const p of wave) {
        for (const e of p.links) if (e.left && e.to.pass!==pass) {
          e.to.pass=pass;
          e.to.via=e;
          wave.push(e.to);
        }
        if (outside.pass===pass) break;
      }
      if (outside.pass!==pass) break;
      let amount=Infinity;
      for (let p=outside;p!==source;p=p.via.back.to) amount=Math.min(amount,p.via.left);
      for (let p=outside;p!==source;p=p.via.back.to) {
        p.via.left-=amount;
        p.via.back.left+=amount;
      }
    }

    // A shorter border can seal off the back of a pocket. Rejoin small
    // enclosed remnants, with diminishing odds for larger tracts.
    for (const root of queue) if (root.pass!==pass && !root.checked) {
      const part=[root];
      root.checked=true;
      let open=false,area=0;
      for (const p of part) {
        open ||= p.open;
        for (let bits=p.mask;bits;bits&=bits-1) area+=0.25;
        for (const {to:q} of p.links) if (q.i!==undefined && q.pass!==pass && !q.checked) {
          q.checked=true;
          part.push(q);
        }
      }
      if (!open && TD.hash2(root.i,city.id,seed+3139)<Math.exp(1-area/16))
        for (const p of part) p.pass=pass;
    }

    // Keep an ordinary city corner on open ground. Only take components
    // that actually meet terrain, then extend the bordering wards through
    // shared dry sides so every new yard stays attached to its district.
    for (const root of queue) if (root.pass===pass && !root.seen) {
      const part=[root],wave=[];
      root.seen=true;
      let touchesBank=false;
      for (const p of part) {
        touchesBank ||= p.bank;
        if (p.ward!=null) wave.push(p);
        for (const {to:q} of p.links) if (q!==source && q.pass===pass && !q.seen) {
          q.seen=true;
          part.push(q);
        }
      }
      if (!touchesBank) continue;
      for (const p of wave) {
        p.taken=true;
        claim(p.i,p.ward,p.mask);
        for (const {to:q} of p.links) if (q!==source && q.pass===pass && q.ward==null) {
          q.ward=p.ward;
          wave.push(q);
        }
      }
    }

    // Join turns on the vacant side. Cutting the occupied side instead
    // breaks a diagonal at every street end or district boundary.
    function owner(i,side) {
      if (core.has(i)) return core.get(i);
      const p=halo.get(i);
      if (p?.taken && (p.mask & (1<<side))) return p.ward;
    }
    function corner(i) {
      const sides=steps.map((_,k)=>owner(adjacent(i,k),k^2));
      let mask=0;
      for (let k=0;k<4;k++) if (sides[k]!=null) mask|=1<<k;
      const k=[3,6,12,9].indexOf(mask);
      if (k<0) return;
      const l=(k+1)%4;
      const joint=i+steps[k]+steps[l];
      // Require a solid elbow, never join two blocks across a gap.
      const inside=owner(joint,k^2);
      if (inside==null || owner(joint,l^2)==null) return;
      return {ward:sides[k]===inside ? sides[k] : sides[l],mask,k,l};
    }
    // A two-tile offset needs a full square between two diagonal halves.
    // Plan all such squares together so the change cannot spread.
    const offsets=[];
    for (const p of queue) {
      if (p.taken || p.mask!==15) continue;
      const c=corner(p.i);
      if (!c) continue;
      function leg(k,l) {
        const next=halo.get(p.i-steps[l]);
        if (next?.mask!==15 || next.taken) return 0;
        const side=p.i+steps[k]-steps[l];
        if (!core.has(side)) return 0;
        return core.has(side-steps[l]) ? 3 : 2;
      }
      if (Math.min(leg(c.k,c.l),leg(c.l,c.k))===2) offsets.push([p,c.ward]);
    }
    for (const [p,ward] of offsets) {
      p.taken=true;
      p.ward=ward;
      claim(p.i,ward,15);
    }
    for (const p of queue) if (!p.taken && p.mask===15) {
      const c=corner(p.i);
      if (c) claim(p.i,c.ward,c.mask);
    }
  }
}
if (typeof module!=='undefined') module.exports=Object.assign(placeSettlements,{fitCityEdges});
