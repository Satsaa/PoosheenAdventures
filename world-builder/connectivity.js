'use strict';
// Foot travel before any optional crossing is installed. IDs start at 1.
// Keep the physical survey separate from actual, parallel travel links.
const Connectivity=(()=>{
  const node=typeof module!=='undefined';
  const engine=node ? require('./gen.js') : TD;
  const objects=node ? require('./objects.js') : WorldObjects;
  const crossings=node ? require('./crossings.js') : surveyCrossings;

  function floors(ctx) {
    const {map,width,height,tile}=ctx, {pitch,cols}=map.grid;
    const {material,lakeBits,riverTiles,faces}=map.shapes;
    const levels=new Uint8Array(width*height),masks=new Uint8Array(width*height);
    const cliff=ctx.airspace ? new Uint8Array(width*height) : undefined;
    function sample(x,y) {
      const t=tile(x,y),i=y*width+x;
      if(cliff && t.wallTier>=0 && !t.fall) cliff[i]=t.wallTier+1;
      levels[i]=t.groundTier+1;
      masks[i]=t.groundMask;
    }
    // A full dry tile has four open edges. Query the native triangles on
    // cut cells, including where two different kinds of boundary meet.
    for (let y=0;y<height;y++) {
      const row=Math.floor(y/pitch)*cols;
      for (let x=0;x<width;x+=pitch) {
        const i=row+Math.floor(x/pitch),j=i*4,m=material[j],end=Math.min(width,x+pitch);
        if (lakeBits[i]===15) continue;
        if (!lakeBits[i] && m===material[j+1] && m===material[j+2] && m===material[j+3]) {
          if (!m) continue;
          const level=1+(m-1)%(engine.MAXT+1);
          for (let u=x;u<end;u++) {
            const river=riverTiles[y*cols*pitch+u];
            if (river===15) continue;
            if (river) sample(u,y);
            else {levels[y*width+u]=level;masks[y*width+u]=15;}
          }
        } else for (let u=x;u<end;u++) sample(u,y);
      }
    }
    // Resolve only the native tiles covered by each projected face.
    // The survey also sees the neighboring faces at mitred corners.
    for (const {poly,y0,y1} of faces) for(let y=Math.max(0,y0);y<Math.min(y1,height);y++) {
      let left=width,right=0;
      for (let k=0;k<4;k++) {
        const [x,a]=poly[k],[u,b]=poly[(k+1)%4];
        if (a===b || Math.min(a,b)>y || Math.max(a,b)<=y) continue;
        const slope=(u-x)/(b-a),p=x+(y-a)*slope;
        left=Math.min(left,p,p+slope);
        right=Math.max(right,p,p+slope);
      }
      for(let x=Math.max(0,Math.floor(left));x<Math.min(width,right);x++) sample(x,y);
    }
    // A yard, street, or reserved approach is still ground. A door is
    // a destination and does not provide a path through the building.
    for (const o of ctx.objects) {
      if (!o.buildings) {
        for(const [x,y] of o.tiles) masks[y*width+x]=levels[y*width+x]=0;
      } else for (const b of o.buildings) for (const [x,y,cover] of b.footprint) {
        const i=y*width+x;
        if(cliff) cliff[i]=0;
        masks[i]&=15^cover;
        if (!masks[i]) levels[i]=0;
      }
    }
    return cliff?{levels,masks,cliff}:{levels,masks};
  }

  // Iterative depth-first search. Positive labels count quarters visited
  // at discovery. A finished cell holds its negative area ID.
  // A tree edge with no back edge across it is a one-tile bottleneck.
  const quarters=[0,1,1,2,1,2,2,3,1,2,2,3,2,3,3,4];
  function partition(width,height,levels,masks=new Uint8Array(levels.length).fill(15)) {
    const core=node?require('./rust-core.js'):BuilderCore;
    const result=core.partition(width,height,levels,masks);
    if(result) return result;
    const cells=new Int32Array(width*height),areas=[],steps=[-width,1,width,-1];
    let low=new Int32Array(1024),dir=new Uint8Array(1024);
    for(let root=0;root<cells.length;root++) {
      const level=levels[root];
      if (!level || !masks[root] || cells[root]) continue;
      const id=areas.length+1, cuts=[];
      let i=root,depth=0,weight=quarters[masks[root]];
      low[0]=cells[i]=1;
      dir[0]=0;
      for (;;) {
        if (dir[depth]<4) {
          const d=dir[depth]++,j=i+steps[d];
          // A diagonal lane passes through the adjoining dry halves.
          // Corner contact alone cannot connect two tiles across a wall.
          if ((d===1 && i%width===width-1) || (d===3 && i%width===0) || levels[j]!==level ||
              !(masks[i] & (1<<d)) || !(masks[j] & (1<<(d^2)))) continue;
          if (cells[j]) {
            if (cells[j]>0 && (!depth || dir[depth-1]-1!==((d+2)%4))) low[depth]=Math.min(low[depth],cells[j]);
            continue;
          }
          if (++depth===low.length) {
            const l=new Int32Array(depth*2),r=new Uint8Array(depth*2);
            l.set(low);r.set(dir);low=l;dir=r;
          }
          i=j;
          dir[depth]=0;
          low[depth]=cells[i]=weight+1;
          weight+=quarters[masks[i]];
          continue;
        }
        const detached=(weight-cells[i]+1)/4;
        cells[i]=-id;
        if (!depth) break;
        const parent=i-steps[dir[depth-1]-1];
        if (low[depth]>cells[parent] && detached>=4) cuts.push({i,parent,detached});
        low[depth-1]=Math.min(low[depth-1],low[depth]);
        depth--;
        i=parent;
      }
      // Ignore tiny shoreline tips. Report the smaller side of each cut.
      const necks=[],size=weight/4;
      for (const {i,parent,detached} of cuts) {
        const smaller=Math.min(detached,size-detached);
        if (smaller>=4) necks.push({i,parent,size:smaller});
      }
      areas.push({id,tier:level-1,size,necks,regions:[],neighbors:[],options:{},built:0});
    }
    for (let i=0;i<cells.length;i++) cells[i]=-cells[i];
    return {areas,cells};
  }

  // Articulation points and cut edges in the reversible travel graph.
  // No recursion limit and no assumption that the world is connected.
  function topology(areas,links) {
    const n=areas.length,adj=Array.from({length:n},()=>[]);
    for (const e of links) {
      adj[e.a-1].push([e.b-1,e]);
      adj[e.b-1].push([e.a-1,e]);
      e.cut=false;
    }
    const seen=new Int32Array(n),low=new Int32Array(n);
    let time=0,groups=0;
    for (let root=0;root<n;root++) if (!seen[root]) {
      groups++;
      const stack=[{i:root,next:0,children:0}];
      seen[root]=low[root]=++time;
      while (stack.length) {
        const frame=stack[stack.length-1],i=frame.i;
        areas[i].group=groups;
        if (frame.next<adj[i].length) {
          const [j,edge]=adj[i][frame.next++];
          if (frame.edge===edge) continue;
          if (seen[j]) low[i]=Math.min(low[i],seen[j]);
          else {
            frame.children++;
            seen[j]=low[j]=++time;
            stack.push({i:j,next:0,children:0,edge});
          }
        } else {
          stack.pop();
          if (!stack.length) areas[i].choke=frame.children>1;
          else {
            const p=stack[stack.length-1].i;
            low[p]=Math.min(low[p],low[i]);
            frame.edge.cut=low[i]>seen[p];
            if (p!==root && low[i]>=seen[p]) areas[p].choke=true;
          }
        }
      }
    }
    for (const [i,a] of areas.entries()) {
      a.neighbors=[...new Set(adj[i].map(([j])=>j+1))].sort((a,b)=>a-b);
      a.roles=[];
      if (a.choke) a.roles.push('Chokepoint');
      if (a.neighbors.length>=3) a.roles.push('Hub');
      if (adj[i].some(([,e])=>!e.cut)) a.roles.push('Loop');
      if (!adj[i].length) a.roles.push('Isolated');
      if (adj[i].length===1) a.roles.push('Dead end');
    }
    return groups;
  }

  function analyze(map,placed,steps=engine.Steps.idle,interiors=[],progression,actual) {
    const {width,height,grid:{pitch,cols,regionTriangles}}=map;
    const ctx=objects.context(map,{},steps);
    // Reconstruct just the non-crossing reservations. The snapshot stays
    // intact so even a site underneath a chosen bridge can be considered.
    steps.run('reservations',()=>{
      for (const o of placed) if (o.buildings || o.door) ctx.add({...o});
      steps.output('reserved',ctx.objects);
      ctx.showObjects();
    });
    const {levels,masks}=steps.value('floors',()=>{
      const floor=floors(ctx);
      steps.result('ownership',()=>({cols:width,rows:height,pitch:1,owners:floor.levels,masks:floor.masks}));
      return floor;
    });
    const {areas,cells}=steps.run('partition',()=>{
      const result=partition(width,height,levels,masks);
      steps.result('ownership',()=>({cols:width,rows:height,pitch:1,owners:result.cells,masks}));
      steps.output('areas',result.areas); steps.output('cells',result.cells);
      return result;
    });
    steps.run('ownership',()=>{
      const owners=areas.map(()=>new Set());
      const sites=objects.index(map,placed);
      for (let i=0;i<cells.length;i++) if (cells[i]) {
        const x=i%width,y=Math.floor(i/width),a=owners[cells[i]-1];
        const base=4*(Math.floor(y/pitch)*cols+Math.floor(x/pitch));
        const u=2*(x%pitch)+1-pitch,v=2*(y%pitch)+1-pitch;
        for (let k=0;k<4;k++) if (masks[i]&(1<<k)) {
          const dx=k===1?1:k===3?-1:0,dy=k===0?-1:k===2?1:0;
          const urban=sites.at(x+0.5+dx/3,y+0.5+dy/3);
          const tx=3*u+2*dx,ty=3*v+2*dy;
          const side=Math.abs(ty)>Math.abs(tx)?(ty<0?0:2):(tx<0?3:1);
          const owner=urban?.region ?? regionTriangles[base+side];
          if (owner>=0) a.add(owner);
        }
      }
      areas.forEach((a,i)=>a.regions=[...owners[i]].sort((a,b)=>a-b));

      for (const o of placed) if (o.door) {
        const [x,y]=o.ports[0],a=areas[cells[y*width+x]-1];
        if (a) (a.entrances ||= []).push(o.id);
      }
      for (const m of interiors) for (const e of m.exits) {
        if (e.target!=null && e.form!=='shaft') continue;
        const a=areas[cells[e.front[1]*width+e.front[0]]-1];
        if (!a) continue;
        if (e.form==='shaft' && e.target!=null && !a.entrances?.includes(e.object))
          (a.entrances ||= []).push(e.object);
        (a.gates ||= []).push({interior:m.id,object:e.object,building:e.building,form:e.form,
          front:e.front,returnVia:e.returnVia,house:e.target});
      }
      steps.output('areas',areas);
    });
    const links=[],potential={links:[],sites:[]},options=[],built=new Map(),installed=new Map();
    const key=o=>o.kind+':'+o.f+':'+(o.y*width+o.x);
    const area=([x,y])=>cells[y*width+x];
    const linked=o=>o.kind==='bridge'||o.kind==='stairs'||o.kind==='opening';
    for (const o of placed) if (linked(o)||o.kind==='dock') built.set(key(o),o);
    function add(o,selected) {
      const from=area(o.ports[0]),to=linked(o)?area(o.ports[1]):0;
      if (!from || (linked(o) && !to)) return;
      const type=o.kind==='bridge'?o.variant:o.kind;
      const option={x:o.x,y:o.y,f:o.f,type,length:o.length,width:o.width,from,to};
      if (selected) option.object=o.id;
      const idx=connect(option,selected);
      if (selected) installed.set(o.id,idx);
    }
    function connect(option,selected) {
      const {from,to,type}=option;
      const idx=options.push(option)-1;
      for (const id of to && from!==to?[from,to]:[from]) {
        const a=areas[id-1];
        a.options[type]=(a.options[type]||0)+1;
        if (selected) a.built++;
      }
      if (option.interior==null) potential.sites.push(idx);
      if (!to || from===to) return idx;
      const edge={a:Math.min(from,to),b:Math.max(from,to),from,to,sites:[idx]};
      if (option.interior==null) {
        option.potentialLink=potential.links.length;
        potential.links.push({...edge,id:option.potentialLink});
      }
      if (selected) {
        option.link=links.length;
        links.push({...edge,id:option.link,oneWay:!!option.oneWay,built:1});
      }
      return idx;
    }
    steps.run('connections',()=>{
      crossings(ctx,o=>{
        const k=key(o),chosen=built.get(k);
        add(chosen||o,!!chosen);
        if (chosen) built.delete(k);
      });
      // Multi-lane bridges and piers with a different berth can have a
      // valid footprint even when the smallest single-lane probe fails.
      for (const o of built.values()) add(o,true);
      for(const o of placed) if(o.voyage) {
        const {path,land,peer}=o.voyage;
        connect({type:'voyage',dock:o.id,peer,from:area(o.ports[0]),to:area(land),
          x:o.ports[0][0],y:o.ports[0][1],end:land,length:path.length,path:[o.ports[0],...path,land]},true);
      }
      // A shared underground route joins actual walking areas without
      // turning its projection into traversable tiles on the surface.
      for (const m of interiors) if (m.kind==='dungeon' && m.exits.length>1) {
        const ports=new Map();
        for (const e of m.exits) {
          const id=area(e.front),returnable=e.returnVia!=='drop';
          if (id && (!ports.has(id) || returnable)) ports.set(id,{point:e.front,returnable});
        }
        // Every origin can reach every available exit, but two drops
        // alone cannot connect their source areas to one another.
        for (const [from,a] of ports) for(const [to,b] of ports) {
          if (from===to || !b.returnable || a.returnable && from>to) continue;
          const [x,y]=a.point,end=b.point;
          connect({type:'dungeon',interior:m.id,requires:m.requires,from,to,oneWay:!a.returnable,x,y,end,
            length:Math.hypot(end[0]-x,end[1]-y)},true);
        }
      }
      steps.result('connectivity',()=>({variant:'Connections',
        graph:{width,height,areas,cells,masks,links,options,potential}}),'objects');
      steps.output('options',options); steps.indicator('links',links.length);
    });
    const groups=steps.run('topology',()=>{
      // A one-way drop is never a substitute for the walk back.
      const groups=topology(areas,links.filter(e=>!e.oneWay));
      for (const e of links) if (e.oneWay) {
        e.cut=false;
        areas[e.from-1].neighbors.push(e.to);
      }
      for (const a of areas) a.neighbors=[...new Set(a.neighbors)].sort((a,b)=>a-b);
      steps.result('connectivity',()=>({variant:'Topology',
        graph:{width,height,areas,cells,masks,links,options,groups}}),'objects');
      steps.output('links',links);
      steps.output('areas',areas);
      return steps.output('groups',groups);
    });
    // Resolve the grammar's physical endpoints again on the final map.
    // Buildings can split an area and renumber every one after it.
    const cities=[];
    steps.run('routes',()=>{
      for (const o of placed) if (o.kind==='city') {
        const home=cells[o.y*width+o.x];
        const routes=o.routes.filter(r=>installed.has(r.crossing)).map(({port,crossing})=>{
          const index=installed.get(crossing),option=options[index];
          const from=port ? option.to : option.from, to=port ? option.from : option.to;
          if (from!==home || !home || (to===home && placed[crossing].kind!=='bridge')) throw new Error('Invalid city route at '+o.name);
          return {option:index,to};
        });
        cities.push({object:o.id,area:home,role:o.role,routes});
        (areas[home-1].cities ||= []).push(o.id);
      }
      steps.output('cities',cities);
      steps.result('connectivity',()=>({variant:'City routes',
        graph:{width,height,areas,cells,masks,links,options,groups,cities}}),'objects');
    });
    const graph={width,height,areas,links,options,cities,groups,masks,potential,actual,progression,cells:areas.length<65536?new Uint16Array(cells):cells};
    if (progression && actual) steps.run('progression',()=>{
      for (const a of areas) a.distance=actual.depth[a.id];
      for (const d of progression.dungeons) if (d.requires)
        (areas[d.requires-1].unlocks ||= []).push(d.complex);
      steps.output('progression',progression);
      steps.result('connectivity',()=>({variant:'Progression',graph}),'objects');
    });
    return graph;
  }
  // Use the same half-open diagonal as the atlas rasterizer for taps.
  function areaAt({width,height,masks,cells},x,y) {
    if (x<0 || y<0 || x>=width || y>=height) return 0;
    const u=Math.floor(x),v=Math.floor(y),i=v*width+u;
    const dx=x-u-0.5,dy=y-v-0.5;
    const k=dx>=Math.abs(dy)?1:-dx>Math.abs(dy)?3:dy<0?0:2;
    return masks[i]&(1<<k) ? cells[i] : 0;
  }
  const step={
    id:'connectivity',needs:['map','objects','interiors'],deferred:true,reason:'Analysis deferred',
    preview:{title:'Connectivity',renderer:'connectivity',inputs:['objects']},
    run({inputs:{map,objects:{objects,progression},interiors:{interiors,actual}},steps}) {
      return {graph:steps.output('graph',analyze(map,objects,steps,interiors,progression,actual))};
    }
  };
  return {analyze,partition,topology,floors,areaAt,quarters,step};
})();
if (typeof module!=='undefined') module.exports=Connectivity;
