'use strict';

const TownDraw=(()=>{
  const corners=[[0,0],[1,0],[1,1],[0,1]];
  function tile(path,x,y,mask) {
    if (mask===15) {path.rect(x,y,1,1);return;}
    const k=[3,6,12,9].indexOf(mask);
    for(let j=0;j<3;j++) {
      const [u,v]=corners[(k+j)%4];
      if(j) path.lineTo(x+u,y+v);else path.moveTo(x+u,y+v);
    }
    path.closePath();
  }
  function draw(g,o,px,world) {
    const {materials,plan,roof}=o.style;
    const {wall,beam,trim,road,paving}=materials;
    const ink='#29222a',dark='#312431',pitch=world.width;
    const rnd=(x,y,n)=>TD.hash2(x,y,world.seed+n);
    const rect=(color,x,y,w,h)=>{g.fillStyle=color;g.fillRect(x,y,w,h);};
    const fill=(color,path)=>{g.fillStyle=color;g.fill(path);};
    const stroke=(color,lineWidth,path)=>{g.lineWidth=lineWidth;g.strokeStyle=color;g.stroke(path);};
    const polygon=(color,...points)=>{
      const p=new Path2D();
      for(let j=0;j<points.length;j+=2) p.lineTo(points[j],points[j+1]);
      p.closePath();fill(color,p);
    };
    const diamond=(x,y,r,color)=>polygon(color,x-r,y,x,y-r,x+r,y,x,y+r);
    function pavingStones() {
      const streets=new Path2D(),major=new Path2D(),square=new Path2D();
      for (const [k,[x,y]] of o.streets.entries()) tile(streets,x,y,o.streetMasks?.[k]??15);
      for(const [x,y] of o.main) major.rect(x,y,1,1);
      for(const [x,y] of o.square) square.rect(x,y,1,1);
      fill(road,streets);
      g.save();g.clip(streets);
      fill('#ffedbf38',major);fill(paving,square);
      if(px>=5) for(const [x,y] of o.streets) {
        const a=rnd(x,y,121);
        if(o.wear && a<o.wear*.65) {
          polygon('#59624d92',x,y+.2,x+.68,y,x+.98,y+.71,x+.62,y+1,x,y+.84);
          rect('#c3af8c90',x+.08,y+.27,.45,.25);
          rect('#39493372',x+.2+a,y+.58,.32,.2);
        } else {
          rect(a<.45?'#fff5b92b':'#6d42231e',x+.08,y+.07,.86,.37);
          rect('#62482e28',x+.39,y+.53,.48,.11);
          rect('#ffefcc45',x+.06,y+.67,.21,.12);
        }
      }
      if(o.kind==='city' && o.square.length>4) {
        g.save();g.clip(square);
        const x=o.x+.5,y=o.y+.5;
        const accent=roof[1];
        if(plan.green) {
          // A walkable grass common, divided by crossing paths.
          for(const [a,b] of o.square) if(a!==o.x&&b!==o.y) {
            rect('#77955a',a,b,1,1);
            rect('#9daf692d',a+.04,b+.09,.72,.72);
          }
          diamond(x,y,.72,beam);diamond(x,y,.54,trim);diamond(x,y,.35,accent);
        } else if(plan.mosaic) {
          for(const [a,b] of o.square) {
            rect(road,a+.06,b+.06,.88,.88);rect(trim,a+.15,b+.15,.7,.7);
            diamond(a+.5,b+.5,.3,(a+b)%2?accent:beam);
          }
        } else {
          const bands=[beam,road,trim,accent];
          for(let j=plan.rings;j>0;j--) diamond(x,y,1.55*j/plan.rings,bands[j%4]);
        }
        g.restore();
      }
      if(o.abandoned) fill('#544b407d',streets);
      g.restore();
      // A setback is private ground. Broken strips lead from the lane
      // to the sill but never widen the public street mask.
      if(px>=5) for(const b of o.buildings) if(b.front && b.front[1]!==b.road[1]) {
        const [u,v]=b.front;
        g.save();g.translate(u+.5,v+.5);
        for(let i=0;i<3;i++) rect(b.abandoned?'#9a956c':paving,-.24,-.45+i*.33,.48,.21);
        g.restore();
      }
    }

    function building(b) {
      const d=b.details,wear=b.wear||0;
      const colors=b.abandoned ? ['#403439','#605047',wear>.63?'#8c7960':b.roof[1],'#baac83'] : b.roof;
      const [shade,lower,upper,highlight]=colors;
      const facade=b.abandoned?'#a49379':wall;
      const outline=new Path2D(),border=new Path2D();
      const occupied=new Set(b.footprint.map(([x,y])=>y*pitch+x));
      const sides=[-pitch,1,pitch,-1],fronts=[];

      for(const [x,y,m] of b.footprint) {
        tile(outline,x,y,m);
        const i=y*pitch+x;

        for(let k=0;k<4;k++) if(m&1<<k && !occupied.has(i+sides[k])) {
          const a=corners[k],c=corners[(k+1)%4];
          border.moveTo(x+a[0],y+a[1]);border.lineTo(x+c[0],y+c[1]);
          if(k===2) fronts.push([x,y]);
        }
        if(m!==15) {
          const k=[3,6,12,9].indexOf(m),a=corners[k],c=corners[(k+2)%4];
          border.moveTo(x+a[0],y+a[1]);border.lineTo(x+c[0],y+c[1]);
        }
      }
      if(px<4) {fill(upper,outline);return;}
      g.save();g.clip(outline);
      const h=Math.min(.91,.42+.14*(b.stories-1));
      const flat=d.parapet;
      fill(shade,outline);
      for(const [part,{x:l,y:t,w:W,h:depth}] of b.roofs.entries()) {
        const r=l+W,base=t+depth;
        const H=depth-(occupied.has(base*pitch+l)?0:Math.min(h,depth*.44));
        const cx=l+W/2,cy=t+H/2;
        if(b.roofs[part].tower) {
          rect(ink,l,t,W,H);
          rect(facade,l+.12,t+.12,W-.24,H-.24);
          rect(shade,l+.26,t+.26,W-.52,H-.52);
          for(let j=0;j<W;j+=.5) {
            rect(trim,l+j+.04,t,.29,.2);rect(facade,l+j+.04,t+H-.2,.29,.2);
          }
          for(let j=.24;j<H-.3;j+=.5) {
            rect(trim,l,t+j,.21,.27);rect(facade,r-.21,t+j,.21,.27);
          }
          polygon(upper,l+.35,t+.35,r-.35,t+.35,cx,cy,l+.35,t+H-.35);
          polygon(lower,r-.35,t+.35,r-.35,t+H-.35,l+.35,t+H-.35,cx,cy);
          diamond(cx,cy,.15,trim);
        } else if(flat) {
          rect(upper,l,t,W,H);
          rect(lower,l+.11,t+.11,W-.22,H-.22);
          rect(upper,l+.21,t+.29,W-.42,Math.max(0,H-.5));
          rect(highlight,l,t,W,.15);
          rect(highlight,l,base-.17,W,.14);
          rect(highlight,l,t,.12,H);
          if(W>=2 && H>=1.2) {
            for(let j=l+.2;j<r-.15;j+=.55) rect(trim,j,t,.28,.19);
            rect(shade,l+.34,t+.39,.52,.45);
            rect(trim,l+.34,t+.36,.52,.1);
            rect(beam,l+.54,t+.39,.08,.42);
          }
        } else {
          const vertical=H>W*1.18;
          g.save();
          g.translate(cx,cy);
          if(vertical) g.rotate(-Math.PI/2);
          const L=vertical?H:W,B=vertical?W:H;
          const a=-L/2,c=-B/2;
          const inset=Math.min(L*.44,.06+B*d.hip**2);
          rect(lower,a,c,L,B);
          rect(upper,a,c,L,B/2);
          if(inset>.18) {
            polygon(highlight,a,c,a,-c,a+inset,0);
            polygon(shade,-a,c,-a,-c,-a-inset,0);
            polygon(upper,a,c,a+inset,0,a+inset-.13,0,a,c+.2);
            polygon(shade,a,-c,a+inset,0,a+inset+.14,0,a,-c+.17);
          }
          if(px>=7) {
            const band=.16+d.pitch*.19;
            for(let y=c+.26;y<-c-.06;y+=band) rect('#2b192437',a,y,L,.062);
            for(let j=0;j<L-.5;j++) {
              const k=rnd(l+j,t,472);
              rect('#ffe7ad45',a+j+.09,c+.16,.32+k*.34,.075);
              rect('#33171934',a+j+.16,-c-.19,.34,.085);
            }
          }
          rect(shade,a+inset,-.1,L-2*inset,.26);
          rect(highlight,a+inset,-.12,L-2*inset,.14);
          rect(highlight,a,c,L,.09);
          if (d.dormer && L>=2 && B>=1) {
            const u=Math.min(.91,L*.32,B*.51);
            polygon(ink,-u,-c,0,-.17,u,-c);
            polygon(upper,-u+.13,-c,0,0,u-.13,-c);
            polygon(lower,0,0,u-.13,-c,0,-c);
            rect(trim,-.065,0,.13,-c);
          }
          g.restore();
        }
        if(part) continue;
        if(d.lantern) {
          const size=Math.min(1.34,W*.46,H*.48),x=cx,y=cy;
          const oct=(s,color)=>polygon(color,x-s,y-.43*s,x-.43*s,y-s,x+.43*s,y-s,x+s,y-.43*s,x+s,y+.43*s,x+.43*s,y+s,x-.43*s,y+s,x-s,y+.43*s);
          oct(size,ink);oct(size*.88,trim);oct(size*.75,shade);
          if(d.pitch<.5) {
            oct(size*.66,lower);oct(size*.48,upper);oct(size*.25,highlight);
          } else {
            polygon(upper,x-size*.72,y,x,y-size*.72,x+size*.72,y,x,y+size*.72);
            polygon(lower,x,y-size*.72,x+size*.72,y,x,y+size*.72);
            diamond(x,y,.16,trim);
          }
        }
        if(d.chimney) {
          rect(ink,r-.78,t+.22,.47,.74);
          rect(beam,r-.71,t+.26,.33,.62);
          rect(trim,r-.83,t+.21,.56,.14);
        }
      }
      // Southern walls follow the actual footprint including the backs
      // of open courts. Only the chosen south bay gets a doorway.
      for(const [x,y] of fronts) {
        const base=y+1-h;
        rect(facade,x,base,1,h);
        rect(shade,x,base-.12,1,.19);
        rect(beam,x,base,.095,h);
        if(materials.braced) {
          polygon(beam,x+.08,base,x+.2,base,x+.47,base+h,x+.35,base+h);
        }
        if(d.glazing<.25) {
          rect(beam,x+.2,base+.12,.63,.14);
          rect(dark,x+.28,base+.16,.48,.06);
        } else {
          for(let j=base+.14;j<y+.88;j+=.35) {
            const width=.19+.42*d.glazing;
            rect(beam,x+.52-width/2,j,width,.22);
            rect(b.abandoned?ink:'#ffdd85',x+.58-width/2,j,width-.12,.14);
          }
        }
        if(d.awning) for(let j=0;j<4;j++) rect(j%2?trim:upper,x+j*.25,base-.08,.25,.23);
      }
      if(wear) for(const [x,y] of b.footprint) {
        const f=rnd(x,y,903);
        if (f<wear*.62) {
          polygon('#3c3635',x+.11,y+.33,x+.46,y+.08,x+.94,y+.37,x+.71,y+.76,x+.3,y+.62);
          rect('#a69776',x+.16,y+.25,.65,.1);
          rect('#655346',x+.25,y+.56,.61,.09);
        }
        if(rnd(x,y,904)<wear) {
          rect('#4a603aa6',x+f*.42,y,.27,.39);rect('#748242c7',x+f*.34+.21,y+.06,.21,.23);
        }
      }
      stroke(ink,Math.max(.115,1.7/px),border);
      if (!b.door) {g.restore();return;}
      const [x,y]=b.door;
      g.translate(x+.5,y+.5);
      if(d.fortified) {
        rect(shade,-.5,-.5,1,1);
        rect(trim,-.45,-.49,.9,.15);
        rect(ink,-.31,-.34,.62,.84);
        for(let i=-.45;i<.4;i+=.75) rect(facade,i,-.32,.15,.82);
      }
      rect(beam,-.29,-.06,.58,.56);
      rect(ink,-.2,.03,.4,.47);
      rect(b.abandoned?'#8f8771':trim,-.22,.39,.44,.11);
      g.restore();
    }
    g.save();g.scale(px,px);
    pavingStones();
    for(const b of o.buildings) building(b);
    g.restore();
  }
  return {draw};
})();
