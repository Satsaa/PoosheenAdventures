'use strict';
// Run with Node from any directory. The CSV records each occurrence, including both ends of a portal.
const fs=require('node:fs'),path=require('node:path'),Routes=require('../item-routes');
const build=require('../objects').createBuilder();
const rows=[], stats=[];
function countBy(list,key) {return list.reduce((r,x)=>{const k=key(x);r[k]=(r[k]||0)+1;return r;},{});}
for(let seed=1;seed<=20;seed++) {
  const w=build(seed,320,240),{objects,interiors,progression,gameAccess,gameplay,map:m,itemPlan:p}=w;
  const xy=i=>[i%m.grid.cols,Math.floor(i/m.grid.cols)];
  const pos=o=>[o.x,o.y];
  const point=(group,type,kind,at,ref='',detail='',floor='')=>{
    const [x,y]=at||[];
    rows.push([seed,group,type,kind,floor,x??'',y??'',ref,detail]);
  };
  const reached=new Map(p.waves.flatMap((v,i)=>v.reached.map(n=>[n,i+1])));
  const arrival=n=>'wave '+(reached.get(n)??'unreached');
  const held=new Set(p.pickups.flatMap(i=>i.grants)),all=Routes.explore(p.graph,p.gates,held);
  const loss=skip=>all.size-Routes.explore({...p.graph,edges:p.graph.edges.filter(e=>!skip(e))},p.gates,held).size;
  const a=(...r)=>point(1,...r),b=(...r)=>point(2,...r),c=(...r)=>point(3,...r),d=(...r)=>point(4,...r),e=(...r)=>point(5,...r);
  const st={seed,nodes:all.size,waves:p.waves.length,found:p.waves.flatMap(x=>x.found).length,opened:p.waves.flatMap(x=>x.opened).length,states:p.transitions.length};
  a('Start','Player',pos(progression.start),progression.start.area);
  for(const z of gameplay.zones) a('Area','Gameplay zone',null,z.id,'root '+z.root);
  for(const z of gameAccess.inner) a('Area','Inner area',null,z.id,'zone '+z.zone);
  for(const z of m.regions) a('Region',z.kind,pos(z),z.id);
  for(const z of m.subs) a('Subregion',z.kind,pos(z),z.id,z.name);
  for(const z of m.features) a('Landform',z.kind,pos(z),z.site);
  for(const z of p.graph.exposure.zones) a('Exposure',z.name,null,z.scope+' '+z.id,'requires '+z.ability);
  for(const z of m.shapes.crossings) a('River','Waterfall',xy(z.from),z.from,'width '+z.width+' to '+xy(z.to));
  for(const z of m.rivers.sources) a('Source',z.kind,xy(z.cell),z.cell);
  for(const z of m.rivers.mouths) a('River','Sea mouth',xy(z.from),z.from);
  for(const z of m.rivers.lakeInlets) a('River','Lake inlet',xy(z.from),z.from);
  for(const k of ['from','to']) for(const [i,n] of Object.entries(countBy(m.rivers.edges,v=>v[k]))) if(n>1)
    a('River',k==='from'?'Fork':'Confluence',xy(+i),i,n+' branches');
  // Four triangular sectors per tile. Opposite sides touch across a tile border.
  const bits=m.shapes.lakeBits.slice(),n=m.grid.cols;
  for(let i=0;i<bits.length;i++)while(bits[i]){
    const q=[];
    function take(j,k){if(bits[j]&(1<<k)){bits[j]&=~(1<<k);q.push(j*4+k);}}
    take(i,31-Math.clz32(bits[i]));
    for(const v of q){
      const j=v>>2,k=v&3;
      take(j,(k+1)%4);take(j,(k+3)%4);
      if(k===1&&j%n===n-1||k===3&&j%n===0)continue;
      take(j+[-n,1,n,-1][k],k^2);
    }
    a('Water body','Lake component',xy(i),i,q.length/4+' tiles');
  }
  const essential={};
  for(const o of objects) {
    const {id,kind,variant}=o;
    if(o.buildings) {
      c('Settlement',kind,pos(o),id,[o.name,o.role,o.abandoned?'abandoned':''].filter(Boolean).join(' '));
      if(o.square?.length)c('Public space','Square',o.square[0],id);
      for(const pt of o.exits||[])c('Public space','Road exit',pt,id);
      for(const z of o.districts)c('District',z.kind,z.tiles[0],id,z.name);
      for(const [j,z] of o.buildings.entries()) {
        const key=id+'/'+j;
        c('Building',z.kind,pos(z),key,[z.door?'door':'no door',z.abandoned?'abandoned':'',z.stories+' floors'].filter(Boolean).join(' '));
        if(z.door)c('Facade','South door',z.door,key,z.kind);
      }
    } else if(['cave','temple','dungeon'].includes(kind)) d('Outside '+kind,variant,o.door||pos(o),id,o.portal?.role);
    else {
      const k=kind==='stairs'?(o.f===2?'South':'North'):kind==='opening'?o.width+' wide':variant;
      const isEdge=p.graph.edges.some(x=>x.site==='surface:'+id);
      const delta=isEdge?loss(x=>x.site==='surface:'+id):0;
      if(delta)essential[kind]=(essential[kind]||0)+1;
      b(kind,k,pos(o),id,'length '+o.length+' / '+(kind==='dock'?(o.voyage?'outbound':o.returnDock!=null?'peer':'unpaired'):isEdge?'graph edge':'local')+' / cut '+delta);
      if(o.voyage)b('Travel','Voyage',o.ports[0],id,'peer '+o.voyage.peer);
    }
  }
  st.cuts=essential;
  for(const z of progression.dungeons) {
    d('Purpose',z.role,z.gates[0].front,z.complex,z.gates.length+' entrances / '+z.hurdles.length+' approach links');
    for(const g of z.gates){
      d('Dungeon access',g.form,g.front,z.complex,g.mode);
      d('Access mode',g.mode,g.front,z.complex,g.form);
    }
  }
  const metrics={};
  for(const t of interiors) {
    const f=t.id;
    const visited=[...all].some(n=>String(n).startsWith('room:'+f+':'));
    const record=(type,k,at,description='')=>d(type,k,at,t.complex,description,f);
    record('Interior',t.kind,pos(t.exits[0]),t.title+(visited?'':' unreached'));
    if(t.diving)record('Environment','Submerged',pos(t.exits[0]));
    for(const z of t.rooms)record('Room',t.kind==='house'?'Building room':z.type,pos(z),t.kind);
    for(const z of t.exits)record('Portal',z.form,pos(z),[z.returnVia,z.target!=null?'floor '+z.target:'world '+z.door].filter(Boolean).join(' '));
    for(const z of t.seams||[])record('Seam',z.kind,[z.x+(z.alongX?0:z.off),z.y+(z.alongX?z.off:0)],t.kind);
    for(const z of t.layers||[])record('Seam','Layer stairs',z.stair,'rise '+z.rise);
    for(const z of t.chasms||[])record('Hazard','Chasm',pos(z),t.kind);
    for(const z of t.diving?.pockets||[])record('Resource','Air pocket',pos(z),arrival('room:'+f+':'+z.piece));
    const s=metrics[t.kind]??={total:0,multi:0,loot:0,gates:0,anchors:0,none:0,rooms:0,layers:0,chasms:0,reached:0};
    s.total++;s.multi+=+(t.exits.length>1);s.rooms+=t.rooms.length;
    const has=list=>list.some(v=>v.interior===f);
    s.loot+=+has(p.pickups);s.gates+=+has(p.gates);s.anchors+=+has(p.anchors);
    s.none+=+(!has(p.pickups)&&!has(p.gates)&&!has(p.anchors));
    s.layers+=+!!t.layers?.length;s.chasms+=+!!t.chasms?.length;
    s.reached+=+visited;
  }
  st.metrics=metrics;
  for(const z of p.pickups)e('Pickup',z.name,z.tile??z.point,z.id,arrival(z.node),z.interior);
  for(const z of p.gates)e('Gate',z.name,z.tile??z.points[0],z.id,'cut '+loss(v=>v.site===z.id),z.interior);
  for(const z of p.anchors)b('Anchor',z.name,pos(z),z.id,arrival(z.cell)+' / '+z.arcs.length+' sectors / highest rise '+Math.max(...z.arcs.map(v=>v.rise)),z.interior);
  for(const z of p.graph.edges.filter(v=>v.action))b('Move',z.name,z.path[0],z.id,'to '+z.path.at(-1),z.interior);
  st.interiorGates=countBy(p.gates.filter(g=>g.interior!=null),g=>interiors[g.interior].kind);
  st.caveEmpty=p.gates.filter(g=>g.interior!=null && interiors[g.interior].kind==='cave' &&
    !p.pickups.some(i=>i.interior===g.interior)).length;
  st.pickupPlaces=countBy(p.pickups,i=>i.kind);
  st.moveLoss=loss(v=>v.action); st.anchorsOnly=loss(v=>['launch','boost'].includes(v.action));
  if(st.found!==p.pickups.length||st.opened!==p.gates.length||reached.size!==all.size)throw Error('Replay mismatch '+seed);
  stats.push(st);
}
const write=(name,data)=>fs.writeFileSync(path.join(__dirname,name),data);
const csv=[['seed','group','class','kind','interior','x','y','ref','details'],...rows].map(r=>r.map(s=>JSON.stringify(String(s??'')).replaceAll('\\"','""')).join(',')).join('\n')+'\n';
write('points.csv',csv);
write('stats.json',JSON.stringify(stats,null,2));
console.log(rows.length);
require('./report.cjs')(rows);
