'use strict';

const Exposure=(()=>{
  const node=typeof module!=='undefined';
  const TDcore=node?require('./gen.js'):TD;
  const G=node?require('./graph-grammar.js'):GraphGrammar;

  // Temperature is sampled on the same triangles as region ownership.
  // Never gate the spawn, even if a cold region spans several islands.
  function survey(map,walking,start,count,settings,steps) {
    const {cells:floor,masks}=walking,{width:w,grid,seed}=map;
    const {regionTriangles:region,subTriangles:sub,temperature,pitch,cols}=grid;
    const zones=[],parent={},owner={},edges=[];
    const result={cells:floor,zones,parent,owner,edges};
    const rules=settings.exposure??[];
    if(!rules.length) return result;
    const triangle=i=>{
      const x=i%w,y=(i-x)/w,mask=masks[i];
      // Sample inside the dry triangle at a beveled coastline or wall.
      const dx=x%pitch+.5-pitch/2+((mask>>1&1)-(mask>>3&1))*.2;
      const dy=y%pitch+.5-pitch/2+((mask>>2&1)-(mask&1))*.2;
      return 4*(Math.floor(y/pitch)*cols+Math.floor(x/pitch))+
        (Math.abs(dy)>=Math.abs(dx)?dy<0?0:2:dx<0?3:1);
    };
    const origin=triangle(start.y*w+start.x);
    const chosen=new Int32Array(region.length);
    for(const [scope,ids] of [['region',region],['subregion',sub]]) {
      const byId=new Map();
      for(let j=0;j<ids.length;j++) {
        const id=ids[j];
        if(id<0 || id===ids[origin] || chosen[j] || region[j]<0) continue;
        if(!byId.has(id)) byId.set(id,{id,type:scope,total:0,n:0});
        const s=byId.get(id);
        s.total+=temperature[j>>2];s.n++;
      }
      const graph=G.create({nodes:[...byId.values()]});
      const selected=new Map();
      const productions=rules.map(t=>({
        id:t.id,at:scope,
        weight(_,n) {
          const mean=n.total/(255*n.n);
          const severity=Math.max(0,1-Math.abs(t.extreme-mean)/t.band);
          return t.weight*t[scope]*severity**2;
        },
        replace:(_,n)=>({nodes:[{...n,type:'exposed',key:t.id}]}),
        commit(_,n) {
          selected.set(n.id,zones.push({scope,id:n.id,temperature:n.total/(255*n.n),
            key:t.id,name:t.name,ability:t.ability,color:t.color}));
        }
      }));
      productions.push({id:'Mild',at:scope,replace:(_,n)=>({nodes:[{...n,type:'safe'}]})});
      G.rewrite(graph,productions,{steps,singleDraw:true,
        random:n=>TDcore.hash2(n.id,scope==='region'?1:2,seed+74212)});
      for(let j=0;j<ids.length;j++) if(!chosen[j]) chosen[j]=selected.get(ids[j])||0;
    }
    if(!zones.length) return result;

    // Flood each contiguous piece of the original walking area. A thin
    // exposed strip can separate two mild areas on the same plain.
    const cells=result.cells=new Int32Array(floor.length),used=new Set();
    const queue=[],dirs=[-w,1,w,-1],pairs=new Set();
    let next=count;
    function fill(i) {
      const area=floor[i],z=chosen[triangle(i)];
      const id=used.has(area)?++next:area;
      if(id!==area) parent[id]=area;
      if(z) owner[id]=z;
      used.add(area);
      queue.length=0;queue.push(i);cells[i]=id;
      for(const k of queue) for(let d=0;d<4;d++) {
        const j=k+dirs[d];
        if((d===1 && k%w===w-1) || (d===3 && k%w===0) ||
          floor[j]!==area || !(masks[k]&(1<<d)) || !(masks[j]&(1<<(d^2))) || cells[j]===id) continue;
        if(cells[j]) {
          const key=id+':'+cells[j];
          if(!pairs.has(key)) {
            pairs.add(key);
            edges.push({id:'border:'+key,from:id,to:cells[j],kind:'border'});
          }
        } else if(chosen[triangle(j)]===z) {
          cells[j]=id;queue.push(j);
        }
      }
    }
    fill(start.y*w+start.x);
    for(let i=0;i<floor.length;i++) if(floor[i] && !cells[i]) fill(i);
    steps.indicator('boundaries',edges.length);
    return result;
  }

  // A return may cross other climates. Preserve a safe route by dropping
  // a conflicting scope as a whole, never punching holes in its boundary.
  function apply(graph,returns,steps) {
    const {zones,owner}=graph.exposure;
    const omitted=new Set();
    for(const {edge,path} of returns) {
      const ends=[owner[edge.from],owner[edge.to]];
      for(const area of path) if(owner[area] && !ends.includes(owner[area])) omitted.add(owner[area]);
    }
    const active={};
    for(const [id,z] of Object.entries(owner)) if(!omitted.has(z)) active[id]=z;
    const condition=e=>{
      const needs=[active[e.from],active[e.to]].filter(Boolean).map(z=>zones[z-1].ability);
      if(!needs.length) return e;
      return {...e,needs:(e.needs??[[]]).map(keys=>[...new Set([...keys,...needs])])};
    };
    steps.indicator('protected',omitted.size);
    return {...graph,exposure:{...graph.exposure,owner:active},edges:graph.edges.map(condition)};
  }
  return {survey,apply};
})();
if(typeof module!=='undefined') module.exports=Exposure;
