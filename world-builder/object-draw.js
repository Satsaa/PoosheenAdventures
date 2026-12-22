'use strict';

const worldObjectPalette={
  Roofs:[178,77,50],Paving:[210,177,128],Abandoned:[85,75,68],Temple:[240,205,127],
  Dungeon:[79,73,109],Cave:[39,28,30],Timber:[180,124,71],Stone:[204,189,150]
};
function objectSummary({objects,counts}) {
  const n=counts.city||0,v=counts.village||0;
  return n+' '+(n===1?'city':'cities')+' · '+v+' village'+(v===1?'':'s')+
    ' · '+(objects.length-n-v)+' other sites';
}
function describeSite(sites,x,y) {
  const pos=sites.at(x,y);
  if (!pos) return '';
  const o=sites.objects[pos.object];
  if (o.buildings) {
    const b=o.buildings[sites.buildingAt(x,y)];
    const place=(o.abandoned?'Abandoned ':'')+o.name;
    const district=o.kind==='city'?sites.subs[pos.sub].name:'Village';
    const info=b ? (b.abandoned?'Abandoned ':'')+TownPlans.catalog.uses[b.kind]+' · '+b.stories+(b.stories===1?' floor':' floors')+(b.door?'':' · No entrance')
      : o.buildings.length+' buildings';
    return place+' · '+district+'\n'+info;
  }
  const title=o.kind==='cave' ? 'Cave entrance' : o.kind==='opening' ? 'Cliff opening' :
    (o.embedded?'Cliffside ':'')+(o.variant ? o.variant+' ':'')+o.kind;
  return title[0].toUpperCase()+title.slice(1)+' · '+(o.width && o.length ? o.length+' × '+o.width+' · ' : '')+
    'Tier '+o.tier+(o.requiredBy!=null ? '\nRequired by '+sites.objects[o.requiredBy].name : '');
}

// A bank may leave only one dry triangle where cuts intersect.
function fillSiteTile(g,x,y,px,mask) {
  if (mask===15) return g.fillRect(x*px,y*px,px,px);
  const corners=[[0,0],[1,0],[1,1],[0,1]];
  g.beginPath();
  for (let k=0;k<4;k++) if (mask & (1<<k)) {
    const [u,v]=corners[k],[a,b]=corners[(k+1)%4];
    g.moveTo((x+u)*px,(y+v)*px);
    g.lineTo((x+a)*px,(y+b)*px);
    g.lineTo((x+0.5)*px,(y+0.5)*px);
    g.closePath();
  }
  g.fill();
}

