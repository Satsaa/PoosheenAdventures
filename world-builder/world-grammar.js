'use strict';

// The object rules share one graph. Only occupied sites enter the spatial
// index. Their host and neighbourhood edges are available to later rules.
function worldGrammar(ctx) {
  const Grammar=typeof module!=='undefined' ? require('./graph-grammar.js') : GraphGrammar;
  const {map,steps}=ctx;
  const graph=Grammar.create();
  const buckets=new Map(),span=32;
  let serial=0;
  function install(id,obj) {
    if (!ctx.add(obj) || graph.node(id).object!==obj.id) throw new Error('Invalid site reservation '+id);
    const {x,y}=graph.node(id);
    const key=Math.floor(x/span)+','+Math.floor(y/span);
    if (!buckets.has(key)) buckets.set(key,[]);
    buckets.get(key).push(id);
  }

  function propose(id,type,x,y,region,sub,traits) {
    const host='region:'+region,local='locality:'+sub;
    const nodes=[{id,type,x,y,...traits}],edges=[];
    if (!graph.node(host)) nodes.push({id:host,type:'region',kind:map.regions[region].kind});
    edges.push({id:'host:'+id,type:'host',from:id,to:host});
    if (map.subs[sub]?.region===region) {
      if (!graph.node(local)) {
        nodes.push({id:local,type:'locality',kind:map.subs[sub].kind});
        edges.push({id:'parent:'+sub,type:'parent',from:local,to:host});
      }
      edges.push({id:'within:'+id,type:'within',from:id,to:local});
    }
    const bx=Math.floor(x/span),by=Math.floor(y/span);
    for (let u=bx-1;u<=bx+1;u++) for (let v=by-1;v<=by+1;v++) {
      for (const other of buckets.get(u+','+v)||[]) {
        const a=graph.node(other),distance=Math.hypot(x-a.x,y-a.y);
        if (distance<=span) edges.push({id:'near:'+id+':'+other,type:'near',from:id,to:other,distance});
      }
    }
    graph.apply({nodes,edges});
  }

  // Competing productions use the current graph, including sites already
  // taken in this pass. Geometry is fitted only for the chosen production.
  function offer({id='site:'+serial++,type,x,y,region,sub,traits,roll,weights,fit}) {
    propose(id,type,x,y,region,sub,traits);
    const host=graph.node(graph.links(id,'host')[0].to);
    const nearby=graph.links(id,'near').map(e=>({site:graph.node(e.to),distance:e.distance}));
    const odds=weights(graph.node(id),host,nearby);
    let object,accepted=false;
    const rules=Object.entries(odds).map(([kind,weight])=>({
      id:kind,at:type,weight,
      replace(g,n) {
        if (kind==='Leave') return {dropNodes:[id]};
        if (fit) {
          object=fit(kind);
          if (!object) return {dropNodes:[id]};
        }
        const result={...n,type:kind};
        if (object) result.object=ctx.objects.length;
        return {nodes:[result]};
      },
      commit(g) {
        accepted=!!g.node(id);
        if (object) install(id,object);
      }
    }));
    Grammar.rewrite(graph,rules,{steps,order:[id],singleDraw:true,random:()=>roll,
      describe(g,n,rule,trace) {
        trace.indicator('x',x);
        trace.indicator('y',y);
        trace.indicator('host',host.kind);
        trace.indicator('nearby',nearby.length);
        if (trace.selected) trace.mark('point',{x,y,type:rule.id});
        if (!accepted) trace.reject(rule.id==='Leave'?'Left open':'Footprint did not fit');
      }});
    return accepted;
  }
  return {graph,Grammar,offer,propose,install};
}
if (typeof module!=='undefined') module.exports=worldGrammar;
