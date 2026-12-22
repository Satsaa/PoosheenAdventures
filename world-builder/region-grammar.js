'use strict';

// The terrain solver supplies small, wall-aware patches. Only a shared
// triangle side creates a border. Each rule either starts a territory or
// annexes the patch through a real border to an established neighbour.
const RegionGrammar=(()=>{
  const Grammar=typeof module!=='undefined' ? require('./graph-grammar.js') : GraphGrammar;

  function partition({sites,ids,material,band,cols,pitch,steps,random,size,weights,regions}) {
    const local=!!regions;
    const nodes=sites.map(s=>({id:s.id,type:'patch',site:s.site,x:s.x,y:s.y,
      parent:s.region,kind:s.kind,area:0}));
    const borders=new Map(),edges=[];
    const unit=pitch*pitch/4;
    function contact(j,k) {
      const a=ids[j],b=ids[k];
      if (a===b || b<0 || b===undefined || nodes[a].parent!==nodes[b].parent) return;
      const from=Math.min(a,b),to=Math.max(a,b),id=from*sites.length+to;
      let border=borders.get(id);
      if (!border) {
        border={id,from,to,type:'border',length:0,wall:0};
        borders.set(id,border);
        edges.push(border);
      }
      border.length++;
      if ((material[j]-1)%band!==(material[k]-1)%band) border.wall++;
    }
    for (let j=0;j<ids.length;j++) {
      if (ids[j]<0) continue;
      nodes[ids[j]].area+=unit;
      const side=j&3;
      contact(j,side===3 ? j-3 : j+1);
      if (side===1 && (j>>2)%cols+1<cols) contact(j,j+6);
      if (side===2 && j+4*cols-2<ids.length) contact(j,j+4*cols-2);
    }
    if (local) {
      for (const r of regions) nodes.push({id:'r'+r.id,type:'region',kind:r.kind});
      for (const s of sites) edges.push({id:'p'+s.id,type:'within',from:s.id,to:'r'+s.region});
    }
    const graph=Grammar.create({nodes,edges});
    const target=local?'locality':'region';
    // Resolve the strongest cores first. Each decision sees the current
    // borders. The next patch can extend a territory across several hops.
    const order=sites.map(s=>s.id).sort((a,b)=>nodes[b].area-nodes[a].area);
    function options(g,n) {
      const choices=weights(sites[n.id]);
      if (!choices) return [{kind:n.kind,weight:1}]; // retained plan or physical lake/coast/peak
      const adjacent=new Set(),joins=[];
      for (const e of g.links(n.id,'border','both')) {
        const other=g.node(e.from===n.id ? e.to : e.from);
        if (other.type!==target) continue;
        adjacent.add(other.kind);
        const affinity=choices.get(other.kind) || 0;
        if (!affinity) continue;
        const contact=Math.min(1,e.length*pitch/Math.sqrt(Math.max(unit,n.area)));
        const continuity=1-0.94*e.wall/e.length;
        const pressure=1/(0.18+n.area/size);
        joins.push({kind:other.kind,via:other.id,root:other.root,
          weight:affinity*contact*continuity*pressure*(local?0.65:2.2)});
      }
      for (const [kind,weight] of choices) {
        // Equal touching biomes must merge. Localities may remain distinct.
        if (!local && adjacent.has(kind)) continue;
        joins.push({kind,weight});
      }
      return joins;
    }
    let anchor,bindings;
    const rules=['Join',local?'Divide':'Settle'].map(id=>({
      id,at:'patch',
      match(g,n) {
        if (anchor!==n) {
          anchor=n;
          bindings=options(g,n);
          steps.snapshot('choices',()=>bindings);
        }
        return bindings.filter(b=>(b.via!=null)===(id==='Join'));
      },
      weight:(g,n,b)=>b.weight,
      replace(g,n,b) {
        const result={...n,type:target,kind:b.kind,root:b.root??n.id};
        const patch={nodes:[result]};
        if (b.via!=null) patch.edges=[{id:'j'+n.id,type:'join',from:n.id,to:b.via}];
        steps.indicator('kind',b.kind);
        steps.indicator('joined',b.via!=null);
        steps.indicator('area',n.area);
        if (steps.selected) steps.mark('point',{x:n.x,y:n.y});
        return patch;
      },
      commit(g,n) { sites[n.id].kind=g.node(n.id).kind; }
    }));
    Grammar.rewrite(graph,rules,{steps,order,singleDraw:true,random,stepName:()=>local?'locality':'territory'});
    steps.indicator('patches',sites.length);
    steps.indicator('borders',borders.size);
    steps.snapshot('graph',graph.snapshot);
    if (!local) {
      const neighbours=sites.map(()=>new Set());
      for (const {from,to} of borders.values()) {
        neighbours[from].add(to);
        neighbours[to].add(from);
      }
      return neighbours;
    }
    // Remap joining localities into their chosen parent patch. Keep the
    // root's anchor and host, which are used again by the naming pass.
    const remap=new Int32Array(sites.length);
    const roots=sites.filter(s=>graph.node(s.id).root===s.id);
    for (let i=0;i<roots.length;i++) remap[roots[i].id]=i;
    for (const s of sites) remap[s.id]=remap[graph.node(s.id).root];
    for (let i=0;i<ids.length;i++) if (ids[i]>=0) ids[i]=remap[ids[i]];
    sites.length=0;
    for (const s of roots) {
      s.id=sites.length;
      sites.push(s);
    }
  }
  return {partition};
})();
if (typeof module!=='undefined') module.exports=RegionGrammar;
