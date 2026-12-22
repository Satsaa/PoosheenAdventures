'use strict';

const GameplayDraw=(()=>{
  const features={
    settlements:['Settlements','#dbab73'],caves:['Caves','#9286ba'],temples:['Temples','#d58e8c'],
    dungeons:['Dungeons','#c56b58'],crossings:['Crossings','#52b2ad'],vertical:['Ascent','#8da2bf'],
    detours:['Detours','#8da85a'],equipment:['Equipment','#c1ad4e']
  };
  const labels=Object.fromEntries(Object.values(features));
  const dim='#485360';
  function pigment(hex,intensity) {
    const channel=i=>Math.round(parseInt(hex.slice(i,i+2),16)*intensity);
    return 0xff000000|(channel(5)<<16)|(channel(3)<<8)|channel(1);
  }
  function prepare({world,data,px,variant}) {
    const {gameplay,gameAccess,progression,objects}=data;
    if(!gameplay || !gameAccess) return {legend:{},summary:'No exploration regions'};
    const {zones,runs,width,height}=gameplay;
    const detail=variant==='Inner areas',inner=gameAccess.inner;
    const areas=new Int32Array(width*height);
    let areaColors=new Uint32Array(zones.length+1);
    const visited=gameAccess.zones.filter(z=>z.areas.length).length;
    areaColors[0]=pigment(dim,.8);
    const attrs=zones.map(z=>{
      const a=gameAccess.zones[z.id-1];
      const ranked=Object.entries(z.traits).sort((a,b)=>b[1]-a[1]);
      const color=features[ranked[0][0]][1];
      areaColors[z.id]=pigment(a.areas.length?color:dim,.84+.24*((z.id*17)%19)/19);
      return ranked.map(([key,value])=>features[key][0]+' '+value.toFixed(2)+'×');
    });
    for(let i=0;i<runs.length;i+=3) areas.fill(runs[i+2],runs[i],runs[i+1]);
    const rounds=gameAccess.zones.map(()=>new Set());
    for(const a of gameAccess.areas) if(a.round) rounds[a.zone-1].add(a.round);
    const legend=detail?{}:{...labels};
    const centres=[];
    const byEdge=new Map(gameAccess.links.map(e=>[e.id,e]));
    if(detail) {
      const byArea=new Map(gameAccess.areas.map(a=>[a.id,a.inner]));
      areaColors=new Uint32Array(inner.length+1);
      areaColors[0]=pigment(dim,1);
      const palette=['#63bba7','#7fabe1','#beb0e8','#e1b665','#cb8c81','#9eab68','#ad85bc'];
      for(const p of [...inner].sort((a,b)=>a.round-b.round)) {
        const color=palette[((p.round||1)-1)%palette.length];
        legend['Round '+(p.round||1)]=color;
        areaColors[p.id]=pigment(color,.74+.32*((p.id*11)%17)/16);
      }
      areas.fill(0);
      const r=data.itemRuns;
      for(let j=0;r && j<r.length;j+=3) areas.fill(byArea.get(r[j+2])||0,r[j],r[j+1]);
      // A centroid can fall on a cliff or in a bay. Pick a point on
      // reachable floor near it, with room for the label on both sides.
      for(const p of inner) centres[p.id]={x:0,y:0,n:0,best:Infinity,id:p.id};
      for(let j=0;r && j<r.length;j+=3) {
        const c=centres[areas[r[j]]];
        if(!c) continue;
        for(let i=r[j];i<r[j+1];i++) {c.x+=i%width;c.y+=Math.floor(i/width);c.n++;}
      }
      const start=progression?.start;
      for(let j=0;r && j<r.length;j+=3) {
        const c=centres[areas[r[j]]];
        if(!c) continue;
        for(let i=r[j];i<r[j+1];i++) {
          const x=i%width,y=Math.floor(i/width);
          if(start && Math.hypot(start.x-x,start.y-y)*px<15) continue;
          const margin=Math.min(x,width-1-x,i-r[j],r[j+1]-i);
          const loss=(x-c.x/c.n)**2+(y-c.y/c.n)**2+36/(1+margin);
          if(loss<c.best) {c.best=loss;c.u=(x+.5)*px;c.v=(y+.5)*px;}
        }
      }
      legend['Within area']='#b4c6c8';
    }
    Object.assign(legend,{'Unreachable':dim,'Built link':'#fff1c1','Start':'#fcffeb'});
    const sea=new Map();
    for(const e of gameAccess.links) if(e.kind==='voyage') {
      legend['Sea route']='#98eff2';
      const dock=objects[e.object];
      for(const [x,y] of dock.voyage.path) sea.set(y*width+x,e);
    }
    return {
      areas,areaColors,legend,
      summary:detail?inner.length+' inner areas · '+visited+' gameplay regions · color by discovery round':
        visited+' reachable gameplay regions · color by strongest preference',
      hint:detail?'tap an area for destinations, entrances and requirements':'tap a region for preferences and connections',
      inspect(x,y) {
        const i=Math.floor(y)*width+Math.floor(x);
        const voyage=sea.get(i);
        if(voyage) return 'Sea route · Area '+voyage.from+' ↔ '+voyage.to+' · '+(objects[voyage.object].voyage.path.length-1)+' water steps';
        if(detail) {
          const p=inner[areas[i]-1];
          if(!p) return '';
          const entrances=new Set(p.access.map(({from,via})=>{
            const e=byEdge.get(via);
            const needs=e.needs?.map(group=>group.join(' + ')).join(' or ');
            return ['From '+from+' by '+(e.kind||e.action),e.obstacle,needs,
              e.requires?'Visit walking area '+e.requires+' first':'',e.oneWay?'one way':''].filter(Boolean).join(' · ');
          }));
          return ['Inner area '+p.id+' · Gameplay region '+p.zone,
            'Round '+(p.round||1)+' · '+p.areas.length+' walking '+(p.areas.length===1?'area':'areas'),
            p.features.join(', '),...entrances].join('\n');
        }
        const id=areas[i];
        if(!id) return '';
        const z=zones[id-1],a=gameAccess.zones[id-1];
        const host=z.regions.map(([r])=>data.regions[r]?.kind).filter(Boolean);
        const timing=[...rounds[id-1]].sort((a,b)=>a-b);
        return ['Gameplay region '+id,[...new Set(host)].join(', '),
          a.inner.length?a.inner.length+' inner '+(a.inner.length===1?'area':'areas'):'No route from start',
          timing.length?'Discovery rounds '+timing.join(', '):'',
          a.routes+' routes · '+a.settlements+' settlements · '+a.dungeons+' dungeons · '+a.items+' items',
          ...attrs[id-1]].filter(Boolean).join(' · ');
      },
      draw(g) {
        g.save();
        g.lineWidth=Math.max(1,px*.4);
        for(const internal of detail?[true,false]:[false]) {
          g.strokeStyle=internal?legend['Within area']:legend['Built link'];
          g.beginPath();
          for(const link of gameAccess.links) {
            if(detail && (link.fromInner===link.toInner)!==internal) continue;
            if(link.kind==='voyage') {
              for(const dock of [objects[link.object],objects[link.peer]]) {
                const [[x,y],[u,v]]=dock.ports;
                g.moveTo((x+.5)*px,(y+.5)*px);
                g.lineTo((u+.5)*px,(v+.5)*px);
              }
              continue;
            }
            if(link.paths) {
              for(const path of link.paths) {
                const [x,y]=path[0],[u,v]=path.at(-1);
                g.moveTo((x+.5)*px,(y+.5)*px);
                g.lineTo((u+.5)*px,(v+.5)*px);
              }
              continue;
            }
            const ports=link.action?[link.path[0],link.path.at(-1)]:link.interior!=null?
              data.interiors[link.interior].exits.map(e=>e.front):objects[link.object]?.ports;
            if(!ports || ports.length<2) continue;
            const [[x,y],[u,v]]=ports;
            g.moveTo((x+.5)*px,(y+.5)*px);
            g.lineTo((u+.5)*px,(v+.5)*px);
          }
          g.stroke();
        }
        if(sea.size) {
          g.save();
          g.strokeStyle=legend['Sea route'];
          g.setLineDash([px*1.5,px*.75]);
          g.beginPath();
          for(const link of gameAccess.links) if(link.kind==='voyage') {
            const path=objects[link.object].voyage.path;
            g.moveTo((path[0][0]+.5)*px,(path[0][1]+.5)*px);
            for(const [x,y] of path) g.lineTo((x+.5)*px,(y+.5)*px);
          }
          g.stroke();
          g.restore();
        }
        if(detail) {
          const occupied=new Set();
          g.textAlign='center';g.textBaseline='middle';g.font='600 14px system-ui';
          g.lineWidth=3;g.strokeStyle='#243338';g.fillStyle='#fff9e4';
          for(const c of centres.slice(1).sort((a,b)=>b.n-a.n)) {
            if(!Number.isFinite(c.best)) continue;
            const x=Math.floor(c.u/14),y=Math.floor(c.v/10);
            const cells=[x+','+y,(x+1)+','+y,x+','+(y+1),(x+1)+','+(y+1)];
            if(cells.some(k=>occupied.has(k))) continue;
            cells.forEach(k=>occupied.add(k));
            g.strokeText(String(c.id),c.u,c.v);
            g.fillText(String(c.id),c.u,c.v);
          }
        }
        const start=progression?.start;
        if(start) {
          g.beginPath();
          g.arc((start.x+.5)*px,(start.y+.5)*px,Math.max(4,1.3*px),0,2*Math.PI);
          g.fillStyle='#fcffeb';
          g.fill();
          g.strokeStyle='#253b33';
          g.stroke();
        }
        g.restore();
      }
    };
  }
  return {prepare};
})();
if(typeof module!=='undefined') module.exports=GameplayDraw;
