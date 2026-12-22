'use strict';

const TravelMap=(()=>{
  const types={voyage:'Dock',dungeon:'Dungeon passage',stairs:'Stairs',opening:'Opening',mountain:'Ravine bridge',river:'River bridge',water:'Water bridge',dock:'Dock'};
  const colors={'Dungeon passage':'#d7a2ff',Stairs:'#ffd783',Opening:'#ee9b56','Ravine bridge':'#caadfc','River bridge':'#94efb4',
    'Water bridge':'#94efb4',Dock:'#79d7ff',Placed:'#ffffff'};
  const roles={Chokepoint:'#c47658',Hub:'#9880bd',Loop:'#459587','Dead end':'#ba9b57',Isolated:'#687581'};
  const cityColors={Gateway:'#efa878',Junction:'#ffd36c',Port:'#60dcef',Local:'#b9bdbe'};
  const count=n=>n.toLocaleString();
  const views={
    Areas:{
      legend:{'One color per walking area':'#83bdaa','Blocked ground':'#343b3c'},
      summary({areas,links}) {
        const total=areas.reduce((n,a)=>n+a.size,0),biggest=areas.reduce((n,a)=>Math.max(n,a.size),0);
        return count(areas.length)+' areas · '+count(links.length)+' links · '+Math.round(100*biggest/(total||1))+'% in largest';
      }
    },
    Connections:{
      legend:{'Dungeon passage':colors['Dungeon passage'],Stairs:colors.Stairs,Opening:colors.Opening,'Water / river':colors['Water bridge'],
        Ravine:colors['Ravine bridge'],Dock:colors.Dock,Placed:colors.Placed},
      spans:true,color:()=>'#526c63',
      summary:({options})=>count(options.length)+' options · '+count(options.filter(o=>o.object!=null || o.interior!=null).length)+' placed'
    },
    Topology:{
      legend:{...roles,'One way':'#ffecac','Narrow passage':'#ffdf84','Cut link':'#fff3da','Loop link':'#6ff6e2'},
      links:true,color:a=>roles[a.roles[0]],
      summary:({areas,links,groups})=>count(areas.filter(a=>a.choke).length)+' chokepoints · '+
        count(links.filter(e=>!e.oneWay).length-areas.length+groups)+' independent loops'
    },
    'City routes':{
      legend:{...cityColors,'Required route':'#fff9db'},
      cities:true,color:()=>'#37534b',
      summary({cities}) {
        const n=cities.length,local=cities.filter(c=>!c.routes.length).length;
        const routes=cities.reduce((sum,c)=>sum+c.routes.length,0);
        return n ? count(n-local)+' planned · '+count(local)+' local · '+count(routes)+' required route'+(routes===1?'':'s') : 'No cities on this map';
      }
    },
    Progression:{
      progression:true,
      legend:{Start:'#fff19d',Dungeon:'#efc5ff',Route:'#95decc','Visit first':'#ffae79',Unreachable:'#383f48'},
      color:a=>a.unlocks?'#956141':a.distance<0?'#383f48':['#497c67','#406e68','#3d5b67','#3d4c61','#4c4361'][Math.min(4,a.distance)],
      summary({progression,areas}) {
        const amount=(n,unit)=>count(n)+' '+unit+(n===1?'':'s');
        return [amount(areas.filter(a=>a.distance>=0).length,'reachable area'),
          amount(progression.dungeons.length,'dungeon'),
          amount(progression.dungeons.filter(d=>d.requires).length,'conditional passage')].join(' · ');
      }
    }
  };
  const terrain=['#50977f','#b18a57','#7283b8','#ab6f69','#6f9eae','#8f9f56','#ad77a0','#589ba2','#b89b70','#698b64','#8a78a9','#a67351'];
  function palette(graph,view) {
    const chosen=[],packed=new Uint32Array(graph.areas.length+1);
    packed[0]=0xff3c3b34;
    for (const a of graph.areas) {
      // Prefer different colors on opposite banks even when area IDs
      // happen to be a whole palette apart.
      let color=view.color?.(a);
      if (!color) {
        const near=new Set(a.neighbors.map(i=>chosen[i]));
        let k=a.id*7%terrain.length;
        for(let j=0;j<terrain.length && near.has(k);j++) k=(k+1)%terrain.length;
        chosen[a.id]=k;
        color=terrain[k];
      }
      const rgb=parseInt(color.slice(1),16);
      packed[a.id]=0xff000000|(rgb&255)<<16|(rgb&65280)|(rgb>>16);
    }
    return packed;
  }
  function bounds(o) {
    if (o.f&1) {
      const [dx,dy]=TD.DIRS[o.f],n=o.length;
      return [o.x-(dx<0?n-1:0),o.y-(dy<0?n-1:0),n,n];
    }
    const along=o.f%4===0,w=along?o.length:o.width,h=along?o.width:o.length;
    return [o.x-(o.f===4?w-1:0),o.y-(o.f===6?h-1:0),w,h];
  }
  function prepare(graph,px) {
    const {width,height,cells,masks,areas,options,links}=graph;
    const buckets=new Map(),stride=Math.ceil(width/16);
    for(const o of options) {
      if (o.end) {
        for(const [u,v] of [[o.x,o.y],o.end]) {
          const k=(v>>4)*stride+(u>>4);
          if (!buckets.has(k)) buckets.set(k,[]);
          if(!buckets.get(k).includes(o)) buckets.get(k).push(o);
        }
        continue;
      }
      const [x,y,w,h]=bounds(o);
      for (let v=y>>4;v<=(y+h-1)>>4;v++) for(let u=x>>4;u<=(x+w-1)>>4;u++) {
        const k=v*stride+u;
        if(!buckets.has(k)) buckets.set(k,[]);
        buckets.get(k).push(o);
      }
    }
    const labels=[null,...areas.map(a=>({area:a.size,cx:0,cy:0,distance:Infinity,
      halfWidth:Math.ceil((String(a.id).length*4+4)/px),halfHeight:Math.ceil(10/px)}))];
    for(let i=0;i<cells.length;i++) if (cells[i]) {
      const a=labels[cells[i]];
      const mask=masks[i],weight=Connectivity.quarters[mask]/4;
      a.cx+=(i%width+0.5)*weight+(((mask>>1)&1)-((mask>>3)&1))/12;
      a.cy+=(Math.floor(i/width)+0.5)*weight+(((mask>>2)&1)-(mask&1))/12;
    }
    for (const a of areas) {
      labels[a.id].cx/=a.size;
      labels[a.id].cy/=a.size;
    }
    const scan=scanLabelRows(labels,width),row=new Int32Array(width);
    for(let y=0;y<height;y++) {
      for(let x=0;x<width;x++) row[x]=masks[y*width+x]===15?cells[y*width+x]:-1;
      scan(y,row);
    }
    return {...graph,labels,buckets,stride,labelScale:px,markerRadius:Math.max(14,px*2)};
  }

  function drawCities(g,graph,sites,px) {
    // Draw the same clipped blocks and street tiles as the Objects layer.
    const roads='#fff9db',ink='#18282a';
    const {objects}=sites;
    const labels=[];
    for (const [y,row] of sites.rows.entries()) if (row) for (let k=0;k<row.length;k+=4) {
      const region=sites.regions[row[k+1]];
      if (region.kind!=='city') continue;
      g.fillStyle=cityColors[objects[region.object].role]+'60';
      fillSiteTile(g,row[k],y,px,row[k+3]);
    }
    for (const c of graph.cities) {
      const city=objects[c.object],color=cityColors[c.role];
      let top=city.y;
      for (const [,y] of city.tiles) top=Math.min(y,top);
      g.fillStyle='#19282b';
      for (const b of city.buildings) for (const [x,y,m] of b.footprint) fillSiteTile(g,x,y,px,m);
      g.fillStyle=color;
      for (const [k,[x,y]] of city.streets.entries()) fillSiteTile(g,x,y,px,city.streetMasks?.[k] ?? 15);
      for (const route of city.routes) {
        const crossing=objects[route.crossing];
        const [u,v]=crossing.ports[1-route.port];
        top=Math.min(top,v-1);
        g.beginPath();
        for (const [x,y] of route.path) g.lineTo((x+0.5)*px,(y+0.5)*px);
        g.lineTo((u+0.5)*px,(v+0.5)*px);
        g.lineJoin='round';
        g.strokeStyle=ink;g.lineWidth=Math.max(3,px*0.86);g.stroke();
        g.strokeStyle=roads;g.lineWidth=Math.max(1.5,px*0.43);g.stroke();
        const mark=Math.max(4,px);
        g.fillStyle=ink;g.fillRect((u+0.5)*px-mark/2-1,(v+0.5)*px-mark/2-1,mark+2,mark+2);
        g.fillStyle=roads;g.fillRect((u+0.5)*px-mark/2,(v+0.5)*px-mark/2,mark,mark);
      }
      const x=(city.x+0.5)*px,y=(city.y+0.5)*px;
      const r=Math.max(4,px*0.94);
      g.fillStyle=ink;g.fillRect(x-r,y-r,2*r,2*r);
      g.fillStyle=color;g.fillRect(x-r+2,y-r+2,2*r-4,2*r-4);
      labels.push({text:city.name+' · '+city.role,x,y:Math.max(11,top*px-12),color});
    }
    g.textAlign='center';g.textBaseline='middle';g.font='600 13px system-ui';
    const occupied=new Set();
    for (const {text,x,y,color} of labels) {
      const w=g.measureText(text).width+14;
      const cx=Math.max(w/2,Math.min(graph.width*px-w/2,x));
      const keys=[];
      for(let j=Math.floor((y-10)/20);j<=Math.floor((y+10)/20);j++)
        for(let i=Math.floor((cx-w/2)/20);i<=Math.floor((cx+w/2)/20);i++) keys.push(j+','+i);
      if (keys.some(key=>occupied.has(key))) continue;
      for (const k of keys) occupied.add(k);
      g.fillStyle=ink;g.fillRect(cx-w/2,y-10,w,20);
      g.fillStyle=color;g.fillText(text,cx,y);
    }
  }

  function draw(g,graph,view,px,sites) {
    const {areas,links,options,labels,width}=graph;
    g.save();
    if (view.cities) {drawCities(g,graph,sites,px);g.restore();return;}
    function line(o,color,weight,offset=0.5,outline=true) {
      if (o.end) {
        g.save();
        g.strokeStyle=color;g.lineWidth=weight;
        g.setLineDash([px,px*0.6]);g.beginPath();g.moveTo((o.x+.5)*px,(o.y+.5)*px);
        for(const [x,y] of o.path||[o.end]) g.lineTo((x+.5)*px,(y+.5)*px);
        g.stroke();
        if(o.oneWay) {
          g.translate((o.x+o.end[0]+1)*px/2,(o.y+o.end[1]+1)*px/2);
          g.rotate(Math.atan2(o.end[1]-o.y,o.end[0]-o.x));
          g.scale(Math.max(3,px),Math.max(3,px));
          g.beginPath();g.moveTo(1,0);g.lineTo(-1,-.82);g.lineTo(-1,.82);g.closePath();
          g.fillStyle='#ffecac';g.fill();
        }
        g.restore();
        return;
      }
      const [dx,dy]=TD.DIRS[o.f];
      const ax=px*(o.x+(dx ? (1-dx)/2 : o.width*offset));
      const ay=px*(o.y+(dy ? (1-dy)/2 : o.width*offset));
      const bx=ax+dx*o.length*px,by=ay+dy*o.length*px;
      g.beginPath();g.moveTo(ax,ay);g.lineTo(bx,by);
      if(outline && weight>2) {
        g.strokeStyle='#15252c';g.lineWidth=weight+2;g.stroke();
      }
      g.strokeStyle=color;g.lineWidth=weight;g.stroke();
    }
    if(view.spans) {
      // A thin mark is one viable axis. White cores are installed spans.
      for (const o of options) if(o.object==null && !o.end) {
        const color=colors[types[o.type]];
        const offset=o.type==='opening'?0.7:o.type==='stairs'?0.3:0.5;
        const t=Math.max(1,px*0.23);
        line(o,color+(o.from===o.to?'65':'c9'),t,offset,false);
      }
      for(const o of options) if(o.object!=null || o.end) {
        line(o,colors[types[o.type]],Math.max(3,px*0.8));
        if (!o.end) line(o,colors.Placed,Math.max(1,px*0.25));
      }
    }
    if(view.links) {
      for(const a of areas) for(const {i,parent} of a.necks) {
        const x=(i%width+parent%width+1)*px/2;
        const y=(Math.floor(i/width)+Math.floor(parent/width)+1)*px/2;
        const w=i%width===parent%width?px:Math.max(1,px/3);
        const h=i%width!==parent%width?px:Math.max(1,px/3);
        g.fillStyle=view.legend['Narrow passage'];
        g.fillRect(x-w/2,y-h/2,w,h);
      }
      for(const e of links)
        line(options[e.sites[0]],e.oneWay?'#ffecac':view.legend[e.cut?'Cut link':'Loop link'],Math.max(2,px*0.46));
    }
    if (view.progression) {
      const {start,dungeons}=graph.progression;
      for (const o of options) if (o.link!=null && areas[o.from-1].distance>=0)
        line(o,o.requires?view.legend['Visit first']:view.legend.Route,Math.max(2,px*.52));
      function marker(x,y,color,label) {
        const r=graph.markerRadius;
        g.save();
        g.translate((x+.5)*px,(y+.5)*px);
        g.fillStyle=color;g.lineWidth=2;g.strokeStyle='#1b2024';
        g.beginPath();g.arc(0,0,r,0,Math.PI*2);g.fill();g.stroke();
        g.font='bold '+Math.ceil(r*1.1)+'px system-ui';g.fillStyle='#192629';
        g.textAlign='center';g.textBaseline='middle';g.fillText(label,0,0,r*1.7);
        g.restore();
      }
      for (const a of areas) if (a.unlocks) {
        const {x,y,distance}=labels[a.id];
        if (Number.isFinite(distance)) marker(x-.5,y-.5,view.legend['Visit first'],'A'+a.id);
      }
      for (const d of dungeons) for (const {front:[x,y]} of d.gates)
        marker(x,y,view.legend.Dungeon,d.complex+1);
      if (start) marker(start.x,start.y,view.legend.Start,'S');
      g.restore();
      return;
    }
    g.textAlign='center';g.textBaseline='middle';g.font='600 13px system-ui';
    g.lineWidth=3;g.strokeStyle='#17282ccc';g.fillStyle='#fffaed';
    for (const a of areas) {
      const {x,y,distance}=labels[a.id];
      if (!Number.isFinite(distance)) continue;
      g.strokeText(a.id,x*px,y*px);
      g.fillText(a.id,x*px,y*px);
    }
    g.restore();
  }

  function inspect(graph,sites,view,x,y) {
    const {width,height,cells,areas,buckets,stride,links}=graph;
    if (x<0 || y<0 || x>=width || y>=height) return '';
    const cell=Math.floor(y)*width+Math.floor(x),id=Connectivity.areaAt(graph,x,y);
    if (view.progression) {
      const {start,dungeons}=graph.progression;
      const at=(u,v)=>Math.hypot(u+.5-x,v+.5-y);
      const points=[];
      if (start) points.push([at(start.x,start.y),'Player start · Area '+start.area]);
      for (const d of dungeons) {
        const tags=['Dungeon '+(d.complex+1)+' · '+d.role+' · Area '+d.area];
        const hurdles=d.hurdles.map(h=>{
          const change=h.rise>0?' up '+h.rise:h.rise<0?' down '+(-h.rise):'';
          return (h.requires?'Visit area '+h.requires+' → ':'')+(types[h.kind]||h.kind)+change+' → '+h.to;
        });
        tags.push('Start '+start.area+(hurdles.length?' → '+hurdles.join(' → '):' · Direct access'));
        if (d.anchor!=null) tags.push('Linked to '+(sites.objects[d.anchor].name||sites.objects[d.anchor].kind));
        if (d.requires) tags.push('Visit area '+d.requires+' to unlock passage');
        for (const t of d.gates) {
          const mode={walk:'Walk out',light:'Light pedestal',drop:'One-way drop'}[t.mode];
          points.push([at(...t.front),[...tags,t.form+' · '+mode+' · Area '+t.area].join('\n')]);
        }
      }
      const hit=points.sort(([a],[b])=>a-b)[0];
      if (hit && hit[0]<=graph.markerRadius/graph.labelScale) return hit[1];
      if (!id) return '';
      const depth=areas[id-1].distance;
      return 'Area '+id+' · '+(depth<0?'Unreachable':depth+' crossings from start')+
        dungeons.filter(d=>d.requires===id).map(d=>'\nUnlocks passage '+(d.complex+1)).join('');
    }
    if (view.cities) {
      const hit=sites.objects[sites.at(x,y)?.object];
      const city=hit?.kind==='city' ? hit : sites.objects[hit?.requiredBy];
      if (city) {
        const c=graph.cities.find(c=>c.object===city.id);
        const info=[city.name+' · '+c.role+' · Area '+c.area];
        for (const r of c.routes) {
          const option=graph.options[r.option];
          info.push(types[option.type]+' → '+(r.to===c.area ? 'Same-area shortcut' : r.to ? 'Area '+r.to : 'Water access'));
        }
        if (!c.routes.length) info.push('No required crossings');
        return info.join('\n');
      }
    } else if (view.spans || view.links) {
      const hits=(buckets.get((y>>4)*stride+(x>>4))||[]).filter(o=>{
        if (view.links && o.link==null) return false;
        if (o.end) return (o.path||[[o.x,o.y],o.end]).some(([a,b])=>Math.floor(x)===a && Math.floor(y)===b);
        const [u,v,w,h]=bounds(o);
        if (x<u || x>=u+w || y<v || y>=v+h) return false;
        if (!(o.f&1)) return true;
        const [dx,dy]=TD.DIRS[o.f];
        return Math.abs((x-o.x-0.5)*dy-(y-o.y-0.5)*dx)<1;
      });
      if (hits.length) return hits.sort((a,b)=>Number(b.object!=null)-Number(a.object!=null)).map(o=>{
        const e=links[o.link];
        if (o.end) return (o.type==='voyage'?'Sea route':'Dungeon passage')+' · Area '+o.from+(o.oneWay?' → ':' ↔ ')+o.to;
        const dest=o.to===o.from?' · Same-area shortcut':!o.to?' · Water access':' ↔ '+o.to+(e?.cut==null?'':e.cut?' · Cut link':' · Loop link');
        return (o.object!=null?'Placed ':'Possible ')+types[o.type].toLowerCase()+' · '+o.width+' wide × '+o.length+' long · Area '+o.from+dest;
      }).join('\n');
    }
    if (!id) return '';
    const a=areas[id-1];
    const regions=a.regions.map(i=>{
      const r=sites.regions[i];
      return r.name || TD.regionTypes[r.kind].label+' #'+(i+1);
    });
    const text=['Area '+id+' · '+a.size.toLocaleString()+' tiles · Tier '+a.tier,
      ...(a.roles?[a.roles.join(' · ')+' · Group '+a.group]:[]),
      'Regions  '+(regions.join(', ')||'—'),
      ...(a.roles?['Neighbors  '+(a.neighbors.join(', ')||'None')]:[])];
    const neck=a.necks.find(n=>n.i===cell||n.parent===cell);
    if (neck) text.push('Narrow passage · '+neck.size+' tiles on the smaller side');
    if (a.cities) text.push('Cities  '+a.cities.map(i=>sites.objects[i].name).join(', '));
    if (a.entrances) text.push('Entrances  '+a.entrances.map(i=>sites.objects[i].kind).join(', '));
    const choices=Object.entries(a.options).map(([k,n])=>n+' '+types[k].toLowerCase()+(n===1||k==='stairs'?'':'s'));
    if (choices.length) text.push('Options  '+choices.join(' · ')+' · '+a.built+' placed');
    return text.join('\n');
  }
  return {views,palette,prepare,draw,inspect};
})();
