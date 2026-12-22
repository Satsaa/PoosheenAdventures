'use strict';

const InteriorDraw=(()=>{
  const palettes={
    cave:['#17191f','#4e403b','#76604a','#957858','#b89c73','#c9ad83'],
    dungeon:['#151621','#393346','#594e65','#82768a','#9f9298','#bbb0ad'],
    temple:['#131d23','#305053','#45716e','#749488','#cab590','#ead5a9'],
    house:['#211c20','#5c392c','#8c583c','#bd8150','#ce9b65','#e6b781']
  };
  const entryColors={cave:'#9de7ca',dungeon:'#d9b6ff',temple:'#ffdb83',house:'#ffc197'};
  function path(loop,side) {
    const p=new Path2D();
    for(const [x,y] of Interiors.contour(loop,side)) p.lineTo(x,y);
    p.closePath();
    return p;
  }
  function draw(g,map,px) {
    const {w,h,kind,walls,seed}=map;
    const cave=kind==='cave',house=kind==='house';
    const style=house && map.materials;
    const [voidColor,edge,rock,rim,ground,light]=map.abandoned ?
      ['#191c1c','#413935','#6a6051','#82735f','#97866e','#a9997c'] :
      map.diving ? ['#091926','#102636','#235064','#5d929e','#176883','#49a6b0'] :
      style ? ['#211c20',style.beam,style.road,style.trim,style.wall,style.paving] : palettes[kind];
    const box=(x,y,w,h,color)=>{g.fillStyle=color;g.fillRect(x,y,w,h);};
    const fill=(p,color)=>{g.fillStyle=color;g.fill(p,'evenodd');};
    g.save();
    g.scale(px,px);
    box(0,0,w,h,voidColor);
    // Each face meets its neighbours on the same centre-to-corner
    // section used for collision. No overlaid rectangles at bends.
    const surface=new Path2D(),outer=new Path2D();
    for(const loop of walls) {
      outer.addPath(path(loop,1));
      surface.addPath(path(loop,-1));
    }
    function face(loop,raised=false) {
      const out=Interiors.contour(loop,1),inside=Interiors.contour(loop,-1);
      for(let i=0;i<loop.length;i++) {
        const a=out.at(i-1),b=out[i],c=inside[i],d=inside.at(i-1);
        const run=Math.max(Math.abs(a[0]-b[0]),Math.abs(a[1]-b[1]));
        function point(t,z) {
          return a.map((v,k)=>(v+(b[k]-v)*t)*(1-z)+(d[k]+(c[k]-d[k])*t)*z);
        }
        function panel(t,u,p,q,color) {
          const s=new Path2D();
          for(const pt of [point(t,p),point(u,p),point(u,q),point(t,q)]) s.lineTo(...pt);
          s.closePath();fill(s,color);
        }
        const north=raised ? b[0]<a[0] : b[0]>a[0];
        panel(0,1,.09,.92,north?rock:edge);
        panel(0,1,.12,.43,rock);
        panel(0,1,.44,.51,rim);
        const n=Math.max(1,Math.round(run/(cave?2.4:1.55)));
        for(let j=0;j<n;j++) {
          const shade=TD.hash2(j,i,seed);
          panel((j+.03)/n,(j+.97)/n,.16,.39,shade>.6?'#ffffff10':'#00000012');
          if (north) {
            panel(j/n,(j+.04)/n,.52,.9,edge);
            panel(j/n,(j+1)/n,.72,.76,'#20192644');
          }
        }
      }
    }
    fill(outer,edge);
    for(const loop of walls) face(loop);
    fill(surface,ground);
    g.save();g.clip(surface,'evenodd');
    const floor=Interiors.floor(map);
    for(let i=0;i<floor.length;i++) if (floor[i]) {
      const x=i%w,y=Math.floor(i/w),r=TD.hash2(x,y,seed);
      if (house && map.wear && r<map.wear*.29) {
        box(x,y,1,.85,'#534f4159');box(x+.2,y+.4,.66,.08,'#3b342d80');
      }
      if (style?.tiled) {
        box(x+.035,y+.035,.93,.93,r>.5?'#89433222':'#78402913');
        box(x,y,.05,1,'#56353444');
      } else if (house) {
        box(x,y,1,.055,'#80513870');
        if ((x+y*2)%4===0) box(x,y,.06,1,'#80513860');
      } else if (!cave) {
        box(x+.04,y+.04,.93,.93,r>.5?'#fff5ce16':'#2921360a');
      }
      if(map.diving && r<.12) {
        box(x+.07,y+.56,.61,.06,'#78efeb56');
        box(x+.47,y+.49,.36,.07,'#78efeb4a');
      }
      if (cave && r<.19) {
        box(x+.13,y+.22,.31,.16,'#56413836');
        box(x+.49,y+.58,.18,.12,light);
      }
      box(x,y,1,1,r>.5?'#ffe6c209':'#351f1808');
    }
    g.strokeStyle='#24182930';g.lineJoin='miter';g.lineWidth=.85;g.stroke(surface);
    g.restore();
    // Central trace at the joint. Door jambs occupy one native tile
    // either side of it, just as on the perimeter.
    function divider(s) {
      g.save();g.translate(s.x,s.y);
      if (s.alongX) g.transform(0,1,1,0,0,0);
      for(const [x,width] of [[0,s.off],[s.off+s.width,s.span-s.off-s.width]]) {
        box(x,0,width,2,edge);
        box(x,.08,width,1.77,rock);
        box(x,.14,width,.61,rim);
        box(x,.8,width,.13,edge);
        for(let i=0;i<width;i++) box(x+i,.98,.08,.88,edge);
        box(x===0?width-.13:x,0,.13,2,edge);
      }
      g.restore();
    }
    for (const s of map.seams||[]) if(s.kind==='door') divider(s);
    for(const s of map.chasms||[]) {
      g.save();g.translate(s.x,s.y);
      if(s.alongX) g.transform(0,1,1,0,0,0);
      box(0,0,s.span,2,'#0e111a');
      box(0,0,s.span,.38,edge);
      box(0,0,s.span,.08,rock);
      box(0,1.88,s.span,.12,edge);
      for(let j=0;j<s.span;j++) box(j+.1,.12,.8,TD.hash2(j,s.x,seed)*.52,'#ffffff0d');
      g.restore();
    }
    for(const {loop,rise,level,stair:[x,y]} of map.layers||[]) {
      fill(path(loop,1),edge);
      face(loop,rise>0);
      fill(path(loop,-1),rise>0?'#d1b587':'#947857');
      if (Math.abs(level)>1) fill(path(loop,-1),rise>0?'#ffedb040':'#32201944');
      box(x,y,2,2,edge);
      for(let j=0;j<5;j++) box(x+.12,y+j*.4,1.76,.26,rim);
    }
    for(const {x,y} of map.diving?.pockets??[]) {
      g.save();g.translate(x+.5,y+.5);
      for(const [u,v,r] of [[0,0,.49],[.43,-.52,.23],[-.04,-.87,.13]]) {
        g.beginPath();g.arc(u,v,r,0,Math.PI*2);
        g.fillStyle='#92fff1';g.fill();
        g.strokeStyle='#103a52';g.lineWidth=.09;g.stroke();
        g.beginPath();g.arc(u,v,r*.67,0,Math.PI*2);
        g.fillStyle='#23849a';g.fill();
        box(u-.5*r,v-.48*r,.55*r,.37*r,'#eeffff');
      }
      g.restore();
    }
    for (const [i,e] of map.exits.entries()) {
      g.save();g.translate(e.x+.5,e.y+.5);
      if (e.form==='wall') {
        box(-.5,.5,1,1,rim);
        box(-.38,.5,.76,.87,voidColor);
      } else if (e.form==='door') {
        box(-.5,.5,1,2,voidColor);
        for(const x of [-.5,.37]) box(x,.5,.13,2,rim);
        box(-.35,.67,.7,1.66,edge);
        for (const x of [-.31,-.09,.13]) box(x,.74,.18,1.5,rock);
        box(.16,1.48,.13,.13,'#ffda78');
      }
      if (e.form.startsWith('stairs-')) {
        box(-.9,-.9,1.8,1.8,edge);
        for(let j=0;j<5;j++) box(-.84,-.86+j*.36,1.68,.22,rim);
      }
      if (e.form==='shaft') {
        if(e.returnVia==='light') {
          box(-1,-1,2,2,'#294c61');box(-.85,-.85,1.7,1.7,'#75eadc');
          box(-.64,-.64,1.28,1.28,'#edffff');
          box(-.32,-1.7,.64,2.1,'#a5fff694');box(-.09,-2.1,.18,2.4,'#f8fffa');
        } else {
          box(-.5,-.5,1,1,'#51435a');
          for(let i=0;i<3;i++) for(const d of [-1,1]) box(i*d*.15-.09,.16-i*.15,.18,.18,'#c2cee0');
          g.restore();continue;
        }
      }
      if (e.form==='down') {
        box(-.5,-.5,1,1,edge);
        box(-.42,-.42,.84,.84,voidColor);
        for(let i=0;i<3;i++) for(const d of [-1,1]) box(i*d*.12-.07,.26-i*.11,.14,.12,'#d8a2ff');
        g.fillStyle='#d8a2ff';g.font='bold .45px system-ui';g.textAlign='center';g.textBaseline='middle';
        g.fillText(String(i+1),0,-.17,.77);
        g.restore();continue;
      }
      if(e.form!=='wall' && e.form!=='door') g.translate(.78,-.78);
      const size=e.form==='wall'?.64:.82;
      g.scale(size,size);
      box(-.7,-.7,1.4,1.4,'#191725');
      g.strokeStyle=e.returnVia==='light'?'#9bfff2':e.form==='down'?'#d8a2ff':'#ffdf80';g.lineWidth=.12;
      g.strokeRect(-.67,-.67,1.34,1.34);
      g.fillStyle=g.strokeStyle;g.font='bold 1px system-ui';g.textAlign='center';g.textBaseline='middle';
      g.fillText(String(i+1),0,0);g.restore();
    }
    g.restore();
  }

  // The marker and its hit area fit the same tile as the opening.
  const radius=.5/Math.SQRT2;
  function markerIndex(maps) {
    const cells=new Map();
    for(const m of maps) for(const e of m.exits) if (e.target==null)
      cells.set(e.door.join(','),m);
    return (x,y)=>cells.get(Math.floor(x)+','+Math.floor(y));
  }
  function overview(g,maps,px) {
    g.save();g.scale(px,px);
    for (const m of maps) for(const e of m.exits) if (e.target==null) {
      const [x,y]=e.door,r=radius;
      g.save();g.translate(x+.5,y+.5);g.rotate(Math.PI/4);
      g.fillStyle='#1b1b25';g.fillRect(-r,-r,2*r,2*r);
      g.fillStyle=entryColors[m.kind];g.fillRect(-r*.74,-r*.74,1.48*r,1.48*r);
      g.restore();
    }
    g.restore();
  }
  return {draw,overview,entryColors,markerIndex};
})();
