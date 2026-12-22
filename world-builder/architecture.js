'use strict';

const Architecture=(()=>{
  const node=typeof module!=='undefined';
  const engine=node ? require('./gen.js') : TD;
  const plans=node ? require('./town-plans.js') : TownPlans;
  const draw=(seed,x,y)=>engine.Rng(Math.floor(engine.hash2(x,y,seed)*4294967296));
  const vary=(value,rng)=>rng.chance(.12) ? rng.f() : .75*value+.25*rng.f();

  // Share the regional tendency between settlements, but sample a local
  // preference and a family of designs for each trade separately.
  function profile(ctx,draft) {
    const {x,y,region,city}=draft;
    const {seed,map}=ctx;
    const rng=draw(seed+7411,x,y),r=draw(seed+7412,region,0);
    const kind=map.regions[region].kind;
    const rough=ctx.hilliness*(ctx.regionSettings?.[kind]?.settings?.hilliness ??
      engine.regionTypes[kind]?.settings.hilliness ?? 1);
    const relief=({peak:1.9,hills:1.55,highland:1.6,marsh:.5,meadow:.55,coast:.75})[kind] ?? 1;
    const regional=vary(1-Math.exp(-.4*rough*relief),r);
    const climb=vary(regional,rng);
    return {regional,climb,connect:vary(.52+.4*climb,rng),
      setback:vary(city ? .24 : .5,rng),alignment:vary(.79,rng),
      rise:vary(city ? .53 : .23,rng),families:{}};
  }

  // A local building family inherits construction preferences from the
  // settlement. The use identifies a shared stream, never a blueprint.
  function family(ctx,draft,kind) {
    const {style}=draft;
    if(style.families[kind]) return style.families[kind];
    const salt=[...kind].reduce((n,c)=>Math.imul(n,31)+c.charCodeAt(0),ctx.seed);
    const rng=draw(salt,draft.x,draft.y);
    const {materials:m}=style;
    const aspect=Math.exp((rng.f()-.5)*1.5);
    const span=2+2.6*rng.f()*(.65+.65*style.spacing);
    return style.families[kind]={
      width:Math.max(2,Math.round(span*Math.sqrt(aspect))),
      depth:Math.max(2,Math.round(span/Math.sqrt(aspect))),
      roof:rng.chance(.65)?style.roof:plans.roofColours(m,rng),
      rise:Math.min(.94,vary(style.rise,rng)),
      symmetry:vary(style.symmetry,rng),articulation:vary(style.articulation,rng),
      pitch:vary(m.pitch,rng),hip:vary(style.hip,rng),
      ornament:vary(m.ornament,rng),glazing:vary(style.glazing,rng)
    };
  }

  function details(model,area,rng) {
    const pitch=vary(model.pitch,rng),ornament=vary(model.ornament,rng);
    return {
      pitch,hip:vary(model.hip,rng),glazing:vary(model.glazing,rng),
      parapet:rng.chance((1-pitch)**3),
      dormer:rng.chance(pitch*ornament),
      lantern:rng.chance(ornament**2*area/(area+8)),
      chimney:rng.chance(pitch**2*.65),
      awning:rng.chance((1-pitch)*ornament*.7)
    };
  }
  // Cover a plan by a large roof and successively smaller wings.
  // This keeps ridges and towers over actual rooms, including on an L.
  function roofs(footprint) {
    const cells=new Set(footprint.map(([x,y])=>x+','+y)),parts=[];
    while(cells.size) {
      let best;
      for(const [x,y] of footprint) {
        let w=Infinity;
        for(let h=1;cells.has(x+','+(y+h-1));h++) {
          let n=1;
          while(n<w && cells.has((x+n)+','+(y+h-1))) n++;
          w=n;
          const score=w*h+Math.min(w,h)*.6;
          if(!best || score>best.score) best={x,y,w,h,score};
        }
      }
      const {x,y,w,h}=best;
      parts.push({x,y,w,h});
      for(let u=x;u<x+w;u++) for(let v=y;v<y+h;v++) cells.delete(u+','+v);
    }
    return parts;
  }

  // Subtract bays from the actual lot. A recess may repeat on either
  // axis, in all four quarters or on just one side. Reject pinched
  // corners and disconnected rooms before committing the rewrite.
  function recess(cells,w,h,anchor,model,rng) {
    const across=rng.chance(.5);
    const span=across?w:h,depth=across?h:w;
    const length=rng.int(1,Math.max(1,Math.floor(span*.63)));
    const into=rng.int(1,Math.max(1,Math.floor(depth*.64)));
    const start=rng.chance(.65)?rng.pick([0,span-length]):rng.int(0,span-length);
    const reverse=rng.chance(.5),mirror=rng.chance(model.symmetry);
    const repeat=mirror && rng.chance(model.symmetry);
    const left=new Set(cells);
    for(let i=start;i<start+length;i++) for(let t=0;t<into;t++){
      const j=reverse?depth-t-1:t;
      for(const u of mirror?[i,span-1-i]:[i]) for(const v of repeat?[j,depth-1-j]:[j])
        left.delete(across?v*w+u:u*w+v);
    }
    if(left.size===cells.length || left.size<Math.max(3,.54*w*h) || !left.has(anchor)) return;
    const connected=new Set([anchor]);
    for(const i of connected) {
      const x=i%w,y=Math.floor(i/w);
      for(const j of [i-w,i+w,x?i-1:-1,x<w-1?i+1:-1]) if(left.has(j)) connected.add(j);
      if(x+1<w && y+1<h && left.has(i+w+1) && !left.has(i+1) && !left.has(i+w)) return;
      if(x && y+1<h && left.has(i+w-1) && !left.has(i-1) && !left.has(i+w)) return;
    }
    if(connected.size!==left.size) return;
    return [...left];
  }

  // Bid on intact blocks before shops and houses subdivide the street.
  // A proposal owns both a street connection and one contiguous parcel.
  function estates(ctx,draft,{fronts,owners,kinds,blocked,square,main,placed}) {
    const {steps,world:{Grammar},width:w}=ctx,{city,style}=draft;
    const rng=draw(ctx.seed+7475,draft.x,draft.y);
    const bids=[],lots=[];
    for(const front of fronts) {
      const door=front-w,district=owners.get(door);
      if(district==null) continue;
      const free=i=>owners.get(i)===district && !blocked.has(i);
      let left=Infinity,right=Infinity,best;
      for(let d=1;;d++) {
        const i=front-d*w;
        if(!free(i)) break;
        let l=0,r=0;
        while(l<left && free(i-l-1)) l++;
        while(r<right && free(i+r+1)) r++;
        left=l;right=r;
        const span=1+l+r;
        if(span<5 || l<1 || r<1) break;
        if(d<4) continue;
        const breadth=Math.min(span,d+rng.int(1,4));
        const score=Math.min(breadth,d)*Math.sqrt(breadth*d)/(1+.3*Math.abs(d-breadth))*(.6+rng.f());
        if(!best || score>best.score) {
          const off=Math.max(breadth-r-1,Math.min(l,Math.floor(breadth/2)));
          best={x:door%w-off,y:Math.floor(front/w)-d,w:breadth,h:d,score};
        }
      }
      if(!best) continue;
      const {x,y,w:width,h}=best,ward=kinds[district];
      const priority=(square.has(front)?2:main.has(front)?1.4:1)*Math.sqrt(width*h/24);
      bids.push({id:front,type:'block',x,y,w:width,h,district,ward,priority,
        anchor:[door%w,Math.floor(door/w)],road:[front%w,Math.floor(front/w)]});
    }
    bids.sort((a,b)=>b.priority-a.priority);
    const graph=Grammar.create({nodes:bids});
    function plot(n) {
      const cells=[];
      for(let y=n.y;y<n.y+n.h;y++) for(let x=n.x;x<n.x+n.w;x++) cells.push(y*w+x);
      return cells;
    }
    const rules=Object.entries(plans.catalog.estates).map(([kind,t])=>({
      id:kind,at:'block',
      weight(_,n) {
        if(plot(n).some(i=>blocked.has(i))) return 0;
        const terrain=1+t.relief*style.regional;
        return t.weight*(city?1:.06)*terrain*n.priority*(t.wards[n.ward]??1)/(1+lots.length)**2;
      },
      replace:(_,n)=>({nodes:[{...n,type:'estate',kind}]}),
      commit(_,n) {
        const {id,type,ward,priority,...lot}=n;
        for(const i of plot(n)) blocked.add(i);
        family(ctx,draft,kind);
        lots.push({...lot,kind,estate:true});
        placed[n.district]++;
      }
    }));
    rules.push({id:'Subdivide',at:'block',replace:(_,n)=>({nodes:[{...n,type:'ordinary'}]})});
    Grammar.rewrite(graph,rules,{steps,random:rng.f,singleDraw:true});
    steps.indicator('parcels',lots.length);
    return lots;
  }

  // Grow connected ranges by splitting the actual site. Both sides of a
  // division retain enough depth for rooms and a shared internal doorway.
  function estate(ctx,draft,b,rng,model) {
    const {steps,world:{Grammar}}=ctx;
    const spec=plans.catalog.estates[b.kind];
    const g=Grammar.create({nodes:[{id:'root',type:'range',x:b.x,y:b.y,w:b.w,h:b.h}]});
    const divisions=[];
    Grammar.rewrite(g,[
      {id:'Divide',at:'range',match(_,n) {
        const choices=[];
        for(const axis of ['w','h']) for(let a=2;a<=n[axis]-2;a++) {
          if(axis==='w' && [b.anchor[0],b.anchor[0]+1].includes(n.x+a) && n.y+n.h===b.y+b.h) continue;
          choices.push({axis,a});
        }
        return choices;
      },weight:(_,n)=>n.id==='root'?1:spec.division*(.65+model.articulation),
      replace(_,n,{axis,a}) {
        const xy=axis==='w'?'x':'y';
        divisions.push({axis,at:n[xy]+a,x:n.x,y:n.y});
        return {dropNodes:[n.id],nodes:[{...n,id:n.id+'a',[axis]:a},
          {...n,id:n.id+'b',[xy]:n[xy]+a,[axis]:n[axis]-a}]};
      }},
      {id:'Enclose',at:'range',weight:(_,n)=>n.id==='root'?0:1,
        replace:(_,n)=>({nodes:[{...n,type:'wing'}]})}
    ],{steps,random:rng.f,singleDraw:true});
    const roofs=g.snapshot().nodes.map(r=>({...r})).sort((a,b)=>b.w*b.h-a.w*a.h);
    const footprint=[];
    for(const [j,r] of roofs.entries()) {
      r.tower=j>0 && rng.chance(spec.towers*Math.min(r.w,r.h)/Math.max(r.w,r.h));
      for(let y=r.y;y<r.y+r.h;y++) for(let x=r.x;x<r.x+r.w;x++) footprint.push([x,y,15]);
    }
    if(spec.fortified && !roofs.some(r=>r.tower)) roofs.at(-1).tower=true;
    let stories=2;
    while(rng.chance(model.rise/(1+.3*(stories-1)))) stories++;
    return {...b,footprint,roofs,divisions,stories,tier:draft.tier,roof:model.roof,
      details:{...details(model,footprint.length,rng),fortified:spec.fortified}};
  }

  function shape(ctx,draft,b) {
    const {steps,world:{Grammar}}=ctx;
    const model=draft.style.families[b.kind],rng=draw(ctx.seed+7453,...b.anchor);
    if(b.estate) return estate(ctx,draft,b,rng,model);
    const [dx,dy]=[b.anchor[0]-b.road[0],b.anchor[1]-b.road[1]];
    const W=dx ? b.h : b.w,H=dx ? b.w : b.h;
    const setback=H>=3 && rng.chance(draft.style.setback) ? 1 : 0;
    b={...b};
    if (setback) {
      b.setback=Array.from({length:W},(_,i)=>dx ? [b.anchor[0],b.y+i] : [b.x+i,b.anchor[1]]);
      b.anchor=[b.anchor[0]+dx,b.anchor[1]+dy];
    }
    const start=dx ? b.anchor[1]-b.y : b.anchor[0]-b.x;
    const point=(u,v)=>[b.anchor[0]+(dx?dx*v:u-start),b.anchor[1]+(dy?dy*v:u-start)];
    const depth=H-setback;
    const cells=Array.from({length:W*depth},(_,i)=>i);
    const graph=Grammar.create({nodes:[{id:'lot',type:'plot',cells,cuts:0}]});
    const add=(_,n)=>model.rise/(1+.24*(n.stories-1));
    Grammar.rewrite(graph,[
      {id:'Recess',at:'plot',
        match:(_,n)=>{
          const choices=[];
          for (let k=0;k<Math.max(W,depth);k++) {
            const cut=recess(n.cells,W,depth,start,model,rng);
            if(cut) choices.push(cut);
          }
          return choices;
        },
        weight:(_,n)=>model.articulation/(1+n.cuts*2),
        replace:(_,n,cells)=>({nodes:[{...n,cells,cuts:n.cuts+1}]})},
      {id:'Enclose',at:'plot',replace:(_,n)=>({nodes:[{...n,type:'floor',stories:1}]})},
      {id:'Raise',at:'floor',weight:add,
        replace:(_,n)=>({nodes:[{...n,stories:n.stories+1}]})},
      {id:'Roof',at:'floor',weight:(g,n)=>1-add(g,n),
        replace:(_,n)=>({nodes:[{...n,type:'building'}]})}
    ],{steps,singleDraw:true,random:rng.f});
    const floor=graph.node('lot'),lot=new Map();
    for(const i of floor.cells) {
      const p=point(i%W,Math.floor(i/W));
      lot.set(String(p),[...p,15]);
    }
    // A wing is eligible only if it can share its entire join with the
    // building. This also keeps opposite corners from touching at a point.
    if(b.wing) {
      const a=b.wing,more=[];
      for(let x=a.x;x<a.x+a.w;x++) for(let y=a.y;y<a.y+a.h;y++) more.push([x,y,15]);
      const join=more.filter(([x,y])=>x-dx>=b.x && x-dx<b.x+b.w && y-dy>=b.y && y-dy<b.y+b.h);
      if(join.length && join.every(([x,y])=>lot.has([x-dx,y-dy].join(',')))) {
        for(const p of more) lot.set(p.slice(0,2).join(','),p);
      } else delete b.wing;
    }
    // A clipped corner leaves the opposite dry half available outside.
    if (rng.chance(.095)) {
      const cuts=[];
      for(const p of lot.values()) {
        const [x,y]=p;
        if (x===b.anchor[0] && y===b.anchor[1]) continue;
        let mask=0;
        for (const [j,[a,c]] of [[0,-1],[1,0],[0,1],[-1,0]].entries())
          if (lot.has([x+a,y+c].join(','))) mask|=1<<j;
        if (![3,6,9,12].includes(mask)) continue;
        const u=(mask&2)?1:-1,v=(mask&4)?1:-1;
        if (lot.has([x+u,y+v].join(',')) && !lot.has([x+u,y-v].join(',')) && !lot.has([x-u,y+v].join(','))) cuts.push([p,mask]);
      }
      if(cuts.length) {const [p,m]=rng.pick(cuts);p[2]=m;}
    }
    const footprint=[...lot.values()];
    return {...b,footprint,roofs:roofs(footprint),stories:floor.stories,tier:draft.tier,
      details:details(model,lot.size,rng),
      roof:rng.chance(.8)?model.roof:plans.roofColours(draft.style.materials,rng)};
  }
  // Road frontage orients the parcel. The visible facade is always south.
  // Wait until all lots have been shaped so another wing cannot cover a sill.
  function entrances(ctx,buildings,cells,streets,angles) {
    const {steps,world:{Grammar},width:w,seed}=ctx;
    const occupied=new Set();
    for(const b of buildings) for(const [x,y] of b.footprint) occupied.add(y*w+x);
    const point=i=>[i%w,Math.floor(i/w)];
    const lane=i=>streets.has(i) && !angles.has(i);
    const nodes=buildings.map((b,id)=>{
      const bays=[];
      for(const [x,y,mask] of b.footprint) {
        if(b.estate && (x!==b.anchor[0] || y!==b.anchor[1])) continue;
        const front=(y+1)*w+x;
        if(mask!==15 || occupied.has(front) || !cells.has(front) || angles.has(front)) continue;
        // A straight approach is best. A short turn off a side lane
        // is possible if the entire tile in front of the sill is free.
        const road=lane(front)?front:[front+w,front-1,front+1].find(lane);
        if(road==null) continue;
        const center=Math.abs(x+.5-b.x-b.w*.5);
        const weight=(road===front?4:road===front+w?2:1)/(1+center*center);
        bays.push({door:[x,y],front:point(front),road:point(road),weight});
      }
      return {id,type:'facade',bays};
    });
    const graph=Grammar.create({nodes});
    Grammar.rewrite(graph,[
      {id:'SouthDoor',at:'facade',match:(_,n)=>n.bays,weight:(_,n,b)=>b.weight,
        replace:(_,n,{door,front,road})=>({nodes:[{id:n.id,type:'open',entry:{door,front,road,facing:'S'}}]})},
      {id:'Closed',at:'facade',weight:(_,n)=>n.bays.length?0:1,
        replace:(_,n)=>({nodes:[{id:n.id,type:'closed'}]})}
    ],{steps,singleDraw:true,random:n=>engine.hash2(...buildings[n.id].anchor,seed+9473)});
    steps.indicator('doors',nodes.filter(n=>graph.node(n.id).entry).length);
    return buildings.map((b,id)=>({...b,...graph.node(id).entry}));
  }
  return {profile,family,shape,entrances,estates};
})();
if (typeof module!=='undefined') module.exports=Architecture;
