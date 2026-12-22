'use strict';

const ItemDraw=(()=>{
  const ink='#102129',locked='#ff967d',opened='#81e6b3',neutral='#ffe0a2';
  function badge(g,point,px,size,color,text,square=false) {
    const [x,y]=point;
    g.save();
    g.translate((x+.5)*px,(y+.5)*px);
    g.strokeStyle=ink;
    g.lineWidth=Math.max(1,size*.17);
    g.fillStyle=color;
    g.beginPath();
    if (square) g.rect(-size,-size,size*2,size*2);
    else g.arc(0,0,size,0,Math.PI*2);
    g.fill();
    g.stroke();
    if (text==='✓') {
      g.lineWidth=size*.23;
      g.beginPath();
      g.moveTo(-size*.59,0);
      g.lineTo(-size*.15,size*.46);
      g.lineTo(size*.59,-size*.48);
      g.stroke();
    } else if (text==='◆') {
      g.fillStyle=ink;
      g.rotate(Math.PI/4);
      g.fillRect(-size*.41,-size*.41,size*.82,size*.82);
    } else if (size>=5) {
      g.fillStyle=ink;
      g.font='bold '+Math.round(size*1.35)+'px sans-serif';
      g.textAlign='center';g.textBaseline='middle';
      g.fillText(text,0,size*.06);
    }
    g.restore();
  }
  const actionColor='#8de8fa';
  const need=groups=>(groups||[]).map(group=>group.join(' + ')).join(' or ');
  const same=(a,b)=>a[0]===b[0] && a[1]===b[1];

  function access(data,world,reached,wave,legend) {
    const current=new Set(wave.reached);
    const possible=new Set(data.itemPlan.waves.flatMap(w=>w.reached));
    const areas=new Uint8Array(world.width*world.height),runs=data.itemRuns;
    for(let i=0;i<runs.length;i+=3) {
      const a=runs[i+2];
      const index=current.has(a)?3:reached.has(a)?2:possible.has(a)?1:0;
      areas.fill(index,runs[i],runs[i+1]);
    }
    const colors={'No route':'#39444f','Later':'#917575','Explored':'#658782','New ground':'#b8c973'};
    Object.assign(legend,colors);
    const areaColors=Uint32Array.from(Object.values(colors),c=>0xff000000|(parseInt(c.slice(5),16)<<16)|
      (parseInt(c.slice(3,5),16)<<8)|parseInt(c.slice(1,3),16));
    return {areas,areaColors};
  }

  // A path records both flanks of a corner. Tint the checked tiles, but
  // connect the actual endpoints directly to avoid drawing a false bend.
  function showPaths(g,px,moves,aim) {
    for(const {path,enabled,arcs} of moves) {
      if(arcs) {
        const [x,y]=path[0];
        for(const {radius,lo,hi,rise} of arcs) {
          g.beginPath();
          g.arc((x+.5)*px,(y+.5)*px,radius*px,lo,hi);
          g.strokeStyle=ink;g.lineWidth=5;g.stroke();
          g.strokeStyle=rise>0?'#ffda82':actionColor;g.lineWidth=3;g.stroke();
        }
        if(aim) {
          const t=(Math.atan2(aim.y/px-y-.5,aim.x/px-x-.5)+Math.PI*2)%(Math.PI*2);
          const hit=arcs.find(a=>t>=a.lo && t<a.hi);
          const radius=hit?.radius??Math.max(...arcs.map(a=>a.radius));
          const u=(x+.5+radius*Math.cos(t))*px,v=(y+.5+radius*Math.sin(t))*px;
          g.beginPath();g.moveTo((x+.5)*px,(y+.5)*px);g.lineTo(u,v);
          g.strokeStyle=hit?'#faffed':locked;g.lineWidth=2;g.stroke();
          if(hit) {
            g.beginPath();g.arc(u,v,4,0,Math.PI*2);g.fillStyle='#fff';g.fill();
          }
        }
        continue;
      }
      const [x,y]=path[0],[u,v]=path.at(-1);
      const color=enabled?actionColor:locked;
      g.fillStyle=color+'42';
      for(const [a,b] of path) g.fillRect(a*px,b*px,px,px);
      g.beginPath();
      g.moveTo((x+.5)*px,(y+.5)*px);
      g.lineTo((u+.5)*px,(v+.5)*px);
      g.strokeStyle=ink;g.lineWidth=4;g.stroke();
      g.strokeStyle=color;g.lineWidth=2;g.stroke();
      g.save();
      g.translate((u+.5)*px,(v+.5)*px);
      g.rotate(Math.atan2(v-y,u-x));
      const size=Math.max(4,Math.min(11,px*.4));
      g.beginPath();
      g.moveTo(size,0);g.lineTo(-size,-size);g.lineTo(-size,size);g.closePath();
      g.strokeStyle=ink;g.stroke();g.fillStyle=color;g.fill();
      g.restore();
    }
  }

  function layer(frame,data,px,round,overview,world,room) {
    const p=data.itemPlan;
    if (!p) return frame;
    const all=round<0,markers=new Map(),legend=room?{...frame.legend}:{};
    const waves=all?p.waves:p.waves.slice(0,round+1);
    const reached=new Set(waves.flatMap(w=>w.reached)),open=new Set(waves.flatMap(w=>w.opened));
    const visible=new Set(p.graph.edges.filter(e=>reached.has(e.from)||!e.oneWay && reached.has(e.to)).map(e=>e.site));
    const collected=new Set((all?waves:waves.slice(0,-1)).flatMap(w=>w.found));
    const skills=new Set(p.pickups.filter(t=>collected.has(t.id)).flatMap(t=>t.grants));
    if (!all && !room) frame={...frame,...access(data,world,reached,waves.at(-1),legend)};
    const climate=overview && !room && p.graph.exposure;
    const runs=data.itemRuns;
    const at=i=>{
      let a=0,b=runs.length/3;
      while(a<b) {
        const k=(a+b)>>1;
        if(i<runs[3*k]) b=k;
        else if(i>=runs[3*k+1]) a=k+1;
        else return climate.zones[climate.owner[runs[3*k+2]]-1];
      }
    };
    if(climate) for(const z of new Set(Object.values(climate.owner))) {
      const t=climate.zones[z-1];
      legend[t.name]=t.color;
    }
    const size=room?px*.6:overview?Math.max(8,px*1.1):px*.55;
    const pickupNumber=t=>p.waves.findIndex(w=>w.found.includes(t.id))+1;
    const local=item=>room?room.id===item.interior:overview || item.interior==null;
    function add(point,marker) {
      if(!point) return;
      const key=point.join(',');
      if(!markers.has(key)) markers.set(key,{point,items:[]});
      markers.get(key).items.push(marker);
    }
    if (overview && !room) {
      const start=data.progression.start;
      legend.Start='#f9f5df';
      add([start.x,start.y],{color:legend.Start,text:'S',label:'Player start'});
    }
    for (const g of p.gates) if (all || visible.has(g.id)) {
      if(!local(g) && (room || !data.interiors[g.interior]?.exits.some(e=>same(g.tile,[e.x,e.y])))) continue;
      const color=all?neutral:open.has(g.id)?opened:locked;
      const label=all?'Obstacle':open.has(g.id)?'Open':'Blocked';
      legend[label]=color;
      const at=p.waves.findIndex(w=>w.opened.includes(g.id));
      const when=at<0?'No route':at===p.waves.length-1?'Opens after collection':'Opens in round '+(at+1);
      for (const point of room?[g.tile]:g.points) add(point,{color,text:all?'!':open.has(g.id)?'✓':'×',
        interior:g.interior,square:true,label:[g.name,need(g.needs),when].filter(Boolean).join(' · ')});
    }
    const byAnchor=new Map();
    for(const e of p.graph.edges.concat(p.transitions||[])) if(e.action && e.path?.length) {
      if(!byAnchor.has(e.anchor)) byAnchor.set(e.anchor,[]);
      const enabled=reached.has(e.from) && (!e.requires || reached.has(e.requires)) &&
        (!e.needs || e.needs.some(group=>group.every(k=>skills.has(k))));
      byAnchor.get(e.anchor).push({...e,enabled});
    }
    for(const anchor of p.anchors||[]) if(local(anchor)) {
      const moves=(byAnchor.get(anchor.id)||[]).filter(e=>!e.arc);
      if(anchor.arcs?.length) moves.push({arcs:anchor.arcs,path:[[anchor.x,anchor.y]],from:anchor.cell});
      if(!all && !moves.some(e=>reached.has(e.from)||reached.has(e.to))) continue;
      const point=[anchor.x,anchor.y];
      const routes=moves.map(e=>{
        if(e.arcs) return [...new Set(e.arcs.map(a=>a.radius+' tiles'+(a.rise>0?' · climb '+a.rise:'')))].join(' / ');
        const out=same(e.path[0],point),dest=out?e.path.at(-1):e.path[0];
        return [e.name||e.action,(out?'to ':'from ')+dest.join(', '),need(e.needs),
          e.effects?'Local action':e.enabled?'':'Blocked'].filter(Boolean).join(' · ');
      });
      legend['Action']=actionColor;
      if(anchor.arcs?.some(a=>a.rise>0)) legend['Climb arc']='#ffda82';
      add(room || anchor.interior==null?point:anchor.point,{
        text:'◆',color:actionColor,interior:anchor.interior,
        label:[anchor.name||anchor.kind,...routes].join('\n'),
        moves:room || anchor.interior==null?moves:[]});
    }
    for (const t of p.pickups) if (local(t) && (all || waves.at(-1)?.found.includes(t.id))) {
      const n=pickupNumber(t),color=t.color||neutral;
      legend[n+' · '+t.name+(t.optional?' (optional)':'')]=color;
      const next=p.pickups.filter(q=>t.dependents.includes(q.id)).map(q=>q.name);
      const impact=t.optional?'Optional · '+t.benefit+(t.benefit===1?' route':' routes'):
        t.access+(t.access===1?' location depends':' locations depend')+' on this';
      add(room?t.tile:t.point,{color,text:String(n),interior:t.interior,
        label:[t.name,t.grants.join(' + '),t.title||'Surface',t.tile.join(', '),impact,
          next.length?'Needed for '+next.join(', '):''].filter(Boolean).join(' · ')});
    }

    // One entry may lead to several rooms, gates and pickups. Keep the
    // stack centred over the door and give every destination its own action.
    const groups=[...markers.values()];
    function hit(x,y,radius=0) {
      let best,nearest=Math.max(radius,size/px);
      for(const group of groups) {
        const d=Math.hypot(group.point[0]+.5-x,group.point[1]+.5-y);
        if(d<=nearest) {nearest=d;best=group;}
      }
      return best;
    }
    const count=(n,label)=>n+' '+label+(n===1?'':'s');
    return {...frame,legend:overview || room?legend:frame.legend,
      summary:overview?[count(p.pickups.length,'item'),count(p.gates.length,'obstacle'),
        count(p.waves.length-1,'discovery round')].join(' · '):frame.summary,
      hint:'tap a marker to inspect routes and entrances',
      inspect(x,y,radius) {
        const group=hit(x,y,radius);
        if(!group) {
          const t=climate && at(Math.floor(y)*world.width+Math.floor(x));
          const text=frame.inspect(x,y);
          if(!t) return text;
          const gear=p.pickups.find(q=>q.grants.includes(t.ability));
          return [text,t.name+' · '+t.scope+' · '+(gear?.name??t.ability)+' required'].filter(Boolean).join('\n');
        }
        const {point,items}=group;
        const buttons=[],moves=items.flatMap(m=>m.moves||[]);
        if(room) {
          const exit=frame.exitAt(...point.map(v=>v+.5));
          if(exit) buttons.push({title:'Use exit',run:()=>frame.activate(exit.x+.5,exit.y+.5)});
        } else {
          const ids=new Set(items.map(m=>m.interior));
          const door=frame.entranceAt?.(...point);
          if(door) ids.add(door.id);
          for(const id of ids) if(id!=null) buttons.push({
            title:'Enter '+data.interiors[id].title,run:()=>frame.enterRoom(id)
          });
        }
        return {text:items.map(m=>m.label).join('\n'),buttons,
          aiming:moves.some(m=>m.arcs),
          paint:moves.length?(g,scale,aim)=>showPaths(g,px*scale,moves,aim):null};
      },
      activate(x,y,radius) {
        if(hit(x,y,radius)) return false;
        return frame.activate(x,y);
      },
      draw(g) {
        frame.draw?.(g);
        if(climate) for(let j=0;j<runs.length;j+=3) {
          const t=climate.zones[climate.owner[runs[j+2]]-1];
          if(!t) continue;
          g.fillStyle=t.color+(all?'4a':skills.has(t.ability)?'28':'77');
          for(let i=runs[j],end;i<runs[j+1];i=end) {
            const y=Math.floor(i/world.width);
            end=Math.min((y+1)*world.width,runs[j+1]);
            g.fillRect((i%world.width)*px,y*px,(end-i)*px,px);
          }
        }
        for (const {point,items} of groups) {
          const main=items.at(-1);
          badge(g,point,px,main.square?size*.72:size,main.color,main.text,main.square);
          if(items.length>1) {
            const d=.7*size/px;
            const m=items[0],extra=items.length>2;
            badge(g,[point[0]+d,point[1]-d],px,size*.55,m.color,extra?'+':m.text,!extra && m.square);
          }
        }
      }
    };
  }
  return {layer,badge};
})();