// Draw in eighths of a native tile. All silhouettes are constrained to
// the reserved footprint. At low resolution keep the identifying colours.
function drawWorldObjects(g,sites,px,world) {
  const s=px/8;
  function box(x,y,w,h,color) {
    const l=Math.round(x*s),t=Math.round(y*s);
    g.fillStyle=color;
    g.fillRect(l,t,Math.round((x+w)*s)-l,Math.round((y+h)*s)-t);
  }
  function poly(color,...points) {
    g.beginPath();
    for (let k=0;k<points.length;k+=2) g.lineTo(points[k]*s,points[k+1]*s);
    g.closePath();
    g.fillStyle=color;
    g.fill();
  }
  const roll=(x,y,n)=>TD.hash2(x,y,world.seed+n);
  const wood='#56372b',post='#f3c580',black='#241f24',stone='#776956';
  function diagonalDeck(o,timber) {
    const [dx,dy]=TD.DIRS[o.f],dock=o.kind==='dock';
    const corners=[[0,0],[1,0],[1,1],[0,1]];
    const rails=[],posts=[];
    g.save();
    g.scale(px,px);
    g.beginPath();
    function piece([x,y],m) {
      if (m===15) {
        g.rect(x,y,1,1);
        return;
      }
      const k=[3,6,12,9].indexOf(m);
      const point=n=>[x+corners[n%4][0],y+corners[n%4][1]];
      const a=point(k),b=point(k+2);
      g.moveTo(...a);g.lineTo(...point(k+1));g.lineTo(...b);g.closePath();
      rails.push([a,b]);
      if ((x-o.x)%3===0) posts.push(a);
    }
    o.tiles.forEach((p,k)=>piece(p,o.masks[k]));
    o.aprons.forEach((m,k)=>piece(o.ports[k],m));
    // Clip once so plank lines run uninterrupted across tile seams.
    g.clip();
    g.fillStyle=timber;
    g.fillRect(o.x-o.length-5,o.y-o.length-5,2*o.length+10,2*o.length+10);
    if (px>=3) {
      g.save();
      g.translate(o.x+0.5,o.y+0.5);
      g.transform(dx,dy,-dy,dx,0,0);
      for (let t=-1;t<=o.length+2;t+=0.25) {
        g.fillStyle='#77462e';g.fillRect(t,-5,0.07,10);
        if (px>5) {g.fillStyle='#e5af6d';g.fillRect(t+0.07,-5,0.05,10);}
      }
      g.restore();
      g.strokeStyle=wood;g.lineWidth=0.28;
      g.beginPath();
      for (const [a,b] of rails) {g.moveTo(...a);g.lineTo(...b);}
      g.stroke();
      for (const [x,y] of posts) {
        g.fillStyle=wood;g.fillRect(x-0.25,y-0.25,0.5,0.5);
        g.fillStyle=post;g.fillRect(x-0.14,y-0.14,0.28,0.28);
      }
      if (dock) {
        const [x,y]=o.ports[1];
        g.fillStyle=wood;
        g.fillRect(x+(dx>0?0.86:0),y,0.14,1);
        g.fillRect(x,y+(dy>0?0.86:0),1,0.14);
      }
    }
    g.restore();
  }
  function deck(o) {
    const dock=o.kind==='dock',high=o.variant==='mountain';
    const timber=high?'#915339':dock?'#bd834a':'#d19759';
    if (o.f&1) return diagonalDeck(o,timber);
    const cells=new Set(o.tiles.map(([x,y])=>y*world.width+x));
    const vertical=o.f===2 || o.f===6;
    for (const [u,v] of o.tiles) {
      const x=u*8,y=v*8,i=v*world.width+u;
      const along=dock ? cells.has(i-world.width)||cells.has(i+world.width) : vertical;
      box(x,y,8,8,timber);
      if (px<3) continue;
      for (let k=0;k<8;k+=3) {
        box(x+(along?0:k),y+(along?k:0),along?8:1,along?1:8,'#76452f');
        if (px>5) box(x+(along?0:k+1),y+(along?k+1:0),along?8:1,along?1:8,'#e5af6d');
      }
      for (const side of [-1,1]) {
        if (!cells.has(i+side) && (dock||vertical))
          box(x+(side>0?7:0),y,1,8,wood);
        if (!cells.has(i+side*world.width) && (dock||!vertical))
          box(x,y+(side>0?7:0),8,1,wood);
      }
    }
    if (px>=4) for (const [u,v] of o.tiles) {
      const i=v*world.width+u;
      for (const dx of [-1,1]) for (const dy of [-1,1]) {
        const a=cells.has(i+dx),b=cells.has(i+dy*world.width);
        if ((a||b) && !(high && (vertical?!a:!b) && (u+v)%2===0 && dx===dy)) continue;
        const x=u*8+(dx>0?5:0),y=v*8+(dy>0?5:0);
        box(x,y,3,3,wood);box(x+1,y,1,2,post);
      }
    }
  }

  function cut(o) {
    const x=o.x*8,y=o.y*8,w=o.width*8,h=o.length*8;
    if (o.kind==='opening') {
      // Continue each column of the two landings through the cut. Sample
      // inside the ground tiles, clear of the crest outline and wall strata.
      const left=o.x*px,top=o.y*px,cols=o.width*px,rows=o.length*px;
      const patch=g.getImageData(left,top-px,cols,rows+2*px);
      const data=patch.data,stride=cols*4,north=Math.floor(px/2)*stride;
      const south=north+(rows+px)*stride;
      for (let j=0;j<rows;j++) for (let i=0;i<cols;i++) {
        const t=j/(rows-1),mix=t*t*(3-2*t);
        const fleck=roll(left+i,top+j,73);
        const shade=4*t*(1-t)*(fleck<0.08 ? 13 : fleck>0.92 ? -15 : -4);
        for (let k=i*4;k<i*4+3;k++)
          data[(j+px)*stride+k]=data[north+k]*(1-mix)+data[south+k]*mix+shade;
      }
      g.putImageData(patch,left,top-px,0,px,cols,rows);
      for (const side of [0,1]) {
        const a=side?x+w:x,d=side?-1:1;
        poly('#5a3b2b',a,y,a+d*3,y,a+d*2,y+12,a,y+16);
        poly('#856142',a,y,a+d*2,y,a+d,y+11,a,y+14);
      }
      return;
    }
    box(x,y,w,h,'#49362c');
    for (let j=1;j<h;j+=3) {
      box(x+1,y+j,w-2,2,'#94714f');
      box(x+2,y+j,w-4,1,'#eed298');
      if (w>8) {
        box(x+1,y+j,2,1,'#cea877');
        box(x+w-3,y+j,2,1,'#cea877');
      }
    }
  }

  function landmark(o) {
    const x=o.x*8,y=o.y*8,w=o.w*8,h=o.h*8;
    if (o.variant==='dive') {
      poly('#69d7ce',x,y+2,x+2,y+1,x+6,y+1,x+8,y+2,x+8,y+5,x+6,y+7,x+2,y+7,x,y+5);
      box(x+1,y+2,6,4,'#156276');box(x+2,y+3,4,3,'#0c2940');
      box(x+2,y+1,3,1,'#d7ffec');box(x+4,y+6,3,1,'#afeade');
      box(x+6,y,1,1,'#c7ffff');box(x+4,y+2,1,1,'#b0faff');
      return;
    }
    if (o.variant==='shaft') {
      poly('#553f33',x,y+2,x+2,y,x+6,y,x+8,y+2,x+8,y+6,x+6,y+8,x+2,y+8,x,y+6);
      poly('#211c28',x+1,y+3,x+3,y+1,x+5,y+1,x+7,y+3,x+7,y+5,x+5,y+7,x+3,y+7,x+1,y+5);
      box(x+2,y+7,4,1,'#ac8c63');
      for(let j=0;j<2;j++) for(const sign of [-1,1])
        box(x+3+j*sign,y+4-j,2,1,'#d8a2ff');
      return;
    }
    if (o.kind==='cave'||o.kind==='dungeon') {
      poly('#483228',x,y+8,x,y+3,x+2,y,x+6,y,x+8,y+3,x+8,y+8);
      poly('#19161c',x+1,y+8,x+1,y+4,x+3,y+2,x+5,y+2,x+7,y+4,x+7,y+8);
      box(x+1,y+7,6,1,o.kind==='dungeon'?'#af9ab5':'#735741');
      return;
    }
    const holy=o.kind==='temple';
    const bright=holy?'#ffe3a3':'#b0a1a1',middle=holy?'#ce9654':'#69617b',
      dark=holy?'#74452f':'#373345',roof=holy?'#34716c':'#494456';
    for (const part of o.parts) {
      const a=part.x*8,b=part.y*8,l=part.w*8,t=part.h*8;
      box(a,b,l,t,dark);box(a+1,b+1,l-2,t-2,middle);
      box(a+1,b+1,l-2,2,bright);
      if (part.kind==='tower') {
        box(a+2,b+4,l-4,t-6,dark);
        for(let i=1;i<l-2;i+=4) box(a+i,b,2,3,bright);
        box(a+l/2-1,b+t-6,2,4,black);
      } else if (part.kind==='facade'||part.kind==='columns') {
        for(let i=2;i<l-1;i+=5) {
          box(a+i,b+5,2,t-8,dark);box(a+i-1,b+4,1,t-7,bright);
        }
        box(a+1,b+t-4,l-2,2,bright);
      } else if (part.kind!=='entrance') {
        box(a+2,b+3,l-4,t-9,roof);
        const inset=Math.min(l/4,t/4);
        poly(holy?'#569286':'#625d70',a+2,b+3,a+l-2,b+3,a+l-inset,b+inset,a+inset,b+inset);
        box(a+inset,b+inset,l-2*inset,2,bright);
        for(let i=2;i<l-2;i+=5) box(a+i,b+t-5,2,4,bright);
      }
    }
    const u=o.door[0]*8,v=o.door[1]*8;
    box(u,v-3,8,11,bright);box(u+1,v-1,6,9,dark);box(u+2,v,4,8,black);
    box(u+1,v+6,6,2,stone);
    if (o.embedded||holy) {
      poly(bright,u-4,v-3,u+4,v-10,u+12,v-3);
      box(u+3,v-6,2,2,roof);
    }
  }
  g.save();
  // Colour open ground by its district, including half tiles at corners.
  for (const [v,row] of sites.rows.entries()) if (row) {
    for (let j=0;j<row.length;j+=4) {
      const sub=sites.subs[row[j+2]],host=sites.objects[sub.object];
      if(!host?.style) continue;
      const tint=host.abandoned?'#686745':host.style.materials.ground;
      g.fillStyle=tint+(sub.kind==='market'?'ab':sub.kind==='village'||sub.kind==='gardens'?'46':'85');
      fillSiteTile(g,row[j],v,px,row[j+3]);
    }
  }
  for (const o of sites.objects) {
    if (o.buildings) TownDraw.draw(g,o,px,world);
    else if (o.kind==='dock'||o.kind==='bridge') deck(o);
    else if (o.kind==='stairs'||o.kind==='opening') cut(o);
    else landmark(o);
  }
  g.restore();
}
