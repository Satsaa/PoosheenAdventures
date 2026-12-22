'use strict';

const TownPlans=(()=>{
  const catalog=typeof module!=='undefined'?require('./towns.json'):TownCatalog;
  const defaults={townSize:1,townDensity:1,abandonedTowns:7,abandonedBuildings:5};
  function settings(values={}) {
    const result={};
    for(const [key,base] of Object.entries(defaults)) {
      const value=values[key]??base;
      if (!Number.isFinite(value)||value<(key.startsWith('abandoned')?0:.25)||value>(key.startsWith('abandoned')?100:4))
        throw new RangeError('Invalid '+key);
      result[key]=value;
    }
    return result;
  }

  // Neighbours share regional biases. Local climate and site conditions
  // shift each trait independently, including within a single region.
  function character(ctx,draft,role,rng) {
    const {steps,seed,TD}=ctx;
    const {city,waterfront,region,x,y,style}=draft;
    const {temperature,dampness}=ctx.map.survey(x+.5,y+.5);
    const wet=1-Math.exp(-waterfront.size/6);
    const trait=(id,mean,influence=.5)=>{
      const local=rng.f(),regional=TD.hash2(region,id,seed+9807);
      if(rng.chance(.12)) return local;
      return mean*influence+(regional*.6+local*.4)*(1-influence);
    };
    const density=trait(1,city?.75:.22);
    const spacing=1.65-density*1.22;
    const masonry=trait(2,(style.regional+density+1-dampness)/3,.38);
    const pitch=trait(3,(1-temperature+dampness)/2);
    const ornament=trait(4,density,.28);
    const regularity=trait(5,(density+1-style.climb)/2,.32);
    const materials=steps.value('materials',()=>{
      const hue=360*trait(6,0,0);
      const clay=trait(7,temperature,.3);
      const sand=15+33*clay;
      const wallHue=rng.chance(.76)?sand:hue+35;
      const stone=1-masonry;
      return {
        wall:colour(wallHue,.19+stone*.48,.6+trait(8,temperature)*.28),
        beam:colour(sand-11,.16+stone*.37,.21+.16*masonry),
        trim:colour(sand+6,.38+.39*ornament,.79+.13*clay),
        road:colour(sand,.14+.39*stone,.53+.18*clay),
        paving:colour(sand+3,.22+.38*stone,.71+.14*clay),
        ground:colour(sand+16,.17+.16*clay,.46+.15*dampness),
        braced:rng.chance((1-masonry)**1.4),tiled:rng.chance(masonry),
        hue,sand,clay,masonry,pitch,ornament
      };
    });
    const plan=steps.value('street-preferences',()=>({
      gap:4+6*trait(10,1-density),
      align:regularity,branch:.16+.78*trait(11,density),
      court:trait(12,(regularity+density)/2)**1.55,
      quay:trait(13,(wet+Number(role==='Port'))/2,.67),
      diagonal:trait(14,(Number(role==='Junction')+1-regularity)/2,.4)**1.6,
      green:rng.chance((1-density)**1.6),mosaic:rng.chance(ornament*masonry),
      rings:rng.int(2,Math.round(3+ornament*5))
    }));
    const symmetry=trait(15,regularity),articulation=trait(16,ornament);
    const hip=trait(17,pitch,.25),glazing=trait(18,temperature);
    const roof=roofColours(materials,rng);
    // Each trade draws its own local prevalence instead of inheriting a
    // package of fixed trades with a palette or a street layout.
    const prevalence={};
    for (const [i,k] of Object.keys(catalog.uses).entries())
      if(!catalog.estates[k]) prevalence[k]=Math.exp(3*(trait(30+i,0,0)-.5));
    steps.indicator('roof pitch',pitch);
    steps.indicator('masonry',masonry);
    steps.indicator('street alignment',regularity);
    return {materials,plan,symmetry,articulation,hip,glazing,roof,prevalence,spacing,
      density:ctx.towns.townDensity/Math.sqrt(spacing),
      rise:Math.min(.94,style.rise*(.58+density)),setback:Math.min(.9,style.setback*spacing),
      families:{}};
  }

  // Convert procedural HSL values to portable colours for the worker,
  // the canvas and the interior preview.
  function colour(h,s,l) {
    const a=s*Math.min(l,1-l);
    const channel=n=>{
      const k=(n+((h%360)+360)/30)%12;
      return Math.round(255*(l-a*Math.max(-1,Math.min(k-3,9-k,1)))).toString(16).padStart(2,'0');
    };
    return '#'+channel(0)+channel(8)+channel(4);
  }
  function roofColours(m,rng) {
    const hue=(rng.chance(.47)?m.sand-18:m.hue)+rng.f()*34-17;
    const saturation=.24+.39*rng.f()+.12*m.ornament;
    const mid=.31+.23*rng.f()+.07*m.clay;
    return [colour(hue-9,saturation*.76,mid-.17),colour(hue,saturation,mid-.045),
      colour(hue+5,saturation,mid+.095),colour(hue+16,.7*saturation,mid+.28)];
  }
  // Lay out the main street and the green first. Additional streets
  // compete for unused frontage. A branch can turn, meet another lane
  // or end at the edge of buildable land.
  function streets(ctx,draft,cells,square,exits,rng) {
    const {world:{Grammar},width:w,steps}=ctx;
    const {site,city,style,waterfront}=draft,{plan}=style;
    const streets=new Set(square),main=new Set(square);
    const cross=d=>Math.abs(d)===1?w:1;
    const gap=Math.max(4,Math.round(plan.gap*Math.sqrt(style.spacing)));
    function ray(i,d,n=Infinity) {
      const path=[];
      while(path.length<n && cells.has(i+d)) {
        i+=d;
        if(streets.has(i) && !square.has(i)) break;
        path.push(i);
      }
      return path;
    }
    function pave(path,primary=false) {
      for(const i of path) {
        streets.add(i);
        if(primary) main.add(i);
      }
    }
    const dryLength=d=>ray(site,d).length+ray(site,-d).length;
    const road=dryLength(draft.minor)>dryLength(draft.major)*(1+rng.f())?draft.minor:draft.major;
    const axes=[road,-road,cross(road),-cross(road)];
    const nodes=[];
    // The shore road follows connected bank cells. The linker will
    // connect its nearest point to the existing network.
    function link(start) {
      if(!cells.has(start)) return false;
      const prev=new Map([[start,null]]);
      for(const i of prev.keys()) {
        if(streets.has(i)) {
          for(let j=i;j!=null;j=prev.get(j)) {streets.add(j);main.add(j);}
          return true;
        }
        for(const d of axes) if(cells.has(i+d) && !prev.has(i+d)) prev.set(i+d,i);
      }
      return false;
    }
    const offset=()=>Math.max(4,gap+rng.int(-1,1));
    function seed(path,dir,depth) {
      let next=offset();
      for(let j=next-1;j<path.length;j+=next) {
        const i=path[j];
        for(const d of [-cross(dir),cross(dir)]) nodes.push({start:i,dir:d,depth});
        next=offset();
      }
    }
    for (const dir of axes) {
      if(Math.abs(dir)!==road && !rng.chance(city ? .92:plan.branch)) continue;
      const run=ray(site,dir);
      if(!run.length) continue;
      pave(run,true);exits.add(run.at(-1));seed(run,dir,1);
    }
    if(waterfront.size && rng.chance(plan.quay)) {
      const wet=rng.pick([...waterfront].filter(i=>cells.has(i)));
      if(wet!=null && link(wet)) {
        const bank=new Set([wet]);
        for(const i of bank) for(const d of axes) if(waterfront.has(i+d)&&cells.has(i+d)) bank.add(i+d);
        pave(bank,true);exits.add(wet);
      }
    }
    if(rng.chance(plan.court)) {
      // Fit a closed lane in one or more quadrants. Perimeter sites
      // include both junctions, so even a partial court stays connected.
      for(const a of rng.shuffle([1,-1])) for(const b of [w,-w]) {
        const x=offset(),y=offset();
        const lot=[];
        for(let i=0;i<=x;i++) lot.push(site+a*i,site+a*i+b*y);
        for(let j=1;j<y;j++) lot.push(site+b*j,site+a*x+b*j);
        if(lot.every(i=>cells.has(i)) && rng.chance(plan.court)) pave(lot);
      }
    }
    const graph=Grammar.create({nodes:nodes.map((n,id)=>({...n,id,type:'junction'}))});
    let next=nodes.length;
    const options=(_,n)=>{
      const result=[];
      const d=n.dir,side=cross(d);
      const path=ray(n.start,d);
      for(let j=0;j<path.length;j++) {
        const i=path[j];
        if (streets.has(i-side)||streets.has(i+side)) {path.length=j;break;}
      }
      if(path.length<3) return result;
      const len=Math.min(path.length,offset()+rng.int(0,gap));
      const reach=streets.has(path.at(-1)+d);
      const align=streets.has(n.start-d);
      const demand=(align?1+plan.align:1)*(city?1:.6)*plan.branch/n.depth;
      result.push({path:path.slice(0,reach || rng.chance(plan.align)?path.length:len),weight:demand*(reach?2.5:1.55)});
      for(const turn of [-side,side]) {
        const branch=ray(path[len-1],turn,gap);
        if(branch.length>=3 && branch.every(i=>!streets.has(i+d)&&!streets.has(i-d)))
          result.push({path:path.slice(0,len).concat(branch),weight:demand*(1-plan.align)});
      }
      return result;
    };
    Grammar.rewrite(graph,[
      {id:'KeepBlock',at:'junction',weight:(_,n)=>.35+(.95-plan.branch)*n.depth,
        replace:(_,n)=>({nodes:[{...n,type:'closed'}]})},
      {id:'Street',at:'junction',match:options,weight:(_,n,q)=>q.weight,
        replace(_,n,q) {
          const children=[];
          for(let j=offset()-1;j<q.path.length;j+=offset()) for(const d of [-cross(n.dir),cross(n.dir)])
            children.push({id:next++,type:'junction',start:q.path[j],dir:d,depth:n.depth+1});
          return {nodes:[{...n,type:'street',length:q.path.length},...children],
            edges:children.map(child=>({id:child.id,from:n.id,to:child.id,type:'branch'}))};
        },
        commit:(_,n,q)=>pave(q.path)}
    ],{steps,random:rng.f,singleDraw:true});
    steps.indicator('frontage',streets.size);
    steps.snapshot('graph',graph.snapshot);
    return {streets,main,link};
  }

  // A town can fall out of use as a whole. In a living town, vacancies
  // cluster in districts and on the same street without changing access.
  function condition(ctx,host) {
    const {steps,world:{Grammar},towns,TD,seed}=ctx;
    const id='town',nodes=[{id,type:'town'}],edges=[];
    const prior=new Map();
    for(const [k,b] of host.buildings.entries()) {
      nodes.push({id:k,type:'property',ward:b.district});
      edges.push({id:k,type:'part',from:k,to:id});
      const [x,y]=b.road;
      const bucket=(u,v)=>b.district+','+u+','+v;
      const u=Math.floor(x/6),v=Math.floor(y/6);
      for(let a=u-1;a<=u+1;a++) for(let c=v-1;c<=v+1;c++)
        for(const j of prior.get(bucket(a,c))||[]) {
          const [l,t]=host.buildings[j].road;
          if(Math.hypot(l-x,t-y)<=6) edges.push({id:k+':'+j,type:'near',from:k,to:j});
        }
      const block=bucket(u,v);
      if(!prior.has(block)) prior.set(block,[]);
      prior.get(block).push(k);
    }
    const graph=Grammar.create({nodes,edges});
    const chance=(pct,weight)=>pct*weight/(100-pct+pct*weight);
    const fate=chance(towns.abandonedTowns,host.role==='Port' ? .65:host.role==='Junction' ? .55:1);
    const rule=(at,name,p)=>({id:name,at,weight:p,
      replace:(_,n)=>({nodes:[{...n,type:name}]})});
    const vacancy=(g,n)=>{
      if(g.node(id).type==='Abandoned') return 1;
      const local=TD.hash2(host.x+n.ward,host.y,seed+9361);
      const nearby=g.links(n.id,'near').some(e=>g.node(e.to).type==='Vacant');
      return chance(towns.abandonedBuildings,(.32+local*1.25)*(nearby?3:1));
    };
    Grammar.rewrite(graph,[rule('town','Abandoned',fate),rule('town','Settled',1-fate),
      rule('property','Vacant',vacancy),rule('property','Occupied',(g,n)=>1-vacancy(g,n))],
      {steps,singleDraw:true,random:n=>TD.hash2(...(n.id===id?[host.x,host.y]:host.buildings[n.id].anchor),seed+(n.id===id?9347:9353))});
    host.abandoned=graph.node(id).type==='Abandoned';
    host.wear=host.abandoned ? .4+.6*TD.hash2(host.x,host.y,seed+9364):0;
    for(const [k,b] of host.buildings.entries()) {
      b.abandoned=graph.node(k).type==='Vacant';
      b.wear=b.abandoned ? .45*host.wear+.25+.3*TD.hash2(...b.anchor,seed+9377):0;
    }
    steps.indicator('abandoned',host.abandoned);
    steps.indicator('vacancies',host.buildings.filter(b=>b.abandoned).length);
    steps.snapshot('graph',graph.snapshot);
    ctx.showObjects();
  }
  return {catalog,defaults,settings,character,roofColours,streets,condition};
})();
if(typeof module!=='undefined') module.exports=TownPlans;
