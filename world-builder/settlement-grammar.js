'use strict';

// Each proposed settlement gets its own short-lived graph. A failed
// layout discards the entire plan, including every tentative building.
function settlementGrammar({Grammar,trace,city,wards,owners,waterfront,quays,site,w,rng,style,districtsCatalog,main,square}) {
  const edges=[],borders=new Set();
  const nodes=wards.map((part,id)=>{
    let shore=0;
    for (const i of part) {
      owners.set(i,id);
      if (waterfront.has(i)) shore++;
    }
    return {id,type:'ward',shore,centre:part.has(site),quay:quays.some(i=>part.has(i))};
  });
  for (const [i,a] of owners) for (const j of [i+1,i+w]) {
    const b=owners.get(j);
    if (b==null || a===b) continue;
    const id=Math.min(a,b)+':'+Math.max(a,b);
    if (borders.has(id)) continue;
    borders.add(id);
    edges.push({id,type:'adjacent',from:a,to:b});
  }
  const graph=Grammar.create({nodes,edges});
  const settings={steps:trace,random:rng.f,singleDraw:true};
  function zone(g,n) {
    if (!city) return ['village'];
    if (n.centre) return ['market'];
    if (n.quay) return ['riverfront'];
    const adjacent=g.links(n.id,'adjacent','both').map(e=>g.node(n.id===e.to?e.from:e.to).kind);
    if (adjacent.includes('market') && !adjacent.includes('residential') &&
        !nodes.some(other=>g.node(other.id).kind==='residential')) return ['residential'];
    return Object.keys(districtsCatalog).filter(k=>!['village','market'].includes(k));
  }
  trace.run('districts',()=>{
    Grammar.rewrite(graph,[{id:'Zone',at:'ward',
      match:(g,n)=>zone(g,n),
      weight(g,n,kind) {
        if (n.quay || n.centre || !city) return 1;
        const neighbors=g.links(n.id,'adjacent','both').map(e=>g.node(n.id===e.to?e.from:e.to).kind);
        const nearMarket=neighbors.includes('market');
        const affinity={riverfront:5*(1-Math.exp(-n.shore/3)),residential:1.75,
          gardens:style.spacing,crafts:nearMarket?1.9:1,civic:nearMarket?1.5:.3,temple:.76};
        return (affinity[kind]??1)*(neighbors.includes(kind) ? .25:1);
      },
      replace:(g,n,kind)=>({nodes:[{...n,type:'district',kind}]})
    }],settings);
    trace.snapshot('graph',graph.snapshot);
  });
  const kinds=nodes.map(n=>graph.node(n.id).kind);

  const neighbours=kinds.map(()=>[]);
  const built=kinds.map(()=>new Map());
  function frontage(anchor,front,district,fit) {
    const id='lot:'+anchor;
    graph.apply({nodes:[{id,type:'frontage',x:anchor%w,y:Math.floor(anchor/w)}],
      edges:[{id,type:'in',from:id,to:district}]});
    const local=built[district];
    const busy=main.has(front),plaza=square.has(front);
    const density=1-Math.exp(-style.density*(city?1.4:.8)*(busy?1.18:.82));
    // All uses can compete for every parcel. The nearest successful lots
    // influence the neighbours. Frontage, transport and household demand
    // affect individual uses independently of the ward's name.
    const pool={...style.prevalence};
    const alongWater=waterfront.has(anchor);
    const residents=(local.get('house')||0)+(local.get('rowhouse')||0);
    const streetDemand=(plaza?3:busy?1:.25)*(1+Math.sqrt(residents));
    pool.house*=city ? 6:14;
    pool.rowhouse*=style.density**2;
    pool.shop*=streetDemand;
    pool.inn*=Math.sqrt(streetDemand);
    pool.bazaar*=plaza?6:.18;
    pool.hall*=plaza?7:.24;
    pool.warehouse*=alongWater?10:.5;
    pool.barn*=style.spacing**2*(city?.24:2);
    const nearby=neighbours[district];
    const x=anchor%w,y=Math.floor(anchor/w);
    for(const lot of nearby) {
      const distance=Math.hypot(lot.x-x,lot.y-y);
      if(distance<9) pool[lot.use]*=1+2*(1-distance/9);
    }
    for(const k in pool) {
      const repeated=local.get(k)||0;
      pool[k]/=1+(k==='house'||k==='rowhouse'?.12:1.75)*repeated;
    }
    const total=Object.values(pool).reduce((a,b)=>a+b,0);
    Grammar.rewrite(graph,[
      {id:'Build',at:'frontage',match:()=>Object.keys(pool),weight:(g,n,k)=>density*pool[k]/total,
        replace(g,n,k) {
          if (!fit(k)) return {dropNodes:[id]};
          nearby.push({x,y,use:k});
          local.set(k,(local.get(k)||0)+1);
          return {nodes:[{...n,type:'building',kind:k}],edges:[{id,type:'occupied',from:id,to:district}]};
        }},
      {id:'Yard',at:'frontage',weight:1-density,replace:()=>({dropNodes:[id]})}
    ],{...settings,order:[id]});
  }
  return {kinds,frontage};
}
if (typeof module!=='undefined') module.exports=settlementGrammar;
